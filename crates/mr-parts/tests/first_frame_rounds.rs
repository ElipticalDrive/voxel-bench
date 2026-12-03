//! The first frame of rounds kept on a device against a steady one: discover-gpu.graph, a
//! program made anew per seed tile size, its first and third frames counted by `Program::rounds`,
//! `Program::units` and `Program::waits`. A steady frame runs one unit per round, one for the
//! discoverer's sight of the volume (once a frame, before the rounds) and one for the shading
//! (the store, reading what it read before, is not run). The first frame runs the store's
//! unit, and again (its state grows) and each round's unit again where the round emits more
//! than the room it was given (64 items for a round never run before): an emission's room per
//! round is known only from the frame before. At 320 by 200 a round emits up to four times the
//! tiles it reads: seed size 1, 1 round, 5 units (steady 3); 8, 4 rounds, 11 units (steady 6);
//! 64, 7 rounds, 17 units (steady 9).
use mr_testing::unopened;
use std::fs;

use mr_core::{Builds, Graph, Options, Program};

const GRAPH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs/discover-gpu.graph");

/// What one frame counted: rounds, units run (a unit run again counted again), waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Counts {
    rounds: usize,
    units: usize,
    waits: usize,
}

#[test]
fn a_first_frame_of_rounds_runs_each_unit_at_most_once_more() {
    let _keep = mr_core::Keep::new();
    let g = Graph::parse(&fs::read_to_string(GRAPH).unwrap()).unwrap();
    // Built code in place from the first frame: no build swapped in between frames.
    let wait = Options { builds: Builds::Wait, ..Options::default() };
    for size in [1.0, 8.0, 64.0] {
        let made = Program::compile_with(&g, &mr_parts::library(), wait).map(mr_parts::Fed::new);
        let mut p = match made {
            Ok(p) => p,
            Err(e) if unopened(&e) => {
                eprintln!("SKIPPED: {e:?}");
                return;
            }
            Err(e) => panic!("{e:?}"),
        };
        p.set_knob("seed", "size", size).unwrap();
        let mut c = vec![];
        for _ in 0..3 {
            p.frame().unwrap();
            c.push(Counts { rounds: p.rounds(), units: p.units(), waits: p.waits() });
        }
        println!("seed size {size}: first {:?}, steady {:?}", c[0], c[2]);
        let (first, steady) = (c[0], c[2]);
        assert_eq!(c[1], steady, "the second frame is steady already: {c:?}");
        assert_eq!(first.rounds, steady.rounds, "{c:?}");
        // A steady frame: one unit per round, one for the discoverer's sight of the volume and
        // one for the shading; the store, reading what it read before, is not run.
        assert_eq!(steady.units, steady.rounds + 2, "a steady frame runs no unit again: {c:?}");
        // The first: each unit run at most once again (the store's and the rounds').
        assert!(first.units < 2 * (steady.units + 1), "a unit run more than twice: {c:?}");
    }
}
