//! The user sees a type by its category's name, never by its Rust type's: no graph file, no
//! label the editor gives a component of the library and no refusal names a type with `<`,
//! `::` or `Arc`.
use mr_core::{Graph, Program, input, meta};
use mr_editor::describe::Described;

/// The marks of a Rust type's name.
const RUST: [&str; 3] = ["<", "::", "Arc"];

/// Each of `texts` (where, text) holding a mark of a Rust type's name.
fn rust_named(texts: &[(String, String)]) -> Vec<String> {
    let named = texts.iter().filter(|(_, t)| RUST.iter().any(|r| t.contains(r)));
    named.map(|(at, t)| format!("{at}: {t}")).collect()
}

/// The graph files, by name.
fn graphs() -> Vec<(String, String)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
    let mut all: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    all.retain(|p| p.extension().is_some_and(|e| e == "graph"));
    all.sort();
    all.iter().map(|p| (p.display().to_string(), std::fs::read_to_string(p).unwrap())).collect()
}

#[test]
fn no_graph_file_names_a_rust_type() {
    let all = graphs();
    assert!(!all.is_empty());
    for (at, text) in &all {
        Graph::parse(text).unwrap_or_else(|e| panic!("{at}: {e}"));
    }
    let found = rust_named(&all);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn no_label_of_a_library_component_names_a_rust_type() {
    let lib = mr_parts::library();
    let described = Described::new(&lib);
    let mut texts = vec![];
    for (name, about) in described.components() {
        for p in about.inputs.iter().chain(&about.outputs) {
            texts.push((format!("{name}.{}", p.name), p.ty.clone().unwrap_or_default()));
            texts.extend(p.notes.iter().map(|n| (format!("{name}.{} note", p.name), n.clone())));
        }
        texts.extend(about.refused.iter().map(|r| (format!("{name} refused"), r.clone())));
    }
    for t in &described.node_types {
        texts.extend(t.takes.iter().chain(&t.gives).map(|e| (format!("node type {}", t.name), e.clone())));
    }
    texts.extend(described.edge_types.iter().map(|e| ("edge type".to_string(), e.name.clone())));
    texts.extend(described.stored_types().into_iter().map(|(n, _)| ("stored type".to_string(), n.to_string())));
    assert!(!texts.is_empty());
    let found = rust_named(&texts);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The library's refusals, the refusal of a type it has not and of a field a type has not, and
/// per graph file the refusals of the graph with its first and last edges' sources swapped
/// (mismatched types, each named).
#[test]
fn no_refusal_names_a_rust_type() {
    let lib = mr_parts::library();
    let mut texts: Vec<(String, String)> = meta::refused(&lib).into_iter().map(|r| ("library".to_string(), r)).collect();
    let none = input::stored_type(&lib, "no such type").expect_err("refused");
    texts.push(("stored type".into(), none));
    for (name, port) in input::stored_types(&lib) {
        if let Err(e) = input::with_fields(&port, None, &[("no_such_field".into(), 1.0)]) {
            texts.push((format!("field of {name}"), e));
        }
    }
    let mut swapped = 0;
    for (at, text) in graphs() {
        let mut g = Graph::parse(&text).unwrap();
        let n = g.edges.len();
        if n < 2 || g.edges[0].from == g.edges[n - 1].from {
            continue;
        }
        let first = g.edges[0].from.clone();
        g.edges[0].from = std::mem::replace(&mut g.edges[n - 1].from, first);
        if let Err(refused) = Program::compile(&g, &lib) {
            swapped += 1;
            texts.extend(refused.into_iter().map(|r| (format!("{at} swapped at {}", r.at), r.reason)));
        }
    }
    assert!(swapped > 0 && texts.iter().any(|t| t.1.contains("mismatched types")), "no type refused");
    let found = rust_named(&texts);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The image a shipped graph gives is shown as a field of colours: the spine's output `image`
/// is read off the port of the node writing it.
#[test]
fn the_image_of_a_shipped_graph_reads_field_of_colours() {
    let lib = mr_parts::library();
    let spine = graphs().into_iter().find(|(at, _)| at.ends_with("/spine.graph"));
    let (_, text) = spine.expect("spine");
    let g = Graph::parse(&text).unwrap();
    let (_, end) = g.outputs.iter().find(|(name, _)| name == "image").expect("an output image");
    let node = g.nodes.iter().find(|n| n.id == end.node).expect("its writer");
    let c = lib.component(&node.component).expect("a component of the library");
    let port = c.outputs.iter().find(|p| p.name == end.port).expect("its port");
    assert_eq!(port.category_name(), "field of colours");
}
