//! A renderer's source built through its host and run in a worker process (`mr_parts::host`):
//! the structure the worker reports is the one the same source builds in this process, each
//! place the same; a source that does not compile is a diagnostic on its line. A component a
//! source defines (`sources/own.rs`) runs among the library's, built through its host and in
//! this process alike, giving what its code computes, and meets the library's checks there
//! (the host's check request) and here; a wrong one fails them, and one no reference judges
//! declaring a feature never on. A pipeline holding a source of the program's own
//! (`sources/own_sky.rs`) is checked against its reference, which runs in a worker of the
//! program's host, where that source is. The hosts are built once and
//! kept (under `target/hosts/`): a run after the first builds nothing.
use std::path::{Path, PathBuf};

use mr_core::{
    Component, Graph, Isolated, Options, Program,
    check::Sampling,
    compile::Output,
    source::Places,
    structure::{Build, Settings, Structure},
};
use mr_testing::{outputs_at, sized};

#[path = "sources/small.rs"]
mod small;
#[path = "sources/own_sky.rs"]
mod own_sky;

use own_sky::own;

const SIZE: [u32; 2] = [64, 48];

fn source(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sources").join(name)
}

/// Where each object of `g` was made, and each call that changed it: line and column, and
/// whether in the file `file`.
fn places(g: &Graph, file: &str) -> Vec<(bool, u32, u32)> {
    let mut all: Vec<&Places> = g.topology.units.iter().map(|u| &u.places).collect();
    all.extend(g.inputs.iter().map(|i| &i.places).chain(g.nodes.iter().map(|n| &n.places)));
    all.extend(g.groups.iter().map(|x| &x.places).chain(g.edges.iter().map(|e| &e.places)));
    all.push(&g.places);
    let made = all.iter().filter_map(|p| p.made);
    let said = g.outputs.iter().filter_map(|(name, _)| g.places.said(mr_core::source::Call::Output, name));
    made.chain(said).map(|p| (Path::new(p.file).ends_with(file), p.line, p.column)).collect()
}

#[test]
fn a_source_run_by_its_host_reports_the_structure_it_builds_here() {
    let reported = mr_parts::host::structure(&source("small.rs")).unwrap_or_else(|e| panic!("{e}"));
    let s = Structure::default();
    small::Renderer.build(&s);
    let here = s.graph_in(&mr_parts::library()).unwrap();
    assert_eq!(reported, here);
    let (there, here) = (places(&reported, "sources/small.rs"), places(&here, "sources/small.rs"));
    assert_eq!(there, here);
    assert_eq!(here.len(), reported.inputs.len() + reported.nodes.len() + reported.edges.len() + 1);
    assert!(here.iter().all(|p| p.0), "{here:?}");
}

#[test]
fn a_source_that_does_not_compile_is_a_diagnostic_on_its_line() {
    let wrong = source("wrong.rs");
    let said = mr_parts::host::build(&wrong).expect_err("it does not compile");
    let on = |d: &&mr_parts::host::Diagnostic| d.error && d.file.as_deref().is_some_and(|f| f.ends_with("sources/wrong.rs"));
    let d = said.iter().find(on).unwrap_or_else(|| panic!("{said:?}"));
    assert_eq!((d.line, d.column), (12, 26), "{d}");
    assert!(d.message.contains("mismatched types"), "{d}");
}

/// Of nodes placed as Rust values, a wrong input, a value of another type and a wrong output are
/// each refused by the compiler on its line, by name, and nothing else is.
#[test]
fn a_node_type_s_wrong_name_or_type_is_a_diagnostic_on_its_line() {
    let said = mr_parts::host::build(&source("wrong_typed.rs")).unwrap_err();
    let mut errors: Vec<(usize, &str)> = said.iter().filter(|d| d.error && d.line > 0).map(|d| (d.line, d.message.as_str())).collect();
    errors.sort();
    let text = std::fs::read_to_string(source("wrong_typed.rs")).unwrap();
    let line = |what: &str| text.lines().position(|l| l.contains(what)).unwrap() + 1;
    let want = [
        (line("camra"), "no method named `camra` found for struct `QueryHits<'s>` in the current scope"),
        (line("lights"), "an input taking `Lights` is given `View`"),
        (line("prim.hit)"), "no field `hit` on type `QueryHits<'_>`"),
    ];
    assert_eq!(errors, want, "{said:?}");
}

/// The words of output `name` of `outputs`.
fn words<'a>(outputs: &'a [Output], name: &str) -> &'a [u32] {
    &outputs.iter().find(|o| o.name == name).unwrap_or_else(|| panic!("no output `{name}`")).words
}

/// `posterized` is `image` posterized by the source's own code, and differs from it.
fn posterized_by_its_code(outputs: &[Output]) {
    let (image, posterized) = (words(outputs, "image"), words(outputs, "posterized"));
    let want: Vec<u32> = image.iter().map(|w| own::level(f32::from_bits(*w), own::LEVELS).to_bits()).collect();
    assert_eq!(posterized, want);
    assert_ne!(posterized, image, "nothing posterized");
}

#[test]
fn a_component_of_the_program_runs_among_the_library_s_here_and_through_its_host() {
    let here = mr_parts::assembled(|s| own::Renderer.build(s)).unwrap();
    assert_eq!(here.own, ["own_levels"]);
    let mut program = Program::compile_with(&here.graph, &here.library, Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let outputs = outputs_at(&mut program, SIZE).unwrap();
    posterized_by_its_code(&outputs);

    let host = mr_parts::host::build(&source("own.rs")).unwrap_or_else(|d| panic!("{d:?}"));
    assert!(host.sources.iter().any(|f| f.ends_with("sources/own.rs")), "{:?}", host.sources);
    // None the build makes itself (what its build script writes beside the program), which a
    // build changes: a watch on them would build again what it just built.
    let made = host.program.parent().unwrap();
    assert!(!host.sources.iter().any(|f| f.starts_with(made)), "{:?}", host.sources);
    let worker = mr_parts::host::start(&host, &Options::default());
    let reported = worker.structure().wait().unwrap().unwrap();
    let own: Vec<&str> = reported.own.iter().map(|d| d.name).collect();
    assert_eq!((&reported.graph, own), (&here.graph, vec!["own_levels"]));
    // Declared as it is here: another process holds its ports, knobs and metadata.
    let held = mr_parts::host::library(&reported).component("own_levels").unwrap();
    let mine = own::component();
    let ports = |c: &Component| c.inputs.iter().chain(&c.outputs).map(|p| (p.name, p.ty)).collect::<Vec<_>>();
    assert_eq!((ports(&held), held.knobs, held.meta), (ports(&mine), mine.knobs, mine.meta));
    let shot = worker.shoot_with(vec![], sized(&here.graph, SIZE), true).wait().unwrap();
    let there = shot.outputs.unwrap();
    posterized_by_its_code(&there);
    assert_eq!(words(&there, "posterized"), words(&outputs, "posterized"));
}

/// A host's program given settings builds its structure with them, as a program here does.
#[test]
fn settings_given_a_host_s_worker_set_the_structure_it_serves() {
    let settings = Settings::parse(["shade=sky_shade", "view.w=64"]).unwrap();
    let mut here = mr_parts::assembled(|s| small::Renderer.build(s)).unwrap();
    mr_parts::set(&mut here, &settings).unwrap();
    let host = mr_parts::host::build(&source("small.rs")).unwrap_or_else(|d| panic!("{d:?}"));
    let worker = mr_parts::host::start_with(&host, &Options::default(), &settings);
    let reported = worker.structure().wait().unwrap().unwrap();
    assert_eq!(reported.graph, here.graph);
    assert!(reported.graph.nodes.iter().any(|n| n.id == "shade" && n.component == "sky_shade"));
    let shot = worker.shoot_with(vec![], sized(&here.graph, SIZE), true).wait().unwrap();
    assert!(shot.outputs.is_ok(), "{:?}", shot.outputs.err());
}

#[test]
fn a_component_of_the_program_meets_the_library_s_checks_there_and_here() {
    let lines = |c: &mr_parts::host::Checked| c.lines.join("\n");
    let there = mr_parts::host::check(&source("own.rs")).unwrap_or_else(|d| panic!("{d:?}"));
    assert!(there.failures.is_empty(), "{:?}", there.failures);
    let here = mr_parts::assembled(|s| own::Renderer.build(s)).unwrap();
    let judges = mr_core::check::references_of(&here.library, &own::component());
    let compared = |l: &String| judges.iter().any(|r| l.starts_with(&format!("own_levels vs {r} ")));
    assert!(!judges.is_empty() && there.lines.iter().any(compared), "{}", lines(&there));
    let checked = mr_parts::host::checks(&here, &Sampling::default());
    assert_eq!(checked, there);

    // A wrong one, its declaration the same, fails its check against the reference: it keeps
    // a level more than its knob says.
    let wrong = || Component { new: mr_core::node_maker(|k| own::node(k.get("levels") as u32 + 1)), ..own::component() };
    let s = Structure::default();
    own::Renderer.build(&s);
    s.own_node("own_wrong", wrong);
    let wrong = s.assembled(mr_parts::library()).unwrap();
    let checked = mr_parts::host::checks(&wrong, &Sampling::default());
    assert!(checked.failures.iter().any(|f| f.contains("own_wrong")), "{checked:?}");
    assert!(checked.failures.iter().all(|f| !f.contains("own_levels")), "{checked:?}");
}

/// A component of the program no reference judges (a copy of the library's first such),
/// declaring a feature no input of it reads from a type stating it, fails its checks as never
/// on: its path would never run.
#[test]
fn a_component_of_the_program_no_reference_judges_is_held_to_its_features() {
    const GLOW: mr_core::Feature = mr_core::Feature { name: "glow", doc: "a feature nothing reads", concerns: &[] };
    let lib = mr_parts::library();
    let unjudged = |c: &Component| !c.outputs.is_empty() && !mr_core::check::has_reference(&lib, c);
    let (_, make) = lib.components().iter().find(|(_, m)| unjudged(&m())).expect("a component no reference judges").clone();
    let glowing = move || {
        let c = make();
        let outputs = c.outputs.iter().map(|p| mr_core::Port { only_with: vec![GLOW], ..p.clone() }).collect();
        Component { outputs, ..c }
    };
    let s = Structure::default();
    own::Renderer.build(&s);
    s.own_node("own_glow", glowing);
    let a = s.assembled(mr_parts::library()).unwrap();
    let checked = mr_parts::host::checks(&a, &Sampling::default());
    let said = |f: &String| f.contains("own_glow") && f.contains("`glow`") && f.contains("never on");
    assert!(checked.failures.iter().any(said), "{checked:?}");
}

#[test]
fn a_component_of_the_program_is_defined_once_under_a_name_the_library_lacks() {
    let s = Structure::default();
    s.own_node("own_levels", own::component);
    s.own_node("own_levels", own::component);
    let twice = s.assembled(mr_parts::library()).err().unwrap();
    assert!(twice.contains("defined twice"), "{twice}");
    let s = Structure::default();
    s.own_node(mr_parts::library().components()[0].0, own::component);
    let taken = s.assembled(mr_parts::library()).err().unwrap();
    assert!(taken.contains("one of the library's"), "{taken}");
}

/// A pipeline holding a source of the program's own is checked end to end: its derived
/// reference keeps that source (given, judged by nothing) and swaps every technique, its own
/// among them, for the reference of its type; it runs in a worker of the program's host, handed
/// that graph, as here it cannot (the source's code is there only). The pipeline its host runs
/// is the reference's in every element; one whose own technique keeps a level more, run here,
/// scores below in what that technique gives.
#[test]
fn a_pipeline_with_a_source_of_the_program_s_own_is_checked_where_that_source_is() {
    use mr_parts::pipeline::{Check, Place};
    let host = mr_parts::host::build(&source("own_sky.rs")).unwrap_or_else(|d| panic!("{d:?}"));
    let worker = mr_parts::host::start(&host, &Options::default());
    let reported = worker.structure().wait().unwrap().unwrap();
    let (lib, graph) = (mr_parts::host::library(&reported), reported.graph.clone());
    assert_eq!(mr_parts::assembled(|s| own_sky::Renderer.build(s)).unwrap().graph, graph);
    let reference = mr_parts::pipeline::reference_of(&lib, &graph).unwrap_or_else(|e| panic!("{e}"));
    let component = |id: &str| reference.nodes.iter().find(|n| n.id == id).map(|n| n.component.clone());
    assert_eq!(component("sky").as_deref(), Some("own_sky"));
    assert_ne!(component("levels").as_deref(), Some("own_levels"));
    let inputs = sized(&graph, SIZE);
    let shot = worker.shoot_with(vec![], inputs.clone(), true).wait().unwrap();
    let stated = worker.status().wait().unwrap().stated;
    let program = host.program.clone();
    let there = || {
        let program = program.clone();
        Place::Worker { command: Box::new(move |o| Ok(mr_parts::host::command(&program, o))), source: String::new() }
    };
    let checked = |ours: &[Output]| {
        let mut c = Check::start(&graph, &stated, &reference, &lib, there()).unwrap_or_else(|e| panic!("{e}"));
        c.compare(inputs.clone(), ours).unwrap_or_else(|e| panic!("{e}"));
        assert!(c.failed.is_none(), "{}", c.said());
        c
    };
    let scores = |c: &Check| c.compared.iter().map(|o| (o.output.clone(), o.equal == o.total && o.total > 0)).collect::<Vec<_>>();
    let right = checked(&shot.outputs.unwrap());
    assert_eq!(scores(&right), [("image".into(), true), ("posterized".into(), true)], "{}", right.said());
    assert_eq!(right.given, ["sky"]);
    assert!(right.said().contains("judged by nothing: sky"), "{}", right.said());

    let here = Check::start(&graph, &stated, &reference, &lib, Place::Here).err().unwrap_or_default();
    assert!(here.starts_with("the reference graph is invalid") && here.contains("own_sky"), "{here}");

    let wrong = || Component { new: mr_core::node_maker(|k| own::node(k.get("levels") as u32 + 1)), ..own::component() };
    let s = Structure::default();
    own_sky::built(&s, wrong);
    let wrong = s.assembled(mr_parts::library()).unwrap();
    assert_eq!(wrong.graph, graph);
    let mut program = Program::compile_with(&wrong.graph, &wrong.library, Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    for (name, element, words) in inputs.clone() {
        program.set_input(&name, &element, words).unwrap();
    }
    let wrong = checked(&program.next_values().unwrap());
    assert_eq!(scores(&wrong), [("image".into(), true), ("posterized".into(), false)], "{}", wrong.said());
}
