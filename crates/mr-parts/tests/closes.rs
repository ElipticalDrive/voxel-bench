//! What a program opens closes with it: once the program and the values it gave are dropped, no
//! thread of the process runs that did not before it was compiled, a device driver's own threads
//! among them (one at work when the process runs its exit handlers crashes it). The only test of
//! its binary: it counts the threads of the process.
#![cfg(target_os = "linux")]
use std::{collections::BTreeSet, fs, time::Duration, time::Instant};

use mr_core::{Graph, Program};
use mr_parts::Fed;

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");

/// The threads of this process, by id and name.
fn threads() -> BTreeSet<(String, String)> {
    let of = |e: fs::DirEntry| {
        let name = fs::read_to_string(e.path().join("comm")).unwrap_or_default();
        (e.file_name().to_string_lossy().into_owned(), name.trim().to_string())
    };
    fs::read_dir("/proc/self/task").unwrap().flatten().map(of).collect()
}

#[test]
fn no_thread_is_left_once_a_program_is_dropped() {
    let lib = mr_parts::library();
    for name in ["spine.graph", "spine-all-gpu.graph", "faces-gpu.graph"] {
        let graph = Graph::parse(&fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap();
        let before = threads();
        let mut p = match Program::compile(&graph, &lib).map(Fed::new) {
            Ok(p) => p,
            Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => {
                eprintln!("SKIPPED {name}: {e:?}");
                continue;
            }
            Err(e) => panic!("{name}: {e:?}"),
        };
        let given = (0..2).map(|_| p.frame().unwrap()).collect::<Vec<_>>();
        drop(p);
        drop(given);
        // A thread that was joined may still be listed for a moment.
        let until = Instant::now() + Duration::from_secs(5);
        let mut left: Vec<_> = threads().difference(&before).cloned().collect();
        while !left.is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
            left = threads().difference(&before).cloned().collect();
        }
        assert!(left.is_empty(), "{name}: threads left: {left:?}");
    }
}
