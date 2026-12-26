//! A compile asks the library for each component's declaration, and the library makes it once
//! and keeps it while it lists the same function under that name: a first compile makes at
//! most one declaration per component its nodes name, or per component of the library where
//! the structure has input nodes (their stored types are found among all components), a second
//! compile with the same library none, nor one with a copy of it (a program compiled anew from a
//! running one compiles with a copy), and a function replaced is made anew. Counted by
//! [`mr_core::Library::components_made`].
use mr_testing::structure;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use mr_core::{BuiltStructure, Options};


/// The makes of compiling `g` with `lib` (`None` where its devices cannot be opened here).
fn makes(g: &BuiltStructure, lib: &mr_core::Library) -> Option<usize> {
    let before = lib.components_made();
    mr_testing::made(g, lib, Options::default()).map(|_| lib.components_made() - before)
}

#[test]
fn a_compile_makes_each_named_component_once() {
    let g = structure("spine");
    let named: HashSet<&str> = g.nodes.iter().map(|n| n.component.as_str()).collect();
    let lib = mr_parts::library();
    let first = makes(&g, &lib).unwrap();
    let again = makes(&g, &lib).unwrap();
    println!("spine: {} nodes, {} edges, {} components named; makes {first}, then {again}", g.nodes.len(), g.edges.len(), named.len());
    let bound = if g.inputs.is_empty() { named.len() } else { lib.components().len() };
    assert!(first <= bound, "{first} makes, more than {bound}");
    assert_eq!(again, 0, "a second compile made declarations again");
    // A copy of the library holds what it made.
    assert_eq!(makes(&g, &lib.clone()), Some(0), "a compile with a copy made declarations again");
}

/// A program compiled anew from the running one (an edge observed, then no longer) asks no
/// function of the library for a declaration again, also where its structure has input nodes,
/// whose stored types are found among all components: as many edits or observations make as
/// many declarations as none.
#[test]
fn a_program_compiled_anew_makes_no_declaration_again() {
    let g = structure("spine");
    assert!(!g.inputs.is_empty(), "spine has input nodes");
    let calls = Arc::new(AtomicUsize::new(0));
    let mut lib = mr_parts::library();
    for (_, make) in lib.components_mut() {
        let (was, calls) = (make.clone(), calls.clone());
        *make = mr_core::component_maker(move || {
            calls.fetch_add(1, Ordering::Relaxed);
            was()
        });
    }
    let Some(mut program) = mr_testing::made(&g, &lib, Options::default()) else { return };
    let first = calls.load(Ordering::Relaxed);
    assert_eq!(first, lib.components().len(), "every component made once");
    for round in 0..3 {
        program.observe(0, Some("seen")).unwrap();
        program.observe(0, None).unwrap();
        let again = calls.load(Ordering::Relaxed) - first;
        assert_eq!(again, 0, "declarations made again by round {round} of observing an edge");
    }
}

/// A component wrapped by a closure capturing its own state (as a test plants one) is made from
/// the function the library lists now: replacing it makes it anew, and another library's
/// wrapping is never handed out.
#[test]
fn a_replaced_component_is_made_anew() {
    let g = structure("spine");
    let name = g.nodes[0].component.clone();
    let wrapped = |lib: &mr_core::Library, calls: Arc<AtomicUsize>| {
        let mut lib = lib.clone();
        let at = lib.components().iter().position(|(n, _)| *n == name).unwrap();
        let make = lib.components()[at].1.clone();
        lib.components_mut()[at].1 = mr_core::component_maker(move || {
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
    let at = lib.components().iter().position(|(n, _)| *n == name).unwrap();
    lib.components_mut()[at].1 = wrapped(&base, c.clone()).components()[at].1.clone();
    makes(&g, &lib).unwrap();
    makes(&g, &lib).unwrap();
    assert_eq!((a.load(Ordering::Relaxed), c.load(Ordering::Relaxed)), (1, 1));
}
