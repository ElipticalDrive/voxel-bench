//! A field: one value per index of a grid, row by row, such as one per pixel of a frame. Its
//! grid is the one its writer states (from a size, see `size`); the value holds only the
//! values. One generic type: each value type makes a distinct edge type (`Field<Rgb>` and
//! `Field<u32>` never bind to each other), and what is written here is written once for all
//! of them.
pub use crate::divide;
pub mod knobs;
pub mod focus;
pub(crate) mod history;
pub mod map;
pub(crate) mod matrix;
pub mod occlusion;
pub(crate) mod radial;
pub mod exposure;
pub use crate::mean;
pub mod window;

use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, OnceLock};

use crate::image::{Image, Rgb};
use mr_core::{Across, Category, Element, Family, Parts, Port, Split, Stored};

#[derive(Clone, Debug, PartialEq)]
pub struct Field<T> {
    /// Row by row from the top left.
    pub values: Vec<T>,
}

impl<T> Field<T> {
    /// What a function over a grid of `extent` (width, height) writes over `rows` (first, one
    /// past the last; see `Io::rows`): `f` called for every index of those rows. Its values
    /// are those rows' only; the system joins the shares of a split node into the whole grid.
    pub(crate) fn from_fn(extent: [u32; 2], rows: [u32; 2], mut f: impl FnMut([u32; 2]) -> T) -> Field<T> {
        let mut values = Vec::with_capacity(extent[0] as usize * (rows[1] - rows[0]) as usize);
        for y in rows[0]..rows[1] {
            for x in 0..extent[0] {
                values.push(f([x, y]));
            }
        }
        Field { values }
    }
    /// The values of `rows` of a whole grid's field `w` wide.
    pub fn rows(&self, w: u32, rows: [u32; 2]) -> &[T] {
        let w = w as usize;
        &self.values[rows[0] as usize * w..rows[1] as usize * w]
    }
}

/// What a field edge of value type `T` carries.
pub type Value<T> = Arc<Field<T>>;

/// A port carrying fields of `T`; stored, an array of `T`'s element, row by row. Scalar code
/// built together reads it with [`at`] and [`len`] and writes it with [`collect`] and
/// [`scattered`].
pub fn port<T: Element>(name: &'static str) -> Port {
    Port::of::<Value<T>>(name).category(Category::new(
        "field",
        "One value per cell of a grid, row by row.",
    ).of(const { &T::CATEGORY })).code("scalar", concat!(module_path!(), "::{at, len, collect, scattered}")).stored(Stored {
        types: T::TYPES,
        shared: T::SHARED,
        measure: mr_core::measure_of::<T>(),
        fields: T::FIELDS,
        form: T::FORM.map(|knobs| mr_core::Form { name: T::SHARED.unwrap_or(std::any::type_name::<T>()), apply: form::<T>, knobs }),
        elements: Some(elements::<T>),
        collect: Some(collected::<T>),
        ..Stored::new(T::WORDS, upload::<T>, download::<T>)
    }).splits::<Field<T>>()
}

/// How a field divides: into tiles, each the whole width of some rows (what a function over a
/// grid can be asked to cover, [`mr_core::Io::rows`]), joined row after row. A tile reads any
/// distance into its neighbours: the tile a cell lies in answers for it.
impl<T: Element> Split for Field<T> {
    type Value = Value<T>;
    type Piece = Value<T>;
    const REACH: Across = Across::Anywhere;
    fn count(v: &Value<T>) -> usize {
        v.values.len()
    }
    fn piece(v: &Value<T>, [first, end]: [u32; 2]) -> Value<T> {
        Arc::new(Field { values: copies(&v.values[first as usize..end as usize]).collect() })
    }
    fn join(pieces: Vec<Value<T>>, _: Option<Value<T>>) -> Value<T> {
        let mut values = Vec::with_capacity(pieces.iter().map(|p| p.values.len()).sum());
        for piece in pieces {
            match Arc::try_unwrap(piece) {
                Ok(own) => values.extend(own.values),
                Err(held) => values.extend(copies(&held.values)),
            }
        }
        Arc::new(Field { values })
    }
}

/// The elements `of` again, each through its words.
fn copies<T: Element>(of: &[T]) -> impl Iterator<Item = T> {
    let mut words = Vec::with_capacity(T::WORDS);
    of.iter().map(move |e| {
        words.clear();
        e.write(&mut words);
        T::read(&words)
    })
}

/// The values of the field `v`, for a dynamic form the system makes ([`mr_core::derive`]).
fn elements<T: Element>(v: &mr_core::Value) -> (&dyn std::any::Any, usize) {
    let f = v.downcast_ref::<Value<T>>().expect("a field of its type");
    (&f.values, f.values.len())
}

/// The field of `values` (a `Vec<T>`, the rows written in order), as [`collect`] writes it.
fn collected<T: Element>(_: [u32; 2], _: [u32; 2], values: Box<dyn std::any::Any>) -> mr_core::Value {
    let values = *values.downcast::<Vec<T>>().expect("values of the field's type");
    Box::new(Arc::new(Field { values }) as Value<T>)
}

/// Fields as a container of elements ([`mr_core::Container`]).
struct Fields;

impl mr_core::Container for Fields {
    fn port<T: Element>() -> Port {
        port::<T>("")
    }
    fn map<A: Element, B: Element>(v: &mr_core::Value, to: fn(&A) -> B) -> Option<mr_core::Value> {
        let held = v.downcast_ref::<Value<A>>()?;
        Some(Box::new(Arc::new(Field { values: held.values.iter().map(to).collect() }) as Value<B>))
    }
}

/// The fields of the elements of family `F` (holding any set of its parts) as fields of those
/// holding fewer: their scalar `narrow` ([`mr_core::narrow_family`]).
pub struct Parted<F>(PhantomData<F>);

impl<F: Family> Parted<F> {
    /// The field `v` as one of elements holding the parts whose bits are set in `taken`.
    pub fn narrow(v: &mr_core::Value, taken: u32) -> mr_core::Value {
        mr_core::narrow_family::<F, Fields>(v, taken)
    }
    /// Element `e` of `F` as the one holding the parts of `B` ([`mr_core::family_to`]).
    pub fn to<A: mr_core::InFamily<Family = F>, B: mr_core::InFamily<Family = F>>(e: &A) -> B {
        mr_core::family_to(e)
    }
}

/// The scalar code naming [`Parted::<F>::narrow`] and [`Parted::<F>::to`], made once per family.
fn parted_code<F: Family>() -> &'static str {
    static MADE: OnceLock<Mutex<HashMap<std::any::TypeId, &'static str>>> = OnceLock::new();
    let mut made = MADE.get_or_init(Default::default).lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let name = std::any::type_name::<F>();
    let code = || &*Box::leak(format!("{}::{{Parted::<{name}>::narrow, Parted::<{name}>::to}}", module_path!()).into_boxed_str());
    made.entry(std::any::TypeId::of::<F>()).or_insert_with(code)
}

fn parted_variant<F: Family>(held: u32) -> Port {
    F::port::<Fields>(held).code("scalar", parted_code::<F>()).parts(Parts { parts: F::PARTS, variant: mr_core::variant(parted_variant::<F>), stated: &[], members: false, input_knobs: &[] })
}

/// A port carrying fields of the elements of family `F` (as declared: holding no part): each
/// edge's value holds the parts its readers read ([`mr_core::Parts`]), its elements those of `F`
/// holding them.
pub(crate) fn parted<F: Family>(name: &'static str) -> Port {
    Port { name, ..parted_variant::<F>(0) }
}

/// The value of the pixel `d` away from `px` in a frame `size` large, the pixel clamped to
/// the frame (a border pixel repeats outward); the default where `values` ends short. The
/// scalar side of `clamped_px` in WGSL.
#[inline]
pub fn clamped_at<T: Copy + Default>(values: &[T], px: [u32; 2], d: [i32; 2], size: [u32; 2]) -> T {
    let near = |p: u32, d: i32, n: u32| (p as i32 + d).clamp(0, n as i32 - 1) as u32;
    let (x, y) = (near(px[0], d[0], size[0]), near(px[1], d[1], size[1]));
    values.get((y * size[0] + x) as usize).copied().unwrap_or_default()
}

/// The WGSL of [`clamped_at`] over a colour field read at any index, its input port named
/// `$port`: `fn $self.at(px, dx, dy, screen) -> vec3<f32>`, the colour `dx`, `dy` away from `px`
/// clamped to the frame, black past the field's end.
macro_rules! clamped_wgsl {
    ($port:literal) => {
        concat!(
            "fn $self.at(px: vec2<u32>, dx: i32, dy: i32, screen: vec2<u32>) -> vec3<f32> {\n",
            "    let q = clamped_px(px, vec2<i32>(dx, dy), screen);\n",
            "    let i = q.y * screen.x + q.x;\n",
            "    if i >= $count.", $port, " { return vec3<f32>(0.0); }\n",
            "    let c = $any.", $port, "(i);\n",
            "    return vec3<f32>(c.x, c.y, c.z);\n",
            "}\n"
        )
    };
}
pub(crate) use clamped_wgsl;

/// Whether the sum of `terms` is at least 0, decided exactly (no rounding can turn it): each
/// term is added into an expansion of floats by error-free sums (Shewchuk's grow-expansion),
/// whose largest nonzero part has the sum's sign. Where the terms cancel in real numbers it is
/// exactly 0, so two sides working in different precisions agree on every tie of their own
/// values (fxaa and its reference, which compare second differences this way). Overflow aside.
pub(crate) fn sum_at_least_zero<T, const N: usize>(terms: [T; N]) -> bool
where
    T: Copy + Default + PartialOrd + std::ops::Add<Output = T> + std::ops::Sub<Output = T>,
{
    let mut parts = [T::default(); N];
    for (n, t) in terms.into_iter().enumerate() {
        let mut q = t;
        for p in &mut parts[..n] {
            let s = q + *p;
            let b = s - q;
            *p = (q - (s - b)) + (*p - b);
            q = s;
        }
        parts[n] = q;
    }
    let zero = T::default();
    parts.iter().rev().find(|p| **p != zero).is_none_or(|p| *p >= zero)
}

/// The WGSL of [`sum_at_least_zero`] for nine terms: `$self.sum_at_least_zero(terms)`.
macro_rules! sum_at_least_zero_wgsl {
    () => {
        "fn $self.sum_at_least_zero(terms: array<f32, 9>) -> bool {
    var parts = array<f32, 9>(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for (var n = 0; n < 9; n++) {
        var q = terms[n];
        for (var k = 0; k < n; k++) {
            let s = q + parts[k];
            let b = s - q;
            parts[k] = (q - (s - b)) + (parts[k] - b);
            q = s;
        }
        parts[n] = q;
    }
    for (var k = 8; k >= 0; k--) {
        if parts[k] != 0.0 { return parts[k] > 0.0; }
    }
    return true;
}
"
    };
}
pub(crate) use sum_at_least_zero_wgsl;

/// The family's luma weights of red, green and blue.
pub(crate) const LUMA: [f32; 3] = [0.299, 0.587, 0.114];

/// The luma of colour `c`, 0.299 r + 0.587 g + 0.114 b ([`LUMA`]), added in this order (fxaa,
/// the edge outline). The scalar side of [`luma_wgsl!`].
#[inline]
pub(crate) fn luma(c: crate::image::Rgb) -> f32 {
    LUMA[0] * c[0] + LUMA[1] * c[1] + LUMA[2] * c[2]
}

/// Whether colours `a` and `b` of neighbouring pixels lie across an edge: their lumas
/// ([`luma`], in f32) differ by more than `threshold` (morphological antialiasing and its
/// reference: the same f32 values, so they agree on every edge). Symmetric in `a` and `b`.
#[inline]
pub fn across(a: crate::image::Rgb, b: crate::image::Rgb, threshold: f32) -> bool {
    (luma(a) - luma(b)).abs() > threshold
}

/// The WGSL of [`luma`] at a pixel of a colour field read at any index, its input port named
/// `$port`: `fn $self.luma(px, dx, dy, screen) -> f32`, the luma of `$self.at` (with
/// [`clamped_wgsl!`]).
macro_rules! luma_wgsl {
    ($port:literal) => {
        concat!(
            $crate::edges::field::clamped_wgsl!($port),
            "fn $self.luma(px: vec2<u32>, dx: i32, dy: i32, screen: vec2<u32>) -> f32 {\n",
            "    let c = $self.at(px, dx, dy, screen);\n",
            "    return 0.299 * c.x + 0.587 * c.y + 0.114 * c.z;\n",
            "}\n"
        )
    };
}
pub(crate) use luma_wgsl;

/// The whole luma level of colour `c`: `floor(255 luma)` held to 0 ..= 255 (Kuwahara's
/// smoothing, the bilateral filter). The scalar side of [`level_wgsl!`].
#[inline]
pub fn level(c: crate::image::Rgb) -> i32 {
    (luma(c) * 255.0).floor().clamp(0.0, 255.0) as i32
}

/// The WGSL of [`level`] at a pixel of a colour field read at any index, its input port named
/// `$port`: `fn $self.level(px, dx, dy, screen) -> i32`, with [`luma_wgsl!`].
macro_rules! level_wgsl {
    ($port:literal) => {
        concat!(
            $crate::edges::field::luma_wgsl!($port),
            "fn $self.level(px: vec2<u32>, dx: i32, dy: i32, screen: vec2<u32>) -> i32 {\n",
            "    return i32(clamp(floor($self.luma(px, dx, dy, screen) * 255.0), 0.0, 255.0));\n",
            "}\n"
        )
    };
}
pub(crate) use level_wgsl;

/// The value at index `i` of a whole grid's field.
#[inline]
pub fn at<T>(v: &Value<T>, i: usize) -> &T {
    &v.values[i]
}

/// Its number of values.
#[inline]
pub fn len<T>(v: &Value<T>) -> usize {
    v.values.len()
}

/// A scatter's field over a grid of `extent`: at each index what `f` says landed there, else
/// the element of zero words (what a device's cleared grid reads as).
#[inline]
pub fn scattered<T: Element>(extent: [u32; 2], mut f: impl FnMut(u32) -> Option<T>) -> Value<T> {
    let zero = vec![0; T::WORDS];
    let n = extent[0] * extent[1];
    Arc::new(Field { values: (0..n).map(|k| f(k).unwrap_or_else(|| T::read(&zero))).collect() })
}

/// What a function over a grid of `extent` writes over `rows`, its value at each index given
/// by `f`.
#[inline]
pub fn collect<T>(extent: [u32; 2], rows: [u32; 2], f: impl FnMut([u32; 2]) -> T) -> Value<T> {
    Arc::new(Field::from_fn(extent, rows, f))
}

/// Every value of the field `v` in the form of `T` ([`mr_core::Element::FORM`]), by `code`, an
/// API's code of it putting one element in the form; in place where nothing else holds it.
fn form<T: Element>(v: &mut mr_core::Value, knobs: &[f64], code: mr_core::NativeForm) {
    let v = v.downcast_mut::<Value<T>>().expect("a field of its type");
    let formed = |mut e: T| {
        code(&mut e, knobs);
        e
    };
    match Arc::get_mut(v) {
        Some(f) => f.values = std::mem::take(&mut f.values).into_iter().map(formed).collect(),
        None => {
            *v = Arc::new(Field { values: copies(&v.values).map(formed).collect() });
        }
    }
}

fn upload<T: Element>(v: &mr_core::Value) -> Vec<u32> {
    let f = v.downcast_ref::<Value<T>>().expect("a field of its type");
    let mut out = Vec::with_capacity(f.values.len() * T::WORDS);
    f.values.iter().for_each(|e| e.write(&mut out));
    out
}

fn download<T: Element>(words: &[u32], reuse: Option<mr_core::Value>) -> mr_core::Value {
    let values = words.chunks_exact(T::WORDS).map(T::read);
    if let Some(mut old) = reuse
        && let Some(f) = old.downcast_mut::<Value<T>>().and_then(Arc::get_mut)
    {
        f.values.clear();
        f.values.extend(values);
        return old;
    }
    Box::new(Arc::new(Field { values: values.collect() }) as Value<T>)
}

/// A field of colours over a grid of `extent`, in its stored form, as an image.
fn to_image(words: &[u32], [w, h]: [u32; 2]) -> Option<Image> {
    let (colours, rest) = words.as_chunks::<3>();
    (rest.is_empty() && colours.len() == w as usize * h as usize).then(|| Image::of(w, h, colours.iter().map(|c| Rgb::read(c))))
}

pub fn observers() -> Vec<crate::Observer> {
    vec![crate::Observer { ty: std::any::TypeId::of::<Value<Rgb>>(), image: to_image }]
}
