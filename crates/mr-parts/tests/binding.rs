//! The binding tests of `docs/target-architecture.md` ("Keeping to this document") that the
//! skeleton can already state:
//! - code outside a part's directory never names it (an edge type may be named by components
//!   and node types, an API by components and edge types, which state their code per API);
//! - adding a component, or a new edge type with a node type and a component using it, is
//!   adding their directories: a copy of the tree with only those added builds, lists them and
//!   refuses none (the new node type's metadata form, with a field and values no other type
//!   has, is touched by nothing else; the component's value fits it).
//! - the core names no image, colour, screen or pixel: no word of its source, comments
//!   included, says one (a frame's size is a value at an input node; grids are sized by values).
//!
//! "Names" means, outside comments: the string `"name"`, or `name` joined to a path by `::`.
//! The fixture parts are read from `tests/fixtures/` by directory, so this file names none.
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const PARTS: &str = "crates/mr-parts";
/// Not code of the tree: build output, local notes, editor state, run data.
const SKIP: &[&str] = &[
    ".git", "target", "notes", ".agent", ".claude", ".idea", "runs", "plans",
];
/// Code of the tree that is not ours: third-party crates, patched copies (vendor/README.md).
/// Copied with the tree (it builds from them), never scanned.
const THIRD_PARTY: &[&str] = &["vendor"];
/// Not code: documentation, graphs (which may name components), lock files, licences, images.
const NOT_CODE: &[&str] = &["md", "graph", "lock", "ppm", "png", "txt"];

fn root() -> PathBuf {
    fs::canonicalize(ROOT).unwrap()
}

/// The parts under `root`: (kind directory, name, part directory).
fn parts(root: &Path) -> Vec<(&'static str, String, PathBuf)> {
    let mut out = vec![];
    for kind in ["components", "nodes", "edges", "apis", "worlds"] {
        let Ok(entries) = fs::read_dir(root.join(PARTS).join(kind)) else {
            continue;
        };
        for e in entries.flatten() {
            if e.path().join("mod.rs").is_file() {
                out.push((kind, e.file_name().into_string().unwrap(), e.path()));
            }
        }
    }
    out
}

fn files(dir: &Path, top: bool, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let (path, name) = (e.path(), e.file_name().into_string().unwrap_or_default());
        if top && (SKIP.contains(&name.as_str()) || THIRD_PARTY.contains(&name.as_str())) || path.ends_with("tests/fixtures") {
            continue;
        }
        if path.is_dir() {
            files(&path, false, out);
        } else if !name.starts_with("LICENSE")
            && !NOT_CODE.iter().any(|x| name.ends_with(&format!(".{x}")))
        {
            out.push(path);
        }
    }
}

/// Code with `//` comments removed (line and doc comments; enough for the tree's languages).
fn uncommented(text: &str) -> String {
    text.lines()
        .map(|l| l.split("//").next().unwrap())
        .collect::<Vec<_>>()
        .join("\n")
}

fn names(code: &str, name: &str) -> bool {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    code.match_indices(name).any(|(i, _)| {
        let before = code[..i].chars().next_back();
        let after = &code[i + name.len()..];
        if before.is_some_and(ident) || after.starts_with(ident) {
            return false;
        }
        before == Some('"') && after.starts_with('"')
            || code[..i].ends_with("::")
            || after.starts_with("::")
    })
}

/// Every file under `root` that names a part it may not name.
fn violations(root: &Path) -> Vec<String> {
    let parts = parts(root);
    let mut all = vec![];
    files(root, true, &mut all);
    let mut out = vec![];
    for file in &all {
        let code = uncommented(&fs::read_to_string(file).unwrap_or_default());
        for (kind, name, dir) in &parts {
            let under = |k: &str| file.starts_with(root.join(PARTS).join(k));
            let user = match *kind {
                "edges" => under("components") || under("nodes") || under("worlds"),
                "apis" => under("components") || under("edges"),
                _ => false,
            };
            if !file.starts_with(dir) && !user && names(&code, name) {
                out.push(format!(
                    "{} names {kind}/{name}",
                    file.strip_prefix(root).unwrap().display()
                ));
            }
        }
    }
    out
}

fn copy(from: &Path, to: &Path, top: bool) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        let name = e.file_name();
        if top && SKIP.contains(&name.to_str().unwrap_or_default()) {
            continue;
        }
        if e.path().is_dir() {
            copy(&e.path(), &to.join(&name), false);
        } else {
            fs::copy(e.path(), to.join(&name)).unwrap();
        }
    }
}

/// A fresh copy of the tree under `target/binding/<what>`.
fn tree_copy(what: &str) -> PathBuf {
    let dir = root().join("target/binding").join(what);
    let _ = fs::remove_dir_all(&dir);
    copy(&root(), &dir, true);
    dir
}

#[test]
fn no_part_named_outside_itself() {
    let v = violations(&root());
    assert!(v.is_empty(), "{}", v.join("\n"));
}

#[test]
fn adding_parts_touches_only_their_files() {
    let tree = tree_copy("add");
    let fixtures = root().join(PARTS).join("tests/fixtures");
    copy(&fixtures, &tree.join(PARTS), false);
    let added = parts(&tree)
        .into_iter()
        .filter(|(k, n, _)| fixtures.join(k).join(n).is_dir())
        .collect::<Vec<_>>();
    assert!(added.iter().any(|p| p.0 == "components") && added.iter().any(|p| p.0 == "nodes") && added.iter().any(|p| p.0 == "edges"));

    let out = Command::new(env!("CARGO"))
        .args(["run", "-q", "--", "parts"])
        .current_dir(&tree)
        .env("CARGO_TARGET_DIR", root().join("target/binding/build"))
        .env_remove("RUSTFLAGS")
        .output()
        .unwrap();
    let listed = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "the copy did not build:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    for (kind, name, _) in &added {
        let line = match *kind {
            "edges" => format!("EdgeType {name}"),
            "apis" => format!("Api {name}"),
            "nodes" => format!("NodeType {name}"),
            _ => format!("Component {name}"),
        };
        assert!(
            listed.lines().any(|l| l == line),
            "`{line}` not listed:\n{listed}"
        );
    }
    let v = violations(&tree);
    assert!(v.is_empty(), "{}", v.join("\n"));
}

#[test]
fn naming_a_part_outside_it_is_caught() {
    let tree = tree_copy("leak");
    let fixtures = root().join(PARTS).join("tests/fixtures");
    copy(&fixtures, &tree.join(PARTS), false);
    let added = parts(&tree)
        .into_iter()
        .filter(|(k, n, _)| fixtures.join(k).join(n).is_dir())
        .collect::<Vec<_>>();
    // Each fixture part named from the core, once by path and once by string; in a comment,
    // which is allowed, too.
    for (i, (kind, name, _)) in added.iter().enumerate() {
        fs::write(
            tree.join(format!("crates/mr-core/src/leak{i}.rs")),
            format!("// {name}\nuse crate::{kind}::{name};\n"),
        )
        .unwrap();
        fs::write(
            tree.join(format!("src/leak{i}.rs")),
            format!("const N: &str = \"{name}\";\n"),
        )
        .unwrap();
    }
    let v = violations(&tree);
    assert_eq!(v.len(), 2 * added.len(), "{}", v.join("\n"));
}

/// The words the core never says (lower case), with what each would name.
const NOT_IN_CORE: &[&str] = &["screen", "image", "colour", "color", "rgb", "pixel"];

/// The places in the source files under `dir` saying one of [`NOT_IN_CORE`]: file, line, word.
fn said_in(dir: &Path) -> Vec<String> {
    let mut out = vec![];
    let mut all = vec![];
    files(dir, false, &mut all);
    for file in all.iter().filter(|f| f.extension().is_some_and(|e| e == "rs")) {
        for (n, line) in fs::read_to_string(file).unwrap_or_default().lines().enumerate() {
            let lower = line.to_lowercase();
            for w in NOT_IN_CORE.iter().filter(|w| lower.contains(*w)) {
                out.push(format!("{}:{}: {w}", file.display(), n + 1));
            }
        }
    }
    out
}

#[test]
fn the_core_names_no_image_colour_screen_or_pixel() {
    let core = root().join("crates/mr-core/src");
    let said = said_in(&core);
    assert!(said.is_empty(), "the core says:\n{}", said.join("\n"));
    // Caught when said.
    let planted = root().join("target/binding/core");
    let _ = fs::remove_dir_all(&planted);
    fs::create_dir_all(&planted).unwrap();
    fs::write(planted.join("planted.rs"), "// the Screen of a frame\n").unwrap();
    assert_eq!(said_in(&planted).len(), 1);
}
