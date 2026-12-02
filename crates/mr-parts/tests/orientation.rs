//! A hit's orientation, a part of hits given on demand, through the real graphs: a camera, a
//! mesh asked by the triangle query, primary rays and face shading (which reads the orientation
//! only with lighting). Unlit, nothing holds or computes it: no edge holds it, the built code
//! (the scalar build's Rust, the WGSL) names only the narrow hit. Lit, it is held exactly on the edges leading to the shading that reads
//! it, and a gate carries three words a pixel more. A sloped triangle's hits give its real unit
//! normal, turned towards the eye, on every API (the node object, WGSL, the reference); voxel
//! hits give the axis of the face entered. Names no part: the graphs do.
use std::sync::{Mutex, MutexGuard, OnceLock};

use mr_core::{ApiDecl, Backend, Bind, Buf, Built, Builds, Calls, DynNode, Graph, Group, Invalid, Io, Library, Options, Plan, Program};
use mr_parts::Fed;

const SIZE: [u32; 2] = [16, 12];
const PIXELS: u64 = (SIZE[0] * SIZE[1]) as u64;

/// Tests here record sources and count bytes relayed: one at a time.
fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(|p| p.into_inner())
}

// ---- Sources recorded by wrapping every API's back end.

static SOURCES: Mutex<Vec<String>> = Mutex::new(vec![]);
type Open = fn(&str) -> Result<Box<dyn Backend>, String>;
static OPENS: OnceLock<Vec<Open>> = OnceLock::new();

struct Recording(Box<dyn Backend>);

impl Backend for Recording {
    fn device_name(&self) -> String {
        self.0.device_name()
    }
    fn offers(&self, plan: &Plan, n: usize, f: usize) -> Result<(), String> {
        self.0.offers(plan, n, f)
    }
    fn can_fuse(&self, plan: &Plan, reader: (usize, usize), writer: (usize, usize)) -> Result<(), String> {
        self.0.can_fuse(plan, reader, writer)
    }
    fn build(&self, plan: &Plan, n: usize, f: usize) -> Result<(Built, Vec<Bind>), Invalid> {
        if let Some(src) = self.0.source(plan, n, f) {
            SOURCES.lock().unwrap().push(src);
        }
        self.0.build(plan, n, f)
    }
    fn build_note(&self, built: &Built) -> String {
        self.0.build_note(built)
    }
    fn bakes_knobs(&self, plan: &Plan, n: usize) -> bool {
        self.0.bakes_knobs(plan, n)
    }
    fn call(&self, node: &mut dyn DynNode, f: usize, io: &mut Io) {
        self.0.call(node, f, io)
    }
    fn call_built(&self, built: &Built, group: &mut Group) {
        self.0.call_built(built, group)
    }
    fn run(&self, built: &Built, binds: &[Option<&Buf>], calls: Calls<'_>, extent: [u32; 2]) {
        self.0.run(built, binds, calls, extent)
    }
    fn upload(&self, words: &[u32]) -> Buf {
        self.0.upload(words)
    }
    fn alloc(&self, words: usize) -> Buf {
        self.0.alloc(words)
    }
    fn copy(&self, buf: &Buf, words: usize, into: Option<Buf>) -> Buf {
        self.0.copy(buf, words, into)
    }
    fn read(&self, bufs: &[(&Buf, usize)], into: &mut [Vec<u32>]) {
        self.0.read(bufs, into)
    }
}

fn open(k: usize, device: &str) -> Result<Box<dyn Backend>, String> {
    Ok(Box::new(Recording(OPENS.get().expect("set")[k](device)?)))
}

/// The library, every API's back end recording the sources it builds.
fn library() -> Library {
    let mut lib = mr_parts::library();
    let opens: [Open; 4] = [|d| open(0, d), |d| open(1, d), |d| open(2, d), |d| open(3, d)];
    assert!(lib.apis.len() <= opens.len(), "more APIs than wrappers");
    OPENS.get_or_init(|| lib.apis.iter().map(|(_, a)| a.open).collect());
    for (k, (_, api)) in lib.apis.iter_mut().enumerate() {
        *api = ApiDecl { open: opens[k], ..api.clone() };
    }
    lib
}

// ---- The graphs.

/// Where the graph's nodes run and how the hits reach the shading.
#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    CpuApart,
    CpuFused,
    GpuApart,
    GpuFused,
}

const HOWS: [How; 4] = [How::CpuApart, How::CpuFused, How::GpuApart, How::GpuFused];

/// The eye 12 in front of a sloped triangle, looking at it along +z. The triangle a (-8,-8,-2),
/// b (8,-8,2), c (0,8,3): n = (b - a) x (c - a) = (16,0,4) x (8,16,5) = (-64, -48, 256); the
/// eye's rays go along about +z, n . d > 0: they meet it from behind n, so its hits' orientation
/// is -n / |n| = (64, 48, -256) / sqrt 71936, about (0.2386, 0.1790, -0.9545).
const SCENE: &str = "input view : View w=16 h=12 x=0 y=0 z=-12 tx=0 ty=0 tz=0
input mesh : Arc<Vec<Triangle>> ax=-8 ay=-8 az=-2 bx=8 by=-8 bz=2 cx=0 cy=8 cz=3 material=6
node cam = pinhole_camera
edge view -> cam.view
input colours : Arc<Vec<Material>>
input lighting : Lights
";

/// The orientation the scene's hits give, each component rounded once to f32.
fn sloped() -> [f32; 3] {
    [64.0, 48.0, -256.0].map(|c: f64| (c / 71936f64.sqrt()) as f32)
}

/// `body` added to the scene, as `how` says: `MARK` replaced by `fuse` or `apart`; on the GPU
/// the rays and the shading in kernel `gpu` (the triangle query's open function compiled into
/// the rays with its state).
fn text(body: &str, how: How) -> String {
    let gpu = matches!(how, How::GpuApart | How::GpuFused);
    let mark = if matches!(how, How::CpuFused | How::GpuFused) { "fuse" } else { "apart" };
    let mut out = if gpu { "kernel gpu = gpu\n".to_string() } else { String::new() };
    for line in SCENE.lines().chain(body.lines()) {
        let line = line.trim();
        if gpu && line.starts_with("node ") && (line.ends_with("= primary") || line.ends_with("= face_shade")) {
            out += &format!("{line} in gpu\n");
        } else {
            out += &format!("{}\n", line.replace("MARK", mark));
        }
    }
    out
}

/// One chain: the triangle query, primary rays, face shading; `lit`: its output with the
/// feature lighting (the shading reads the orientation), else `lighting=0`.
fn chain(lit: bool) -> String {
    let unlit = if lit { "" } else { " lighting=0" };
    format!(
        "node tris = triangle_query\nnode prim = primary\nnode shade = face_shade\n\
         edge mesh -> tris.triangles\nedge cam.camera -> prim.camera\nedge tris.query -> prim.query\n\
         edge prim.hits -> shade.hits MARK\nedge colours -> shade.materials\nedge lighting -> shade.lights\n\
         edge view -> prim.view\nedge view -> shade.view\noutput image = shade.colour{unlit}\n"
    )
}

/// `text` compiled (builds waited for), its world inputs fed, the sources built for it; `None`
/// where a device does not open here.
fn compiled(text: &str) -> Option<(Fed, Vec<String>)> {
    SOURCES.lock().unwrap().clear();
    let g = Graph::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    match Program::compile_with(&g, &library(), Options { builds: Builds::Wait, ..Options::default() }) {
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => None,
        Err(e) => panic!("{}\n{text}", e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")),
        Ok(p) => Some((Fed::new(p), std::mem::take(&mut *SOURCES.lock().unwrap()))),
    }
}

/// Each output's words of one frame, by name.
fn frame(p: &mut Fed) -> Vec<(String, Vec<u32>)> {
    mr_parts::set_size(p, SIZE).unwrap();
    let mut out: Vec<_> = p.frame().unwrap_or_else(|e| panic!("{e}")).into_iter().map(|o| (o.name, o.words)).collect();
    out.sort();
    out
}

fn output(f: &[(String, Vec<u32>)], name: &str) -> Vec<u32> {
    f.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no output {name}")).1.clone()
}

/// The parts each edge of `p` holds, by the edge as shown (`A.x -> B.y`).
fn holds(p: &Program, edge: &str) -> Vec<&'static str> {
    let all: Vec<_> = p.edges().iter().map(|e| (e.edge.clone(), e.parts.clone())).collect();
    all.iter().find(|(e, _)| e == edge).unwrap_or_else(|| panic!("no edge `{edge}`: {all:?}")).1.clone()
}

/// What only code holding the orientation names: the wide hit (WGSL `HitN` and its fields;
/// the scalar build's element functions of that holding).
const WIDE: &[&str] = &["HitN", "nx", "Orientation", "oriented::", "wide::"];

// ---- The tests.

#[test]
fn unlit_nothing_holds_or_computes_the_orientation() {
    let _s = serial();
    let mut images = vec![];
    for how in HOWS {
        let Some((mut prog, sources)) = compiled(&text(&chain(false), how)) else {
            eprintln!("{how:?}: no GPU, skipped");
            continue;
        };
        let f = frame(&mut prog);
        assert!(prog.edges().iter().all(|e| e.parts.is_empty()), "{how:?}: {:?}", prog.edges().iter().map(|e| e.to_string()).collect::<Vec<_>>());
        let all = sources.join("\n");
        for trace in WIDE {
            assert!(!all.contains(trace), "{how:?}: `{trace}` in a built source:\n{all}");
        }
        match how {
            How::CpuApart => {}
            How::CpuFused => assert!(all.contains("::hits(") && all.contains("::colour("), "{how:?}: no scalar build:\n{all}"),
            How::GpuApart | How::GpuFused => assert!(all.contains("struct Hit "), "{how:?}:\n{all}"),
        }
        images.push((how, output(&f, "image")));
    }
    for (how, image) in &images[1..] {
        assert!(*image == images[0].1, "{how:?}: unlit frame differs from {:?}", images[0].0);
    }
}

#[test]
fn lit_it_is_held_and_built_only_where_read() {
    let _s = serial();
    let mut images = vec![];
    for how in HOWS {
        let Some((mut prog, sources)) = compiled(&text(&chain(true), how)) else {
            eprintln!("{how:?}: no GPU, skipped");
            continue;
        };
        let f = frame(&mut prog);
        assert_eq!(holds(&prog, "tris.query -> prim.query"), ["orientation"], "{how:?}");
        assert_eq!(holds(&prog, "prim.hits -> shade.hits"), ["orientation"], "{how:?}");
        let all = sources.join("\n");
        match how {
            How::CpuApart => {}
            How::CpuFused => assert!(all.contains("oriented::") && all.contains("lit::"), "{how:?}:\n{all}"),
            How::GpuApart | How::GpuFused => assert!(all.contains("HitN"), "{how:?}:\n{all}"),
        }
        images.push((how, output(&f, "image")));
    }
    for (how, image) in &images[1..] {
        assert!(*image == images[0].1, "{how:?}: lit frame differs from {:?}", images[0].0);
    }
}

/// Two chains from one mesh: `tris` to `shade`, which reads the orientation (lit), and `lens`
/// to `flat`, which does not (unlit); `both` shades `tris`'s hits unlit beside `shade`.
const BRANCHES: &str = "node tris = triangle_query\nnode prim = primary\nnode shade = face_shade\nnode both = face_shade
node lens = triangle_query\nnode rays = primary\nnode flat = face_shade
edge mesh -> tris.triangles\nedge mesh -> lens.triangles
edge cam.camera -> prim.camera\nedge cam.camera -> rays.camera
edge tris.query -> prim.query\nedge lens.query -> rays.query
edge prim.hits -> shade.hits MARK\nedge prim.hits -> both.hits MARK\nedge rays.hits -> flat.hits MARK
edge colours -> shade.materials\nedge colours -> both.materials\nedge colours -> flat.materials
edge lighting -> shade.lights\nedge lighting -> both.lights\nedge lighting -> flat.lights
edge view -> prim.view\nedge view -> rays.view\nedge view -> shade.view\nedge view -> both.view\nedge view -> flat.view
output image = shade.colour\noutput both = both.colour lighting=0\noutput flat = flat.colour lighting=0
";

#[test]
fn read_on_one_branch_it_is_held_on_the_edges_leading_there_only() {
    let _s = serial();
    let mut seen = vec![];
    for how in HOWS {
        let Some((mut prog, _)) = compiled(&text(BRANCHES, how)) else { continue };
        let f = frame(&mut prog);
        assert_eq!(holds(&prog, "tris.query -> prim.query"), ["orientation"], "{how:?}");
        assert_eq!(holds(&prog, "prim.hits -> shade.hits"), ["orientation"], "{how:?}");
        // One value per port: `both` reads the hits `shade` asks the orientation of.
        assert_eq!(holds(&prog, "prim.hits -> both.hits"), ["orientation"], "{how:?}");
        assert!(holds(&prog, "lens.query -> rays.query").is_empty(), "{how:?}");
        assert!(holds(&prog, "rays.hits -> flat.hits").is_empty(), "{how:?}");
        // Unlit from wide hits or narrow: the same frame.
        assert!(output(&f, "both") == output(&f, "flat"), "{how:?}");
        seen.push((how, f));
    }
    for (how, f) in &seen[1..] {
        assert!(*f == seen[0].1, "{how:?}: frames differ from {:?}", seen[0].0);
    }
}

#[test]
fn a_gate_on_the_hits_carries_the_orientation_only_where_read() {
    let _s = serial();
    let relayed = |lit: bool| {
        let body = chain(lit).replace("MARK", "gate piece=100000000");
        let (mut prog, _) = compiled(&text(&body, How::CpuApart)).unwrap();
        let before = mr_core::gate::relayed();
        for _ in 0..3 {
            frame(&mut prog);
        }
        mr_core::gate::relayed() - before
    };
    let (narrow, wide) = (relayed(false), relayed(true));
    assert_eq!(wide - narrow, 3 * 3 * PIXELS * 4, "three words a hit more read: {narrow} against {wide}");
}

/// The hits (eight words: t, cell, orientation, material) of `body` with `output hits =
/// prim.hits` as `how` says.
fn hits(body: &str, how: How) -> Option<Vec<[u32; 8]>> {
    let (mut prog, _) = compiled(&text(&format!("{body}output hits = prim.hits\n"), how))?;
    let f = frame(&mut prog);
    Some(output(&f, "hits").as_chunks::<8>().0.to_vec())
}

fn orientation(h: &[u32; 8]) -> [f32; 3] {
    [h[4], h[5], h[6]].map(f32::from_bits)
}

#[test]
fn a_sloped_triangle_gives_its_real_orientation_on_every_api() {
    let _s = serial();
    let want = sloped();
    let reference = "node tris = triangle_walk\nnode prim = pixel_rays\nedge mesh -> tris.triangles\n\
        edge cam.camera -> prim.camera\nedge tris.query -> prim.query\nedge view -> prim.view\n";
    let mut cases: Vec<(String, Vec<[u32; 8]>)> = vec![("reference".into(), hits(reference, How::CpuApart).unwrap())];
    for how in [How::CpuApart, How::GpuApart] {
        if let Some(h) = hits(&chain(false), how) {
            cases.push((format!("{how:?}"), h));
        }
    }
    for (name, hits) in &cases {
        let met: Vec<_> = hits.iter().filter(|h| h[7] == 6).collect();
        assert!(met.len() as u64 > PIXELS / 3, "{name}: the triangle met by {} pixels", met.len());
        for h in met {
            let got = orientation(h);
            let steps = (0..3).map(|k| mr_core::math::rounding_steps(got[k], want[k])).max().unwrap();
            // The reference in f64, rounded once: exact; f32 code within rounding steps.
            let most = if name == "reference" { 0 } else { 4 };
            assert!(steps <= most, "{name}: {got:?}, expected {want:?} ({steps} steps)");
        }
        // Misses hold no orientation.
        assert!(hits.iter().filter(|h| h[7] == 0).all(|h| orientation(h) == [0.0; 3]), "{name}");
    }
}

#[test]
fn voxel_hits_give_the_axis_of_the_face_entered() {
    let _s = serial();
    let graphs = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
    for name in ["spine.graph", "spine-all-gpu.graph"] {
        let text = std::fs::read_to_string(format!("{graphs}/{name}")).unwrap() + "output hits = prim.hits\n";
        let g = Graph::parse(&text).unwrap();
        let mut prog = match Program::compile(&g, &mr_parts::library()) {
            Ok(p) => Fed::new(p),
            Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => continue,
            Err(e) => panic!("{name}: {e:?}"),
        };
        let f = frame(&mut prog);
        let hits = output(&f, "hits");
        let hits = hits.as_chunks::<8>().0;
        assert!(hits.iter().any(|h| h[7] != 0), "{name}: nothing hit");
        for h in hits.iter().filter(|h| h[7] != 0) {
            let n = orientation(h);
            let axes = n.iter().filter(|c| **c != 0.0).count();
            assert!(axes <= 1 && n.iter().all(|c| [0.0, 1.0, -1.0].contains(c)), "{name}: {n:?}");
        }
    }
}
