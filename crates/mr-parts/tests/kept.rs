//! Structures derived from the world are kept while nothing they are made from changes, and
//! patched by what changed: the spine on the CPU (spine.graph), with its walk on the GPU
//! reading the storage kept on the CPU (spine-gpu.graph) and all on the GPU
//! (spine-all-gpu.graph). The world reaches the storage as a list of changes, which the
//! storage applies cell by cell. Counted by `Program::ran` (the functions a frame ran) and
//! `Program::uploaded` (bytes written from the host in a frame): a frame in which no input
//! changed runs neither the inputs nor the storage, uploads nothing, and its image is the one
//! before (the camera, writing its state, runs in every frame, and what reads it); a frame
//! changing a few cells runs the storage's update over those changes and what reads the
//! storage, and uploads no more than the changes or the words they changed; its image is the
//! one a program made anew from the patched world gives. Before, every function of the
//! schedule ran in every frame (`Program::calls`), the storage's update over an empty list of
//! changes included.
use std::{collections::BTreeMap, fs};

use mr_core::{Builds, Graph, InputElement, Options, Program};
use mr_parts::{Feeder, image::Image};

const SCREEN: [u32; 2] = [160, 100];

/// A world as cells and their materials (no entry: empty).
type World = BTreeMap<[i32; 3], u32>;

fn path(graph: &str) -> String {
    format!("{}/../../graphs/{graph}", env!("CARGO_MANIFEST_DIR"))
}

/// A program of a graph, its inputs given their first values but `world`, set per frame.
struct Run {
    p: Program,
    element: InputElement,
}

impl Run {
    /// `None` where a device of the graph cannot be opened.
    fn new(graph: &str) -> Option<Run> {
        let g = Graph::parse(&fs::read_to_string(path(graph)).unwrap()).unwrap();
        // Built code in place from the first frame: no build swapped in between frames.
        let wait = Options { builds: Builds::Wait, ..Options::default() };
        let mut p = match Program::compile_with(&g, &mr_parts::library(), wait) {
            Ok(p) => p,
            Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => {
                eprintln!("SKIPPED {graph}: {e:?}");
                return None;
            }
            Err(e) => panic!("{graph}: {e:?}"),
        };
        let mut element = None;
        for (name, el, w) in Feeder::of(&p).values() {
            if name == "world" {
                element = Some(el);
            } else {
                p.set_input(&name, &el, w).unwrap();
            }
        }
        mr_parts::set_size(&mut p, SCREEN).unwrap();
        Some(Run { p, element: element.expect("a world input") })
    }

    /// One frame with `changes`: its image, the functions it ran, the bytes it uploaded.
    fn frame(&mut self, changes: &World) -> (Image, Vec<String>, usize) {
        let words = changes.iter().flat_map(|(c, &m)| [c[0] as u32, c[1] as u32, c[2] as u32, m]).collect();
        self.p.set_input("world", &self.element, words).unwrap();
        let out = self.p.frame().unwrap();
        let image = mr_parts::images(&out, Some(SCREEN)).into_iter().find(|(n, _)| n == "image").unwrap().1;
        (image, self.p.ran(), self.p.uploaded())
    }
}

/// The first world the graph's world source gives (all of it, as changes).
fn first_world(graph: &str) -> World {
    let g = Graph::parse(&fs::read_to_string(path(graph)).unwrap()).unwrap();
    let inputs = mr_parts::inputs_of(&g);
    let (_, _, w) = Feeder::new(&inputs).values().into_iter().find(|v| v.0 == "world").unwrap();
    w.as_chunks::<4>().0.iter().map(|c| ([c[0] as i32, c[1] as i32, c[2] as i32], c[3])).collect()
}

/// Three solid cells of `world` given another material.
fn few(world: &World) -> World {
    let solid: Vec<[i32; 3]> = world.iter().filter(|(_, m)| **m != 0).map(|(c, _)| *c).collect();
    let other = |c: &[i32; 3]| if world[c] == 1 { 2 } else { 1 };
    [solid[0], solid[solid.len() / 2], solid[solid.len() - 1]].iter().map(|c| (*c, other(c))).collect()
}

/// Whether no input and nothing of the storage ran.
fn kept(ran: &[String]) -> bool {
    !ran.iter().any(|c| c.ends_with(".give") || c.starts_with("store."))
}

#[test]
fn a_structure_is_kept_while_nothing_changes_and_patched_by_what_changed() {
    let _keep = mr_core::Keep::new();
    let mut shown = 0;
    for graph in ["spine.graph", "spine-gpu.graph", "spine-all-gpu.graph"] {
        let mut world = first_world(graph);
        let Some(mut run) = Run::new(graph) else { continue };
        let calls = run.p.calls();
        let (_, first, _) = run.frame(&world);
        eprintln!("{graph}: the first frame ran {first:?}");
        let (before, _, _) = run.frame(&World::new());
        // Steady: the world's changes, the view, colours and lighting as they were.
        let (steady, ran, bytes) = run.frame(&World::new());
        eprintln!("{graph}: steady frame ran {ran:?} of {calls:?}, uploaded {bytes} bytes");
        assert!(kept(&ran), "{graph}: a frame in which nothing changed runs an input or the storage: {ran:?}");
        assert_eq!(bytes, 0, "{graph}: a frame in which nothing changed uploads nothing");
        assert_eq!(steady.matching(&before), 1.0, "{graph}: the steady frame's image changed");

        let patch = few(&world);
        let (image, ran, bytes) = run.frame(&patch);
        world.extend(patch.clone());
        eprintln!("{graph}: a frame of {} changes ran {ran:?}, uploaded {bytes} bytes", patch.len());
        let update = calls.iter().find(|c| c.ends_with(".update")).expect("a storage's update");
        assert!(ran.contains(update), "{graph}: the edit's frame runs {update}: {ran:?}");
        // The changes cross (16 bytes each), or the words they change of the state kept on
        // the CPU (a cell's material, a brick's count where one empties or fills).
        assert!(bytes <= 16 * patch.len(), "{graph}: {bytes} bytes uploaded for {} changes", patch.len());
        let Some(mut fresh) = Run::new(graph) else { return };
        let (expected, _, _) = fresh.frame(&world);
        assert_eq!(image.matching(&expected), 1.0, "{graph}: the patched image differs from a program made anew");

        // The world's changes emptied: the storage's update runs over none.
        let (after, ran, bytes) = run.frame(&World::new());
        eprintln!("{graph}: the changes emptied ran {ran:?}, uploaded {bytes} bytes");
        assert!(!ran.contains(update), "{graph}: {update} runs over no changes: {ran:?}");
        let (again, ran, bytes2) = run.frame(&World::new());
        assert!(kept(&ran) && bytes2 == 0, "{graph}: not steady again after the edit: {ran:?}, {bytes2} bytes");
        assert_eq!(again.matching(&after), 1.0, "{graph}: the image changed with nothing changed");
        assert_eq!(again.matching(&expected), 1.0, "{graph}: the kept image differs from a program made anew");
        shown += 1;
    }
    assert!(shown > 0, "no graph ran");
}
