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
