//! The naming rule of the binding tests, shared by `binding.rs` (over the whole tree) and
//! `component.rs` (for one part): code outside a part's directory never names it (an edge type
//! may be named by components, node types, worlds, renderers' sources and the generators an edge
//! type supplies (in its `generators/`, components as any), an API by components
//! and edge types, a node type by renderers' sources and by the components of that type,
//! generators among them, as the library finds their types).
//! "Names" means, in code (comments and text for people left out, see [`code_of`]): the string
//! `"name"`, or `name` joined to a path by `::`, or a component's Rust value (`parts::Name`).
// Each test binary including this module uses a part of it.
#![allow(dead_code)]
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
pub const PARTS: &str = "crates/mr-parts";
/// Not code of the tree: build output, local notes, editor state, run data.
pub const SKIP: &[&str] = &[
    ".git", "target", "notes", ".agent", ".claude", ".idea", "runs", "plans",
];
/// Code of the tree that is not ours: third-party crates, patched copies (vendor/README.md).
/// Copied with the tree (it builds from them), never scanned.
pub const THIRD_PARTY: &[&str] = &["vendor"];
/// Not code: documentation and tours (data, which may name components), lock files,
/// licences, images.
pub const NOT_CODE: &[&str] = &["md", "tour", "lock", "ppm", "png", "txt"];

/// The renderers written as Rust programs, those built into the library and the graphs kept as
/// source: they say by
/// name which components they are made of (a string handed to `mr_core::Structure`); a path into
/// a part is no name and is held against them as against any code, but for an edge type's
/// ([`SOURCES`]).
pub const PROGRAMS: &[&str] = &["crates/mr-parts/programs", "graphs"];

/// The renderers' sources besides [`PROGRAMS`]: those the tests build through a host. A source
/// may define components of its own, which name the edge types of their ports and their node type
/// as a component of the library does; so a source may name both.
pub const SOURCES: &[&str] = &["crates/mr-parts/tests/sources"];

/// Whether `file` (its path in the tree) is test code, read as a program is: tests state
/// structures, as programs do, so they say the names of the parts in them as strings.
fn states_structures(file: &Path) -> bool {
    let at: Vec<&str> = file.iter().filter_map(|c| c.to_str()).collect();
    matches!(at[..], ["crates", _, "tests", ..] | ["crates", "mr-testing", ..] | [.., "linked.rs"])
}

pub fn root() -> PathBuf {
    fs::canonicalize(ROOT).unwrap()
}

/// The parts under `root`: (kind directory, name, part directory).
pub fn parts(root: &Path) -> Vec<(&'static str, String, PathBuf)> {
    let mut out = vec![];
    for &kind in mr_parts::KINDS {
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

pub fn files(dir: &Path, top: bool, out: &mut Vec<PathBuf>) {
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

/// The code of `text`, lexed: comments (`//` to the line's end, `/* */`) dropped, and string
/// literals holding text for people (any space in them: a sentence, a hint, a label) emptied;
/// a literal of one word (a key, a path) is code and kept. Raw strings, escapes and character
/// literals are read as Rust reads them, which covers the tree's languages.
pub fn code_of(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    let at = |i: usize, s: &str| s.chars().enumerate().all(|(k, x)| c.get(i + k) == Some(&x));
    while i < c.len() {
        if at(i, "//") {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if at(i, "/*") {
            let (mut depth, start) = (0, i);
            while i < c.len() {
                if at(i, "/*") {
                    depth += 1;
                    i += 2;
                } else if at(i, "*/") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            // Its lines kept, so a line of the rest stays where it was.
            out.extend(c[start..i].iter().filter(|x| **x == '\n'));
        } else if c[i] == '\'' && (c.get(i + 1) == Some(&'\\') || c.get(i + 2) == Some(&'\'')) {
            // A character literal (a lifetime goes on as code).
            let from = i + 2 + (c[i + 1] == '\\') as usize;
            let end = (from..c.len()).find(|&k| c[k] == '\'').unwrap_or(c.len() - 1);
            out.extend(&c[i..=end]);
            i = end + 1;
        } else if c[i] == '"'
            || c[i] == 'r'
                && matches!(c.get(i + 1), Some('"' | '#'))
                && (i == 0 || !c[i - 1].is_alphanumeric() && c[i - 1] != '_')
        {
            let raw = c[i] == 'r';
            let mut j = i + raw as usize;
            let hashes = c[j..].iter().take_while(|x| **x == '#').count();
            if raw && c.get(j + hashes) != Some(&'"') {
                out.push(c[i]);
                i += 1;
                continue;
            }
            j += hashes + 1;
            let start = j;
            while j < c.len() {
                if !raw && c[j] == '\\' {
                    j += 2;
                } else if c[j] == '"'
                    && c[j + 1..].iter().take(hashes).filter(|x| **x == '#').count() == hashes
                {
                    break;
                } else {
                    j += 1;
                }
            }
            let inner: String = c[start..j.min(c.len())].iter().collect();
            if inner.chars().any(char::is_whitespace) {
                out.push_str("\"\"");
                out.extend(inner.chars().filter(|x| *x == '\n'));
            } else {
                out.push('"');
                out.push_str(&inner);
                out.push('"');
            }
            i = j + 1 + hashes;
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

pub fn names(code: &str, name: &str) -> bool {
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

/// Whether `code` names the component `name` as the Rust value a program places
/// (`parts::Value`, alone or in a group in braces).
pub fn names_value(code: &str, name: &str) -> bool {
    let value: String = name.split('_').map(|w| w[..1].to_uppercase() + &w[1..]).collect();
    code.split("parts::").skip(1).any(|after| {
        let named = after.strip_prefix('{').map_or(after, |g| g.split('}').next().unwrap_or(g));
        let mut words = named.split(|c: char| !c.is_ascii_alphanumeric());
        if after.starts_with('{') { words.any(|w| w == value) } else { words.next() == Some(&value) }
    })
}

/// Every file under `root` that names a part it may not name.
pub fn violations(root: &Path) -> Vec<String> {
    violations_of(root, None)
}

/// Each component of the library with the name of its node type (those of a type).
pub fn types() -> Vec<(&'static str, &'static str)> {
    let made = mr_parts::library().made();
    made.parts.iter().filter_map(|p| Some((p.name, made.type_name(p)?))).collect()
}

/// [`violations`] that concern the part `only` (kind directory, name) alone, if given: its own
/// files naming another part, and other files naming it. Only the files of the tree are read,
/// no part built, so it takes a fraction of a second.
pub fn violations_of(root: &Path, only: Option<(&str, &str)>) -> Vec<String> {
    violations_typed(root, only, &types())
}

/// [`violations_of`] with the components' node types `types` (component, type).
pub fn violations_typed(root: &Path, only: Option<(&str, &str)>, types: &[(&str, &str)]) -> Vec<String> {
    let parts = parts(root);
    let mine = only.map(|(k, n)| root.join(PARTS).join(k).join(n));
    let mut all = vec![];
    files(root, true, &mut all);
    let mut out = vec![];
    for file in &all {
        let own = mine.as_ref().is_none_or(|d| file.starts_with(d));
        let mut code = code_of(&fs::read_to_string(file).unwrap_or_default());
        if PROGRAMS.iter().any(|p| file.starts_with(root.join(p))) || states_structures(file.strip_prefix(root).unwrap()) {
            code = code.replace('"', " ");
        }
        for (kind, name, dir) in &parts {
            if !own && only.is_some_and(|o| o != (*kind, name.as_str())) {
                continue;
            }
            let under = |k: &str| file.starts_with(root.join(PARTS).join(k));
            let source = PROGRAMS.iter().chain(SOURCES).any(|p| file.starts_with(root.join(p)));
            // A generator an edge type supplies is a component: it names its ports' edge types.
            let within = file.strip_prefix(root.join(PARTS).join("edges")).unwrap_or(Path::new(""));
            let generator = within.iter().skip_while(|c| *c != "generators").nth(1).and_then(|c| c.to_str());
            let user = match *kind {
                "edges" => under("components") || under("nodes") || under("worlds") || source || generator.is_some(),
                "apis" => under("components") || under("edges"),
                "nodes" => source || types.iter().any(|(c, t)| t == name && (generator == Some(c) || file.starts_with(root.join(PARTS).join("components").join(c)))),
                _ => false,
            };
            // A component's Rust value is its name too, said by what states structures alone.
            let says = source || states_structures(file.strip_prefix(root).unwrap());
            let value = *kind == "components" && !says && names_value(&code, name);
            if !file.starts_with(dir) && !user && (names(&code, name) || value) {
                out.push(format!(
                    "{} names {kind}/{name}",
                    file.strip_prefix(root).unwrap().display()
                ));
            }
        }
    }
    out
}

