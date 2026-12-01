//! Edges from the previous frame (`late`). Any one edge of a graph carrying a stored value,
//! marked late, makes the graph show each frame what it showed the frame before (the world
//! source changes cells every frame, nothing else changes; an input node's edge, whose value is the
//! same every frame, shows the same frame): on the CPU, the GPU and across
//! them, fused or not. The first frame takes the empty value of the type, a grid also the first
//! after its grid changes size (the frame's size set anew). An edge carrying an open value is refused ("not yet"). A cycle is
//! invalid unless a timing breaks it: the iterated edge of a graph replaced by a plain edge is
//! refused, by a late one runs. Graphs are configured only by knobs on node ids; no component
//! is named.
use std::fs;

use mr_parts::{Fed, image::Image};
use mr_core::{Builds, EdgeHow, Graph, Options, Program};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: [u32; 2] = [80, 50];
const FRAMES: usize = 4;
const NAMES: [&str; 5] = [
    "spine.graph",
    "spine-gpu.graph",
    "spine-all-gpu.graph",
    "faces.graph",
    "faces-gpu.graph",
];

fn graph(name: &str) -> Graph {
    Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

/// `p` fed the test world with 24 edits a frame.
fn edited(mut p: Fed) -> Fed {
    p.feeder.set("world", "edits", 24.0).unwrap();
    p
}

fn options(fuse: bool) -> Options {
    Options {
        fuse,
        builds: Builds::Wait,
        ..Options::default()
    }
}

/// `g` compiled; `None` where its devices cannot be opened here.
fn compile(g: &Graph, fuse: bool) -> Option<Result<Fed, Vec<mr_core::Invalid>>> {
    match Program::compile_with(g, &mr_parts::library(), options(fuse)).map(Fed::new).map(edited) {
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => None,
        made => Some(made),
    }
}

fn frames(p: &mut Fed, screen: [u32; 2], n: usize) -> Vec<Image> {
    (0..n).map(|_| frame(p, screen).unwrap().remove(0).1).collect()
}

#[test]
fn a_late_edge_carries_the_previous_frame() {
    for name in NAMES {
        let g = graph(name);
        for fuse in [true, false] {
            let Some(plain) = compile(&g, fuse) else {
                eprintln!("SKIPPED: {name}");
                break;
            };
            let plain = frames(&mut plain.unwrap(), SCREEN, FRAMES);
            let mut carried = 0;
            for k in 0..g.edges.len() {
                let mut late = g.clone();
                late.edges[k].late = true;
                late.edges[k].fuse = None;
                let edge = format!("{} -> {}", g.edges[k].from, g.edges[k].to);
                let mut p = match compile(&late, fuse).unwrap() {
                    Ok(p) => p,
                    Err(e) => {
                        assert!(
                            e.iter().all(|e| e.reason.contains("not yet: a late edge carrying an open value")),
                            "{name}, {edge} late: {e:?}"
                        );
                        continue;
                    }
                };
                let shown = p.edges().iter().find(|e| e.edge == edge).unwrap();
                assert_eq!(shown.how, EdgeHow::Late, "{name}, {edge}");
                carried += 1;
                let got = frames(&mut p, SCREEN, FRAMES);
                // An input node's value not fed a world, never set here, is the same every
                // frame: carried a frame late it changes nothing after the first.
                let from = &g.edges[k].from.node;
                let same = g.inputs.iter().any(|i| i.name == *from) && !p.feeder.feeds(from);
                for i in 1..FRAMES {
                    let equal = got[i].matching(&plain[if same { i } else { i - 1 }]);
                    assert!(equal == 1.0, "{name} (fuse {fuse}), {edge} late, frame {i}: {:.4} % as the frame before", 100.0 * equal);
                }
                // The frame's size changed: a late grid starts over empty, at the new size.
                let other = [40, 30];
                frames(&mut p, other, 2);
                frames(&mut p, SCREEN, 1);
            }
            assert!(carried > 0, "{name}: no edge could be late");
            println!("{name} (fuse {fuse}): {carried} of {} edges late, each frame the frame before's", g.edges.len());
        }
    }
}

#[test]
fn a_cycle_needs_a_timing() {
    for name in ["discover.graph", "discover-gpu.graph"] {
        let g = graph(name);
        let k = g.edges.iter().position(|e| e.iterated).expect("an iterated edge");
        // The cycle closed by a plain edge, the input's other edge removed.
        let mut plain = g.clone();
        plain.edges[k].iterated = false;
        let to = plain.edges[k].to.clone();
        plain.edges.retain(|e| e.to != to || e.from == g.edges[k].from);
        let Some(refused) = compile(&plain, true) else {
            eprintln!("SKIPPED: {name}");
            continue;
        };
        let refused = refused.err().expect("a cycle with no timing compiled");
        println!("{name}, plain: {refused:?}");
        assert!(refused.iter().any(|e| e.reason.contains("cycle")), "{refused:?}");
        let mut late = plain.clone();
        let k = late.edges.iter().position(|e| e.to == to).unwrap();
        late.edges[k].late = true;
        let mut p = compile(&late, true).unwrap().unwrap_or_else(|e| panic!("{name}, late: {e:?}"));
        frames(&mut p, SCREEN, FRAMES);
        println!("{name}, late: runs");
    }
}

/// One frame of `p` at the frame size `s` (its size inputs set first): the outputs an observer
/// shows, as images.
#[allow(dead_code)]
fn frame(p: &mut Fed, s: [u32; 2]) -> Result<Vec<(String, Image)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why.
    let _ = mr_parts::set_size(p, s);
    p.frame().map(|o| mr_parts::images(&o, Some(s)))
}

/// One frame of `p` at the frame size `s` (its size inputs set first): every output's words.
#[allow(dead_code)]
fn frame_stored(p: &mut Fed, s: [u32; 2]) -> Result<Vec<(String, Vec<u32>, mr_core::Stored)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why.
    let _ = mr_parts::set_size(p, s);
    p.frame_stored()
}
