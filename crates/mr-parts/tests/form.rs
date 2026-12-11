//! The form of the colour a graph gives out: the shading clips it at 2^headroom, the knob
//! needing recompilation `headroom` of its view, and keeps what lies below zero. A shipped graph
//! at headroom 0 gives nothing above 1.0, at headroom 2 nothing above 4.0 and the same wherever
//! its light lies below 1; a change of the headroom leaves stale exactly the nodes asking it.
use mr_core::{Graph, Options, Program};

const SIZE: [u32; 2] = [64, 40];

/// The shipped graph `name` with its view's headroom set to `headroom`.
fn at(name: &str, headroom: u32) -> Graph {
    let text = mr_testing::graph_text(&format!("{name}.graph"));
    let text: String = text
        .lines()
        .map(|l| match l.starts_with("input view : camera data") {
            true => format!("{l} headroom={headroom}\n"),
            false => format!("{l}\n"),
        })
        .collect();
    Graph::parse(&text).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The program of `name` at `headroom`, or none where its devices are lacking.
fn program(name: &str, headroom: u32) -> Option<Program> {
    match mr_testing::compiled(&at(name, headroom), &mr_parts::library(), Options::default())? {
        Ok(p) => Some(p),
        Err(e) => panic!("{name}: {e:?}"),
    }
}

/// The channels of the output `image` of one frame of `p`.
fn channels(mut p: Program) -> Vec<f32> {
    let out = mr_testing::outputs_at(&mut p, SIZE).unwrap_or_else(|e| panic!("{e:?}"));
    let image = out.iter().find(|o| o.name == "image").expect("an output image");
    image.words.iter().map(|&w| f32::from_bits(w)).collect()
}

/// `name` at headroom 0 and 2: nothing above the top of each; equal below 1; returns the
/// largest channel at headroom 2.
fn clipped_at_the_headroom(name: &str) -> Option<f32> {
    let (none, two) = (channels(program(name, 0)?), channels(program(name, 2)?));
    assert_eq!(none.len(), two.len());
    let top = |v: &[f32]| v.iter().copied().fold(f32::MIN, f32::max);
    assert!(top(&none) <= 1.0, "{name}: {} above 1 at headroom 0", top(&none));
    assert!(top(&two) <= 4.0, "{name}: {} above 4 at headroom 2", top(&two));
    for (k, (&a, &b)) in none.iter().zip(&two).enumerate() {
        if b < 1.0 {
            assert_eq!(a.to_bits(), b.to_bits(), "{name}: channel {k} below 1 differs");
        } else {
            assert_eq!(a, 1.0, "{name}: channel {k} of {b} at headroom 2 is not 1 at headroom 0");
        }
    }
    Some(top(&two))
}

#[test]
fn a_shipped_graph_gives_its_colour_clipped_at_its_headroom() {
    let top = clipped_at_the_headroom("spine").expect("the CPU");
    eprintln!("spine: largest channel at headroom 2: {top}");
    if let Some(top) = clipped_at_the_headroom("spine-gpu") {
        eprintln!("spine-gpu: largest channel at headroom 2: {top}");
    }
}

#[test]
fn a_change_of_headroom_leaves_stale_exactly_the_nodes_asking_it() {
    let p = program("spine", 0).expect("the CPU");
    assert_eq!(p.incomplete("headroom", 2.0), ["shade"]);
    assert!(p.incomplete("headroom", 0.0).is_empty());
    assert!(p.incomplete("precision", 12.0).is_empty(), "nothing asks the precision");
}
