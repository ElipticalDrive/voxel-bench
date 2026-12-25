//! The binding tests of `docs/architecture/` ("Keeping to this document") that the
//! skeleton can already state:
//! - code outside a part's directory never names it (an edge type may be named by components
//!   and node types, an API by components and edge types, which state their code per API, a
//!   node type by the components of that type, for code they share);
//! - adding a component, or a new edge type with a node type and a component using it, is
//!   adding their directories: a copy of the tree with only those added builds, lists them and
//!   refuses none (the new node type's metadata form, with a field and values no other type
//!   has, is touched by nothing else; the component's value fits it).
//! - the core names no image, colour, screen or pixel: no word of its source, comments
//!   included, says one (a frame's size is a value at an input node; grids are sized by values).
//!
//! A renderer written as a Rust program (`programs/`) names components by
//! strings (`naming::PROGRAMS`), and so does test code, which states structures.
//!
//! "Names" means, in code (comments and text for people left out, `naming::code_of`): the
//! string `"name"`, or `name` joined to a path by `::`.
//! The fixture parts are read from `tests/fixtures/` by directory, so this file names none.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use crate::naming;
use naming::{PARTS, SKIP, code_of, files, parts, root, types, violations, violations_typed};

/// Files of a copy by their path, each with the file it copies.
type Files = BTreeMap<PathBuf, PathBuf>;

/// The files under `from` (at the top, [`SKIP`] left out) by their path below `to`, into
/// `files`, and the directories into `dirs`.
fn wanted(from: &Path, to: &Path, top: bool, files: &mut Files, dirs: &mut BTreeSet<PathBuf>) {
    dirs.insert(to.to_path_buf());
    for e in fs::read_dir(from).unwrap().flatten() {
        let name = e.file_name();
        if top && SKIP.contains(&name.to_str().unwrap_or_default()) {
            continue;
        }
        if e.path().is_dir() {
            wanted(&e.path(), &to.join(&name), false, files, dirs);
        } else {
            files.insert(to.join(&name), e.path());
        }
    }
}

/// What lies under `dir` and is neither in `files` nor `dirs`, removed.
fn unwanted(dir: &Path, files: &Files, dirs: &BTreeSet<PathBuf>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let path = e.path();
        if dirs.contains(&path) && path.is_dir() {
            unwanted(&path, files, dirs);
        } else if path.is_dir() {
            fs::remove_dir_all(&path).unwrap();
        } else if !files.contains_key(&path) {
            fs::remove_file(&path).unwrap();
        }
    }
}

/// A copy of the tree under `target/binding/<what>`, the fixture parts laid over its library,
/// made equal to them file by file: a file already holding the same bytes is left as it was, so
/// the build of the copy (`adding_parts_touches_only_their_files`) finds new what changed since
/// its last run and nothing else (copied anew, every crate of the workspace and the vendored
/// crate it patches were built again on each run, 60 s of CPU); a file in neither is
/// removed.
fn tree_copy(what: &str) -> PathBuf {
    let dir = root().join("target/binding").join(what);
    let (mut files, mut dirs) = (BTreeMap::new(), BTreeSet::new());
    wanted(&root(), &dir, true, &mut files, &mut dirs);
    let fixtures = root().join(PARTS).join("tests/fixtures");
    wanted(&fixtures, &dir.join(PARTS), false, &mut files, &mut dirs);
    for d in &dirs {
        if !d.is_dir() {
            let _ = fs::remove_file(d);
            fs::create_dir_all(d).unwrap();
        }
    }
    unwanted(&dir, &files, &dirs);
    for (to, from) in &files {
        if fs::read(to).ok() != Some(fs::read(from).unwrap()) {
            fs::copy(from, to).unwrap();
        }
    }
    dir
}

#[test]
fn no_part_named_outside_itself() {
    let v = violations(&root());
    assert!(v.is_empty(), "{}", v.join("\n"));
}

/// The node types of the library's components ([`types`]) and of the fixture components among
/// `added`, which this build's library lacks: each states its own in its line `Is`.
fn types_with<'a>(added: &'a [(&'static str, String, PathBuf)]) -> Vec<(&'a str, &'a str)> {
    let mut all: Vec<(&str, &str)> = types();
    for (_, component, dir) in added.iter().filter(|p| p.0 == "components") {
        let text = fs::read_to_string(dir.join("mod.rs")).unwrap();
        let line = text.lines().find(|l| l.starts_with("pub type Is")).expect("a component states its node type");
        let stated = added.iter().find(|(k, n, _)| *k == "nodes" && line.contains(&format!("::{n}::")));
        all.extend(stated.map(|(_, node, _)| (component.as_str(), node.as_str())));
    }
    all
}

#[test]
fn adding_parts_touches_only_their_files() {
    let tree = tree_copy("add");
    let fixtures = root().join(PARTS).join("tests/fixtures");
    let added = parts(&tree)
        .into_iter()
        .filter(|(k, n, _)| fixtures.join(k).join(n).is_dir())
        .collect::<Vec<_>>();
    assert!(added.iter().any(|p| p.0 == "components") && added.iter().any(|p| p.0 == "nodes") && added.iter().any(|p| p.0 == "edges"));

    let out = Command::new(env!("CARGO"))
        // The core optimised: unoptimised, its checks of every part's code took 110 s of CPU
        // (12 s so), more than building it does.
        .args(["run", "-q", "--config", "profile.dev.package.mr-core.opt-level=2", "--", "parts"])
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
            // A component's line goes on with its metadata.
            listed.lines().any(|l| l == line || l.strip_prefix(&line).is_some_and(|rest| rest.starts_with(' '))),
            "`{line}` not listed:\n{listed}"
        );
    }
    let v = violations_typed(&tree, None, &types_with(&added));
    assert!(v.is_empty(), "{}", v.join("\n"));
}

#[test]
fn naming_a_part_outside_it_is_caught() {
    let tree = tree_copy("leak");
    let fixtures = root().join(PARTS).join("tests/fixtures");
    let added = parts(&tree)
        .into_iter()
        .filter(|(k, n, _)| fixtures.join(k).join(n).is_dir())
        .collect::<Vec<_>>();
    // Each fixture part named from the core in code, once by path and once by a string that
    // is its name; and in text, which is not code: a comment of each kind and a sentence for
    // people (escapes, a raw string and character literals around it read as Rust reads them).
    for (i, (kind, name, _)) in added.iter().enumerate() {
        fs::write(
            tree.join(format!("crates/mr-core/src/leak{i}.rs")),
            format!("// {name}\n/* a {name} */\nuse crate::{kind}::{name};\n"),
        )
        .unwrap();
        fs::write(
            tree.join(format!("src/leak{i}.rs")),
            format!(
                "const S: &str = \"a \\\"field\\\" of {kind}::{name}\";\n\
                 const R: &str = r#\"of \"{name}\"\"#;\nconst Q: [char; 2] = ['\\'', '\"'];\n\
                 const N: &str = \"{name}\";\n"
            ),
        )
        .unwrap();
    }
    let v = violations_typed(&tree, None, &types_with(&added));
    assert_eq!(v.len(), 2 * added.len(), "{}", v.join("\n"));
}

/// A node type's module is named by a component of that type and by no component of another:
/// a tree of one node type and two components naming it, one of its type, one not.
#[test]
fn a_node_type_is_named_by_its_components_alone() {
    let tree = root().join("target/binding/types");
    let _ = fs::remove_dir_all(&tree);
    for (dir, text) in [
        ("nodes/kind_a", "pub fn shared() {}\n"),
        ("nodes/kind_b", "pub fn shared() {}\n"),
        ("components/of_a", "use crate::nodes::kind_a::shared;\n"),
        ("components/of_b", "use crate::nodes::kind_a::shared;\n"),
    ] {
        let dir = tree.join(PARTS).join(dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("mod.rs"), text).unwrap();
    }
    let v = violations_typed(&tree, None, &[("of_a", "kind_a"), ("of_b", "kind_b")]);
    assert_eq!(v, ["crates/mr-parts/components/of_b/mod.rs names nodes/kind_a"]);
}

/// A renderer written as a Rust program says its components' names to the structure it builds,
/// and reaches into none by path, as test code does; the same words elsewhere are a violation.
#[test]
fn a_program_names_components_only_as_a_structure_file_does() {
    let tree = root().join("target/binding/programs");
    let _ = fs::remove_dir_all(&tree);
    for (file, text) in [
        ("components/some_part/mod.rs", "pub fn shared() {}\n"),
        ("programs/says.rs", "fn program(s: &Structure) { s.node(\"some_part\"); }\n"),
        ("programs/reaches.rs", "use mr_parts::components::some_part::shared;\n"),
        ("src/says.rs", "fn program(s: &Structure) { s.node(\"some_part\"); }\n"),
        ("tests/says.rs", "fn program(s: &Structure) { s.node(\"some_part\"); }\n"),
        ("tests/reaches.rs", "use mr_parts::components::some_part::shared;\n"),
        ("programs/places.rs", "use mr_parts::parts::{Other, SomePart};\n"),
        ("src/places.rs", "fn program(s: &Structure) { s.add(mr_parts::parts::SomePart); }\n"),
        ("src/groups.rs", "use mr_parts::parts::{Other, SomePart};\n"),
        ("src/others.rs", "use mr_parts::parts::{Other, SomePartOther};\n"),
    ] {
        let file = tree.join(PARTS).join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let mut v = violations_typed(&tree, None, &[]);
    v.sort();
    let named = |f: &str| format!("crates/mr-parts/{f} names components/some_part");
    assert_eq!(v, [named("programs/reaches.rs"), named("src/groups.rs"), named("src/places.rs"), named("src/says.rs"), named("tests/reaches.rs")]);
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

/// What a part never reaches for: files, the environment, the clock and the network. Camera, time
/// and the world enter through the boundary, and nothing reaches a node by another route.
const NOT_IN_A_PART: &[&str] =
    &["std::fs", "std::env", "std::time", "std::net", "SystemTime", "Instant", "wgpu"];

/// The text with every item under `#[cfg(test)]` (up to its `;` or its closing brace) blanked,
/// the lines kept.
fn without_test_items(code: &str) -> String {
    let mut c: Vec<char> = code.chars().collect();
    let attr: Vec<char> = "#[cfg(test)]".chars().collect();
    let mut i = 0;
    while i + attr.len() <= c.len() {
        if c[i..i + attr.len()] != attr[..] {
            i += 1;
            continue;
        }
        let (mut j, mut depth) = (i + attr.len(), 0);
        while j < c.len() {
            match c[j] {
                '{' => depth += 1,
                '}' => depth -= 1,
                ';' if depth == 0 => break,
                _ => {}
            }
            if depth == 0 && c[j] == '}' {
                break;
            }
            j += 1;
        }
        for k in i..(j + 1).min(c.len()) {
            if c[k] != '\n' {
                c[k] = ' ';
            }
        }
        i = j + 1;
    }
    c.into_iter().collect()
}

/// The paths a `use` tree names, groups expanded (`std::{fs, io::{self}}` is `std::fs` and
/// `std::io::self`); spaces around `::`, braces and commas are already removed.
fn use_paths(tree: &str) -> Vec<String> {
    let (mut items, mut depth, mut from) = (vec![], 0, 0);
    for (i, ch) in tree.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => {
                items.push(&tree[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    items.push(&tree[from..]);
    let mut out = vec![];
    for item in items.into_iter().filter(|i| !i.is_empty()) {
        match item.find('{') {
            Some(open) => {
                let inner = &item[open + 1..item.rfind('}').unwrap_or(item.len())];
                out.extend(use_paths(inner).into_iter().map(|p| format!("{}{p}", &item[..open])));
            }
            None => out.push(item.split(" as ").next().unwrap_or(item).to_string()),
        }
    }
    out
}

/// The `use` statements of the code: the line each starts on and the paths it names.
fn imports_of(code: &str) -> Vec<(usize, Vec<String>)> {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = vec![];
    for (at, _) in code.match_indices("use ") {
        if code[..at].ends_with(ident) {
            continue;
        }
        let Some(end) = code[at..].find(';') else { continue };
        let mut tree = code[at + 4..at + end].split_whitespace().collect::<Vec<_>>().join(" ");
        for glue in ["::", "{", "}", ","] {
            tree = tree.replace(&format!(" {glue}"), glue).replace(&format!("{glue} "), glue);
        }
        let line = code[..at].matches('\n').count() + 1;
        out.push((line, use_paths(tree.trim_start_matches("::"))));
    }
    out
}

/// The places in the non-test code under `dir` (a file's code ends at its `#[cfg(test)]`) saying
/// one of [`NOT_IN_A_PART`] as a whole word: one sentence each, naming file, line, word and why.
fn reached_in(dir: &Path) -> Vec<String> {
    let mut out = vec![];
    let mut all = vec![];
    files(dir, false, &mut all);
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    for file in all.iter().filter(|f| f.extension().is_some_and(|e| e == "rs")) {
        if file.components().any(|c| c.as_os_str() == "tests") {
            continue;
        }
        let text = fs::read_to_string(file).unwrap_or_default();
        let code = without_test_items(&code_of(&text));
        let why = "a part reaches nothing past the boundary (camera, time and the world enter \
                   through it, and a part requests no loading)";
        for (n, paths) in imports_of(&code) {
            for w in NOT_IN_A_PART.iter().filter(|w| w.contains("::")) {
                if paths.iter().any(|p| p == w || p.starts_with(&format!("{w}::"))) {
                    out.push(format!("{}:{n}: {w}: {why}", file.display()));
                }
            }
        }
        for (n, line) in code.lines().enumerate() {
            for w in NOT_IN_A_PART {
                let whole = line.match_indices(w).any(|(i, _)| {
                    !line[..i].ends_with(ident) && !line[i + w.len()..].starts_with(ident)
                });
                if whole {
                    out.push(format!("{}:{}: {w}: {why}", file.display(), n + 1));
                }
            }
        }
    }
    out
}

#[test]
fn no_part_reaches_for_files_the_environment_the_clock_or_the_network() {
    for kind in ["components", "nodes", "edges"] {
        let said = reached_in(&root().join(PARTS).join(kind));
        assert!(said.is_empty(), "{kind} reach past the boundary:\n{}", said.join("\n"));
    }
    // Caught when reached: a component reading the clock.
    let planted = root().join("target/binding/clock");
    let _ = fs::remove_dir_all(&planted);
    fs::create_dir_all(planted.join("grain")).unwrap();
    fs::write(
        planted.join("grain/mod.rs"),
        "fn jitter() -> u64 { std::time::Instant::now().elapsed().as_nanos() as u64 }\n\
         #[cfg(test)]\nmod tests { fn t() { let _ = std::fs::read(\"x\"); } }\n",
    )
    .unwrap();
    let named = reached_in(&planted);
    assert_eq!(named.len(), 2, "{named:?}");
    assert!(named.iter().all(|m| m.contains("grain/mod.rs:1:") && m.contains("past the boundary")));
    assert!(named.iter().any(|m| m.contains("std::time")) && named.iter().any(|m| m.contains("Instant")));
    // Caught when imported in a group, nested or over lines; an item under cfg(test) is skipped
    // and the code after it is not; the graphics API is not a part's either.
    let planted = root().join("target/binding/grouped");
    let _ = fs::remove_dir_all(&planted);
    fs::create_dir_all(planted.join("grain")).unwrap();
    fs::write(
        planted.join("grain/mod.rs"),
        "use std::{fs, sync::Arc};\n\
         use std::{\n    sync::Mutex,\n    io::{self, Read},\n    net::{TcpStream},\n};\n\
         #[cfg(test)]\nuse std::env;\n\
         #[cfg(test)]\nmod tests {\n    use std::time::Duration;\n}\n\
         use std::{sync::mpsc, env as vars};\n\
         fn device(d: &wgpu::Device) {}\n\
         use std::{io::{Write}, sync::Arc as Shared};\n",
    )
    .unwrap();
    let named = reached_in(&planted);
    let at = |line: &str, w: &str| named.iter().any(|m| m.contains(&format!("mod.rs:{line}: {w}:")));
    assert!(at("1", "std::fs") && at("2", "std::net") && at("13", "std::env"), "{named:?}");
    assert!(at("14", "wgpu"), "{named:?}");
    assert_eq!(named.len(), 4, "{named:?}");
}

/// The script making a new part knows every kind of part the library finds
/// (`mr_parts::KINDS`, which the build script writes from its own list).
#[test]
fn the_new_part_script_knows_every_kind_of_part() {
    let script = fs::read_to_string(root().join("scripts/new_component.py")).unwrap();
    let line = script.lines().find(|l| l.starts_with("KINDS = ")).expect("KINDS in scripts/new_component.py");
    let mut said: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
    let mut kinds = mr_parts::KINDS.to_vec();
    said.sort();
    kinds.sort();
    assert_eq!(said, kinds, "scripts/new_component.py: {line}");
}
