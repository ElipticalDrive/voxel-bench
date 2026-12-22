//! A second part of hits, planted (compiled only with the feature `planted`, which the crate's
//! own tests turn on): [`Mark`], a word declared beside the orientation ([`super::declared`]),
//! given by one planted query ([`plane`]) and read by one planted reader ([`reader`]). No other
//! component names it: primary rays carry it from the query to their hits and face shading reads
//! the orientation beside it, unchanged. Not parts: in no list of the library; the tests below
//! add them.
use std::marker::PhantomData;
use std::sync::atomic::{AtomicU64, Ordering};

use mr_core::{Access, Component, Domain, DynNode, ElementPart, FnDecl, Io, KnobDecl, Number, Out, PickParts, Ray, Read, TypePart, Write};

use super::{Hit, RayQuery, Set, Value};

/// The planted part's name.
pub const MARK: &str = "mark";

/// The mark a [`Plane`] gives its hits.
pub const GIVEN: u32 = 5;

/// Marks computed so far by [`Plane`]s.
pub static MARKS: AtomicU64 = AtomicU64::new(0);

/// A word on a hit, given on demand.
pub struct Mark;

impl ElementPart for Mark {
    const PART: TypePart = TypePart { name: MARK, doc: "a word planted by the tests", needs: &[] };
    type Value = u32;
    const NONE: u32 = 0;
    const FIELDS: &'static [(&'static str, Number)] = &[(MARK, Number::U32)];
    #[inline]
    fn write(v: &u32, out: &mut Vec<u32>) {
        out.push(*v);
    }
    #[inline]
    fn read(w: &[u32]) -> u32 {
        w[0]
    }
}

/// The plane y = 0 seen from above, material 1: hit by a ray going down from above it, its
/// orientation up and its mark [`GIVEN`] (counted in [`MARKS`]).
pub struct Plane;

impl<S: Set> RayQuery<S> for Plane {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<S>> {
        if !(ray.dir[1] < 0.0 && ray.origin[1] > 0.0) {
            return None;
        }
        let t = -ray.origin[1] / ray.dir[1];
        if !(0.0..=tmax).contains(&t) {
            return None;
        }
        let hit = Hit::new(t, super::cell_behind(ray, t, super::BEHIND), 1).orientation(|| [0.0, 1.0, 0.0]);
        Some(hit.with::<Mark>(|| {
            MARKS.fetch_add(1, Ordering::Relaxed);
            GIVEN
        }))
    }
}

/// The plane's node; its field: the parts its query's hits hold.
pub struct PlaneNode(u32);

/// Its query, for scalar code built together and its node alike.
#[inline]
pub fn cast(_: &PlaneNode) -> Plane {
    Plane
}

impl DynNode for PlaneNode {
    fn call(&mut self, _: usize, io: &mut Io) {
        super::put(io, 0, self.0, cast(self));
    }
}

const PLANE_WGSL: &str = "
fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var h: $type.query;
    if (!(ray.dir.y < 0.0 && ray.origin.y > 0.0)) { return h; }
    let t = -ray.origin.y / ray.dir.y;
    if (!(t <= tmax)) { return h; }
    let p = ray.origin + ray.dir * (t + (1.0 / 1024.0) / length(ray.dir));
    h.t = t; h.cx = i32(floor(p.x)); h.cy = i32(floor(p.y)); h.cz = i32(floor(p.z)); h.material = 1u;
$holds query.orientation
    h.nx = 0.0; h.ny = 1.0; h.nz = 0.0;
$end
$holds query.mark
    h.mark = 5u;
$end
    return h;
}
";

/// The planted query: the plane, giving the orientation and the mark.
pub fn plane() -> Component {
    Component {
        outputs: vec![super::port("query").gives(super::ORIENTATION).gives(MARK)],
        functions: vec![FnDecl {
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("cast", Domain::Open)
        }],
        code: vec![("wgsl", PLANE_WGSL), ("scalar", concat!(module_path!(), "::{cast}"))],
        ..Component::new("Planted: the plane y = 0, its hits marked.", mr_core::node_maker(|k| Box::new(PlaneNode(super::held_out(k, 0)))))
    }
}

/// The hits of a query holding `I` that hold the mark [`GIVEN`], as hits holding the reader's
/// `O`; the others missed.
struct Marked<I>(Value<I>);

impl<I: Set, O: Set> RayQuery<O> for Marked<I> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        self.0.cast(ray, tmax).filter(|h| h.part::<Mark>() == GIVEN).map(Hit::to)
    }
}

/// The reader's node: the parts its query's hits hold, and those of the query it reads.
struct ReaderNode {
    out: u32,
    read: u32,
}

/// [`Marked`] given, its output's hits holding `O` and its input's the set it is made with.
struct Reading<'a, 'b, O>(&'a mut Io<'b>, PhantomData<O>);

impl<O: Set> PickParts for Reading<'_, '_, O> {
    type Out = ();
    fn make<I: Set>(self) {
        let q = super::input::<I>(self.0, 0);
        super::give::<O, _>(self.0, 0, Marked(q));
    }
}

impl super::Holding for ReaderNode {
    fn run<O: Set>(&mut self, io: &mut Io) {
        super::pick(self.read, Reading::<O>(io, PhantomData));
    }
}

impl DynNode for ReaderNode {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.out;
        super::run(self, held, io)
    }
}

const READER_WGSL: &str = "
fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    let h = $marked.cast(ray, tmax);
    var miss: $type.query;
    if (h.mark != 5u) { return miss; }
    return $as.query.marked(h);
}
";

/// The planted reader: a query of the hits of the one it reads that hold the mark [`GIVEN`]
/// (carrying every other part).
pub fn reader() -> Component {
    Component {
        inputs: vec![super::port("marked").reads(MARK)],
        outputs: vec![super::port("query").carries("marked")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("cast", Domain::Open)
        }],
        code: vec![("wgsl", READER_WGSL)],
        ..Component::new(
            "Planted: the hits of its query marked as the plane marks them.",
            mr_core::node_maker(|k| Box::new(ReaderNode { out: super::held_out(k, 0), read: super::held_in(k, 0) })),
        )
    }
}

/// Gives the batch of `count` rays [`crate::random::ray`] draws, starting and aimed within 24
/// cells of the origin.
struct BatchNode(u32);

impl DynNode for BatchNode {
    fn call(&mut self, _: usize, io: &mut Io) {
        let rays = (0..self.0).map(|i| crate::random::ray(i, 7, 24, false).0).collect();
        io.put::<super::batch::Value>(0, std::sync::Arc::new(rays));
    }
}

/// The planted batch of rays.
pub fn batch() -> Component {
    Component {
        outputs: vec![super::batch::port("rays")],
        knobs: vec![KnobDecl { name: "count", default: 100.0, ..Default::default() }],
        functions: vec![FnDecl {
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("give", Domain::Once)
        }],
        ..Component::new("Planted: a batch of rays.", mr_core::node_maker(|k| Box::new(BatchNode(k.get("count") as u32))))
    }
}

/// Casts every ray of its batch.
struct CastNode;

impl DynNode for CastNode {
    fn call(&mut self, _: usize, io: &mut Io) {
        let query = super::input::<super::Plain>(io, 1);
        let met = |r: &Ray| {
            let h = query.cast(r, 1000.0).unwrap_or(Hit::MISS);
            Ray { origin: [h.t, h.material.into(), r.dir[0]], dir: h.cell.map(|c| c as f32) }
        };
        let met = io.input::<super::batch::Value>(0).iter().map(met).collect();
        io.put::<super::batch::Value>(0, std::sync::Arc::new(met));
    }
}

/// The planted caster of a batch, one call a ray; what each met is told as a ray: `t`, the
/// material and the ray's own `dx`, then the cell. `how`: how it says it reads the batch.
pub fn cast_batch(how: Access) -> Component {
    Component {
        inputs: vec![super::batch::port("rays"), super::port("query")],
        outputs: vec![super::batch::port("met")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("cast", Domain::Items { input: 0 })
        }],
        ..Component::new("Planted: what each ray of a batch meets.", mr_core::node_maker(|_| Box::new(CastNode)))
    }
}
