//! The core and the parts are Rust dylibs (so that generated builds link against the very
//! library the program runs and are loaded into it), and std is linked dynamically. On ELF
//! targets the binary finds them without a library path: next to itself (`target/<profile>`),
//! and std in the toolchain's library directory. Windows has no such path in the binary but
//! looks beside the program first: there the core and the parts are built, and std's DLL is
//! copied there from the toolchain (into the profile's directory: the parent of the `build`
//! directory `OUT_DIR` lies in, `build/<pkg>-<hash>/out` or `build/<pkg>/<hash>/out`), so
//! that `target/<profile>/multirenderer.exe` runs as built.
use std::{env, fs, path::Path, process::Command};

/// Also the first step of a host's build script (`mr_parts::host`).
pub(crate) fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let os = env::var("CARGO_CFG_TARGET_OS");
    if !matches!(os.as_deref(), Ok("linux" | "freebsd" | "windows")) {
        return;
    }
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let target = env::var("TARGET").expect("cargo sets TARGET");
    let out = Command::new(rustc)
        .args(["--print", "target-libdir", "--target", &target])
        .output()
        .expect("rustc runs");
    let std_dir = String::from_utf8(out.stdout).expect("a UTF-8 path");
    let std_dir = std_dir.trim();
    if os.as_deref() == Ok("windows") {
        let out_dir = env::var("OUT_DIR").expect("cargo sets OUT_DIR");
        let profile = Path::new(&out_dir)
            .ancestors()
            .find(|p| p.file_name().is_some_and(|n| n == "build"))
            .and_then(Path::parent)
            .expect("OUT_DIR lies in target/<profile>/build");
        let dlls = fs::read_dir(std_dir).expect("the toolchain's library directory");
        for dll in dlls.flatten() {
            let name = dll.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("std-") && name.ends_with(".dll") {
                fs::copy(dll.path(), profile.join(&*name))
                    .expect("std's DLL copied beside the program");
            }
        }
        return;
    }
    println!("cargo::rustc-link-arg=-Wl,-rpath,$ORIGIN:$ORIGIN/..:{std_dir}");
}
