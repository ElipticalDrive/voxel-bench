//! A second part of hits, planted (compiled only with the feature `planted`, which the crate's
//! own tests turn on): [`Mark`], a word declared beside the orientation ([`super::declared`]),
//! given by one planted query ([`plane`]) and read by one planted reader ([`reader`]). No other
//! component names it: primary rays carry it from the query to their hits and face shading reads
//! the orientation beside it, unchanged. Not parts: in no list of the library; the tests below
//! add them.
use std::marker::PhantomData;
use std::sync::atomic::{AtomicU64, Ordering};

use mr_core::{Access, Component, Domain, DynNode, ElementPart, FnDecl, Io, Number, Out, PickParts, Ray, Read, TypePart, Write};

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
    const PART: TypePart = TypePart { name: MARK, doc: "a word planted by the tests" };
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Fed;
    use mr_core::{Graph, Library, Options, Program};

    const SIZE: [u32; 2] = [16, 12];

    fn library() -> Library {
        let mut lib = crate::library();
        lib.components_mut().extend([("planted_plane", mr_core::component_maker(plane)), ("planted_marks", mr_core::component_maker(reader))]);
        lib
    }

    /// Where the graph's nodes run and how the hits reach the shading. (Code the scalar API
    /// builds takes the library's own types, not this test binary's: no fused scalar case.)
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum How {
        CpuApart,
        GpuApart,
        GpuFused,
    }

    const HOWS: [How; 3] = [How::CpuApart, How::GpuApart, How::GpuFused];

    /// The eye above the plane looking down at it: the lower rows meet it, the upper miss.
    const SCENE: &str = "input view : View w=16 h=12 x=0 y=4 z=-12 tx=0 ty=0 tz=0
node cam = pinhole_camera
edge view -> cam.view
input colours : Arc<Vec<Material>> r=0.5 g=0.25 b=1
input lighting : Lights r=0.1 g=0.2 b=0.3 xp=0.5 xn=0.5 yp=0.75 yn=0.25 zp=0.5 zn=0.5
node prim = primary
edge cam.camera -> prim.camera
edge view -> prim.view
node shade = face_shade
edge prim.hits -> shade.hits MARK
edge colours -> shade.materials
edge lighting -> shade.lights
edge view -> shade.view
";

    const PLANE: &str = "node q = planted_plane\n";

    /// The query `query` (its nodes, ending in node `q`) feeding the primary rays, through the
    /// reader where `marked`; the shading `lit` (reading the orientation) or not; as `how` says.
    fn text(query: &str, lit: bool, marked: bool, how: How) -> String {
        let gpu = matches!(how, How::GpuApart | How::GpuFused);
        let mark = if how == How::GpuFused { "fuse" } else { "apart" };
        let unlit = if lit { "" } else { " lighting=0" };
        let feed = if marked { "node read = planted_marks\nedge q.query -> read.marked\nedge read.query -> prim.query\n" } else { "edge q.query -> prim.query\n" };
        let body = format!("{query}{feed}output image = shade.colour{unlit}\n");
        let mut out = if gpu { "kernel gpu = gpu\n".to_string() } else { String::new() };
        for line in SCENE.lines().chain(body.lines()) {
            let placed = ["= primary", "= face_shade"].iter().any(|n| line.ends_with(n));
            if gpu && line.starts_with("node ") && placed {
                out += &format!("{line} in gpu\n");
            } else {
                out += &format!("{}\n", line.replace("MARK", mark));
            }
        }
        out
    }

    /// `text` compiled (builds waited for); `None` where a device does not open here.
    fn compiled(text: &str) -> Option<Result<Fed, String>> {
        let g = Graph::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        match Program::compile_with(&g, &library(), Options { builds: mr_core::Builds::Wait, ..Options::default() }) {
            Err(e) if mr_testing::unopened(&e) => None,
            Err(e) => Some(Err(e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))),
            Ok(p) => Some(Ok(Fed::with(p, mr_testing::tests_world()).unwrap_or_else(|e| panic!("{e}")))),
        }
    }

    /// The image of one frame.
    fn image(p: &mut Fed) -> Vec<u32> {
        crate::set_size(p, SIZE).unwrap();
        let out = p.frame().unwrap_or_else(|e| panic!("{e}"));
        out.into_iter().find(|o| o.name == "image").expect("an image").words
    }

    /// The parts the edge `edge` (as shown) holds.
    fn holds(p: &Program, edge: &str) -> Vec<&'static str> {
        let all: Vec<_> = p.edges().iter().map(|e| (e.edge.clone(), e.parts.clone())).collect();
        all.iter().find(|(e, _)| e == edge).unwrap_or_else(|| panic!("no edge `{edge}`: {all:?}")).1.clone()
    }

    /// Both parts, either or none: each edge holds what its readers read; the reader keeps the
    /// hits marked [`GIVEN`], so the image is the plane's as without it, on every API; the mark is
    /// computed only where held.
    #[test]
    fn a_hit_holds_both_parts_either_or_none() {
        for lit in [false, true] {
            let mut images: Vec<(How, bool, Vec<u32>)> = vec![];
            for marked in [false, true] {
                for how in HOWS {
                    let Some(made) = compiled(&text(PLANE, lit, marked, how)) else { continue };
                    let mut prog = made.unwrap_or_else(|e| panic!("{how:?}, lit {lit}, marked {marked}: {e}"));
                    let shown: Vec<&str> = if lit { vec![super::super::ORIENTATION] } else { vec![] };
                    assert_eq!(holds(&prog, "prim.hits -> shade.hits"), shown, "{how:?}, lit {lit}, marked {marked}");
                    let asked: Vec<&str> = shown.iter().copied().chain(marked.then_some(MARK)).collect();
                    let first = if marked { "q.query -> read.marked" } else { "q.query -> prim.query" };
                    assert_eq!(holds(&prog, first), asked, "{how:?}, lit {lit}, marked {marked}");
                    let before = MARKS.load(Ordering::Relaxed);
                    images.push((how, marked, image(&mut prog)));
                    if how == How::CpuApart {
                        assert_eq!(MARKS.load(Ordering::Relaxed) > before, marked, "lit {lit}, marked {marked}: the mark computed");
                    }
                }
            }
            let (how, marked, first) = &images[0];
            assert!(first.chunks(3).any(|c| c != first[..3].to_vec()), "lit {lit}: the plane and the sky expected");
            for (other, m, image) in &images[1..] {
                assert!(image == first, "lit {lit}: {other:?} (marked {m}) differs from {how:?} (marked {marked})");
            }
        }
    }

    /// A reader of the mark bound to the triangle query (which gives none) is refused, as is one
    /// bound to a join of the plane and the triangle query (which carries the triangle query's).
    #[test]
    fn a_reader_of_the_mark_bound_to_a_query_not_giving_it_is_refused() {
        let tris = "input mesh : Arc<Vec<Triangle>>\nnode q = triangle_query\nedge mesh -> q.triangles\n";
        let joined = "node p = planted_plane\ninput mesh : Arc<Vec<Triangle>>\nnode t = triangle_query\nedge mesh -> t.triangles\n\
                      node q = query_join\nedge p.query -> q.first\nedge t.query -> q.second\n";
        for (query, how, from) in [(tris, "reads", "`q`"), (joined, "carries to a reader", "`t`")] {
            let Some(made) = compiled(&text(query, true, true, How::CpuApart)) else { continue };
            let said = made.err().unwrap_or_else(|| panic!("compiled:\n{query}"));
            assert!(said.contains(&format!("{how} the part(s) mark")) && said.contains(&format!("which {from} does not give on demand")), "{said}");
        }
        assert!(compiled(&text(tris, true, false, How::CpuApart)).is_some_and(|p| p.is_ok()), "the orientation alone is given");
    }
}
