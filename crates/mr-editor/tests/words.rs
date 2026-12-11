//! What the editor says in words: every mark of the table has its meaning, the four words of how
//! an edge came out each theirs, and a port's explanation holds its type's sentence.

use std::time::{Duration, Instant};

use mr_editor::{
    command::Command,
    doc::{OUTCOME, OUTCOME_SAID},
    editor::Editor,
    explain::{self, Explained, Key, MARKS},
};

#[test]
fn no_mark_is_unstated() {
    for m in MARKS.iter() {
        assert!(!m.means.trim().is_empty(), "{}: no meaning", m.mark);
    }
    let outcome = &MARKS[Key::Outcome as usize].means;
    for w in OUTCOME.all() {
        let said = OUTCOME_SAID.of(w).unwrap();
        assert!(said.split_whitespace().count() > 3 && outcome.contains(said), "`{w}`: {outcome}");
    }
}

/// A wire of a running graph, explained, says how it came out (the program's reason) and, under
/// it, what that word means.
#[test]
fn a_compiled_wire_is_explained_with_its_words_meaning() {
    const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let name = "spine.graph";
    let mut e = Editor::default();
    let worlds = mr_testing::worlds_chosen(&mr_testing::graph(name));
    let lines = [format!("open {ROOT}/graphs/{name}"), "check off".into()].into_iter();
    for l in lines.chain(worlds.iter().take(1).map(|(_, w)| format!("world {w}"))) {
        e.push(Command::parse(&l).unwrap());
        assert_eq!(e.settle(), Vec::<String>::new(), "{l}");
    }
    let t = Instant::now();
    while e.shown().unwrap().session.status().is_none() {
        e.graphs.iter_mut().for_each(|o| o.session.shown_at([64, 40]));
        e.frame();
        assert!(t.elapsed() < Duration::from_secs(120), "no program");
        std::thread::sleep(Duration::from_millis(1));
    }
    let g = e.shown().unwrap().doc.graph().clone();
    let mut words = 0;
    for x in &g.edges {
        e.push(Command::parse(&format!("pick edge {} {}", x.from, x.to)).unwrap());
        assert_eq!(e.settle(), Vec::<String>::new());
        let Explained::Said(lines) = explain::of(&e) else { panic!("the legend, not the wire") };
        let compiled = lines.iter().position(|l| l.starts_with("Compiled: "));
        let after = lines.iter().skip_while(|l| !l.starts_with("Compiled: "));
        for l in after.filter(|l| l.starts_with("  `")) {
            let w = OUTCOME.all().into_iter().find(|w| l.starts_with(&format!("  `{w}`: ")));
            let w = w.expect(l);
            assert_eq!(*l, format!("  `{w}`: {}.", OUTCOME_SAID.of(w).unwrap()), "{lines:?}");
            words += 1;
        }
        assert!(compiled.is_some(), "{lines:?}");
    }
    assert!(words > 0, "no wire came out in a word");
}

/// Every port of every component, explained under the pointer, says its type's sentence.
#[test]
fn a_port_is_explained_with_its_types_sentence() {
    let mut e = Editor::default();
    let lib = mr_parts::library();
    let names: Vec<&str> = lib.components().iter().map(|c| c.0).collect();
    assert!(!names.is_empty());
    let adds = names.iter().enumerate().map(|(k, name)| format!("add-node n{k} {name}"));
    for l in ["pause".to_string(), "new".into(), "check off".into()].into_iter().chain(adds) {
        e.push(Command::parse(&l).unwrap());
    }
    assert_eq!(e.settle(), Vec::<String>::new());
    let g = e.shown().unwrap().doc.graph().clone();
    let mut ports = 0;
    for n in &g.nodes {
        let about = e.library.node(&g, n);
        for (list, input) in [(&about.inputs, true), (&about.outputs, false)] {
            for p in list {
                let doc = p.ty_doc.as_ref().unwrap_or_else(|| panic!("{}.{}: its type has no sentence", n.id, p.name));
                let end = mr_core::graph::End { node: n.id.clone(), port: p.name.clone() };
                let said = match explain::at(&e, Some(&explain::Pointed::Port(end, input))) {
                    Explained::Said(l) => l.join("\n"),
                    Explained::Legend => panic!("the legend, not the port"),
                };
                assert!(said.contains(doc.as_str()), "{}.{}: {said}", n.id, p.name);
                ports += 1;
            }
        }
    }
    assert!(ports > 0);
}
