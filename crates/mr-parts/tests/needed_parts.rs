//! A part of a value may name the parts of the same value it is computed from
//! (`TypePart::needs`); asking it asks them too, on every edge that holds it. Through a real
//! structure (a camera, a triangle asked by the triangle query, primary rays) whose hits are a
//! structure output asking some of their parts: for each part of the hits needing others (found by
//! the hits' declared parts), asking it alone gives on CPU and GPU the same words as asking it with
//! what it needs, and the query's edge then holds what it needs; a part needing nothing asks
//! nothing else of it.
use mr_core::{Builds, BuiltStructure, Options, Program, TypePart};
use mr_testing::unopened;
use mr_testing::{built, placed};

/// The scene: the eye at the origin looking aslant at one triangle across the plane z = 10, its
/// primary rays' hits (on the GPU in unit `gpu` where `gpu`) the output `hits`.
fn scene(gpu: bool) -> BuiltStructure {
    built(|s| {
        let gpu = gpu.then(|| s.unit(&["gpu"]));
        let view = s.input("camera data").named("view").field("w", 16).field("h", 12);
        view.field("x", 0).field("y", 0).field("z", 0).field("tx", 0).field("ty", 5).field("tz", 10);
        let mut mesh = s.input("triangles").named("mesh");
        let corners = [("a", [-400, -400, 10]), ("b", [400, -400, 10]), ("c", [0, 400, 10])];
        for (n, p) in corners {
            for (a, v) in ["x", "y", "z"].into_iter().zip(p) {
                mesh = mesh.field(&format!("{n}{a}"), v);
            }
        }
        let mesh = mesh.field("material", 2);
        let cam = s.node("pinhole_camera").named("cam");
        let tris = s.node("triangle_query").named("tris");
        let prim = placed(s.node("primary").named("prim"), gpu);
        cam.read("view", view);
        tris.read("triangles", mesh);
        prim.read("camera", cam.out("camera"));
        prim.read("query", tris.out("query"));
        prim.read("view", view);
        s.output(prim.out("hits")).named("hits");
    })
}

/// The parts the output `hits` of the scene's type states.
fn parts() -> &'static [TypePart] {
    let g = scene(false);
    let prim = g.nodes.iter().find(|n| n.id == "prim").unwrap();
    let c = mr_parts::library().component(&prim.component).unwrap();
    let hits = c.outputs.iter().find(|p| p.name == "hits").unwrap();
    hits.parts.as_ref().expect("hits state parts").parts
}

/// The words of `hits` with the parts `asked` asked of it, and the parts each edge between
/// nodes holding any holds (the query's edge into the rays: what they do not give themselves); `None` where the device does not open here.
type Shown = (Vec<u32>, Vec<(String, Vec<&'static str>)>);

fn shown(gpu: bool, asked: &[&str]) -> Option<Shown> {
    let mut g = scene(gpu);
    g.asked = vec![("hits".into(), asked.iter().map(|s| s.to_string()).collect())];
    let options = Options { builds: Builds::Wait, ..Options::default() };
    let p = match Program::compile_with(&g, &mr_parts::library(), options) {
        Ok(p) => p,
        Err(e) if unopened(&e) => return None,
        Err(e) => panic!("{e:?}"),
    };
    let edges = p.edges().iter().filter(|e| !e.parts.is_empty()).map(|e| (e.edge.clone(), e.parts.clone())).collect();
    let mut p = mr_testing::fed(p);
    mr_parts::set_size(&mut p, [16, 12]).unwrap();
    let f = p.frame().unwrap_or_else(|e| panic!("{e}"));
    Some((f.into_iter().find(|o| o.name == "hits").expect("hits").words.to_vec(), edges))
}

/// The parts the edge into `to` holds among `edges`.
fn held<'a>(edges: &'a [(String, Vec<&'static str>)], to: &str) -> &'a [&'static str] {
    edges.iter().find(|(e, _)| e.ends_with(to)).map_or(&[], |(_, p)| p)
}

#[test]
fn a_part_asked_alone_is_computed_from_the_parts_it_needs() {
    let needing: Vec<&TypePart> = parts().iter().filter(|p| !p.needs.is_empty()).collect();
    assert!(!needing.is_empty(), "no part of hits needs another");
    for gpu in [false, true] {
        for p in &needing {
            let Some((alone, edges)) = shown(gpu, &[p.name]) else {
                eprintln!("gpu {gpu}: no device, skipped");
                continue;
            };
            let both: Vec<&str> = [p.name].into_iter().chain(p.needs.iter().copied()).collect();
            let (with, _) = shown(gpu, &both).expect("opened before");
            assert_eq!(alone, with, "gpu {gpu}: `{}` asked alone differs from asked with {:?}", p.name, p.needs);
            for need in p.needs {
                assert!(held(&edges, "prim.query").contains(need), "gpu {gpu}: `{need}` not held: {edges:?}");
            }
        }
    }
}

#[test]
fn a_part_needing_nothing_asks_nothing_else() {
    let lone: Vec<&TypePart> = parts().iter().filter(|p| p.needs.is_empty()).collect();
    assert!(!lone.is_empty(), "every part of hits needs another");
    for p in lone {
        let Some((_, edges)) = shown(false, &[p.name]) else { return };
        assert!(held(&edges, "prim.query").iter().all(|q| *q == p.name), "`{}` alone: {edges:?}", p.name);
    }
}
