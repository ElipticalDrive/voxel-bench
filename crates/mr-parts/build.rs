//! Finds the library's parts: every directory under `components/` and `edges/` with a `mod.rs`
//! is one, named by its directory. Adding a part is adding its directory; no other file lists
//! it.
use std::{env, fmt::Write as _, fs, path::Path};

fn main() {
    let manifest = env::var("CARGO_MANIFEST_DIR").unwrap();
    let roots = [Path::new(&manifest)];
    let mut code = String::new();
    let mut list = String::new();
    for (dir, kind) in [("edges", "EdgeType"), ("components", "Component")] {
        writeln!(code, "pub mod {dir} {{").unwrap();
        for root in &roots {
            let base = root.join(dir);
            println!("cargo::rerun-if-changed={}", base.display());
            let Ok(entries) = fs::read_dir(&base) else { continue };
            let mut names: Vec<_> = entries
                .filter_map(|e| e.ok())
                .filter(|e| e.path().join("mod.rs").is_file())
                .map(|e| e.file_name().into_string().expect("part directory names are UTF-8"))
                .collect();
            names.sort();
            for name in names {
                let ok = name.starts_with(|c: char| c.is_ascii_lowercase())
                    && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
                if !ok {
                    panic!("part directory `{dir}/{name}`: a name is lower snake case (it becomes a module)");
                }
                let path = base.join(&name).join("mod.rs");
                println!("cargo::rerun-if-changed={}", base.join(&name).display());
                writeln!(code, "    #[path = {:?}]\n    pub mod {name};", path.display().to_string()).unwrap();
                writeln!(list, "    mr_core::Part {{ name: {name:?}, kind: mr_core::PartKind::{kind} }},").unwrap();
            }
        }
        writeln!(code, "}}").unwrap();
    }
    writeln!(code, "/// Every part found, edge types first, each kind sorted by name.\npub const PARTS: &[mr_core::Part] = &[\n{list}];").unwrap();
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("parts.rs"), code).unwrap();
}
