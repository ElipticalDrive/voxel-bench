//! Edges from the previous frame (`late`). Any one edge of a graph, marked late, makes the graph
//! show each frame what it showed the frame before where the edge's source depends on the world
//! input (fed changed cells every frame, nothing else changing), and the same frame where it
//! does not (an input node's edge, whose value is the same every frame): on the CPU, the GPU and
//! across them, fused or not, CPU and GPU forms of a graph alike. An edge carrying open
//! functions carries them over its node's state as the frame before ended (a volume, a walk:
//! the world's edits seen a frame late). The first frame takes the empty value of the type (no
//! items, a grid of empty elements; open functions: every ray misses, so one colour), a grid
//! also the first after its grid changes size (the frame's size set anew). A camera states no
//! empty value, so it is refused as a type mismatch. A cycle is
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

/// Whether node `to` depends on node `from` in `g` (through edges, any timing).
fn depends(g: &Graph, from: &str, to: &str) -> bool {
    let (mut seen, mut todo) = (vec![from.to_string()], vec![from.to_string()]);
    while let Some(n) = todo.pop() {
        for e in g.edges.iter().filter(|e| e.from.node == n) {
            if !seen.contains(&e.to.node) {
                seen.push(e.to.node.clone());
                todo.push(e.to.node.clone());
            }
        }
    }
    seen.iter().any(|n| n == to)
}

#[test]
fn a_late_edge_carries_the_previous_frame() {
    // Per (graph family, edge, fuse), the frames of its first graph: the others equal them.
    let mut families: std::collections::HashMap<(String, String, bool), Vec<Image>> = Default::default();
    for name in NAMES {
        let g = graph(name);
        let family = name.split('-').next().unwrap().trim_end_matches(".graph").to_string();
        for fuse in [true, false] {
            let Some(plain) = compile(&g, fuse) else {
                eprintln!("SKIPPED: {name}");
                break;
            };
            let mut plain = plain.unwrap();
            // The edges carrying open functions: called or compiled into their callers.
            let opens: Vec<String> = plain
                .edges()
                .iter()
                .filter(|e| matches!(e.how, EdgeHow::Called | EdgeHow::CompiledIn))
                .map(|e| e.edge.clone())
                .collect();
            let plain = frames(&mut plain, SCREEN, FRAMES);
            let (mut carried, mut opened) = (0, 0);
            for k in 0..g.edges.len() {
                let mut late = g.clone();
                late.edges[k].late = true;
                late.edges[k].fuse = None;
                let edge = format!("{} -> {}", g.edges[k].from, g.edges[k].to);
                let mut p = match compile(&late, fuse).unwrap() {
                    Ok(p) => p,
                    Err(e) => {
                        assert!(
                            e.iter().all(|e| e.reason.starts_with("mismatched types:") && e.reason.contains("states no empty value")),
                            "{name}, {edge} late: {e:?}"
                        );
                        continue;
                    }
                };
                let shown = p.edges().iter().find(|e| e.edge == edge).unwrap();
                assert_eq!(shown.how, EdgeHow::Late, "{name}, {edge}");
                carried += 1;
                let got = frames(&mut p, SCREEN, FRAMES);
                // A value not depending on the world is the same every frame: carried a frame
                // late it changes nothing after the first.
                let same = !depends(&g, "world", &g.edges[k].from.node);
                if opens.contains(&edge) {
                    opened += 1;
                    let one = got[0].rgb.iter().all(|&c| c == got[0].rgb[0]);
                    assert!(one, "{name} (fuse {fuse}), {edge} late: the first frame is not one colour (the empty value)");
                }
                match families.get(&(family.clone(), edge.clone(), fuse)) {
                    Some(first) => {
                        for i in 0..FRAMES {
                            let (a, b) = (&got[i], &first[i]);
                            let equal = if a.rgb.is_empty() && b.rgb.is_empty() { 1.0 } else { a.matching(b) };
                            assert!(equal == 1.0, "{name} (fuse {fuse}), {edge} late, frame {i}: {:.4} % as its family's first graph", 100.0 * equal);
                        }
                    }
                    None => {
                        families.insert((family.clone(), edge.clone(), fuse), got.clone());
                    }
                }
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
            assert!(opens.len() < 2 || opened > 0, "{name}: no edge carrying open functions could be late");
            println!("{name} (fuse {fuse}): {carried} of {} edges late ({opened} of them open), each frame the frame before's", g.edges.len());
        }
    }
}

#[test]
fn late_edges_from_one_output_each_carry_its_value() {
    for name in NAMES {
        let g = graph(name);
        let Some(plain) = compile(&g, true) else {
            eprintln!("SKIPPED: {name}");
            continue;
        };
        let plain = frames(&mut plain.unwrap(), SCREEN, FRAMES);
        // Every output read by several edges: all of them late at once.
        let mut shared = 0;
        let mut sources: Vec<String> = g.edges.iter().map(|e| e.from.to_string()).collect();
        sources.dedup();
        sources.sort();
        sources.dedup();
        for from in sources {
            let all: Vec<usize> = (0..g.edges.len()).filter(|&k| g.edges[k].from.to_string() == from).collect();
            if all.len() < 2 {
                continue;
            }
            let e = &g.edges[all[0]];
            let mut late = g.clone();
            for &k in &all {
                late.edges[k].late = true;
                late.edges[k].fuse = None;
            }
            let mut p = compile(&late, true).unwrap().unwrap_or_else(|e| panic!("{name}, {from} late: {e:?}"));
            let got = frames(&mut p, SCREEN, FRAMES);
            let same = !depends(&g, "world", &e.from.node);
            for i in 1..FRAMES {
                let equal = got[i].matching(&plain[if same { i } else { i - 1 }]);
                assert!(equal == 1.0, "{name}, every edge from {from} late, frame {i}: {:.4} %", 100.0 * equal);
            }
            shared += 1;
        }
        assert!(shared > 0, "{name}: no output read by several edges");
        println!("{name}: {shared} outputs read by several late edges, each edge its value");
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
