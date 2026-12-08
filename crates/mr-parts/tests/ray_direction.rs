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

/// The part's name, as the parts of hits state it.
const DIRECTION: &str = "direction";

/// The scene: the eye at the origin looking at `at`, one triangle facing it across the plane
/// z = `z` (wide enough to fill the frame).
fn scene(at: [f32; 3], z: f32, gpu: bool) -> String {
    let [tx, ty, tz] = at;
    let kernel = if gpu { "kernel gpu = gpu\n" } else { "" };
    format!(
        "{kernel}input view : View w=16 h=12 x=0 y=0 z=0 tx={tx} ty={ty} tz={tz} lighting=1\n\
         input mesh : Arc<Vec<Triangle>> ax=-400 ay=-400 az={z} bx=400 by=-400 bz={z} cx=0 cy=400 cz={z} material=2\n\
         input colours : Arc<Vec<Material>>\ninput lighting : Lights\n\
         node cam = pinhole_camera\nedge view -> cam.view\n"
    )
}

/// The rays and their shading (on the GPU in kernel `gpu`), the shading the output `image`
/// unless `post` follows it.
fn chain(gpu: bool) -> String {
    let on = if gpu { " in gpu" } else { "" };
    format!(
        "node tris = triangle_query\nnode prim = primary{on}\nnode shade = face_shade{on}\n\
         edge mesh -> tris.triangles\nedge cam.camera -> prim.camera\nedge tris.query -> prim.query\n\
         edge prim.hits -> shade.hits\nedge colours -> shade.materials\nedge lighting -> shade.lights\n\
         edge view -> prim.view\nedge view -> shade.view\n"
    )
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

/// Where the chain gives what an input of the same name takes: `PORT=SOURCE` each.
const SOURCES: &str = "colour=shade.colour hits=prim.hits lights=lighting view=view";

/// The node `post` of component `name` (shaped as `c`) after the chain (on the GPU in kernel
/// `gpu`), each input bound to the chain's output or graph input of its name ([`SOURCES`]),
/// `knobs` on it; its output the image.
fn post(name: &str, c: &Component, gpu: bool, knobs: &str) -> String {
    let source = |port: &str| {
        let found = SOURCES.split(' ').filter_map(|s| s.split_once('=')).find(|(p, _)| *p == port);
        found.unwrap_or_else(|| panic!("{name}: nothing gives its input `{port}`")).1
    };
    let on = if gpu { " in gpu" } else { "" };
    let mut text = format!("node post = {name}{on}{knobs}\n");
    for p in &c.inputs {
        text += &format!("edge {} -> post.{}\n", source(p.name), p.name);
    }
    text + &format!("output image = post.{}\n", c.outputs[0].name)
}

/// The image (r, g, b) of `text`, the parts of each edge holding any and the sources built;
/// `None` where the device does not open here.
type Shown = (Vec<[f32; 3]>, Vec<(String, Vec<&'static str>)>, Vec<String>);

fn shown(text: &str) -> Option<Shown> {
    let g = Graph::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    let sources = recorded::Sources::default();
    let options = Options { builds: Builds::Wait, ..Options::default() };
    let p = match Program::compile_with(&g, &recorded::library(&sources), options) {
        Ok(p) => p,
        Err(e) if unopened(&e) => return None,
        Err(e) => panic!("{e:?}\n{text}"),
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
        let text = scene(AT, 10.0, gpu) + &chain(gpu) + "output image = shade.colour\n";
        let Some((_, edges, built)) = shown(&text) else {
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
        let (want, ..) = shown(&(scene(AT, 10.0, false) + &chain(false) + &post(reference, &r, false, ""))).expect("the CPU");
        for gpu in [false, true] {
            let text = scene(AT, 10.0, gpu) + &chain(gpu) + &post(name, &c, gpu, "");
            let Some((got, edges, built)) = shown(&text) else {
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
        let (plain, ..) = shown(&(scene(AT, 10.0, false) + &chain(false) + "output image = shade.colour\n")).unwrap();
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
            let image = |at: [f32; 3], z: f32, knobs: &str| shown(&(scene(at, z, gpu) + &chain(gpu) + &post(node, comp, gpu, knobs)));
            let (Some(ground), Some(rising)) = (image([0.0, 0.0, 1.0], far, ""), image(AT, 10.0, "")) else {
                eprintln!("{node} gpu {gpu}: no device, skipped");
                continue;
            };
            let bare = |at: [f32; 3], z: f32| image(at, z, " density=0").unwrap().0[middle];
            let (g, s, b) = (ground.0[middle], rising.0[middle], bare([0.0, 0.0, 1.0], far));
            assert_eq!(b, bare(AT, 10.0), "{node} gpu {gpu}: the surfaces differ without the medium");
            let off = |p: [f32; 3]| (0..3).map(|k| (p[k] - b[k]).abs()).sum::<f32>();
            assert!(off(g) > off(s) && off(s) > 0.0, "{node} gpu {gpu}: ground {g:?}, rising {s:?}, bare {b:?}");
        }
    }
}
