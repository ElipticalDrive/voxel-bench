//! The unit-test binary of mr-parts holds one copy of the library: no source compiled into the
//! library (its `src/` and parts, unit tests included) names mr-testing. mr-testing links the
//! library as a dylib, so a unit test reaching it would hold a second copy beside the binary's
//! own: every static twice (two devices, two registries), a lock or cache of one not holding for
//! the other. Cargo gives dev-dependencies to every test target alike, so this test keeps it:
//! a part's test needing mr-testing lives in its `linked.rs` (`linked.rs` here gathers them),
//! linked only against the dylib.
use std::{fs, path::Path};

mod naming;
use naming::{PARTS, files, root};

/// What the library's code may not name.
const TESTING: &str = "mr_testing";

/// The places in the Rust files under `dir` naming [`TESTING`], a part's `linked.rs` aside: file
/// and line.
fn naming_testing(dir: &Path) -> Vec<String> {
    let mut all = vec![];
    files(dir, false, &mut all);
    let mut out = vec![];
    for file in all.iter().filter(|f| f.extension().is_some_and(|e| e == "rs")) {
        if file.file_name().is_some_and(|n| n == "linked.rs") {
            continue;
        }
        for (n, line) in fs::read_to_string(file).unwrap_or_default().lines().enumerate() {
            if line.contains(TESTING) {
                out.push(format!("{}:{}", file.display(), n + 1));
            }
        }
    }
    out
}

#[test]
fn no_unit_test_reaches_mr_testing() {
    let crate_dir = root().join(PARTS);
    let mut found = vec![];
    for dir in ["src", "components", "nodes", "edges", "apis", "worlds"] {
        if crate_dir.join(dir).is_dir() {
            found.extend(naming_testing(&crate_dir.join(dir)));
        }
    }
    let said = found.join("\n");
    assert!(found.is_empty(), "the library's code names {TESTING} (move the test to the part's linked.rs):\n{said}");
    // Caught when named.
    let planted = root().join("target/one_library");
    let _ = fs::remove_dir_all(&planted);
    fs::create_dir_all(&planted).unwrap();
    fs::write(planted.join("planted.rs"), format!("use {TESTING}::graph;\n")).unwrap();
    fs::write(planted.join("linked.rs"), format!("use {TESTING}::graph;\n")).unwrap();
    assert_eq!(naming_testing(&planted).len(), 1);
}
