//! A ray query: asked along a ray, answers with the first hit.
//!
//! A hit tells where along the ray it is, what was hit and the place: its `material` (never 0:
//! stored, material 0 means nothing was hit, [`Hit::MISS`]) and its `cell`, the cell of space
//! holding the point of the hit taken just behind the surface along the ray ([`cell_behind`]):
//! for a voxel the cell hit, for anything else the same rule from its hit point, so no reader
//! asks who made a hit. The surface's orientation there is a part providers give on demand
//! ([`ORIENTATION`]): held only on the edges whose readers state they read it, computed only by
//! the providers of those ([`Hit`]`<`[`Orientation`]`>`; `Hit<()>` holds none).
use std::sync::Arc;

use crate::indirect::Indirect;

use mr_core::{ApiType, Container, Difference, Element, Family, Field, Number, Io, Parts, Port, Ray, TypePart, math::rounding_steps};

/// The part of a hit given on demand: the surface's orientation where the ray met it.
pub const ORIENTATION: &str = "orientation";

/// The parts of hits and ray queries (one list: an output of hits carrying a query passes the
/// demand on by name).
pub const PARTS: &[TypePart] = &[TypePart {
    name: ORIENTATION,
    doc: "the outward unit normal of the surface where the ray met it, on the side the ray came from (a voxel's face axis, a triangle's plane); all zero where the ray starts inside a cell",
}];

/// A hit's orientation held ([`Orientation`]) or not (`()`); `()` computes nothing: the
/// closure given to [`Orient::make`] is never called, so not in code built with it.
pub trait Orient: Copy + Default + std::fmt::Debug + PartialEq + Send + Sync + 'static {
    const NONE: Self;
    const WORDS: usize;
    /// The WGSL name of a hit holding it, and its declarations.
    const WGSL: (&'static str, &'static str);
    const TYPES: &'static [ApiType];
    /// The fields of a hit holding it.
    const HIT_FIELDS: &'static [Field];
    /// The orientation, computed by `f` only where held.
    fn make(f: impl FnOnce() -> [f32; 3]) -> Self;
    /// It, all zero where not held.
    fn get(self) -> [f32; 3];
    fn write(self, out: &mut Vec<u32>);
    fn read(words: &[u32]) -> Self;
    /// As another holding: kept where both hold it.
    #[inline]
    fn to<P: Orient>(self) -> P {
        P::make(|| self.get())
    }
}

/// The orientation held: a unit vector (all zero where the ray starts inside a cell).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Orientation(pub [f32; 3]);

impl Orientation {
    /// The step orientations are measured in: 2^-24, the rounding step of a unit vector's largest
    /// component. A component near 0 has finer steps of its own, but it is a sum of products
    /// rounded in steps of the largest, so its own steps say nothing of the vector's error.
    pub const STEP: f64 = 1.0 / 16_777_216.0;

    /// How far apart two orientations are, in whole steps of [`Orientation::STEP`]: the most of
    /// the three components' differences (each exact in f64), rounded up (so never 0 for
    /// different values), saturating.
    pub fn steps(a: &Orientation, b: &Orientation) -> u64 {
        (0..3)
            .map(|k| {
                let d = (f64::from(a.0[k]) - f64::from(b.0[k])).abs() / Self::STEP;
                if d.is_nan() { u64::MAX } else { d.ceil() as u64 }
            })
            .max()
            .unwrap_or(0)
    }
}

const WGSL0: &str = "struct Hit { t: f32, cx: i32, cy: i32, cz: i32, material: u32 }
// A ray query provides: fn $self.PORT.cast(ray: Ray, tmax: f32) -> Hit (material 0: nothing hit)
";
const WGSL1: &str = "struct HitN { t: f32, cx: i32, cy: i32, cz: i32, nx: f32, ny: f32, nz: f32, material: u32 }
// A ray query holding the orientation provides: fn $self.PORT.cast(ray: Ray, tmax: f32) -> HitN
";

impl Orient for () {
    const NONE: () = ();
    const WORDS: usize = 0;
    const HIT_FIELDS: &'static [Field] = &[
        Field { name: "t", word: 0, number: Number::F32 },
        Field { name: "cx", word: 1, number: Number::I32 },
        Field { name: "cy", word: 2, number: Number::I32 },
        Field { name: "cz", word: 3, number: Number::I32 },
        Field { name: "material", word: 4, number: Number::U32 },
    ];
    const WGSL: (&'static str, &'static str) = ("Hit", WGSL0);
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "Hit", decls: WGSL0 }];
    #[inline]
    fn make(_: impl FnOnce() -> [f32; 3]) {}
    #[inline]
    fn get(self) -> [f32; 3] {
        [0.0; 3]
    }
    #[inline]
    fn write(self, _: &mut Vec<u32>) {}
    #[inline]
    fn read(_: &[u32]) {}
}

impl Orient for Orientation {
    const NONE: Orientation = Orientation([0.0; 3]);
    const WORDS: usize = 3;
    const HIT_FIELDS: &'static [Field] = &[
        Field { name: "t", word: 0, number: Number::F32 },
        Field { name: "cx", word: 1, number: Number::I32 },
        Field { name: "cy", word: 2, number: Number::I32 },
        Field { name: "cz", word: 3, number: Number::I32 },
        Field { name: "nx", word: 4, number: Number::F32 },
        Field { name: "ny", word: 5, number: Number::F32 },
        Field { name: "nz", word: 6, number: Number::F32 },
        Field { name: "material", word: 7, number: Number::U32 },
    ];
    const WGSL: (&'static str, &'static str) = ("HitN", WGSL1);
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "HitN", decls: WGSL1 }];
    #[inline]
    fn make(f: impl FnOnce() -> [f32; 3]) -> Orientation {
        Orientation(f())
    }
    #[inline]
    fn get(self) -> [f32; 3] {
        self.0
    }
    #[inline]
    fn write(self, out: &mut Vec<u32>) {
        out.extend(self.0.map(f32::to_bits));
    }
    #[inline]
    fn read(w: &[u32]) -> Orientation {
        Orientation([f32::from_bits(w[0]), f32::from_bits(w[1]), f32::from_bits(w[2])])
    }
}

/// Where a ray first meets the world; `O`: its orientation held or not ([`Orient`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit<O = ()> {
    /// Distance along the ray, in units of its direction.
    pub t: f32,
    /// The cell holding the point of the hit taken just behind the surface ([`cell_behind`]).
    pub cell: [i32; 3],
    pub material: u16,
    /// The surface's orientation where the ray met it, where held ([`PARTS`]).
    pub orientation: O,
}

impl<O: Orient> Hit<O> {
    pub const MISS: Hit<O> = Hit { t: 0.0, cell: [0; 3], material: 0, orientation: O::NONE };

    /// A hit, its orientation computed by `orientation` only where held.
    #[inline]
    pub fn new(t: f32, cell: [i32; 3], material: u16, orientation: impl FnOnce() -> [f32; 3]) -> Hit<O> {
        Hit { t, cell, material, orientation: O::make(orientation) }
    }
    /// As another holding: the orientation kept where both hold it.
    #[inline]
    pub fn to<P: Orient>(self) -> Hit<P> {
        Hit { t: self.t, cell: self.cell, material: self.material, orientation: self.orientation.to() }
    }
}

/// The orientation of a voxel's face entered along `axis` by a ray stepping `dir` (none: the
/// ray starts inside the cell, all zero).
#[inline]
pub fn face(axis: Option<usize>, dir: [f32; 3]) -> [f32; 3] {
    let mut n = [0.0; 3];
    if let Some(a) = axis {
        n[a] = if dir[a] > 0.0 { -1.0 } else { 1.0 };
    }
    n
}

/// For known answers: a hit holding the orientation, a voxel face's axis given as `[0, 0, -1]`
/// (all zero: none).
pub const fn axis_hit(t: f32, cell: [i32; 3], normal: [i8; 3], material: u16) -> Hit<Orientation> {
    Hit { t, cell, material, orientation: Orientation([normal[0] as f32, normal[1] as f32, normal[2] as f32]) }
}

/// How far behind the surface, along the ray (in units of length), the point naming a hit's
/// cell is taken: the edge type's contract, which its references keep.
pub const BEHIND: f32 = 1.0 / 1024.0;

/// The cell of a hit at `t` along `ray` met on a surface that is not a cell's face: the cell
/// holding the point `behind` ([`BEHIND`] by the contract) past the hit along the ray.
#[inline]
pub fn cell_behind(ray: &Ray, t: f32, behind: f32) -> [i32; 3] {
    let d = ray.dir;
    let s = behind / (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    [0, 1, 2].map(|a| (ray.origin[a] + d[a] * t + d[a] * s).floor() as i32)
}

/// [`cell_behind`] in `f64`, [`BEHIND`] past the hit (the references').
pub fn cell_behind64(o: [f64; 3], d: [f64; 3], t: f64) -> [i32; 3] {
    let s = f64::from(BEHIND) / (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    [0, 1, 2].map(|a| (o[a] + d[a] * t + d[a] * s).floor() as i32)
}

impl<O: Orient> Element for Hit<O> {
    const WORDS: usize = 5 + O::WORDS;
    const TYPES: &'static [ApiType] = O::TYPES;
    const FIELDS: &'static [Field] = O::HIT_FIELDS;
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(self.t.to_bits());
        out.extend(self.cell.map(|c| c as u32));
        self.orientation.write(out);
        out.push(self.material as u32);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Hit {
            t: f32::from_bits(w[0]),
            cell: [w[1] as i32, w[2] as i32, w[3] as i32],
            orientation: O::read(&w[4..]),
            material: w[4 + O::WORDS] as u16,
        }
    }
    /// A wrong cell (another cell or material, or a hit for a miss); else the orientation (where
    /// held) in steps of [`Orientation::STEP`] (2^-24, absolute: the most of its three components'
    /// differences, rounded up to whole steps), and t in rounding steps.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        if a.cell != b.cell || a.material != b.material {
            return vec![Difference { kind: "wrong cell", steps: None }];
        }
        let mut out = vec![];
        let (x, y) = (a.orientation.get(), b.orientation.get());
        if x.map(f32::to_bits) != y.map(f32::to_bits) {
            let steps = Orientation::steps(&Orientation(x), &Orientation(y)).max(1);
            out.push(Difference { kind: "orientation", steps: Some(steps) });
        }
        if a.t.to_bits() != b.t.to_bits() {
            out.push(Difference { kind: "t", steps: Some(rounding_steps(a.t, b.t)) });
        }
        out
    });
}

/// Hits as a family of elements stating the orientation ([`PARTS`]): a container of hits (a
/// field of them, one per pixel) holds `Hit<()>` or `Hit<Orientation>` as its readers read.
pub struct Hits;

impl Family for Hits {
    const PARTS: &'static [TypePart] = PARTS;
    fn port<C: Container>(held: u32) -> Port {
        if held == 0 { C::port::<Hit<()>>() } else { C::port::<Hit<Orientation>>() }
    }
}

/// What a ray query answers: the first hit with `0 <= t <= tmax`, if any, its orientation as
/// `O` holds it.
pub trait RayQuery<O: Orient = ()> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>>;
}

/// What a ray-query edge carries, its hits holding `O`.
pub type Value<O = ()> = Arc<dyn RayQuery<O> + Send + Sync>;

/// A reference to one calls it (code built together holds its providers' values so).
impl<O: Orient, T: RayQuery<O> + ?Sized> RayQuery<O> for &T {
    #[inline]
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        (**self).cast(ray, tmax)
    }
}

/// A shared one calls it.
impl<O: Orient, T: RayQuery<O> + ?Sized> RayQuery<O> for Arc<T> {
    #[inline]
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        (**self).cast(ray, tmax)
    }
}

/// Its dynamic form: each call counted.
impl<O: Orient, T: RayQuery<O>> RayQuery<O> for Indirect<T> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        self.tick();
        self.0.cast(ray, tmax)
    }
}

/// The query carried, as its dynamic form (scalar code calling it at run time), its hits
/// holding nothing.
pub mod plain {
    use super::*;

    #[inline]
    pub fn open(v: &Value) -> &(dyn RayQuery + Send + Sync) {
        &**v
    }
}

/// The query carried, as its dynamic form, its hits holding the orientation.
pub mod oriented {
    use super::*;

    #[inline]
    pub fn open(v: &Value<Orientation>) -> &(dyn RayQuery<Orientation> + Send + Sync) {
        &**v
    }
}

/// Hands `q`, a provider's own query of hits holding `O` (what its element function makes),
/// over on output `port` as its dynamic form.
#[inline]
pub fn give<O: Orient, Q: RayQuery<O> + Send + Sync + 'static>(io: &mut Io, port: usize, q: Q) {
    io.put::<Value<O>>(port, Arc::new(Indirect(q, io.open_calls().clone())));
}

/// Element functions of a caller per holding of the query it calls (`I`, its hits' part) and
/// of the hits it writes (`O`), for scalar code built together, which names its types:
/// `holdings!(NAME<GENERICS>(ARGS) -> R);` makes modules `oriented` (both hold the
/// orientation), `narrowed` (the query's hits hold it, its own do not) and `plain` (neither),
/// each with a `NAME` calling the component's generic `NAME` with `I` and `O` fixed (ARGS, R
/// and the bounds of GENERICS name them; each generic may be unsized). [`holdings_code`] names
/// the one its ports' holdings choose.
macro_rules! holdings {
    ($f:ident <$($g:ident: $b:path),*> ($($a:ident: $t:ty),* $(,)?) $(-> $r:ty)?) => {
        $crate::edges::ray_query::holdings!(@oriented, $crate::edges::ray_query::Orientation,
            $crate::edges::ray_query::Orientation, $f <$($g: $b),*> ($($a: $t),*) $(-> $r)?);
        $crate::edges::ray_query::holdings!(@narrowed, $crate::edges::ray_query::Orientation, (),
            $f <$($g: $b),*> ($($a: $t),*) $(-> $r)?);
        $crate::edges::ray_query::holdings!(@plain, (), (), $f <$($g: $b),*> ($($a: $t),*) $(-> $r)?);
    };
    (@$m:ident, $i:ty, $o:ty, $f:ident <$($g:ident: $b:path),*> ($($a:ident: $t:ty),*) $(-> $r:ty)?) => {
        pub mod $m {
            #[allow(unused_imports)]
            use super::*;
            #[allow(dead_code)]
            type I = $i;
            #[allow(dead_code)]
            type O = $o;
            #[inline]
            #[allow(clippy::too_many_arguments)]
            pub fn $f<$($g: $b + ?Sized),*>($($a: $t),*) $(-> $r)? {
                super::$f($($a),*)
            }
        }
    };
}
pub(crate) use holdings;

/// The scalar code naming element function `f` of the modules [`holdings`] makes, the one the
/// holdings of output `hits` and input `query` (if it calls one) choose.
macro_rules! holdings_code {
    ($f:literal, $hits:literal) => {
        concat!("$holds ", $hits, ".orientation\n", module_path!(), "::oriented::{", $f, "}\n$else\n",
            module_path!(), "::plain::{", $f, "}\n$end\n")
    };
    ($f:literal, $hits:literal, $query:literal) => {
        concat!("$holds ", $hits, ".orientation\n", module_path!(), "::oriented::{", $f, "}\n$else\n$holds ",
            $query, ".orientation\n", module_path!(), "::narrowed::{", $f, "}\n$else\n", module_path!(),
            "::plain::{", $f, "}\n$end\n$end\n")
    };
}
pub(crate) use holdings_code;

/// The empty ray query: nothing to hit.
struct Misses;

impl<O: Orient> RayQuery<O> for Misses {
    fn cast(&self, _: &Ray, _: f32) -> Option<Hit<O>> {
        None
    }
}

fn query_variant(held: u32) -> Port {
    let port = match held {
        0 => Port::of::<Value<()>>("")
            .code("scalar", concat!(module_path!(), "::plain::{open}"))
            .code("wgsl", WGSL0).empty(mr_core::Empty {
            native: || Box::new(Arc::new(Misses) as Value<()>),
            code: &[("wgsl", "fn $self.value.cast(ray: Ray, tmax: f32) -> Hit {\n    var miss: Hit;\n    return miss;\n}\n")],
            offers: &[],
        }),
        _ => Port::of::<Value<Orientation>>("")
            .code("scalar", concat!(module_path!(), "::oriented::{open}"))
            .code("wgsl", WGSL1).empty(mr_core::Empty {
            native: || Box::new(Arc::new(Misses) as Value<Orientation>),
            code: &[("wgsl", "fn $self.value.cast(ray: Ray, tmax: f32) -> HitN {\n    var miss: HitN;\n    return miss;\n}\n")],
            offers: &[],
        }),
    };
    port.parts(Parts { parts: PARTS, variant: mr_core::variant(query_variant) })
}

/// A port carrying a ray query (as declared: its hits holding no part). Its empty value: every
/// ray misses. Its WGSL code: `cast` returns `Hit`, or `HitN` where the port holds the
/// orientation (`$holds PORT.orientation`).
pub fn port(name: &'static str) -> Port {
    Port { name, ..query_variant(0) }
}

/// A query answering for every holding, as a provider gives it.
pub trait Provided: RayQuery<()> + RayQuery<Orientation> + Send + Sync + 'static {}
impl<Q: RayQuery<()> + RayQuery<Orientation> + Send + Sync + 'static> Provided for Q {}

/// Puts `q` on output `port` as the query holding the orientation where `oriented` (what its
/// node's knobs say the port holds, [`mr_core::Knobs::output_holds`]).
pub fn put<Q: Provided>(io: &mut Io, port: usize, oriented: bool, q: Q) {
    if oriented {
        io.put::<Value<Orientation>>(port, Arc::new(Indirect(q, io.open_calls().clone())));
    } else {
        io.put::<Value<()>>(port, Arc::new(Indirect(q, io.open_calls().clone())));
    }
}

/// A query holding the orientation asked as one holding none.
struct Narrowed(Value<Orientation>);

impl RayQuery<()> for Narrowed {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<()>> {
        self.0.cast(ray, tmax).map(Hit::to)
    }
}

/// The query on input `i` as one whose hits hold `O`: as given where it holds that, narrowed
/// where it holds more (a reader whose own output holds less than another reader of the same
/// value asks).
pub fn input<O: Orient>(io: &Io, i: usize) -> Value<O> {
    let v = io.value(i).expect("a query bound");
    if let Some(q) = v.downcast_ref::<Value<O>>() {
        return q.clone();
    }
    let wide = v.downcast_ref::<Value<Orientation>>().expect("a ray query");
    let narrowed: Value<()> = Arc::new(Narrowed(wide.clone()));
    (&narrowed as &dyn std::any::Any).downcast_ref::<Value<O>>().expect("a query holds what any reader asks").clone()
}

/// A cell and its material.
pub type Cell = ([i32; 3], u16);

/// The references' walk as it stands by default ([`Rules::default`]).
pub fn nearest_cell<O: Orient>(cells: &[([i32; 3], u16)], ray: &Ray, tmax: f32) -> Option<Hit<O>> {
    touched_cell(cells, ray, tmax, Rules::default())
}

/// How a ray meets cells where it touches their faces, edges or corners (it starts on a face
/// two cells share, passes exactly through an edge or corner between cells): the corner case
/// `contact` the walk references decide, a knob of theirs with these modes; free mode `any`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contact {
    /// Cells are closed boxes along every axis the ray moves on: a cell it only touches is hit
    /// at the touch; of equal `t` as [`Tie`] says; the normal is the axis entered last, of those
    /// entered at once the one crossed first ([`Rules::crossing`]).
    Touch,
    /// The cells a walk stepping one face at a time visits: it starts in the cell holding the
    /// origin (each axis `[lo, lo + 1)`), crosses the faces in the order met, of faces met at
    /// once in the order of [`Rules::crossing`]; a cell it is in for no length is visited only
    /// when it enters it by axes crossed before those it leaves by. Of equal `t` the first
    /// visited; the normal is the axis of the last face crossed into the cell.
    Step,
}

impl Contact {
    /// The modes of the knob `contact`, in its values' order.
    pub const MODES: &'static [mr_core::Mode] = &[mr_core::Mode { value: 0.0, name: "touch" }, mr_core::Mode { value: 1.0, name: "step" }];

    /// The mode the knob's value picks.
    pub fn of(value: f64) -> Contact {
        if value == 1.0 { Contact::Step } else { Contact::Touch }
    }
}

/// Which of several cells touched at equal `t` is hit ([`Contact::Touch`]; a walk stepping
/// visits one at a time): the corner case `tie`, a nearest-wins scatter's; free mode `any`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tie {
    /// Along an axis the ray does not move on a cell holds `[lo, lo + 1)`, so of the cells
    /// sharing a face whose plane the ray runs in one is met; of equal `t` the first listed.
    Held,
    /// Cells are closed along every axis, so a ray in a shared face's plane meets both cells; of
    /// equal `t` the first by (x, y, z), the order the world's faces are listed in by cell.
    First,
}

/// How the walk references decide their corner cases.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    pub contact: Contact,
    /// The order in which faces met at once (through an edge or a corner) are crossed: the
    /// corner case `crossing`; its free mode `any` is what rounded distances decide.
    pub crossing: [usize; 3],
    pub tie: Tie,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules { contact: Contact::Touch, crossing: [0, 1, 2], tie: Tie::Held }
    }
}

/// The orders of [`Rules::crossing`], in the values' order of the knob `crossing`.
const CROSSINGS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];

const CROSSING_MODES: &[mr_core::Mode] = &[
    mr_core::Mode { value: 0.0, name: "xyz" },
    mr_core::Mode { value: 1.0, name: "xzy" },
    mr_core::Mode { value: 2.0, name: "yxz" },
    mr_core::Mode { value: 3.0, name: "yzx" },
    mr_core::Mode { value: 4.0, name: "zxy" },
    mr_core::Mode { value: 5.0, name: "zyx" },
];

/// The free mode of a case of the references here: the value `value` of its knob.
pub const fn any(value: f64) -> Option<mr_core::Mode> {
    Some(mr_core::Mode { value, name: "any" })
}

/// The rank of a reference of hits ([`rank_knob`]).
pub const RANK: mr_core::Rank = mr_core::Rank { knob: "rank", most: 64 };

/// The knob of [`RANK`].
pub fn rank_knob() -> mr_core::KnobDecl {
    mr_core::KnobDecl { name: RANK.knob, default: 0.0, doc: "where a case is left free (`any`): which of the distinct answers allowed, the last where there are fewer", modes: &[] }
}

/// What a walk reference's knobs allow: the ways to decide, and which of the answers they give.
#[derive(Clone, Debug)]
pub struct Allowed {
    /// Each way to decide: one, or where a case is free one per mode of it.
    rules: Vec<Rules>,
    /// Every cell touched at the nearest t is an answer ([`Tie`] left free).
    tied: bool,
    /// Which of the distinct answers, in the order the ways give them.
    rank: usize,
}

impl Allowed {
    /// What the knobs say.
    pub fn of(k: &mr_core::Knobs) -> Allowed {
        let contacts = match k.get("contact") {
            2.0 => vec![Contact::Touch, Contact::Step],
            v => vec![Contact::of(v)],
        };
        let crossings = match k.get("crossing") {
            6.0 => CROSSINGS.to_vec(),
            v => vec![CROSSINGS[v.clamp(0.0, 5.0) as usize]],
        };
        let tied = k.get("tie") == 2.0;
        let mut rules = vec![];
        for &contact in &contacts {
            for &crossing in &crossings {
                let ties = match k.get("tie") {
                    // A walk stepping is half-open in either mode.
                    2.0 if contact == Contact::Touch => vec![Tie::Held, Tie::First],
                    1.0 => vec![Tie::First],
                    _ => vec![Tie::Held],
                };
                rules.extend(ties.into_iter().map(|tie| Rules { contact, crossing, tie }));
            }
        }
        Allowed { rules, tied, rank: k.get(RANK.knob) as usize }
    }
}

const TIE_MODES: &[mr_core::Mode] = &[mr_core::Mode { value: 0.0, name: "held" }, mr_core::Mode { value: 1.0, name: "first" }];

/// The rays asked of a ray query that exercise [`Contact`]: from points on faces, through edges
/// and corners between cells, along faces. A region of what is asked of the query, not of the
/// query itself (every query lies inside); a probe states the knobs making its rays so.
pub const CONTACTS: mr_core::Region = mr_core::Region { name: "contacts", ty: std::any::TypeId::of::<Value>, takes: mr_core::Takes::Nothing, test: |_, _| true };

impl Rules {
    /// The walk references' knobs, at their defaults [`Rules::default`].
    pub fn knobs() -> Vec<mr_core::KnobDecl> {
        let knob = |name, doc, modes| mr_core::KnobDecl { name, default: 0.0, doc, modes };
        vec![
            knob("contact", "how a ray meets faces, edges and corners: 0 touch, 1 step (Contact), 2 any", Contact::MODES),
            knob("crossing", "the order faces met at once are crossed in: 0 xyz, 1 xzy, 2 yxz, 3 yzx, 4 zxy, 5 zyx, 6 any", CROSSING_MODES),
            knob("tie", "of cells touched at equal t: 0 held (half-open, the first listed), 1 the first by (x, y, z) of the closed cells (Tie), 2 any of those touched", TIE_MODES),
            rank_knob(),
        ]
    }

    /// The walk references' cases, exercised by [`CONTACTS`].
    pub fn cases() -> mr_core::Cases {
        let case = |knob, any, made| mr_core::Case { knob, any, made };
        mr_core::Cases { decides: vec![case("contact", any(2.0), &[CONTACTS]), case("crossing", any(6.0), &[]), case("tie", any(2.0), &[])], rank: Some(RANK), keeps: vec![] }
    }

    /// For a technique whose walk steps ([`Contact::Step`]): crossing in the axes' order where
    /// its distances round as the reference's (`exact`), in any where they do not (`rounded`:
    /// WGSL's division is exact to a few rounding steps, so which of two faces met at once is
    /// nearer is the device's rounding).
    pub fn stepping(exact: &'static [&'static str], rounded: &'static [&'static str]) -> mr_core::Cases {
        let keeps = |case, mode, apis| mr_core::Keeps { case, mode, apis };
        mr_core::Cases { decides: vec![], rank: None, keeps: vec![keeps("contact", "step", &[]), keeps("crossing", "xyz", exact), keeps("crossing", "any", rounded)] }
    }
}

/// The references' walk, by `rules`: `ray` against the box of every cell of `cells`, the
/// nearest kept (references list cells in (z, y, x) order). Slow by design and simple enough to
/// trust.
pub fn nearest_cell_in<O: Orient>(cells: &[([i32; 3], u16)], ray: &Ray, tmax: f32, rules: Rules) -> Option<Hit<O>> {
    match rules.contact {
        Contact::Touch => touched_cell(cells, ray, tmax, rules),
        Contact::Step => stepped_cell(cells, ray, tmax, rules.crossing),
    }
}

/// The answer by `allowed`: of one way to decide as [`nearest_cell_in`], else the one of its rank.
pub fn nearest_cell_by<O: Orient>(cells: &[Cell], ray: &Ray, tmax: f32, allowed: &Allowed) -> Option<Hit<O>> {
    let mut answers = vec![];
    for &rules in &allowed.rules {
        if allowed.tied && rules.contact == Contact::Touch {
            let mut near = vec![];
            touched(cells, ray, tmax, rules).for_each(|h| tied(&mut near, h));
            allow_all(&mut answers, &near);
        } else {
            allow(&mut answers, nearest_cell_in(cells, ray, tmax, rules));
        }
    }
    ranked(&answers, allowed.rank).flatten()
}

/// Adds `h` to the hits `near` (all of one t) if it is as near, in their place if nearer.
pub fn tied<O: Orient>(near: &mut Vec<Hit<O>>, h: Hit<O>) {
    if near.first().is_some_and(|n| h.t < n.t) {
        near.clear();
    }
    if near.first().is_none_or(|n| h.t == n.t) && !near.iter().any(|n| same(n, &h)) {
        near.push(h);
    }
}

/// Adds `answer` to the distinct answers `answers`.
pub fn allow<O: Orient>(answers: &mut Vec<Option<Hit<O>>>, answer: Option<Hit<O>>) {
    let alike = |a: &Option<Hit<O>>| match (a, &answer) {
        (Some(a), Some(b)) => same(a, b),
        (a, b) => a.is_none() && b.is_none(),
    };
    if !answers.iter().any(alike) {
        answers.push(answer);
    }
}

/// Adds each of the equally near hits `near` to the distinct answers `answers`; a miss where
/// there is none.
pub fn allow_all<O: Orient>(answers: &mut Vec<Option<Hit<O>>>, near: &[Hit<O>]) {
    if near.is_empty() {
        allow(answers, None);
    }
    near.iter().for_each(|h| allow(answers, Some(*h)));
}

/// The same answer, 0 and -0 told apart.
fn same<O: Orient>(a: &Hit<O>, b: &Hit<O>) -> bool {
    a == b && a.t.to_bits() == b.t.to_bits()
}

/// The answer of rank `rank`; the last where there are fewer, none where there is none.
pub fn ranked<A: Copy>(answers: &[A], rank: usize) -> Option<A> {
    answers.get(rank).or(answers.last()).copied()
}

/// The nearest of `cells` as closed boxes ([`Contact::Touch`]).
fn touched_cell<O: Orient>(cells: &[Cell], ray: &Ray, tmax: f32, rules: Rules) -> Option<Hit<O>> {
    let mut best: Option<Hit<O>> = None;
    for h in touched(cells, ray, tmax, rules) {
        let later = |b: Hit<O>| b.t < h.t || (b.t == h.t && (rules.tie == Tie::Held || b.cell < h.cell));
        if !best.is_some_and(later) {
            best = Some(h);
        }
    }
    best
}

/// Each of `cells` met as a closed box ([`Contact::Touch`]), in the order listed.
fn touched<O: Orient>(cells: &[Cell], ray: &Ray, tmax: f32, rules: Rules) -> impl Iterator<Item = Hit<O>> {
    cells.iter().filter_map(move |&(cell, material)| {
        let (mut t0, mut t1, mut axis) = (0.0f32, tmax, None);
        for a in rules.crossing {
            let (o, d, lo) = (ray.origin[a], ray.dir[a], cell[a] as f32);
            if d == 0.0 {
                if o < lo || o > lo + 1.0 || (o == lo + 1.0 && rules.tie == Tie::Held) {
                    return None;
                }
                continue;
            }
            let (ta, tb) = ((lo - o) / d, (lo + 1.0 - o) / d);
            let (near, far) = if ta < tb { (ta, tb) } else { (tb, ta) };
            if near > t0 {
                (t0, axis) = (near, Some(a));
            }
            t1 = t1.min(far);
        }
        (t0 <= t1).then(|| Hit::new(t0, cell, material, || face(axis, ray.dir)))
    })
}

/// The first cell of `cells` a walk stepping face by face visits ([`Contact::Step`]), faces met
/// at once crossed in the order `crossing`, each cell tested on its own: the distances at which
/// the ray enters and leaves each axis's slab of it.
fn stepped_cell<O: Orient>(cells: &[([i32; 3], u16)], ray: &Ray, tmax: f32, crossing: [usize; 3]) -> Option<Hit<O>> {
    // The best so far, ordered by (t in, t out, axes entered at t in).
    let mut best: Option<(Hit<O>, f32, usize)> = None;
    'cells: for &(cell, material) in cells {
        let (mut entry, mut exit) = ([None; 3], [f32::INFINITY; 3]);
        for a in 0..3 {
            let (o, d, lo) = (ray.origin[a], ray.dir[a], cell[a] as f32);
            let inside = o >= lo && o < lo + 1.0;
            if d == 0.0 {
                if !inside {
                    continue 'cells;
                }
                continue;
            }
            let (enter, leave) = if d > 0.0 { ((lo - o) / d, (lo + 1.0 - o) / d) } else { ((lo + 1.0 - o) / d, (lo - o) / d) };
            if !inside {
                if enter < 0.0 {
                    continue 'cells;
                }
                entry[a] = Some(enter);
            }
            exit[a] = leave;
        }
        let t_in = entry.iter().flatten().fold(0.0f32, |m, &e| m.max(e));
        let t_out = exit.iter().fold(f32::INFINITY, |m, &e| m.min(e));
        if t_in > tmax || t_in > t_out {
            continue;
        }
        // As places in the order of crossing.
        let entering: Vec<usize> = (0..3).filter(|&k| entry[crossing[k]] == Some(t_in)).collect();
        if t_in == t_out && !entering.is_empty() {
            let leaving = (0..3).find(|&k| exit[crossing[k]] == t_out).unwrap_or(3);
            if entering.iter().any(|&k| k > leaving) {
                continue;
            }
        }
        let axis = entering.last().map(|&k| crossing[k]);
        let t = axis.map_or(t_in, |a| entry[a].expect("entered"));
        let key = (t_in, t_out, entering.len());
        if best.as_ref().is_some_and(|(b, out, n)| (b.t, *out, *n) <= key) {
            continue;
        }
        best = Some((Hit::new(t, cell, material, || face(axis, ray.dir)), t_out, entering.len()));
    }
    best.map(|(h, ..)| h)
}


/// For known answers: rays asked with their `tmax` and the hit expected of each (`None`: none),
/// its orientation too (known answers are run on whole values).
pub fn answers(asked: Vec<(Ray, f32, Option<Hit<Orientation>>)>) -> mr_core::known::Expect {
    mr_core::known::Expect::asked(move |q: &Value<Orientation>| {
        asked
            .iter()
            .filter_map(|(ray, tmax, want)| {
                let got = q.cast(ray, *tmax);
                (got != *want).then(|| format!("{ray:?} up to {tmax}: {got:?}, expected {want:?}"))
            })
            .collect()
    })
}

#[cfg(test)]
pub mod mixed;

/// The walk references' modes of their cases, worked by hand.
#[cfg(test)]
pub mod worked {
    use super::*;
    use mr_core::known::{Frame, Known, run};

    /// The cells of a world (at most one run of cells over any (x, z)) and the rays asked of it.
    type World = (Vec<Cell>, Vec<Asked>);

    pub use super::Cell;

    /// A ray, its `tmax` and the hit expected.
    type Asked = (Ray, f32, Option<Hit<Orientation>>);

    const X: usize = 0;
    const Y: usize = 1;
    const Z: usize = 2;

    /// What mode `mode` of case `case` decides where the rays meet cells as `contact` says, every
    /// other knob at its default.
    fn decided(case: &str, mode: &str, contact: &str) -> Vec<World> {
        let ray = |origin, dir| Ray { origin, dir };
        let hit = |t, cell, normal| Some(axis_hit(t, cell, normal, 1));
        let step = match contact {
            "touch" => false,
            "step" => true,
            _ => panic!("no answers for contact {contact}"),
        };
        let one = |cell: [i32; 3], asked| (vec![(cell, 1)], asked);
        match (case, mode) {
            ("contact", "touch" | "step") => {
                // From (1, 0.5, 0.5), on the face x = 1 of the cell at 0: closed, the cell holds the
                // point, hit at 0 whichever way. Half-open, the point is in (1, 0, 0): +x leaves the
                // cell behind, -x enters it at once by the face x = 1. From x = -2 its face x = 0 is
                // met at t = 2, nothing touched.
                let on = [1.0, 0.5, 0.5];
                let inside = hit(0.0, [0; 3], [0; 3]);
                let (ahead, back) = if step { (None, hit(0.0, [0; 3], [1, 0, 0])) } else { (inside, inside) };
                let start = one(
                    [0; 3],
                    vec![
                        (ray(on, [1.0, 0.0, 0.0]), 100.0, ahead),
                        (ray(on, [-1.0, 0.0, 0.0]), 100.0, back),
                        (ray([-2.0, 0.5, 0.5], [1.0, 0.0, 0.0]), 100.0, hit(2.0, [0; 3], [-1, 0, 0])),
                    ],
                );
                // From the middle of (0, 0, 0) along (1, 1, 0), through the edge x = y = 1 at t = 0.5,
                // x before y. Closed, the cells across x, across y and across both are each touched
                // there (the last by the axis crossed first, x). Stepping goes across x, then across
                // y: the cell across y alone is never in, the one across both entered by y.
                let edge = |want| vec![(ray([0.5; 3], [1.0, 1.0, 0.0]), 100.0, want)];
                vec![
                    start,
                    one([1, 0, 0], edge(hit(0.5, [1, 0, 0], [-1, 0, 0]))),
                    one([0, 1, 0], edge(if step { None } else { hit(0.5, [0, 1, 0], [0, -1, 0]) })),
                    one([1, 1, 0], edge(hit(0.5, [1, 1, 0], if step { [0, -1, 0] } else { [-1, 0, 0] }))),
                    // Too far at tmax 0.25, met at tmax 0.5 itself.
                    one([1, 0, 0], vec![(ray([0.5; 3], [1.0, 1.0, 0.0]), 0.25, None), (ray([0.5; 3], [1.0, 1.0, 0.0]), 0.5, hit(0.5, [1, 0, 0], [-1, 0, 0]))]),
                ]
            }
            ("crossing", _) => {
                // The order the axes are crossed in, as the mode's name says it.
                let order = match mode {
                    "xyz" => [X, Y, Z],
                    "xzy" => [X, Z, Y],
                    "yxz" => [Y, X, Z],
                    "yzx" => [Y, Z, X],
                    "zxy" => [Z, X, Y],
                    "zyx" => [Z, Y, X],
                    _ => panic!("no answers for {case} {mode}"),
                };
                // From the middle of (0, 0, 0) along (1, 1, 1), through the corner (1, 1, 1) at
                // t = 0.5: three faces at once. Stepping is in the cell across the first axis, then
                // the one across the first two, then the one across all three, each entered by the
                // axis just crossed, and in no other cell of the corner. Closed, all seven are
                // touched, each entered by the first of the axes it lies across.
                let across = |axes: &[usize]| [X, Y, Z].map(|a| axes.contains(&a) as i32);
                let by = |a: usize| [X, Y, Z].map(|b| -((a == b) as i8));
                let corner = |cell, want| one(cell, vec![(ray([0.5; 3], [1.0; 3]), 100.0, want)]);
                let mut worlds = vec![];
                for axes in [&[X][..], &[Y], &[Z], &[X, Y], &[X, Z], &[Y, Z], &[X, Y, Z]] {
                    let cell = across(axes);
                    let first = *order.iter().find(|a| axes.contains(a)).expect("one");
                    let visited = cell == across(&order[..axes.len()]);
                    let want = match step {
                        true => visited.then(|| axis_hit(0.5, cell, by(order[axes.len() - 1]), 1)),
                        false => hit(0.5, cell, by(first)),
                    };
                    worlds.push(corner(cell, want));
                }
                // One face alone: nothing is met at once.
                worlds.push(one([2, 0, 0], vec![(ray([0.5; 3], [1.0, 0.0, 0.0]), 100.0, hit(1.5, [2, 0, 0], [-1, 0, 0]))]));
                worlds
            }
            ("tie", "held" | "first") => {
                // Down the plane x = 1 from (1, 3, 1), on the plane z = 1 too, onto tops at y = 1
                // (t = 2). Half-open the line is in the cell (1, 0, 1) alone. Closed it is in (0, 0, 1)
                // and (1, 0, 1), (1, 0, 0) as well: of equal t the lowest (x, y, z). A walk stepping is
                // half-open in either mode.
                let down = ray([1.0, 3.0, 1.0], [0.0, -1.0, 0.0]);
                let up = |cell, material| Some(axis_hit(2.0, cell, [0, 1, 0], material));
                let first = mode == "first" && !step;
                vec![
                    (vec![([0, 0, 1], 1), ([1, 0, 1], 2)], vec![(down, 100.0, if first { up([0, 0, 1], 1) } else { up([1, 0, 1], 2) })]),
                    (vec![([1, 0, 0], 2), ([0, 0, 1], 1)], vec![(down, 100.0, if first { up([0, 0, 1], 1) } else { None })]),
                    // Off the planes one cell is met alone.
                    (vec![([0, 0, 1], 1), ([1, 0, 1], 2)], vec![(ray([0.5, 3.0, 1.5], [0.0, -1.0, 0.0]), 100.0, up([0, 0, 1], 1))]),
                ]
            }
            _ => panic!("no answers for {case} {mode}"),
        }
    }

    /// Runs walk reference `c` with every mode of every case it decides set, where rays meet
    /// cells in either way, on the worlds above, each given by `given`; a mode without answers
    /// fails.
    pub fn check(c: mr_core::Component, given: fn(&[Cell]) -> Option<mr_core::Value>) {
        let set = |c: &mut mr_core::Component, knob: &str, value: f64| {
            let k = c.knobs.iter().position(|k| k.name == knob).expect("a knob per case");
            c.knobs[k].default = value;
        };
        for d in &c.cases.decides {
            let k = c.knobs.iter().position(|k| k.name == d.knob).expect("a knob per case");
            for m in c.knobs[k].modes {
                for way in Contact::MODES.iter().filter(|w| d.knob != "contact" || w.value == m.value) {
                    let mut c = c.clone();
                    set(&mut c, "contact", way.value);
                    set(&mut c, d.knob, m.value);
                    for (cells, asked) in decided(d.knob, m.name, way.name) {
                        let frames = vec![Frame { inputs: vec![given(&cells)], expect: vec![Some(answers(asked))] }];
                        run(&c, &Known { name: m.name, frames }).unwrap_or_else(|e| panic!("{} {} ({}), {cells:?}: {e}", d.knob, m.name, way.name));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cast(cells: &[[i32; 3]], origin: [f32; 3], dir: [f32; 3], contact: Contact) -> Option<([i32; 3], f32, [i8; 3])> {
        let cells: Vec<([i32; 3], u16)> = cells.iter().map(|&c| (c, 1)).collect();
        nearest_cell_in::<Orientation>(&cells, &Ray { origin, dir }, 1000.0, Rules { contact, ..Rules::default() }).map(|h| (h.cell, h.t, h.orientation.0.map(|c| c as i8)))
    }

    /// A ray starting on the face x = 1 between cells (0, 0, 0) and (1, 0, 0), only the first
    /// filled: touching, it is hit at once whichever way the ray goes; stepping, the ray starts
    /// in (1, 0, 0) (each axis [lo, lo + 1)), so going +x it never meets the filled cell and
    /// going -x it enters it at once through the face x = 1 (t = -0, as (0 + 1 - 1) / -1).
    #[test]
    fn a_ray_starting_on_a_shared_face() {
        let (o, at) = ([1.0, 0.5, 0.5], [0, 0, 0]);
        assert_eq!(cast(&[at], o, [1.0, 0.0, 0.0], Contact::Touch), Some((at, 0.0, [0, 0, 0])));
        assert_eq!(cast(&[at], o, [1.0, 0.0, 0.0], Contact::Step), None);
        assert_eq!(cast(&[at], o, [-1.0, 0.0, 0.0], Contact::Touch), Some((at, 0.0, [0, 0, 0])));
        let stepped = cast(&[at], o, [-1.0, 0.0, 0.0], Contact::Step).unwrap();
        assert_eq!((stepped.0, stepped.2), (at, [1, 0, 0]));
        assert!(stepped.1 == 0.0 && stepped.1.is_sign_negative());
    }

    /// A ray from (0.5, 0.5, 0.5) along (1, 1, 0) passes through the edge x = y = 1 at t = 0.5.
    /// Touching, either side cell is hit there, and the diagonal cell's normal is the lower
    /// axis; stepping, x is crossed first: only the side cell across x is visited, and the
    /// diagonal is entered last across y.
    #[test]
    fn a_ray_through_an_edge() {
        let (o, d) = ([0.5, 0.5, 0.5], [1.0, 1.0, 0.0]);
        for (side, normal) in [([1, 0, 0], [-1, 0, 0]), ([0, 1, 0], [0, -1, 0])] {
            assert_eq!(cast(&[side], o, d, Contact::Touch), Some((side, 0.5, normal)));
        }
        assert_eq!(cast(&[[1, 0, 0]], o, d, Contact::Step), Some(([1, 0, 0], 0.5, [-1, 0, 0])));
        assert_eq!(cast(&[[0, 1, 0]], o, d, Contact::Step), None);
        assert_eq!(cast(&[[1, 1, 0]], o, d, Contact::Touch), Some(([1, 1, 0], 0.5, [-1, 0, 0])));
        assert_eq!(cast(&[[1, 1, 0]], o, d, Contact::Step), Some(([1, 1, 0], 0.5, [0, -1, 0])));
        // Both the side across x and the diagonal: of equal t the one visited first.
        assert_eq!(cast(&[[1, 1, 0], [1, 0, 0]], o, d, Contact::Step), Some(([1, 0, 0], 0.5, [-1, 0, 0])));
    }

    /// Along a face (no motion across it), a cell holds [lo, lo + 1) in both modes.
    #[test]
    fn a_ray_along_a_face() {
        let (o, d) = ([0.5, 1.0, 0.5], [1.0, 0.0, 0.0]);
        for contact in [Contact::Touch, Contact::Step] {
            assert_eq!(cast(&[[2, 0, 0]], o, d, contact), None);
            assert_eq!(cast(&[[2, 1, 0]], o, d, contact), Some(([2, 1, 0], 1.5, [-1, 0, 0])));
        }
    }

    /// The ray of [`a_ray_through_an_edge`], y crossed before x: only the side cell across y is
    /// visited, and the diagonal is entered last across x; touching, the diagonal's normal is
    /// y's.
    #[test]
    fn a_ray_through_an_edge_crossed_the_other_way() {
        let ray = Ray { origin: [0.5, 0.5, 0.5], dir: [1.0, 1.0, 0.0] };
        let cast = |cell, contact| {
            let rules = Rules { contact, crossing: [1, 0, 2], ..Rules::default() };
            nearest_cell_in::<Orientation>(&[(cell, 1)], &ray, 1000.0, rules)
        };
        assert_eq!(cast([1, 0, 0], Contact::Step), None);
        assert_eq!(cast([0, 1, 0], Contact::Step), Some(axis_hit(0.5, [0, 1, 0], [0, -1, 0], 1)));
        assert_eq!(cast([1, 1, 0], Contact::Step), Some(axis_hit(0.5, [1, 1, 0], [-1, 0, 0], 1)));
        assert_eq!(cast([1, 1, 0], Contact::Touch), Some(axis_hit(0.5, [1, 1, 0], [0, -1, 0], 1)));
    }

    /// A ray down the plane x = 1 between the cells (0, 0, 1) and (1, 0, 0), from y = 3 at
    /// z = 1 (the face the cells' z slabs share too): held, (1, 0, 1) alone would be met, so
    /// neither of these; the first, both closed cells are met at t = 2 and the lower x wins,
    /// wherever it stands in the list ((z, y, x) order lists it last).
    #[test]
    fn a_ray_in_the_plane_of_a_shared_face() {
        let ray = Ray { origin: [1.0, 3.0, 1.0], dir: [0.0, -1.0, 0.0] };
        let cast = |cells: &[([i32; 3], u16)], tie| nearest_cell_in::<Orientation>(cells, &ray, 1000.0, Rules { tie, ..Rules::default() });
        let cells = [([1, 0, 0], 2), ([0, 0, 1], 1)];
        assert_eq!(cast(&cells, Tie::Held), None);
        assert_eq!(cast(&cells, Tie::First), Some(axis_hit(2.0, [0, 0, 1], [0, 1, 0], 1)));
        // Of the two over the plane x = 1 at z in [1, 2), the one above the plane is held.
        let pair = [([0, 0, 1], 1), ([1, 0, 1], 2)];
        assert_eq!(cast(&pair, Tie::Held), Some(axis_hit(2.0, [1, 0, 1], [0, 1, 0], 2)));
        assert_eq!(cast(&pair, Tie::First), Some(axis_hit(2.0, [0, 0, 1], [0, 1, 0], 1)));
    }

    /// The ray of [`a_ray_in_the_plane_of_a_shared_face`] onto three cells, the tie free: held, the
    /// cell (1, 0, 1) is met; closed, the other two as well, in the order listed; past the third
    /// answer the last again. With (1, 0, 1) away, held meets nothing: a miss is the first answer.
    #[test]
    fn a_free_ties_answers_by_rank() {
        let ray = Ray { origin: [1.0, 3.0, 1.0], dir: [0.0, -1.0, 0.0] };
        let cells = [([1, 0, 0], 3), ([0, 0, 1], 1), ([1, 0, 1], 2)];
        let up = |cell, material| Some(axis_hit(2.0, cell, [0, 1, 0], material));
        let rules = [Tie::Held, Tie::First].map(|tie| Rules { tie, ..Rules::default() }).to_vec();
        let by = |cells: &[Cell], rank| nearest_cell_by::<Orientation>(cells, &ray, 1000.0, &Allowed { rules: rules.clone(), tied: true, rank });
        let three = [up([1, 0, 1], 2), up([1, 0, 0], 3), up([0, 0, 1], 1), up([0, 0, 1], 1)];
        assert_eq!([0, 1, 2, 3].map(|rank| by(&cells, rank)), three);
        assert_eq!([0, 1, 2].map(|rank| by(&cells[..2], rank)), [None, up([1, 0, 0], 3), up([0, 0, 1], 1)]);
    }

    #[test]
    fn the_orientation_measure_is_absolute_steps_of_two_to_the_minus_24() {
        let o = |x: f32, y: f32| Orientation([x, y, 0.0]);
        let step = Orientation::STEP as f32;
        // One step apart near 1 and near 0: one step each.
        assert_eq!(Orientation::steps(&o(1.0 - step, 0.5), &o(1.0, 0.5)), 1);
        assert_eq!(Orientation::steps(&o(0.5, 0.0), &o(0.5, step)), 1);
        // Many of the small component's own rounding steps, still one.
        assert_eq!(Orientation::steps(&o(0.5, 1e-9), &o(0.5, 2e-9)), 1);
        assert_eq!(Orientation::steps(&o(0.5, 0.0), &o(0.5, 3.0 * step)), 3);
        assert_eq!(Orientation::steps(&o(0.5, 0.25), &o(0.5, 0.25)), 0);
        assert_eq!(Orientation::steps(&o(0.0, 0.0), &o(f32::NAN, 0.0)), u64::MAX);
    }

    /// The reduced case of a fused product (one triangle, corners off any grid): the normal's x
    /// component is a difference of nearly equal products, thousands of its own rounding steps
    /// apart when one product is fused, a few steps of 2^-24.
    #[test]
    fn a_fused_product_is_a_few_steps_of_the_orientation() {
        let c = [[-2.778_094_3f32, 6.880_267, -0.090_505_6], [-3.964_002_6, 1.377_248_8, -7.832_108_5], [-1.544_271_5, 3.478_973_4, -4.876_525]];
        let e = |i: usize| [0, 1, 2].map(|a| c[i][a] - c[0][a]);
        let (e1, e2) = (e(1), e(2));
        let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let rounded = Orientation(n.map(|x| -x / l));
        let fused = e1[1].mul_add(e2[2], -(e1[2] * e2[1]));
        let moved = Orientation([-fused / l, rounded.0[1], rounded.0[2]]);
        assert!(rounding_steps(moved.0[0], rounded.0[0]) > 1000);
        let s = Orientation::steps(&moved, &rounded);
        assert!((1..=4).contains(&s), "{s} steps");
    }
}
