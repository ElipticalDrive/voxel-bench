//! The command line itself.

use std::process::Command;

/// Asking for help prints the usage and opens nothing, wherever the word stands.
#[test]
fn help_prints_the_usage() {
    for args in [&["--help"][..], &["-h"], &["help"], &["edit", "--help"]] {
        let out = Command::new(env!("CARGO_BIN_EXE_multirenderer")).args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}");
        let said = String::from_utf8(out.stdout).unwrap();
        assert!(said.starts_with("usage:") && said.contains("multirenderer --help"), "{args:?}: {said}");
    }
}

/// `compare` sets the reference to the corner cases the graph's nodes state and says so.
#[test]
fn compare_names_the_corner_cases_set() {
    let out = Command::new(env!("CARGO_BIN_EXE_multirenderer"))
        .args(["compare", "graphs/spine.graph", "graphs/reference.graph", "33x21"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success() && said.contains("corner case contact = step (set on cells)"), "{said}");
    assert!(said.contains("image: 100.0000 % of pixels equal"), "{said}");
}
