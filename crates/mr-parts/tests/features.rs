//! Features at no cost when unused, requested by the view. With the library: the spine lit and
//! unlit (its view requesting lighting or not) differ, each equal to the reference renderer given
//! the same view, on the CPU and the GPU; unlit, no built source holds the lit code or the
//! lights, no edge or input node binds them, and the output says lighting left out;
//! `multirenderer show` lists each output's supported and left-out features.
use mr_testing::{graph_text, recorded};
use std::process::Command;
use std::sync::Arc;

use mr_core::{Builds, Graph, Library, Options, Program};
use mr_parts::pipeline::Checked;

const SIZE: [u32; 2] = [64, 40];

/// What a library's back ends record: one per library, so tests run side by side.
#[derive(Default)]
struct Seen {
    /// The sources its back ends built since the last [`Seen::recorded`].
    sources: recorded::Sources,
}

impl Seen {
    fn recorded(&self) -> Vec<String> {
        std::mem::take(&mut *self.sources.lock().unwrap())
    }
}

fn library(seen: &Arc<Seen>) -> Library {
    recorded::recording(mr_parts::library(), &seen.sources, |_| true)
}

fn parse(text: &str) -> Graph {
    Graph::parse(text).unwrap_or_else(|e| panic!("{e}"))
}

fn compiled(g: &Graph, lib: &Library) -> Result<Program, String> {
    Program::compile_with(g, lib, Options { builds: Builds::Wait, ..Options::default() })
        .map_err(|e| e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))
}

/// [`compiled`], or why it cannot be reached here (`Err(None)`, said): a device that cannot be
/// opened or lacks a capability the code declares.
fn reached(g: &Graph, lib: &Library, said: &str) -> Result<Program, Option<String>> {
    match Program::compile_with(g, lib, Options { builds: Builds::Wait, ..Options::default() }) {
        Ok(p) => Ok(p),
        Err(e) if mr_core::compile::unreachable(&e) => {
            eprintln!("SKIPPED {said}: {e:?}");
            Err(None)
        }
        Err(e) => Err(Some(e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))),
    }
}

// ---- Lighting, with the library: sources recorded by wrapping every API's back end.

/// `name` with lighting requested by its view as `lighting` says (`None`: as the file states).
fn spine(name: &str, lighting: Option<f64>) -> Graph {
    let mut g = parse(&graph_text(name));
    if let Some(v) = lighting {
        let view = g.inputs.iter_mut().find(|i| i.name == "view").expect("a view");
        view.fields.retain(|(f, _)| f != "lighting");
        view.fields.push(("lighting".into(), v));
    }
    g
}

/// An image's words, the sources built for it, its program.
type Rendered = (Vec<u32>, Vec<String>, Program);

/// `name` with lighting set (or not), checked against the reference renderer for two frames:
/// the image's words and the sources built; `None` where a device does not open here.
fn rendered(name: &str, lighting: Option<f64>) -> Option<Rendered> {
    let g = spine(name, lighting);
    let seen = Arc::<Seen>::default();
    let program = match reached(&g, &library(&seen), name) {
        Ok(p) => p,
        Err(None) => return None,
        Err(Some(e)) => panic!("{name}: {e}"),
    };
    let sources = seen.recorded();
    let reference = parse(&graph_text("reference.graph"));
    let mut c = Checked::new(mr_testing::fed(program), &g, Some(&reference));
    assert!(c.not_checked.is_none(), "{name}: {:?}", c.not_checked);
    c.set_size(SIZE).unwrap();
    let mut words = vec![];
    for _ in 0..2 {
        words = c.frame().unwrap().remove(0).words.to_vec();
    }
    let check = c.check().unwrap();
    assert!(check.compared.iter().all(|o| o.equal == o.total && o.total > 0), "{name} lighting {lighting:?}: {}", check.said());
    Some((words, sources, c.pipeline.program))
}

#[test]
fn the_spine_lit_and_unlit_each_equal_their_reference_on_cpu_and_gpu() {
    let (lit, lit_src, lit_p) = rendered("spine.graph", None).unwrap();
    let (unlit, unlit_src, unlit_p) = rendered("spine.graph", Some(0.0)).unwrap();
    assert_ne!(lit, unlit, "lit and unlit give the same image");
    assert_eq!(rendered("spine.graph", Some(1.0)).unwrap().0, lit);
    // Unlit: nothing binds the lights, no built source holds the lit code.
    assert!(lit_p.inputs().iter().any(|(n, _)| n == "lighting"));
    assert!(lit_p.edges().iter().any(|e| e.edge.contains(".lights")));
    assert!(unlit_p.inputs().iter().all(|(n, _)| n != "lighting"), "{:?}", unlit_p.inputs());
    assert!(unlit_p.edges().iter().all(|e| !e.edge.contains(".lights")));
    assert_eq!((lit_p.features()[0].left_out.clone(), unlit_p.features()[0].left_out.clone()), (vec![], vec!["lighting"]));
    assert!(lit_src.iter().any(|s| s.contains("::lighting::on::")), "the lit code built: {lit_src:?}");
    // Beside the module of the code made without lighting, nothing names the lights.
    let unlit_only = |s: &String| !s.contains("::lighting::on::") && !s.replace("::lighting::off::", "").contains("ights");
    assert!(!unlit_src.is_empty() && unlit_src.iter().all(unlit_only), "{unlit_src:?}");
    let Some((gpu_lit, gpu_lit_src, _)) = rendered("spine-gpu.graph", None) else { return };
    let (gpu_unlit, gpu_unlit_src, _) = rendered("spine-gpu.graph", Some(0.0)).unwrap();
    assert_eq!((gpu_lit, gpu_unlit), (lit, unlit), "GPU = CPU");
    assert!(gpu_lit_src.iter().any(|s| s.contains("ights")), "the lights in the lit shader");
    assert!(!gpu_unlit_src.is_empty() && gpu_unlit_src.iter().all(|s| !s.contains("ights")), "{gpu_unlit_src:?}");
}

/// `multirenderer show` lists each output's supported and left-out features; built in the
/// target directory the boundary tests build it in.
#[test]
fn show_lists_each_outputs_features() {
    let target = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/boundary/build"));
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let built = Command::new(std::env::var("CARGO").unwrap_or("cargo".into()))
        .args(["build", "-q", "--bin", "multirenderer", "--profile", "verify", "--target-dir"])
        .arg(&target)
        .current_dir(root)
        .status()
        .unwrap();
    assert!(built.success());
    let dir = std::env::temp_dir().join(format!("mr-features-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("two.graph");
    let text = graph_text("spine.graph");
    let show = |text: String| {
        std::fs::write(&path, text).unwrap();
        let out = Command::new(target.join("verify/multirenderer")).arg("show").arg(&path).arg(format!("--world={}", mr_testing::tests_world())).env_remove("LD_LIBRARY_PATH").output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success(), "{said}{}", String::from_utf8_lossy(&out.stderr));
        said
    };
    let said = show(format!("{text}output hits = prim.hits\n"));
    assert!(said.contains("# output node image features: supported lighting; left out none; not supported textures\n"), "{said}");
    assert!(said.contains("# output node hits features: supported none; left out none; not supported lighting, textures\n"), "{said}");
    // The view not requesting lighting: left out.
    let said = show(text.replacen(" lighting=1", " lighting=0", 1));
    assert!(said.contains("# output node image features: supported lighting; left out lighting; not supported textures\n"), "{said}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// An isolated renderer (a thread) of the spine lit and of it unlit, side by side, each checked
/// beside it: the reference given each graph's view, both equal to it; unlit, the lights
/// it is given are passed over.
#[test]
fn isolated_renderers_lit_and_unlit_are_checked_beside() {
    let graphs = [spine("spine.graph", None), spine("spine.graph", Some(0.0))];
    let renderers: Vec<mr_core::Renderer> = graphs
        .iter()
        .map(|g| {
            let g = g.clone();
            mr_core::Renderer::start("spine", move || compiled(&g, &mr_parts::library()))
        })
        .collect();
    let reference = parse(&graph_text("reference.graph"));
    let given = |g: &Graph| {
        let inputs: Vec<(String, String)> = g.inputs.iter().map(|i| (i.name.clone(), i.ty.clone())).collect();
        let mut v = mr_parts::sized(g, SIZE).unwrap();
        v.extend(mr_testing::feeder(&inputs).values());
        v
    };
    let asked: Vec<(&dyn mr_core::Isolated, &Graph, Vec<mr_core::InputValue>)> =
        renderers.iter().zip(&graphs).map(|(r, g)| (r as &dyn mr_core::Isolated, g, given(g))).collect();
    let shown = mr_parts::pipeline::side_by_side(&asked, Some(&reference));
    let mut images = vec![];
    for (s, lit) in shown.iter().zip(["lit", "unlit"]) {
        let check = s.check.as_ref().expect("on").as_ref().unwrap_or_else(|e| panic!("{lit}: {e}"));
        assert!(check.frames == 1 && check.compared.iter().all(|o| o.equal == o.total && o.total > 0), "{lit}: {}", check.said());
        images.push(s.outputs.as_ref().unwrap()[0].words.clone());
    }
    assert_ne!(images[0], images[1]);
}
