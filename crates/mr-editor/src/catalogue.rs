//! The library browsed: what it declares, as sections of groups of entries, filtered by words.
use std::path::{Path, PathBuf};

use mr_core::guard::{NODE_SCORES, Records};

use crate::{
    choose::{self, Entry, Group},
    describe::Described,
};

/// A section: its key and its groups.
pub(crate) type Section = (&'static str, Vec<Group>);

pub const COMPONENTS: &str = "components";
pub const TYPES: &str = "edge types";
pub(crate) const APIS: &str = "APIs";
pub const WORLDS: &str = "worlds";

/// Every component by node type, every edge type, API and world, those with each word of
/// `filter`.
pub fn sections(library: &Described, filter: &str) -> Vec<Section> {
    let one = |name: &str, entries: Vec<Entry>| vec![Group { name: name.into(), entries, ..Group::default() }];
    let entry = |name: &str, doc: String| Entry { key: name.into(), text: name.into(), doc, ..Entry::default() };
    let types = library.edge_types.iter().map(|t| entry(&t.name, t.said()));
    let apis = library.api_facts.iter().map(|a| entry(a.name, a.facts.join("; ")));
    let worlds = library.worlds.iter().map(|w| {
        let settings = w.settings.iter().map(|s| format!(" {}", s.name));
        entry(w.name, w.doc.to_string() + &settings.collect::<String>())
    });
    let all = [
        (COMPONENTS, choose::components(library, None, &|_| None)),
        (TYPES, one(TYPES, types.collect())),
        (APIS, one(APIS, apis.collect())),
        (WORLDS, one(WORLDS, worlds.collect())),
    ];
    all.into_iter().map(|(name, groups)| (name, choose::filtered(&groups, filter))).collect()
}

/// Where the shipped file or directory `name` is: beside the executable, else in the source tree
/// it was built from.
fn shipped(name: &str) -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|me| Some(me.parent()?.join(name)));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("a crate of the workspace");
    beside.filter(|p| p.exists()).unwrap_or_else(|| source.join(name))
}

/// The scores recorded.
pub struct Scores(Result<Records, String>);

impl Scores {
    /// As the repository's record has them, found as shipped files are (not by the directory
    /// the editor was started in).
    pub fn load() -> Scores {
        Scores(Records::load(&shipped(NODE_SCORES)))
    }

    pub fn parse(text: &str) -> Scores {
        Scores(Records::parse(text))
    }

    /// Those of `component`: each key and its outputs as recorded, a line each.
    pub fn of(&self, component: &str) -> Result<Vec<(&str, Vec<String>)>, &str> {
        let start = format!("{component} vs ");
        let records = self.0.as_ref().map_err(String::as_str)?;
        let mine = records.scores.iter().filter(|(key, _)| key.starts_with(&start));
        Ok(mine.map(|(key, outputs)| (key.as_str(), outputs.iter().map(|o| mr_core::guard::line(o).replace('\t', "  ")).collect())).collect())
    }
}
