//! A renderer's source built through its host and run in a worker process (`mr_parts::host`):
//! the structure the worker reports is the one the same source builds in this process, each
//! place the same; a source that does not compile is a diagnostic on its line. The hosts are
//! built once and kept (under `target/hosts/`): a run after the first builds nothing.
use std::path::{Path, PathBuf};

use mr_core::{
    Graph,
    source::Places,
    structure::{Build, Structure},
};

#[path = "sources/small.rs"]
mod small;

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
