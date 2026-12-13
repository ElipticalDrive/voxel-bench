//! Folding ([`mr_parts::folding`]) leaves every output word as it was: three graphs on the GPU
//! give the same words folded and not, and what folding removed from their shaders is printed.
//! A post effect at the knob value that makes it give its input (the sharpening's strength 0)
//! behind the spine, whose branch on that value folding decides; the spine lit by shadow rays,
//! every node on the device; the spine with its storage's open function compiled into the
//! device's caller (fused). The planted forms, each folded or left, are the backend's own test
//! (its `fold_planted`).
use mr_core::Options;
use mr_core::compile::StoredOutput;
use mr_parts::folding::{self, Removed};
use mr_testing::{behind_the_output, compiled, frame_stored, graph_text};

const SIZE: [u32; 2] = [64, 40];

/// `text`'s stored outputs of one frame with folding on or off, with what folding removed
/// meanwhile; `None` where the GPU cannot be opened here.
fn frame(text: &str, on: bool) -> Option<(Vec<StoredOutput>, Removed)> {
    folding::set(on);
    let before = folding::tally();
    let g = mr_core::Graph::parse(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    let mut p = compiled(&g, &mr_parts::library(), Options::default())?.unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    let out = frame_stored(&mut p, SIZE).unwrap_or_else(|e| panic!("{e}\n{text}"));
    let after = folding::tally();
    folding::set(true);
    let less = |a: usize, b: usize| a - b;
    let removed = Removed {
        branches: less(after.branches, before.branches),
        loops: less(after.loops, before.loops),
        operations: less(after.operations, before.operations),
        statements: less(after.statements, before.statements),
        expressions: less(after.expressions, before.expressions),
        functions: less(after.functions, before.functions),
        declarations: less(after.declarations, before.declarations),
    };
    Some((out, removed))
}

/// The library's sharpening technique, by what it states.
fn sharpening() -> String {
    let lib = mr_parts::library();
    let stated = |c: &mr_core::Component| {
        c.meta.contains(&("effect", "sharpening")) && c.meta.contains(&("is", "technique"))
    };
    let found = lib.components().iter().map(|(n, _)| *n).find(|n| lib.component(n).is_some_and(|c| stated(&c)));
    found.expect("a sharpening technique").to_string()
}

/// `text` with every node on the device (a kernel `gpu` added).
fn on_the_device(text: &str) -> String {
    let lines = text.lines().map(|l| if l.starts_with("node ") { format!("{l} in gpu\n") } else { format!("{l}\n") });
    "kernel gpu = gpu\n".to_string() + &lines.collect::<String>()
}

#[test]
fn three_graphs_give_the_same_words_folded_and_not() {
    let post = behind_the_output(&graph_text("spine-gpu.graph"), &sharpening());
    let off = |l: &str| match l.starts_with("node post = ") {
        true => format!("{l} in gpu strength=0\n"),
        false => format!("{l}\n"),
    };
    let graphs = [
        ("a post effect at its off value", post.lines().map(off).collect::<String>()),
        ("shadow rays on the device", on_the_device(&graph_text("spine-shadow-rays.graph"))),
        ("the fused spine", graph_text("spine-gpu.graph")),
    ];
    for (what, text) in &graphs {
        let Some((made, none)) = frame(text, false) else {
            eprintln!("SKIPPED: no GPU");
            return;
        };
        assert_eq!(none, Removed::NONE, "{what}: nothing folded with folding off");
        let (folded, removed) = frame(text, true).unwrap();
        println!("{what}: {removed:?}");
        assert!(removed.statements > 0 && removed.expressions > 0, "{what}: something folded: {removed:?}");
        assert_eq!(made.len(), folded.len());
        for ((name, a, _), (_, b, _)) in made.iter().zip(&folded) {
            assert!(a == b, "{what}: output {name} differs folded");
        }
    }
}
