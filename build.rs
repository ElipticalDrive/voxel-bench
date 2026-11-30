//! The core and the parts are Rust dylibs (so that generated builds link against the very
//! library the program runs and are loaded into it), and std is linked dynamically. On ELF
//! targets the binary finds them without a library path: next to itself (`target/<profile>`),
//! and std in the toolchain's library directory.
use std::{env, process::Command};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if !matches!(
        env::var("CARGO_CFG_TARGET_OS").as_deref(),
        Ok("linux" | "freebsd")
    ) {
        return;
    }
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let target = env::var("TARGET").expect("cargo sets TARGET");
    let out = Command::new(rustc)
        .args(["--print", "target-libdir", "--target", &target])
        .output()
        .expect("rustc runs");
    let std_dir = String::from_utf8(out.stdout).expect("a UTF-8 path");
    println!(
        "cargo::rustc-link-arg=-Wl,-rpath,$ORIGIN:$ORIGIN/..:{}",
        std_dir.trim()
    );
}
