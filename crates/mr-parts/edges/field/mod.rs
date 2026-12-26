//! A field: one value per index of a grid, row by row, such as one per pixel of a frame. Its
//! grid is the one its writer states (from a size, see `size`); the value holds only the
//! values. One generic type: each value type makes a distinct edge type (`Field<Rgb>` and
//! `Field<u32>` never bind to each other), and what is written here is written once for all
//! of them.
pub use crate::divide;
pub mod knobs;
pub(crate) mod exactly;
pub mod focus;
pub(crate) mod history;
pub mod map;
pub(crate) mod matrix;
pub mod occlusion;
pub(crate) mod radial;
pub mod exposure;
pub use crate::mean;
pub mod space;
pub mod window;

use std::sync::Arc;

use crate::bands::{BANDS, Interleaved, bands};
use crate::image::{Rgb, Rgb8, Seen};
use mr_core::{Across, Category, Cells, Element, Family, Io, Parts, Port, Split, Stored, split::joined};

#[derive(Clone, Debug, PartialEq)]
pub struct Field<T> {
    /// Row by row from the top left.
    pub values: Vec<T>,
}

impl<T> Field<T> {
    /// What a function over a grid writes in the call `io` sees: `f` called for each index of
    /// the cells it covers ([`mr_core::Io::places`]). Its values are those cells' only; the
    /// system joins the shares of a split node into the whole grid.
    pub(crate) fn from_fn(io: &Io, mut f: impl FnMut([u32; 2]) -> T) -> Field<T> {
        let mut values = Vec::with_capacity(io.count());
        io.places().for_each(|px| values.push(f(px)));
        Field { values }
    }
}

/// What a field edge of value type `T` carries.
pub type Value<T> = Arc<Field<T>>;

/// What a field is, of whatever elements.
const FIELD: Category = Category::new("field", "One value per cell of a grid, row by row.");

/// A port carrying fields of `T`; stored, an array of `T`'s element, row by row. Scalar code
/// built together reads it with [`at`] and [`len`] and writes it with [`collect`] and
/// [`scattered`].
pub fn port<T: Element>(name: &'static str) -> Port {
    Port::of::<Value<T>>(name).category(FIELD.of(const { &T::CATEGORY })).code("scalar", concat!(module_path!(), "::{at, len, collect, scattered}")).stored(Stored {
        types: T::TYPES,
        shared: T::SHARED,
        measure: mr_core::measure_of::<T>(),
        fields: T::FIELDS,
        form: T::FORM.map(|knobs| mr_core::Form { name: T::SHARED.unwrap_or(std::any::type_name::<T>()), apply: form::<T>, knobs, lacks: T::FORM_LACKS, leaves: T::FORM_LEAVES }),
        combine: T::COMBINE,
        ..Stored::new(T::WORDS, upload::<T>, download::<T>)
    }).splits::<Field<T>>().splits::<Interleaved<Field<T>>>().generators(T::GENERATORS)
}

/// How a field divides: in [`bands`], or its rows dealt out in turn ([`Interleaved`]). A piece
/// reads any distance into its neighbours: the piece a cell lies in answers for it.
impl<T: Element> Split for Field<T> {
    const NAME: &'static str = BANDS;
    type Value = Value<T>;
    type Piece = Value<T>;
    const REACH: Across = Across::Anywhere;
    fn count(v: &Value<T>) -> usize {
        v.values.len()
    }
    fn shares(extent: [u32; 2], members: usize) -> Vec<Cells> {
        bands(extent, members)
    }
    fn piece(v: &Value<T>, cells: &Cells) -> Value<T> {
        Arc::new(Field { values: cells.of(&v.values, 1).flat_map(copies).collect() })
    }
    fn join(pieces: Vec<(Cells, Value<T>)>, _: Option<Value<T>>) -> Value<T> {
        let own = |piece| Arc::try_unwrap(piece).map_or_else(|held: Value<T>| copies(&held.values).collect(), |own| own.values);
        Arc::new(Field { values: joined(pieces.into_iter().map(|(cells, p)| (cells, own(p))).collect(), 1) })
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

/// The port of the fields of family `F`'s elements holding the parts set in `held` (the family's
/// own: [`Family::port`]), stating them.
fn parted_variant<F: Family>(held: u32) -> Port {
    F::port(held).category(FIELD.of(const { &F::CATEGORY })).parts(Parts { parts: F::PARTS, variant: mr_core::variant(parted_variant::<F>), stated: &[], members: false, input_knobs: &[] })
}

/// A port carrying fields of the elements of family `F` (as declared: holding no part): each
/// edge's value holds the parts its readers read ([`mr_core::Parts`]), its elements those of `F`
/// holding them.
pub(crate) fn parted<F: Family>(name: &'static str) -> Port {
    Port { name, ..parted_variant::<F>(0) }
}

/// The value at index `i` of `values`, a field's, at any index: past their end the default, a
/// field read so being handed over as it is, of whatever size (a late one, one written over
/// another grid). The scalar side of `$any.PORT(i)` in WGSL.
#[inline]
pub fn any<T: Copy + Default>(values: &[T], i: usize) -> T {
    values.get(i).copied().unwrap_or_default()
}

/// The value of the pixel `d` away from `px` in a frame `size` large, the pixel clamped to
/// the frame (a border pixel repeats outward), read by [`any`]. The scalar side of
/// `clamped_px` in WGSL.
#[inline]
pub fn clamped_at<T: Copy + Default>(values: &[T], px: [u32; 2], d: [i32; 2], size: [u32; 2]) -> T {
    any(values, clamped_index(px, d, size))
}

/// The index of the pixel [`clamped_at`] reads.
#[inline]
pub fn clamped_index(px: [u32; 2], d: [i32; 2], size: [u32; 2]) -> usize {
    let near = |p: u32, d: i32, n: u32| (p as i32 + d).clamp(0, n as i32 - 1) as u32;
    let (x, y) = (near(px[0], d[0], size[0]), near(px[1], d[1], size[1]));
    (y * size[0] + x) as usize
}

/// The WGSL of [`clamped_at`] over a colour field read at any index, its input port named
/// `$port`: `fn $self.at(px, dx, dy, screen) -> vec3<f32>`, the colour `dx`, `dy` away from `px`
/// clamped to the frame, black past the field's end.
macro_rules! clamped_wgsl {
    ($port:literal) => {
        concat!(
            "fn $self.at(px: vec2<u32>, dx: i32, dy: i32, screen: vec2<u32>) -> vec3<f32> {\n",
            "    let q = clamped_px(px, vec2<i32>(dx, dy), screen);\n",
            "    let c = $any.", $port, "(q.y * screen.x + q.x);\n",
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

/// The field of `values`, one per index written, in order.
#[inline]
pub fn collect<T>(values: Vec<T>) -> Value<T> {
    Arc::new(Field { values })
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

fn download<T: Element>(words: &[u32], reuse: Option<mr_core::Value>, _: u32) -> mr_core::Value {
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

/// What is seen of a field of colours of element `T` over a grid of `extent`, in its stored form:
/// each element's colour.
fn seen<T: Element + Into<Rgb>>(words: &[u32], [w, h]: [u32; 2]) -> Option<Seen<'_>> {
    let fills = words.len() == w as usize * h as usize * T::WORDS;
    let colours = words.chunks_exact(T::WORDS).map(|e| T::read(e).into());
    fills.then(|| Seen { w, h, colours: Box::new(colours) })
}

/// A colour's own red, green and blue: what [`seen`] gives of it.
const SHOWN: &[(&str, &str)] = &[(
    "wgsl",
    "fn shown(at: u32) -> vec3<f32> {\n    \
     return vec3<f32>(bitcast<f32>(words[at]), bitcast<f32>(words[at + 1u]), bitcast<f32>(words[at + 2u]));\n}\n",
)];

/// What [`seen`] gives of a colour of 8 bits, one word.
const SHOWN_8: &[(&str, &str)] = &[(
    "wgsl",
    "fn shown(at: u32) -> vec3<f32> {\n    \
     let w = words[at];\n    \
     return vec3<f32>(vec3<u32>(w, w >> 8u, w >> 16u) & vec3<u32>(255u)) / 255.0;\n}\n",
)];

/// The observer of the fields of `T`, showing one element by `code`.
fn observer<T: Element + Into<Rgb>>(code: &'static [(&'static str, &'static str)]) -> crate::Observer {
    crate::Observer { ty: std::any::TypeId::of::<Value<T>>(), seen: seen::<T>, code }
}

pub fn observers() -> Vec<crate::Observer> {
    vec![observer::<Rgb>(SHOWN), observer::<Rgb8>(SHOWN_8)]
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating structures), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/field.rs"));
}


#[cfg(test)]
mod tests {
    use super::*;

    /// Of packed words, red in the low byte, then green, then blue, each level over 255 in linear
    /// light; the high byte unseen; words not filling the grid are not seen.
    #[test]
    fn packed_words_are_seen_as_their_levels_of_linear_light() {
        let words = [0x0000_00ff, 0x00ff_8000, 0xab33_2211, 0];
        let colours: Vec<Rgb> = seen::<Rgb8>(&words, [2, 2]).expect("a filled grid").colours.collect();
        let of = |r: f32, g: f32, b: f32| Rgb([r / 255.0, g / 255.0, b / 255.0]);
        let stated = [of(255.0, 0.0, 0.0), of(0.0, 128.0, 255.0), of(17.0, 34.0, 51.0), of(0.0, 0.0, 0.0)];
        assert_eq!(colours, stated);
        assert!(seen::<Rgb8>(&words[..3], [2, 2]).is_none());
    }
}
