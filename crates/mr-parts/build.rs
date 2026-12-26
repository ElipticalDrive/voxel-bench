//! Finds the library's parts: every directory under `components/`, `nodes/`, `edges/`, `apis/` and
//! `worlds/` with a `mod.rs` is one, named by its directory. Adding a part is adding its directory;
//! no other file lists it. A component's `mod.rs` has `pub fn component() -> mr_core::Component`
//! and `pub type Is<'s>` (its node type's placed node, which is the type it is listed as of), and
//! it is a Rust value in `parts`; a node type's `pub fn node_type() -> mr_core::NodeType`; an edge
//! type's directory may hold `generators/`, every subdirectory of it with a `mod.rs` a generator
//! the type supplies (a component making its values, written as any and listed in the library with
//! the others; the type's module includes their modules, `pub mod generators { include!(...) }`, as
//! written here); an edge type's `mod.rs` may have `pub fn observers() -> Vec<crate::Observer>` and
//! `pub fn viewpoints() -> Vec<crate::Viewpoint>`, `pub fn dimensions() -> Vec<crate::Dimensions>`,
//! `pub fn frame_numbers() -> Vec<crate::FrameNumber>`, `pub fn uses() -> Vec<crate::Uses>`,
//! `pub fn between() -> Vec<crate::Between>`; an API's has `pub fn api() -> mr_core::ApiDecl`
//! and may have `pub fn painting() -> crate::paint::Painting`; a world's `pub fn world() ->
//! crate::World` (worlds are the program's, not the library's: not in `PARTS`). Beside the parts, every `programs/<name>.rs` is a renderer written as a Rust program:
//! a module whose struct `Renderer` builds it (`mr_core::structure::Build`).
use std::{env, fmt::Write as _, fs, path::Path};

// Shared with a host's build script (`src/host.rs`), whose part of it this one does not use.
#[allow(dead_code)]
#[path = "build/code.rs"]
mod code;

fn main() {
    let manifest = env::var("CARGO_MANIFEST_DIR").unwrap();
    let roots = [Path::new(&manifest)];
    let mut code = String::new();
    let mut list = String::new();
    let mut components = String::new();
    let (mut typed, mut placed) = (String::new(), String::new());
    let mut observers = String::new();
    let mut uses = String::new();
    let mut between = String::new();
    let mut apis = String::new();
    let mut paintings = String::new();
    let mut types = String::new();
    let mut viewpoints = String::new();
    let mut generators = String::new();
    let mut dimensions = String::new();
    let mut frame_numbers = String::new();
    let mut worlds = String::new();
    let mut linked = String::new();
    let out = env::var("OUT_DIR").unwrap();
    fs::create_dir_all(Path::new(&out).join("generators")).unwrap();
    let kinds = [
        ("edges", "EdgeType"),
        ("components", "Component"),
        ("nodes", "NodeType"),
        ("apis", "Api"),
        ("worlds", ""),
    ];
    for (dir, kind) in kinds {
        writeln!(code, "pub mod {dir} {{").unwrap();
        writeln!(linked, "mod {dir} {{").unwrap();
        for root in &roots {
            let base = root.join(dir);
            println!("cargo::rerun-if-changed={}", base.display());
            let Ok(entries) = fs::read_dir(&base) else {
                continue;
            };
            let mut names: Vec<_> = entries
                .filter_map(|e| e.ok())
                .filter(|e| e.path().join("mod.rs").is_file())
                .map(|e| {
                    e.file_name()
                        .into_string()
                        .expect("part directory names are UTF-8")
                })
                .collect();
            names.sort();
            for name in names {
                let ok = name.starts_with(|c: char| c.is_ascii_lowercase())
                    && name
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
                if !ok {
                    panic!(
                        "part directory `{dir}/{name}`: a name is lower snake case (it becomes a module)"
                    );
                }
                let path = base.join(&name).join("mod.rs");
                let tests = base.join(&name).join("linked.rs");
                if tests.is_file() {
                    writeln!(linked, "    #[path = {:?}]\n    mod {name};", tests.display().to_string())
                        .unwrap();
                }
                println!("cargo::rerun-if-changed={}", base.join(&name).display());
                writeln!(
                    code,
                    "    #[path = {:?}]\n    pub mod {name};",
                    path.display().to_string()
                )
                .unwrap();
                if dir == "worlds" {
                    writeln!(worlds, "    all.push(({name:?}, worlds::{name}::world()));").unwrap();
                    continue;
                }
                writeln!(
                    list,
                    "    mr_core::Part {{ name: {name:?}, kind: mr_core::PartKind::{kind} }},"
                )
                .unwrap();
                if dir == "components" {
                    writeln!(components, "            ({name:?}, mr_core::component_of::<components::{name}::Is<'static>>(components::{name}::component)),").unwrap();
                    let value: String = name.split('_').map(|w| w[..1].to_uppercase() + &w[1..]).collect();
                    writeln!(typed, "    /// The component `{name}`.\n    #[derive(Clone, Copy, Debug)]\n    pub struct {value};\n    impl mr_core::structure::Part for {value} {{\n        const NAME: &'static str = {name:?};\n        type Is<'s> = crate::components::{name}::Is<'s>;\n    }}").unwrap();
                    writeln!(placed, "    ({name:?}, {value:?}),").unwrap();
                } else if dir == "nodes" {
                    writeln!(types, "            ({name:?}, nodes::{name}::node_type as fn() -> mr_core::NodeType),").unwrap();
                } else if dir == "apis" {
                    writeln!(apis, "            ({name:?}, apis::{name}::api()),").unwrap();
                    if fs::read_to_string(&path).unwrap_or_default().contains("pub fn painting()") {
                        writeln!(paintings, "    all.push(({name:?}, apis::{name}::painting()));").unwrap();
                    }
                } else {
                    if fs::read_to_string(&path).unwrap_or_default().contains("pub fn dimensions()") {
                        writeln!(dimensions, "    all.extend(edges::{name}::dimensions());").unwrap();
                    }
                    if fs::read_to_string(&path).unwrap_or_default().contains("pub fn frame_numbers()") {
                        writeln!(frame_numbers, "    all.extend(edges::{name}::frame_numbers());").unwrap();
                    }
                    let supplied = base.join(&name).join("generators");
                    let mut own: Vec<String> = fs::read_dir(&supplied).map_or(vec![], |d| {
                        d.filter_map(|e| e.ok()).filter(|e| e.path().join("mod.rs").is_file()).map(|e| e.file_name().into_string().expect("generator directory names are UTF-8")).collect()
                    });
                    own.sort();
                    let mut modules = String::new();
                    for g in &own {
                        if !g.starts_with(|c: char| c.is_ascii_lowercase()) || !g.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
                            panic!("generator directory `{dir}/{name}/generators/{g}`: a name is lower snake case (it becomes a module)");
                        }
                        let at = supplied.join(g).join("mod.rs").display().to_string();
                        writeln!(modules, "#[path = {at:?}]\npub mod {g};").unwrap();
                        writeln!(generators, "    all.push(({g:?}, mr_core::component_of::<edges::{name}::generators::{g}::Is<'static>>(edges::{name}::generators::{g}::component)));").unwrap();
                    }
                    if !own.is_empty() {
                        println!("cargo::rerun-if-changed={}", supplied.display());
                        fs::write(Path::new(&out).join("generators").join(format!("{name}.rs")), modules).unwrap();
                    }
                    if fs::read_to_string(&path).unwrap_or_default().contains("pub fn viewpoints()") {
                        writeln!(viewpoints, "    all.extend(edges::{name}::viewpoints());").unwrap();
                    }
                    if fs::read_to_string(&path).unwrap_or_default().contains("pub fn uses()") {
                        writeln!(uses, "    all.extend(edges::{name}::uses());").unwrap();
                    }
                    if fs::read_to_string(&path).unwrap_or_default().contains("pub fn between()") {
                        writeln!(between, "    all.extend(edges::{name}::between());").unwrap();
                    }
                    if fs::read_to_string(&path).unwrap_or_default().contains("pub fn observers()") {
                        writeln!(observers, "    all.extend(edges::{name}::observers());").unwrap();
                    }
                }
            }
        }
        writeln!(code, "}}").unwrap();
        writeln!(linked, "}}").unwrap();
    }
    writeln!(code, "/// The components, each as the Rust value a program places ([`mr_core::Structure::add`]).\npub mod parts {{\n{typed}}}").unwrap();
    writeln!(code, "/// Every component of [`parts`] with the name of its value there.\npub const PLACED: &[(&str, &str)] = &[\n{placed}];").unwrap();
    let mut programs = String::new();
    let base = Path::new(&manifest).join("programs");
    println!("cargo::rerun-if-changed={}", base.display());
    let mut found: Vec<_> = fs::read_dir(&base).map_or(vec![], |d| d.flatten().map(|e| e.path()).collect());
    found.retain(|p| p.extension().is_some_and(|x| x == "rs"));
    found.sort();
    writeln!(code, "mod programs {{").unwrap();
    for path in &found {
        let name = path.file_stem().unwrap().to_str().expect("program names are UTF-8");
        let (module, path) = (name.replace('-', "_"), path.display().to_string());
        // A knob's value may lie near a constant of mathematics without being it.
        writeln!(code, "    #[allow(clippy::approx_constant)]\n    #[path = {path:?}]\n    pub mod {module};").unwrap();
        writeln!(programs, "        Written {{ name: {name:?}, text: include_str!({path:?}), program: mr_core::structure::build::<programs::{module}::Renderer> }},").unwrap();
    }
    writeln!(code, "}}").unwrap();
    writeln!(code, "/// Every renderer written as a Rust program (`programs/`), by name.\npub fn programs() -> Vec<Written> {{\n    vec![\n{programs}    ]\n}}").unwrap();
    let dirs = kinds.map(|k| k.0);
    code_of(&manifest, &dirs);
    writeln!(code, "/// The directories whose subdirectories with a `mod.rs` are parts, one per kind of part.\npub const KINDS: &[&str] = &{dirs:?};").unwrap();
    writeln!(code, "/// Every part found, edge types, then components, then node types, then APIs, each kind sorted by name.\npub const PARTS: &[mr_core::Part] = &[\n{list}];").unwrap();
    writeln!(
        code,
        "/// The library the system uses: every component (the edge types' generators among them, all by\n/// name), node type and API.\npub fn library() -> mr_core::Library {{\n    static CODE: std::sync::OnceLock<std::sync::Arc<mr_core::far::Code>> = std::sync::OnceLock::new();\n    let mut components = vec![\n{components}    ];\n    components.extend(generators());\n    components.sort_by_key(|(name, _)| *name);\n    mr_core::Library::new(\n        components,\n        vec![\n{types}        ],\n        vec![\n{apis}        ],\n    )\n    .with_code(CODE.get_or_init(|| std::sync::Arc::new(code())).clone())\n}}"
    )
    .unwrap();
    writeln!(code, "/// Every generator an edge type supplies (its `generators/`), by name.\n#[allow(clippy::vec_init_then_push)]\npub fn generators() -> Vec<(&'static str, mr_core::MakeComponent)> {{\n    let mut all = vec![];\n{generators}    all\n}}").unwrap();
    writeln!(code, "/// Every way an edge type offers to show its values as an image.\npub fn observers() -> Vec<Observer> {{\n    let mut all = vec![];\n{observers}    all\n}}").unwrap();
    writeln!(code, "/// How each API that does makes pictures on a window's device, by name.\n#[allow(clippy::vec_init_then_push)]\npub fn paintings() -> Vec<(&'static str, paint::Painting)> {{\n    let mut all = vec![];\n{paintings}    all\n}}").unwrap();
    writeln!(code, "/// Every way an edge type offers to say which features a value of it uses.\npub fn uses() -> Vec<Uses> {{\n    let mut all = vec![];\n{uses}    all\n}}").unwrap();
    writeln!(code, "/// Every way an edge type offers to say what lies between two of its values.\npub fn between() -> Vec<Between> {{\n    let mut all = vec![];\n{between}    all\n}}").unwrap();
    writeln!(code, "/// Every way an edge type offers to give its values as a width and height.\npub fn dimensions() -> Vec<Dimensions> {{\n    let mut all = vec![];\n{dimensions}    all\n}}").unwrap();
    writeln!(code, "/// Every way an edge type offers to hold the frame's number.\npub fn frame_numbers() -> Vec<FrameNumber> {{\n    let mut all = vec![];\n{frame_numbers}    all\n}}").unwrap();
    writeln!(code, "/// Every world the program may feed input nodes with, by name.\n#[allow(clippy::vec_init_then_push)]\npub fn worlds() -> Vec<(&'static str, World)> {{\n    let mut all = vec![];\n{worlds}    all\n}}").unwrap();
    writeln!(code, "/// Every way an edge type offers to steer its values as a viewpoint.\npub fn viewpoints() -> Vec<Viewpoint> {{\n    let mut all = vec![];\n{viewpoints}    all\n}}").unwrap();
    // The parts' tests linked against the library as other crates link it (`tests/linked.rs`).
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("linked.rs"), linked).unwrap();
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("parts.rs"),
        code,
    )
    .unwrap();
}

/// Writes `code.rs`: what the code of the library's parts is (`build/code.rs`), the parts of the
/// kinds `kinds`, the crate's own modules and renderers, and the core, and the features it is
/// built with ([`features`]).
fn code_of(manifest: &str, kinds: &[&str]) {
    let root = Path::new(manifest);
    let core = root.join("..").join("mr-core").join("src");
    for dir in [root.join("src"), root.join("programs"), core.clone()] {
        println!("cargo::rerun-if-changed={}", dir.display());
    }
    let parts = code::Parts::of(root, kinds, &core, None);
    let written = code::written(&parts, &features(&root.join("Cargo.toml")));
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("code.rs"), written).unwrap();
}

/// The features of the manifest `manifest` (its table `[features]`) this build has on, as cargo
/// tells a build script (`CARGO_FEATURE_NAME`, upper case, `-` as `_`), sorted.
fn features(manifest: &Path) -> Vec<String> {
    let text = fs::read_to_string(manifest).unwrap_or_default();
    let table = text.lines().skip_while(|l| l.trim() != "[features]").skip(1);
    let table = table.take_while(|l| !l.trim_start().starts_with('[')).filter(|l| !l.trim_start().starts_with('#'));
    let names = table.filter_map(|l| l.split_once('='));
    let mut on: Vec<String> = names
        .map(|(n, _)| n.trim().to_string())
        .filter(|n| env::var_os(format!("CARGO_FEATURE_{}", n.to_uppercase().replace('-', "_"))).is_some())
        .collect();
    on.sort();
    on
}
