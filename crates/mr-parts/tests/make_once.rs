//! A compile asks the library for each component's declaration, and the library makes it once
//! and keeps it while it lists the same function under that name: a first compile makes at
//! most one declaration per component its nodes name, or per component of the library where
//! the graph has input nodes (their stored types are found among all components), a second
//! compile with the same library none, and a library changed or copied makes anew. Counted by
//! [`mr_core::components_made`] (on this thread).
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use mr_core::{Graph, Options, Program, components_made};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");

fn graph(name: &str) -> Graph {
    Graph::parse(&std::fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

/// The makes of compiling `g` with `lib` (`None` where its devices cannot be opened here).
fn makes(g: &Graph, lib: &mr_core::Library) -> Option<usize> {
    let before = components_made();
    match Program::compile_with(g, lib, Options::default()) {
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => None,
        Err(e) => panic!("{e:?}"),
        Ok(_) => Some(components_made() - before),
    }
}

#[test]
fn a_compile_makes_each_named_component_once() {
    let g = graph("spine.graph");
    let named: HashSet<&str> = g.nodes.iter().map(|n| n.component.as_str()).collect();
    let lib = mr_parts::library();
    let first = makes(&g, &lib).unwrap();
    let again = makes(&g, &lib).unwrap();
    println!("spine.graph: {} nodes, {} edges, {} components named; makes {first}, then {again}", g.nodes.len(), g.edges.len(), named.len());
    let bound = if g.inputs.is_empty() { named.len() } else { lib.components.len() };
    assert!(first <= bound, "{first} makes, more than {bound}");
    assert_eq!(again, 0, "a second compile made declarations again");
    // A copy of the library makes anew.
    assert_eq!(makes(&g, &lib.clone()), Some(first));
}

/// A component wrapped by a closure capturing its own state (as a test plants one) is made from
/// the function the library lists now: replacing it makes it anew, and another library's
/// wrapping is never handed out.
#[test]
fn a_replaced_component_is_made_anew() {
    let g = graph("spine.graph");
    let name = g.nodes[0].component.clone();
    let wrapped = |lib: &mr_core::Library, calls: Arc<AtomicUsize>| {
        let mut lib = lib.clone();
        let at = lib.components.iter().position(|(n, _)| *n == name).unwrap();
        let make = lib.components[at].1.clone();
        lib.components[at].1 = mr_core::component_maker(move || {
            calls.fetch_add(1, Ordering::Relaxed);
            make()
        });
        lib
    };
    let base = mr_parts::library();
    let (a, b) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let mut lib = wrapped(&base, a.clone());
    let other = wrapped(&base, b.clone());
    for _ in 0..3 {
        makes(&g, &lib).unwrap();
    }
    assert_eq!((a.load(Ordering::Relaxed), b.load(Ordering::Relaxed)), (1, 0));
    makes(&g, &other).unwrap();
    assert_eq!((a.load(Ordering::Relaxed), b.load(Ordering::Relaxed)), (1, 1));
    // The library changed in place: the new function is asked, the old one no more.
    let c = Arc::new(AtomicUsize::new(0));
    let at = lib.components.iter().position(|(n, _)| *n == name).unwrap();
    lib.components[at].1 = wrapped(&base, c.clone()).components[at].1.clone();
    makes(&g, &lib).unwrap();
    makes(&g, &lib).unwrap();
    assert_eq!((a.load(Ordering::Relaxed), c.load(Ordering::Relaxed)), (1, 1));
}
