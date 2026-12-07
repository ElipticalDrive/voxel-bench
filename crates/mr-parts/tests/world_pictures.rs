//! Every shipped world feeds pictures (by the library's list of worlds): each material in use
//! has a picture on each side, or the world says it leaves some none; and the shipped graph
//! shading with textures shows every world on the CPU and the GPU as the reference shading of
//! its light shows it, pictures fed, and otherwise than without them.
use mr_core::{Builds, Graph, Options, Program};
use mr_parts::Fed;
use mr_testing::unopened;

const SIDE: u32 = 17;

/// The type of `name` in the library.
fn ty(name: &str) -> std::any::TypeId {
    mr_core::input::stored_type(&mr_parts::library(), name).unwrap_or_else(|e| panic!("{name}: {e:?}")).ty
}

/// The first value `world`'s feed of type `t` gives at its default settings.
fn fed(world: &mr_parts::World, t: std::any::TypeId) -> Option<Vec<u32>> {
    let defaults: Vec<f64> = world.settings.iter().map(|s| s.1).collect();
    world.feeds.iter().find(|f| f.0 == t).map(|f| f.1(&defaults)())
}

/// The cells set by a world's first changes (cell, material), 0 left out.
fn cells(world: &mr_parts::World) -> Vec<([i32; 3], u32)> {
    let words = fed(world, ty("Arc<Vec<Change>>")).expect("changes fed");
    words.chunks(4).map(|w| ([w[0] as i32, w[1] as i32, w[2] as i32], w[3])).filter(|c| c.1 != 0).collect()
}

#[test]
fn every_world_gives_each_material_in_use_a_picture_on_each_side() {
    for (name, world) in mr_parts::worlds() {
        let words = fed(&world, ty("Arc<Pictures>")).unwrap_or_else(|| panic!("{name}: no pictures fed"));
        // The stored form: the number of materials, six sides' words per material (0: none),
        // the number of pictures.
        let m = words[0] as usize;
        let count = words[1 + 6 * m];
        let mut used: Vec<u32> = cells(&world).into_iter().map(|c| c.1).collect();
        used.sort_unstable();
        used.dedup();
        assert!(!used.is_empty(), "{name}: no material in use");
        for k in used {
            let k = k as usize;
            assert!(k <= m, "{name}: material {k} in use, pictures for {m}");
            let sides = &words[1 + 6 * (k - 1)..1 + 6 * k];
            assert!(sides.iter().all(|&p| p <= count), "{name}: material {k}: {sides:?} of {count}");
            if sides.contains(&0) {
                assert!(world.doc.contains("none"), "{name}: material {k} has a side of none ({sides:?}) and its doc says nothing of it");
            }
        }
    }
}

/// The shipped graph shading with textures: its text and the node taking pictures.
fn shipped() -> (String, String) {
    let lib = mr_parts::library();
    let mut found = vec![];
    for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs")).expect("graphs") {
        let path = entry.expect("entry").path();
        if path.extension().is_none_or(|e| e != "graph") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("read");
        let g = Graph::parse(&text).unwrap_or_else(|e| panic!("{e}"));
        let shade = g.nodes.iter().find(|n| lib.component(&n.component).is_some_and(|c| c.inputs.iter().any(|p| p.ty == ty("Arc<Pictures>"))));
        if let Some(n) = shade.filter(|_| text.contains(": Arc<Pictures>")) {
            found.push((text.clone(), n.component.clone()));
        }
    }
    assert!(!found.is_empty(), "no shipped graph shades with pictures fed");
    found.swap_remove(0)
}

/// The reference shading of the light of `shade` (meta `light`, none alike) taking pictures.
fn reference_of(shade: &str) -> String {
    let lib = mr_parts::library();
    let all: Vec<(&str, mr_core::Component)> = lib.components().iter().map(|(n, make)| (*n, make())).collect();
    let meta = |c: &mr_core::Component, k: &str| c.meta.iter().find(|m| m.0 == k).map(|m| m.1);
    let c = &all.iter().find(|c| c.0 == shade).expect("the shading").1;
    let light = meta(c, "light");
    let takes = |r: &mr_core::Component| r.inputs.iter().any(|p| p.ty == ty("Arc<Pictures>"));
    let found: Vec<&str> = all
        .iter()
        .filter(|(_, r)| meta(r, "is") == Some("reference") && meta(r, "light") == light && takes(r))
        .map(|r| r.0)
        .collect();
    match found[..] {
        [one] => one.to_string(),
        _ => panic!("{shade}: not one reference of light {light:?} taking pictures: {found:?}"),
    }
}

/// The view line of a graph seen from `eye` looking at `at`.
fn view(eye: [f32; 3], at: [f32; 3]) -> String {
    let ([x, y, z], [tx, ty, tz]) = (eye, at);
    format!("input view : View w={SIDE} h={SIDE} x={x} y={y} z={z} tx={tx} ty={ty} tz={tz}")
}

/// The reference graph with shading `shade`, pictures fed.
fn reference(view: &str, shade: &str) -> String {
    format!(
        "{view}\ninput cells : Arc<Vec<Change>>\ninput colours : Arc<Vec<Material>>\ninput lighting : Lights\n\
         input pictures : Arc<Pictures>\nnode cam = pinhole_camera\nnode store = dense_grid\n\
         node walk = brute_walk\nnode prim = pixel_rays\nnode shade = {shade}\n\
         edge view -> cam.view\nedge cells -> store.changes\nedge store.volume -> walk.volume\n\
         edge cam.camera -> prim.camera\nedge walk.query -> prim.query\nedge view -> prim.view\n\
         edge prim.hits -> shade.hits\nedge colours -> shade.materials\nedge lighting -> shade.lights\n\
         edge view -> shade.view\nedge pictures -> shade.pictures\noutput image = shade.colour\n"
    )
}

/// What `text` shows fed by `world`; `None` where the device does not open.
fn image(text: &str, world: &str) -> Option<Vec<[f32; 3]>> {
    let g = Graph::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    let options = Options { builds: Builds::Wait, ..Options::default() };
    let p = match Program::compile_with(&g, &mr_parts::library(), options) {
        Ok(p) => p,
        Err(e) if unopened(&e) => return None,
        Err(e) => panic!("{e:?}\n{text}"),
    };
    let mut p = Fed::with(p, world).unwrap_or_else(|e| panic!("{world}: {e}"));
    mr_parts::set_size(&mut p, [SIDE, SIDE]).unwrap();
    let f = p.frame().unwrap_or_else(|e| panic!("{world}: {e}"));
    let words = f.into_iter().find(|o| o.name == "image").expect("image").words.to_vec();
    Some(words.chunks(3).map(|c| [c[0], c[1], c[2]].map(f32::from_bits)).collect())
}

fn differ(a: &[[f32; 3]], b: &[[f32; 3]]) -> usize {
    a.iter().zip(b).filter(|(a, b)| a.iter().zip(b.iter()).any(|(a, b)| (a - b).abs() > 1e-4)).count()
}

#[test]
fn the_shipped_textured_graph_shows_every_world_as_the_reference() {
    let _keep = mr_core::Keep::new();
    let (text, shade) = shipped();
    let reference_shade = reference_of(&shade);
    let original = text.lines().find(|l| l.starts_with("input view ")).expect("a view").to_string();
    for (name, world) in mr_parts::worlds() {
        let cells = cells(&world);
        let lo = (0..3).map(|i| cells.iter().map(|c| c.0[i]).min().unwrap() as f32).collect::<Vec<_>>();
        let hi = (0..3).map(|i| cells.iter().map(|c| c.0[i]).max().unwrap() as f32 + 1.0).collect::<Vec<_>>();
        let at = [0, 1, 2].map(|i| (lo[i] + hi[i]) / 2.0);
        let e = (0..3).map(|i| hi[i] - lo[i]).fold(1.0, f32::max);
        let eye = [at[0] - 0.9 * e, at[1] + 0.7 * e, at[2] - 1.2 * e];
        let v = view(eye, at);
        let r = image(&reference(&v, &reference_shade), name).expect("the reference runs on the CPU");
        for gpu in [false, true] {
            let mut t = text.replace(&original, &v);
            if gpu {
                let on = |l: &str| if l.starts_with("node ") { format!("{l} in gpu") } else { l.to_string() };
                t = format!("kernel gpu = gpu\n{}", t.lines().map(on).collect::<Vec<_>>().join("\n"));
            }
            let Some(img) = image(&t, name) else {
                eprintln!("{name}: no device, skipped");
                continue;
            };
            let off = image(&t.replace("\noutput image = shade.colour", "\noutput image = shade.colour textures=0"), name).expect("ran before");
            let n = differ(&img, &r);
            assert!(n * 100 <= 3 * img.len(), "{name} (gpu {gpu}): {n} of {} pixels differ from the reference", img.len());
            assert!(differ(&img, &off) > 0, "{name} (gpu {gpu}): the pictures change nothing");
        }
    }
}
