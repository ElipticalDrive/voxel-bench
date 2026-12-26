//! The graphs kept as source (`graphs/` of the repository): Rust programs as the shipped ones
//! are, but built into nothing. Beside them stands an index ([`FILE`]) of what each is made of,
//! derived from the structures they build ([`Set::index`], every one in one build), so that
//! listing, searching and filtering them builds nothing. A graph is its file alone: what it says
//! of itself is its leading comment, read from the source.
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use mr_core::BuiltStructure;

use crate::{
    choose::{self, Entry, Group, Head},
    describe::Described,
};

/// The index's file, in the graphs' directory.
pub const FILE: &str = "index.txt";

/// The command writing the index.
const COMMAND: &str = "multirenderer graphs index";

/// What a program is made of, as lists show it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MadeOf {
    pub nodes: usize,
    /// Its kind at each of [`choose::RANKS`].
    pub kinds: Vec<String>,
    /// Each facet with its values ([`choose::facets_of`]).
    pub facets: Vec<(String, Vec<String>)>,
}

impl MadeOf {
    pub fn of(library: &Described, graph: &BuiltStructure) -> MadeOf {
        let facets = choose::facets_of(library, graph).into_iter().map(|(what, names)| (what.to_string(), names));
        MadeOf { nodes: graph.nodes.len(), kinds: choose::kinds(library, graph), facets: facets.collect() }
    }

    /// The facets in words, as [`choose::facts`] says them.
    pub fn said(&self) -> String {
        self.facets.iter().map(|(what, names)| format!("{what}: {}", names.join(", "))).collect::<Vec<_>>().join("; ")
    }
}

/// A graph as the index holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Indexed {
    /// The digest of the source it was made from ([`digest`]).
    pub source: String,
    pub made: MadeOf,
}

/// The digest of a source's text, its line ends apart.
fn digest(text: &str) -> String {
    format!("{:016x}", mr_parts::host::hash(&text.replace("\r\n", "\n")))
}

/// A directory of graphs.
#[derive(Clone, Debug)]
pub struct Set {
    pub dir: PathBuf,
}

/// Whether `path` is a graph of a set, wherever that lies: of the repository's ([`set`]), or of one
/// known by the index beside it naming it (another checkout's). Such a file is opened as a copy and
/// never written.
pub fn kept(path: &Path) -> bool {
    let Some(name) = path.file_stem().and_then(|n| n.to_str()) else { return false };
    let named = |dir: &Path| Set { dir: dir.into() }.read().is_ok_and(|all| all.contains_key(name));
    let beside = |p: PathBuf| p.extension().is_some_and(|x| x == "rs") && p.parent().is_some_and(named);
    set().holds(path) || path.canonicalize().is_ok_and(beside)
}

/// The set of the repository.
pub fn set() -> Set {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("the crate lies in crates/");
    Set { dir: root.join("graphs") }
}

impl Set {
    /// Its graphs, by name; none where it is not there.
    pub fn graphs(&self) -> Vec<PathBuf> {
        mr_parts::host::sources(&self.dir).unwrap_or_default()
    }

    /// Whether `path` is one of its graphs.
    pub fn holds(&self, path: &Path) -> bool {
        let full = |p: &Path| p.canonicalize().ok();
        path.extension().is_some_and(|x| x == "rs") && full(path).is_some_and(|p| p.parent().map(Path::to_path_buf) == full(&self.dir))
    }

    /// What the index says of each graph, by name.
    pub fn read(&self) -> Result<BTreeMap<String, Indexed>, String> {
        let path = self.dir.join(FILE);
        parsed(&fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?)
    }

    /// What the graph at `path` says of itself: its leading comment from its source, what it is
    /// made of from the index, nothing built; refused where the index is not of the source as
    /// it stands.
    pub fn head(&self, path: &Path) -> Result<Head, String> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let indexed = self.read()?.remove(&*name).ok_or_else(|| format!("not in the index: `{COMMAND}` puts it there"))?;
        if indexed.source != digest(&text) {
            return Err(format!("changed since it was indexed: `{COMMAND}` indexes it anew"));
        }
        let changed = fs::metadata(path).and_then(|m| m.modified()).ok();
        Ok(Head { changed, description: mr_parts::head_comment(&text).trim().into(), of: choose::Of::Index(indexed.made) })
    }

    /// Each graph's name and the structure it builds, every one built in one build
    /// ([`mr_parts::host::build_all`]); what is wrong with any, each a line naming its file.
    pub fn structures(&self) -> Result<Vec<(String, BuiltStructure)>, String> {
        let said = |d: Vec<mr_parts::host::Diagnostic>| d.iter().map(|d| d.to_string()).collect::<Vec<_>>().join("\n");
        let hosts = mr_parts::host::build_all(&self.dir).map_err(said)?;
        // Every one started before any is waited for.
        let started: Vec<_> = hosts.iter().map(|h| (h, mr_parts::host::start(h, &mr_core::Options::default()))).collect();
        let (mut good, mut bad) = (vec![], vec![]);
        for (host, worker) in &started {
            match worker.structure().wait().map_err(|f| f.to_string()).and_then(|r| r) {
                Ok(reported) => good.push((host.renderer(), reported.structure)),
                Err(why) => bad.push(format!("{}: {why}", host.source.display())),
            }
        }
        if bad.is_empty() { Ok(good) } else { Err(bad.join("\n")) }
    }

    /// The index of the graphs as they stand, given the structures they build
    /// ([`Set::structures`]): the text of [`FILE`].
    pub fn index(&self, library: &Described, structures: &[(String, BuiltStructure)]) -> Result<String, String> {
        let mut out = format!("# What each graph here is made of, derived from the structure it builds.\n# Written by `{COMMAND}`, never by hand.\n");
        for (name, graph) in structures {
            let path = self.dir.join(format!("{name}.rs"));
            let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let made = MadeOf::of(library, graph);
            write!(out, "\n{name}\n  source: {}\n  nodes: {}\n  kinds: {}\n", digest(&text), made.nodes, made.kinds.join(KIND)).expect("text");
            made.facets.iter().for_each(|(what, names)| writeln!(out, "  {what}: {}", names.join(", ")).expect("text"));
        }
        Ok(out)
    }

    /// Builds the graphs and writes the index; how many it is of.
    pub fn write(&self) -> Result<usize, String> {
        let structures = self.structures()?;
        let text = self.index(&Described::new(&mr_parts::library()), &structures)?;
        let path = self.dir.join(FILE);
        fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(structures.len())
    }

    /// The graphs with every word of `typed`, as the picker lists and filters them.
    pub fn listed(&self, typed: &str) -> Vec<Entry> {
        let library = Described::new(&mr_parts::library());
        let heads = self.graphs().into_iter().map(|p| (p.clone(), choose::head(&p))).collect();
        let all = [Group { entries: self.graphs().iter().map(|p| choose::file(p, &heads, &library)).collect(), ..Group::default() }];
        choose::filtered(&all, typed).into_iter().flat_map(|g| g.entries).collect()
    }
}

/// Between the kinds of a graph at each rank.
const KIND: &str = " | ";

/// The index's text, read.
fn parsed(text: &str) -> Result<BTreeMap<String, Indexed>, String> {
    let mut all: BTreeMap<String, Indexed> = BTreeMap::new();
    let mut name = None;
    for (k, line) in text.lines().enumerate().filter(|(_, l)| !l.is_empty() && !l.starts_with('#')) {
        let Some(said) = line.strip_prefix("  ") else {
            name = Some(line.to_string());
            all.insert(line.into(), Indexed { source: String::new(), made: MadeOf::default() });
            continue;
        };
        let bad = || format!("{FILE}: line {}: `{line}`", k + 1);
        let (what, value) = said.split_once(": ").ok_or_else(bad)?;
        let one = name.as_ref().and_then(|n| all.get_mut(n)).ok_or_else(bad)?;
        match what {
            "source" => one.source = value.into(),
            "nodes" => one.made.nodes = value.parse().map_err(|_| bad())?,
            "kinds" => one.made.kinds = value.split(KIND).map(str::to_string).collect(),
            _ => one.made.facets.push((what.into(), value.split(", ").map(str::to_string).collect())),
        }
    }
    Ok(all)
}

/// `path` as a list names it: from where this program was started, where it lies under that.
pub fn named(path: &Path) -> String {
    let here = std::env::current_dir().ok();
    here.and_then(|d| path.strip_prefix(d).ok()).unwrap_or(path).display().to_string()
}
