//! The rounds of an iterated edge kept on the device that runs them: discover-gpu.graph runs
//! its discoverer's rounds on the GPU, and its hits (a unique scatter over the screen) are read
//! after the rounds, by the shading on the same GPU. Each round waits once for the device, at
//! its unit's end, reading the count of the tiles it emitted (4 bytes) and nothing else: the
//! hits are joined there (`Backend::join`), never read back nor uploaded again; in a steady
//! frame no byte crosses from the host. Counted by `Program::rounds`, `Program::waits`,
//! `Program::downloaded` and `Program::uploaded` over seed tile sizes giving different numbers
//! of rounds. Before, each round waited twice (its emission's room, kept per slot, outgrown by
//! every round, ran the unit again) and read the whole grid of hits back each time (4096008
//! bytes a round at 320 by 200), joined on the host and uploaded again for the shading: as
//! with joining on the device off (`Options::join_on_device`), whose image is the same.
use std::fs;

use mr_core::{Builds, Graph, Options, Program};

const GRAPH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs/discover-gpu.graph");

/// What a steady frame (the third with the same seed size) counted: rounds, waits, bytes read
/// back, bytes uploaded.
#[derive(Debug, Clone, Copy)]
struct Counts {
    rounds: usize,
    waits: usize,
    downloaded: usize,
    uploaded: usize,
}

#[test]
fn rounds_on_one_device_wait_once_each_and_cross_only_their_count() {
    let g = Graph::parse(&fs::read_to_string(GRAPH).unwrap()).unwrap();
    // Built code in place from the first frame: no build swapped in between frames.
    let wait = Options { builds: Builds::Wait, ..Options::default() };
    let mut p = match Program::compile_with(&g, &mr_parts::library(), wait).map(mr_parts::Fed::new) {
        Ok(p) => p,
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => {
            eprintln!("SKIPPED: {e:?}");
            return;
        }
        Err(e) => panic!("{e:?}"),
    };
    let mut counts = vec![];
    for size in [1.0, 8.0, 64.0] {
        p.set_knob("seed", "size", size).unwrap();
        for _ in 0..3 {
            p.frame().unwrap();
        }
        let c = Counts { rounds: p.rounds(), waits: p.waits(), downloaded: p.downloaded(), uploaded: p.uploaded() };
        println!("seed size {size}: {c:?}");
        counts.push(c);
    }
    assert_eq!(counts[0].rounds, 1, "a seed tile of one pixel: no round after the first");
    for c in &counts {
        assert_eq!(c.uploaded, 0, "a steady frame uploads nothing: {c:?}");
    }
    for w in counts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let more = b.rounds - a.rounds;
        assert!(more > 0, "larger seed tiles, more rounds: {a:?} {b:?}");
        assert_eq!(b.waits - a.waits, more, "one wait per round: {a:?} {b:?}");
        assert_eq!(b.downloaded - a.downloaded, 4 * more, "a round reads back its count only: {a:?} {b:?}");
    }
}

#[test]
fn rounds_joined_on_the_host_read_more_back_and_give_the_same_image() {
    let g = Graph::parse(&fs::read_to_string(GRAPH).unwrap()).unwrap();
    let steady = |join_on_device: bool| {
        let options = Options { builds: Builds::Wait, join_on_device, ..Options::default() };
        let mut p = match Program::compile_with(&g, &mr_parts::library(), options).map(mr_parts::Fed::new) {
            Ok(p) => p,
            Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => return None,
            Err(e) => panic!("{e:?}"),
        };
        p.set_knob("seed", "size", 8.0).unwrap();
        let mut out = vec![];
        for _ in 0..3 {
            out = p.frame().unwrap();
        }
        let c = Counts { rounds: p.rounds(), waits: p.waits(), downloaded: p.downloaded(), uploaded: p.uploaded() };
        Some((mr_parts::images(&out, None), c))
    };
    let (Some((on, a)), Some((off, b))) = (steady(true), steady(false)) else {
        eprintln!("SKIPPED: no device");
        return;
    };
    println!("joined on the device: {a:?}; on the host: {b:?}");
    assert!(!on.is_empty() && on.len() == off.len(), "the images shown");
    for ((name, x), (_, y)) in on.iter().zip(&off) {
        assert_eq!(x.matching(y), 1.0, "{name}: the image joined on the host differs");
    }
    assert_eq!(a.rounds, b.rounds, "as many rounds either way");
    assert!(b.downloaded > a.downloaded, "joined on the host, more is read back: {a:?} {b:?}");
}
