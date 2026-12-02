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

/// `run` ends once its outputs are handed to sinks that need no one: a file, none. (Left
/// unconnected with a display, an image goes to a window that stays until closed.)
#[test]
fn run_to_a_file_ends() {
    let out = std::env::temp_dir().join(format!("mr-cli-run-{}.ppm", std::process::id()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_multirenderer"))
        .args(["run", "graphs/columns.graph", "320x200"])
        .arg(format!("image=file:{}", out.display()))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        if start.elapsed().as_secs() > 120 {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("run did not end in 120 s");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let wrote = std::fs::metadata(&out).map(|m| m.len() > 0).unwrap_or(false);
    let _ = std::fs::remove_file(&out);
    assert!(status.success() && wrote, "{status:?}, wrote: {wrote}");
}
