//! The ray's direction, a part of hits given on demand by whoever casts the rays, through real
//! graphs: a camera, a triangle asked by the triangle query, primary rays and face shading, and
//! after them each effect whose hits input reads the direction (found by the library's meta and
//! ports, with its reference: the one of the same effect), its inputs bound by their names.
//! Without such a reader no edge holds the direction and no built source names it; with one the
//! hits out of the rays hold it (the rays give it themselves: their query does not). The
//! technique equals its reference on CPU and GPU within rounding; a ray along the ground gathers
//! more of a medium thinning with height than a rising ray of the same length.
use mr_testing::{recorded, unopened};

use mr_core::{Builds, Component, Graph, Library, Options, Program};
use mr_core::structure::{Input, Kernel, Node, Output, Structure};
use mr_testing::{built, placed};

/// The part's name, as the parts of hits state it.
const DIRECTION: &str = "direction";

/// The scene's inputs and its camera, and the kernel the rays and what follows run in.
#[derive(Clone, Copy)]
struct Scene<'s> {
    view: Input<'s>,
    mesh: Input<'s>,
    world: Input<'s>,
    cam: Node<'s>,
    kernel: Option<Kernel<'s>>,
}

/// The scene: the eye at the origin looking at `at`, one triangle facing it across the plane
/// z = `z` (wide enough to fill the frame).
fn scene(s: &Structure, at: [f32; 3], z: f32, gpu: bool) -> Scene<'_> {
    let [tx, ty, tz] = at.map(f64::from);
    let kernel = gpu.then(|| s.kernel(&["gpu"]));
    let view = [("w", 16.0), ("h", 12.0), ("x", 0.0), ("y", 0.0), ("z", 0.0)]
        .into_iter()
        .chain([("tx", tx), ("ty", ty), ("tz", tz), ("lighting", 1.0)])
        .fold(s.input("camera data").named("view"), |view, (name, v)| view.field(name, v));
    let z = f64::from(z);
    let corners = [("ax", -400.0), ("ay", -400.0), ("az", z), ("bx", 400.0), ("by", -400.0)];
    let mesh = corners
        .into_iter()
        .chain([("bz", z), ("cx", 0.0), ("cy", 400.0), ("cz", z), ("material", 2.0)])
        .fold(s.input("triangles").named("mesh"), |mesh, (name, v)| mesh.field(name, v));
    let world = s.input("world").named("world");
    let cam = s.node("pinhole_camera").named("cam");
    cam.read("view", view);
    Scene { view, mesh, world, cam, kernel }
}

/// The rays and their shading: `prim` and `shade`.
fn chain<'s>(s: &'s Structure, scene: Scene<'s>) -> (Node<'s>, Node<'s>) {
    let tris = s.node("triangle_query").named("tris");
    let prim = placed(s.node("primary").named("prim"), scene.kernel);
    let shade = placed(s.node("face_shade").named("shade"), scene.kernel);
    tris.read("triangles", scene.mesh);
    prim.read("camera", scene.cam.out("camera"));
    prim.read("query", tris.out("query"));
    shade.read("hits", prim.out("hits"));
    shade.read("materials", scene.world);
    shade.read("lights", scene.world);
    prim.read("view", scene.view);
    shade.read("view", scene.view);
    (prim, shade)
}

/// The rays' shading the output `image`.
fn shaded(at: [f32; 3], z: f32, gpu: bool) -> Graph {
    built(|s| {
        let (_, shade) = chain(s, scene(s, at, z, gpu));
        s.output(shade.out("colour")).named("image");
    })
}

/// The library's components by name, made.
fn made(lib: &Library) -> Vec<(&'static str, Component)> {
    lib.components().iter().map(|(n, _)| (*n, lib.component(n).expect("made"))).collect()
}

/// Each technique whose input reads the direction, with the reference of its effect.
fn readers(lib: &Library) -> Vec<(&'static str, &'static str, Component)> {
    let all = made(lib);
    let effect = |c: &Component| c.meta.iter().find(|m| m.0 == "effect").map(|m| m.1);
    let reads = |c: &Component| c.inputs.iter().any(|p| p.reads.iter().any(|r| r.0 == DIRECTION));
    let out: Vec<_> = all
        .iter()
        .filter(|(_, c)| reads(c) && c.meta.contains(&("is", "technique")))
        .map(|(n, c)| {
            let e = effect(c).unwrap_or_else(|| panic!("{n}: no effect stated"));
            let r = all.iter().find(|(_, r)| effect(r) == Some(e) && r.meta.contains(&("is", "reference")));
            (*n, r.unwrap_or_else(|| panic!("{n}: no reference of `{e}`")).0, c.clone())
        })
        .collect();
    assert!(!out.is_empty(), "no technique reads the direction");
    out
}



/// The scene, the chain and after it the node `post` of component `name` (shaped as `c`), each
/// input bound to the chain's output or graph input of its name, `knobs` on it; its output the
/// image.
fn post(at: [f32; 3], z: f32, gpu: bool, name: &str, c: &Component, knobs: &[(&str, f64)]) -> Graph {
    built(|s| {
        let scene = scene(s, at, z, gpu);
        let (prim, shade) = chain(s, scene);
        let post = placed(s.node(name).named("post"), scene.kernel);
        let post = knobs.iter().fold(post, |post, &(knob, v)| post.knob(knob, v));
        for p in &c.inputs {
            let source: Output = match p.name {
                "colour" => shade.out("colour"),
                "hits" => prim.out("hits"),
                "lights" => scene.world.into(),
                "view" => scene.view.into(),
                port => panic!("{name}: nothing gives its input `{port}`"),
            };
            post.read(p.name, source);
        }
        s.output(post.out(c.outputs[0].name)).named("image");
    })
}

/// The image (r, g, b) of `g`, the parts of each edge holding any and the sources built;
/// `None` where the device does not open here.
type Shown = (Vec<[f32; 3]>, Vec<(String, Vec<&'static str>)>, Vec<String>);

fn shown(g: &Graph) -> Option<Shown> {
    let sources = recorded::Sources::default();
    let options = Options { builds: Builds::Wait, ..Options::default() };
    let p = match Program::compile_with(g, &recorded::library(&sources), options) {
        Ok(p) => p,
        Err(e) if unopened(&e) => return None,
        Err(e) => panic!("{e:?}\n{g}"),
    };
    let edges = p.edges().iter().filter(|e| !e.parts.is_empty()).map(|e| (e.edge.clone(), e.parts.clone())).collect();
    let mut p = mr_testing::fed(p);
    mr_parts::set_size(&mut p, [16, 12]).unwrap();
    let f = p.frame().unwrap_or_else(|e| panic!("{e}"));
    let words = f.into_iter().find(|o| o.name == "image").expect("image").words.to_vec();
    let built = std::mem::take(&mut *sources.lock().unwrap());
    Some((words.chunks(3).map(|c| [c[0], c[1], c[2]].map(f32::from_bits)).collect(), edges, built))
}

/// Ahead, aslant: the eye looking along +z and up the slope 1/2.
const AT: [f32; 3] = [0.0, 5.0, 10.0];

#[test]
fn without_a_reader_nothing_holds_or_names_the_direction() {
    for gpu in [false, true] {
        let Some((_, edges, built)) = shown(&shaded(AT, 10.0, gpu)) else {
            eprintln!("gpu {gpu}: no device, skipped");
            continue;
        };
        assert!(!built.is_empty(), "gpu {gpu}: nothing built");
        assert!(edges.iter().all(|(_, p)| !p.contains(&DIRECTION)), "gpu {gpu}: {edges:?}");
        let all = built.join("\n");
        for trace in [DIRECTION, "Direction", "h.dx", "out.dx"] {
            assert!(!all.contains(trace), "gpu {gpu}: `{trace}` in a built source:\n{all}");
        }
    }
}

#[test]
fn a_reader_has_it_held_from_the_rays_and_equals_its_reference() {
    let lib = mr_parts::library();
    for (name, reference, c) in readers(&lib) {
        let r = lib.component(reference).unwrap();
        let (want, ..) = shown(&post(AT, 10.0, false, reference, &r, &[])).expect("the CPU");
        for gpu in [false, true] {
            let Some((got, edges, built)) = shown(&post(AT, 10.0, gpu, name, &c, &[])) else {
                eprintln!("{name} gpu {gpu}: no device, skipped");
                continue;
            };
            let held: Vec<_> = edges.iter().filter(|(_, p)| p.contains(&DIRECTION)).map(|(e, _)| e.as_str()).collect();
            assert!(held.contains(&"prim.hits -> post.hits"), "{name} gpu {gpu}: {edges:?}");
            assert!(held.iter().all(|e| e.starts_with("prim.hits ->")), "{name} gpu {gpu}: {held:?}");
            if gpu {
                assert!(built.join("\n").contains("dx"), "{name}: no built source holds the direction");
            }
            let fogged = got.iter().zip(&want).filter(|(a, b)| a != b).count();
            for (i, (a, b)) in got.iter().zip(&want).enumerate() {
                let near = (0..3).all(|k| (a[k] - b[k]).abs() <= b[k].abs().max(a[k].abs()) * 2e-5 + 1e-7);
                assert!(near, "{name} gpu {gpu}: pixel {i} {a:?}, its reference {b:?}");
            }
            eprintln!("{name} gpu {gpu}: {fogged} of {} pixels not bit for bit", got.len());
        }
        // The image differs from the shading without the medium: something was gathered.
        let (plain, ..) = shown(&shaded(AT, 10.0, false)).unwrap();
        assert!(plain != want, "{name}: its reference changes nothing");
    }
}

/// The middle pixel's ray (about) along the ground to a wall 125^(1/2) ahead, and rising at the
/// slope 1/2 to a wall 10 ahead, as long: the first gathers more, so is moved further from the
/// surface's colour without the medium (the same surface facing the same way) than the second,
/// which is moved too. On the CPU and the GPU, technique and reference.
#[test]
fn a_ray_along_the_ground_gathers_more_than_one_rising() {
    let lib = mr_parts::library();
    let far = 125f32.sqrt();
    let middle = 6 * 16 + 8;
    for (name, reference, c) in readers(&lib) {
        let r = lib.component(reference).unwrap();
        for (node, comp, gpu) in [(name, &c, false), (name, &c, true), (reference, &r, false)] {
            let image = |at, z, knobs: &[(&str, f64)]| shown(&post(at, z, gpu, node, comp, knobs));
            let (Some(ground), Some(rising)) = (image([0.0, 0.0, 1.0], far, &[]), image(AT, 10.0, &[])) else {
                eprintln!("{node} gpu {gpu}: no device, skipped");
                continue;
            };
            let bare = |at, z| image(at, z, &[("density", 0.0)]).unwrap().0[middle];
            let (g, s, b) = (ground.0[middle], rising.0[middle], bare([0.0, 0.0, 1.0], far));
            assert_eq!(b, bare(AT, 10.0), "{node} gpu {gpu}: the surfaces differ without the medium");
            let off = |p: [f32; 3]| (0..3).map(|k| (p[k] - b[k]).abs()).sum::<f32>();
            assert!(off(g) > off(s) && off(s) > 0.0, "{node} gpu {gpu}: ground {g:?}, rising {s:?}, bare {b:?}");
        }
    }
}
