//! What every thing of a kind must keep, and what holds it to that: the form of the contract
//! tables (`tests/contract.rs` of mr-parts, and of mr-editor for its own kinds) and the
//! questions their tests put to them. A statement stands in one place: in the Rust type where a
//! type can force it, else as a [`Promise`], which cites a rule of the specification by its id or,
//! where no rule says it, says it itself. `scripts/contract.py` prints a kind, and lists what
//! nothing holds. The work of a table is one entry per kind and per promise, never one per
//! thing, nor per pair of things.
use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use mr_core::{BuiltStructure, Library};
use mr_parts::World;

/// What the kinds' things are found in.
#[derive(Clone)]
pub struct Seen {
    /// The library: components, node types, APIs, and the edge types their ports are of.
    pub library: Library,
    /// The worlds, by name.
    pub worlds: Vec<(&'static str, World)>,
    /// The structures, by name.
    pub structures: Vec<(String, BuiltStructure)>,
}

impl Seen {
    /// All that is shipped.
    pub fn shipped() -> Seen {
        Seen { library: mr_parts::library(), worlds: mr_parts::worlds(), structures: crate::shipped() }
    }
}

/// A thing of a kind: its name, for reports, and its declaration.
pub struct Thing {
    /// What it is called.
    pub name: String,
    value: Box<dyn Any>,
}

impl Thing {
    /// The thing `name`, declared by `value`.
    pub fn new(name: impl ToString, value: impl Any) -> Thing {
        Thing { name: name.to_string(), value: Box::new(value) }
    }
    /// Its declaration, a `T` as its kind's [`Kind::all`] made it.
    pub fn of<T: Any>(&self) -> &T {
        self.value.downcast_ref().unwrap_or_else(|| panic!("{} is no {}", self.name, std::any::type_name::<T>()))
    }
}

/// A kind of thing.
pub struct Kind {
    /// What it is called.
    pub name: &'static str,
    /// The Rust path of the type declaring one.
    pub ty: &'static str,
    /// The directory of the library whose subdirectories are its things
    /// ([`mr_parts::KINDS`]); empty: none is.
    pub dir: &'static str,
    /// The other types of the core's model its declaration is made of, by name.
    pub made_of: &'static [&'static str],
    /// Every thing of the kind.
    pub all: fn(&Seen) -> Vec<Thing>,
    /// What each must keep.
    pub promises: &'static [Promise],
}

/// One thing kept, by whom, and what holds it.
pub struct Promise {
    /// The rule of the specification saying it, by its id; empty where none does.
    pub rule: &'static str,
    /// What is kept, in words, where no rule says it; else empty.
    pub says: &'static str,
    /// Who must keep it.
    pub by: By,
    /// What holds it.
    pub held: Held,
}

/// Who must keep a promise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// Whoever writes a thing of the kind.
    Author,
    /// Whoever writes a program.
    Program,
    /// The core, of every thing of the kind.
    Core,
}

/// What holds a promise.
pub enum Held {
    /// The compiler, by the type or its member at this path.
    Type(&'static str),
    /// The library's build script, which stops saying these words.
    Build(&'static str),
    /// Asked here of every thing of the kind.
    Walk {
        /// Why a thing does not keep it.
        ask: fn(&Seen, &Thing) -> Result<(), String>,
        /// A thing that does not, and what it stands in.
        planted: fn() -> (Seen, Thing),
    },
    /// The system, refusing what does not keep it.
    Refusal {
        /// When it is refused.
        when: When,
        /// The function refusing it, by its path.
        by: &'static str,
        /// Every refusal of what is seen, as that function's caller gives them.
        ask: fn(&Seen) -> Vec<String>,
        /// What holds a thing that does not keep it. Where making one panics, that is the refusal.
        planted: fn() -> Seen,
        /// Words of the refusal of what is planted: one for another reason proves nothing.
        said: &'static str,
    },
    /// The test `FILE::NAME`, of a file of some crate's `tests/`.
    Test(&'static str),
    /// Whoever reviews the change: no code can tell.
    Review,
    /// Nothing yet.
    Nothing,
    /// Nothing, and the code as it is does not keep it.
    Untrue,
}

/// When the system refuses a thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// As its declaration is made, by a panic.
    Declared,
    /// As the library is read.
    Listed,
    /// Before anything is checked with it.
    Checked,
    /// As a structure holding it is compiled.
    Compiled,
}

/// The promise the rule `id` of the specification states.
pub const fn rule(id: &'static str, by: By, held: Held) -> Promise {
    Promise { rule: id, says: "", by, held }
}

/// The promise `says`, which no rule states.
pub const fn says(says: &'static str, by: By, held: Held) -> Promise {
    Promise { rule: "", says, by, held }
}

impl Promise {
    /// What a report calls it.
    fn named(&self) -> &str {
        if self.rule.is_empty() { self.says } else { self.rule }
    }
}

/// What of `seen` does not keep its kind's promises, asked of every thing by every
/// [`Held::Walk`]; a kind nothing is found of is named too, as its walks would ask nothing.
pub fn broken(kinds: &[Kind], seen: &Seen) -> Vec<String> {
    let mut out = vec![];
    for kind in kinds {
        let all = (kind.all)(seen);
        if all.is_empty() {
            out.push(format!("{}: nothing of the kind is found", kind.name));
        }
        for p in kind.promises {
            let Held::Walk { ask, .. } = p.held else { continue };
            out.extend(all.iter().filter_map(|t| Some(format!("{} `{}`: {}: {}", kind.name, t.name, p.named(), ask(seen, t).err()?))));
        }
    }
    out
}

/// The holders of `kinds` that let their planted fault pass: a [`Held::Walk`] keeping it, a
/// [`Held::Refusal`] not refusing it, or not for the reason stated.
pub fn blind(kinds: &[Kind]) -> Vec<String> {
    let mut out = vec![];
    for (kind, p) in kinds.iter().flat_map(|k| k.promises.iter().map(move |p| (k, p))) {
        let why = match &p.held {
            Held::Walk { ask, planted } => {
                let (seen, thing) = planted();
                ask(&seen, &thing).is_ok().then(|| "the planted fault is kept".to_string())
            }
            Held::Refusal { ask, planted, said, .. } => {
                let refused = catch_unwind(AssertUnwindSafe(|| ask(&planted()))).unwrap_or_else(|p| vec![panicked(&*p)]);
                (said.is_empty() || !refused.iter().any(|r| r.contains(said))).then(|| format!("the planted fault is not refused saying `{said}`: {refused:#?}"))
            }
            _ => None,
        };
        out.extend(why.map(|why| format!("{}: {}: {why}", kind.name, p.named())));
    }
    out
}

fn panicked(p: &(dyn Any + Send)) -> String {
    p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
}

/// The repository's root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(at: impl AsRef<Path>) -> String {
    std::fs::read_to_string(&at).unwrap_or_else(|e| panic!("{}: {e}", at.as_ref().display()))
}

/// The `.rs` files under `dir`, each with its text.
fn sources(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let at = e.path();
        if at.is_dir() {
            out.extend(sources(&at));
        } else if at.extension().is_some_and(|x| x == "rs") {
            let text = read(&at);
            out.push((at, text));
        }
    }
    out
}

/// The words of `text`: its runs of letters, digits and `_`.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty())
}

/// Where in `text` the item `name` is declared by one of the keywords `by`.
fn declared(text: &str, by: &[&str], name: &str) -> Option<usize> {
    by.iter().find_map(|k| {
        let head = format!("{k} {name}");
        let ends = |at: usize| !text[at + head.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_');
        text.match_indices(&head).map(|(at, _)| at).find(|at| ends(*at))
    })
}

const TYPES: &[&str] = &["struct", "enum", "trait", "type"];

/// Whether `path` (`CRATE::..::ITEM`, or `..::TYPE::MEMBER`) names something `crates` hold: an
/// item of a type's name anywhere in its crate; a member in its type's declaration, or beside it;
/// any other in the file of its module.
fn exists(crates: &BTreeMap<String, Vec<(PathBuf, String)>>, path: &str) -> bool {
    let parts: Vec<&str> = path.split("::").collect();
    let [first, .., last] = parts[..] else { return false };
    let Some(files) = crates.get(first) else { return false };
    let upper = |s: &str| s.starts_with(|c: char| c.is_uppercase());
    let holder = parts[parts.len() - 2];
    if upper(holder) {
        return files.iter().filter_map(|(_, text)| Some((text, declared(text, TYPES, holder)?))).any(|(text, at)| {
            let body = text[at..].split("\n}").next().unwrap_or_default();
            words(body).any(|w| w == last) || declared(text, &["fn", "const"], last).is_some()
        });
    }
    let of_module = |at: &Path| holder == first || at.file_stem().is_some_and(|s| s == holder) || at.components().any(|c| c.as_os_str() == holder);
    let by = if upper(last) { [TYPES, &["const", "static"]].concat() } else { vec!["fn", "macro_rules!"] };
    files.iter().any(|(at, text)| (upper(last) || of_module(at)) && declared(text, &by, last).is_some())
}

/// Whether `test` (`FILE::NAME`) is a test the whole run runs, in some crate's `tests/`.
fn runs(test: &str) -> bool {
    let Some((file, name)) = test.split_once("::") else { return false };
    std::fs::read_dir(root().join("crates")).into_iter().flatten().flatten().any(|e| {
        let Ok(text) = std::fs::read_to_string(e.path().join("tests").join(format!("{file}.rs"))) else { return false };
        let Some(at) = declared(&text, &["fn"], name) else { return false };
        // Its attributes: the lines above it up to the end of the item before.
        let above = text[..at].lines().rev().take_while(|l| !l.starts_with('}'));
        let above: Vec<&str> = above.filter(|l| l.starts_with("#[")).collect();
        above.contains(&"#[test]") && !above.iter().any(|l| l.starts_with("#[ignore"))
    })
}

/// The rules of the specification, by id.
pub fn rules() -> BTreeSet<String> {
    let text = read(root().join("docs/target-architecture.spec"));
    let id = |l: &str| {
        let (id, who) = (l.split_whitespace().next()?, l.split_whitespace().nth(1)?);
        let named = id.starts_with(|c: char| c.is_ascii_uppercase()) && id.contains(|c: char| c.is_ascii_digit());
        (!l.starts_with(char::is_whitespace) && named && (who == "p" || who == "o" || who.starts_with("o:"))).then(|| id.to_string())
    };
    text.lines().filter_map(id).collect()
}

/// What `kinds` point at that is not there: a type, a function, a test, a rule or words of the
/// build script, each by its text; a promise said both by a rule and in words, or by neither; two
/// kinds of one name, or a kind promising one thing twice; and a part of the library named.
pub fn astray(kinds: &[Kind]) -> Vec<String> {
    let mut out = vec![];
    let named = |dir: PathBuf| (dir.file_name().expect("a crate's name").to_string_lossy().replace('-', "_"), dir);
    let crates = std::fs::read_dir(root().join("crates")).expect("the crates").flatten().map(|e| named(e.path()));
    let crates: BTreeMap<_, _> = crates.map(|(name, dir)| (name, sources(&dir.join("src")))).collect();
    let (rules, build) = (rules(), read(root().join("crates/mr-parts/build.rs")));
    let parts: BTreeSet<&str> = mr_parts::PARTS.iter().map(|p| p.name).collect();
    for (i, kind) in kinds.iter().enumerate() {
        let mut say = |why: String| out.push(format!("{}: {why}", kind.name));
        if kinds[..i].iter().any(|k| k.name == kind.name) {
            say("two kinds are named so".into());
        }
        if !exists(&crates, kind.ty) {
            say(format!("no type `{}`", kind.ty));
        }
        for (k, p) in kind.promises.iter().enumerate() {
            let at = p.named();
            if p.rule.is_empty() == p.says.is_empty() {
                say(format!("`{}`, `{}`: a promise is said by a rule or in words", p.rule, p.says));
            }
            if !p.rule.is_empty() && !rules.contains(p.rule) {
                say(format!("no rule `{}`", p.rule));
            }
            if kind.promises[..k].iter().any(|q| q.named() == at) {
                say(format!("{at}: promised twice"));
            }
            match &p.held {
                Held::Type(path) if !exists(&crates, path) => say(format!("{at}: no `{path}`")),
                Held::Refusal { by, .. } if !exists(&crates, by) => say(format!("{at}: no `{by}`")),
                Held::Test(test) if !runs(test) => say(format!("{at}: no test `{test}`")),
                Held::Build(words) if !build.contains(words) => say(format!("{at}: the build says no `{words}`")),
                _ => {}
            }
            let held = match &p.held {
                Held::Type(s) | Held::Build(s) | Held::Test(s) | Held::Refusal { by: s, .. } => s,
                _ => "",
            };
            let texts = [kind.name, kind.ty, p.says, held];
            for part in texts.iter().flat_map(|t| words(t)).filter(|w| parts.contains(w)) {
                say(format!("{at}: it names the part `{part}`"));
            }
        }
    }
    out
}

/// What belongs to no kind of `kinds`, or to two: a directory of parts of the library
/// ([`mr_parts::KINDS`]), a struct or trait of the core's model; and what a kind says it is made
/// of that is none.
pub fn homeless(kinds: &[Kind]) -> Vec<String> {
    let mut out = vec![];
    let mut placed = |what: &str, n: usize| {
        if n != 1 {
            out.push(format!("{what} belongs to {n} kinds, not one"));
        }
    };
    for dir in mr_parts::KINDS {
        placed(&format!("the directory `{dir}`"), kinds.iter().filter(|k| k.dir == *dir).count());
    }
    let model = sources(&root().join("crates/mr-core/src/model"));
    let item = |l: &str| {
        let rest = l.strip_prefix("pub struct ").or_else(|| l.strip_prefix("pub trait "))?;
        words(rest).next().map(str::to_string)
    };
    let types: BTreeSet<String> = model.iter().flat_map(|(_, text)| text.lines().filter_map(item).collect::<Vec<_>>()).collect();
    assert!(types.len() > 40, "the core's model: {types:?}");
    let own = |k: &Kind, t: &str| usize::from(k.ty.strip_prefix("mr_core::") == Some(t)) + k.made_of.iter().filter(|m| **m == t).count();
    for t in &types {
        placed(&format!("the type `{t}` of the core's model"), kinds.iter().map(|k| own(k, t)).sum());
    }
    let gone = kinds.iter().flat_map(|k| k.made_of.iter().filter(|m| !types.contains(**m)).map(|m| format!("{}: made of `{m}`, no struct or trait of the core's model", k.name)));
    out.extend(gone);
    out
}
