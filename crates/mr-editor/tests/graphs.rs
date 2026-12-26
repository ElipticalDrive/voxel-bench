//! The graphs kept as source (`graphs/`), every one built in one build: each runs breaking no
//! rule (its picture is given no score), stands for a structure of its own, and is in the index
//! as it stands; a set is listed from its index and its sources alone, nothing built, one the
//! index is not of said so; and a graph opened is a copy, its file never written.
use std::{fs, path::{Path, PathBuf}, sync::OnceLock};

use mr_core::{BuiltStructure, structure::NodeSpec};
use mr_editor::{
    App,
    choose::{self, Of},
    command::{Command, Which},
    describe::Described,
    doc::{Document, Edit},
    editor::Editor,
    graphs::{self, Set},
    session::Launch,
};

/// The structures the graphs build, built once for every test here.
fn built() -> &'static [(String, BuiltStructure)] {
    static BUILT: OnceLock<Vec<(String, BuiltStructure)>> = OnceLock::new();
    BUILT.get_or_init(|| graphs::set().structures().unwrap_or_else(|e| panic!("{e}")))
}

/// The index holds what the graphs are made of as they stand, and each says what it is.
#[test]
fn the_index_is_of_the_graphs_as_they_stand() {
    let set = graphs::set();
    let library = Described::new(&mr_parts::library());
    let now = set.index(&library, built()).unwrap();
    let kept = fs::read_to_string(set.dir.join(graphs::FILE)).unwrap_or_default().replace("\r\n", "\n");
    assert!(kept == now, "graphs/{} is not of the graphs as they stand: run `multirenderer graphs index`", graphs::FILE);
    assert_eq!(built().len(), set.graphs().len());
    for path in set.graphs() {
        let head = set.head(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(!head.description.is_empty(), "{}: no leading comment saying what it is", path.display());
    }
}

/// Every graph compiles and runs, the world it is fed changing every frame. What its picture is
/// worth is nobody's to say here.
#[test]
fn every_graph_runs() {
    let ran = mr_testing::run_changing(built());
    let failed: Vec<&String> = ran.iter().filter_map(|r| r.as_ref().err()).collect();
    assert!(failed.is_empty(), "{failed:#?}");
    assert!(ran.iter().filter(|r| matches!(r, Ok(true))).count() >= 2, "hardly one ran");
}

/// A graph that is another, or a shipped program, but for components, places and knobs is an edit
/// of it, not one of its own.
#[test]
fn no_two_graphs_nor_a_shipped_program_stand_for_one_structure() {
    let all = [mr_testing::shipped(), built().to_vec()].concat();
    let same = mr_testing::same_structures(&all);
    assert!(same.is_empty(), "one structure, two programs: {same:?}");
}

/// A directory of graphs of the test's own, empty.
fn made(name: &str) -> Set {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("graphs-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Set { dir }
}

/// What the index says is what it was made from, read back, though the source could not be built;
/// a source changed since, or not in the index, says so.
#[test]
fn a_graph_is_read_from_its_index_and_leading_comment_nothing_built() {
    let set = made("read");
    let library = Described::new(&mr_parts::library());
    let shipped = mr_testing::shipped();
    let (_, graph) = shipped.iter().max_by_key(|(_, g)| g.nodes.len()).unwrap();
    let path = set.dir.join("one.rs");
    fs::write(&path, "//! What it is.\n//! And more.\nno Rust at all\n").unwrap();
    let index = set.index(&library, &[("one".into(), graph.clone())]).unwrap();
    fs::write(set.dir.join(graphs::FILE), index).unwrap();
    let head = set.head(&path).unwrap();
    assert_eq!(head.description, "What it is.\nAnd more.");
    assert_eq!(head.of, Of::Index(graphs::MadeOf::of(&library, graph)));
    fs::write(&path, "//! Another.\n").unwrap();
    assert!(set.head(&path).unwrap_err().contains("changed since it was indexed"));
    let other = set.dir.join("other.rs");
    fs::write(&other, "//! New.\n").unwrap();
    assert!(set.head(&other).unwrap_err().contains("not in the index"));
}

/// A graph that does not build is named by its file and line, beside one that does.
#[test]
fn a_graph_that_does_not_build_is_named_by_its_file() {
    let set = made("broken");
    fs::write(set.dir.join("good.rs"), mr_parts::programs()[0].text).unwrap();
    assert_eq!(set.structures().unwrap()[0].1, mr_parts::programs()[0].built().unwrap());
    fs::write(set.dir.join("bad.rs"), "pub struct Renderer;\nfn wrong() -> u32 { \"text\" }\n").unwrap();
    let said = set.structures().unwrap_err();
    assert!(said.contains("bad.rs:2:") && !said.contains("good.rs"), "{said}");
}

/// Every word typed narrows the list to the graphs saying it or made of it.
#[test]
fn the_list_is_filtered_by_what_a_graph_is_made_of() {
    let set = graphs::set();
    let all = set.listed("");
    assert_eq!(all.len(), set.graphs().len());
    assert!(all.iter().all(|e| e.no.is_none() && !e.kinds.is_empty() && e.nodes.is_some()), "{all:#?}");
    let made = &built()[0].1.nodes[0].component;
    let with = built().iter().filter(|(_, g)| g.nodes.iter().any(|n| n.component == *made)).count();
    assert!(set.listed(made).len() >= with && with > 0);
    assert!(set.listed("no such words in any graph").is_empty());
}

/// Opened by its path or picked, a graph is a copy of no file: saving it onto its own is refused,
/// its file as it was.
#[test]
fn a_graph_opened_is_a_copy_and_its_file_stays() {
    let path = graphs::set().graphs().remove(0);
    let before = fs::read(&path).unwrap();
    let mut e = Editor::launched(Launch::TestThread);
    for command in [Command::Open { path: path.display().to_string(), beside: false }, Command::OpenCopy(path.display().to_string())] {
        e.push(command);
        let refused = e.settle();
        assert!(refused.is_empty(), "{refused:?}");
        let doc = &e.shown().unwrap().doc;
        assert_eq!((&doc.path, doc.graph()), (&None, &built()[0].1));
        e.push(Command::SaveAs(path.display().to_string()));
        assert!(e.settle().iter().any(|r| r.contains("a copy never writes it")));
    }
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(choose::head(&path).is_ok());
}

/// Named to the editor as it starts, by a path from another directory, with settings kept or none,
/// a graph is a copy all the same: a knob set and saved writes nothing. Nor does any copy write a
/// graph, of this set or of another known by its index.
#[test]
fn a_graph_named_at_the_start_is_a_copy_and_no_save_writes_a_graph() {
    let library = mr_parts::library();
    let knob = |n: &NodeSpec| {
        let knobs = (library.listed(&n.component)?.1)().knobs;
        let k = knobs.iter().find(|k| k.default.is_some())?;
        Some((n.id.clone(), k.name.to_string(), k.default))
    };
    let of = |(name, graph): &(String, BuiltStructure)| graph.nodes.iter().find_map(knob).map(|k| (name.clone(), k));
    let (name, (id, knob, value)) = built().iter().find_map(of).expect("a graph with a knob");
    let path = Path::new("../../graphs").join(format!("{name}.rs"));
    let before = fs::read(&path).unwrap();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("graphs-kept");
    let _ = fs::remove_dir_all(&dir);
    let mut app = App::kept(&[path.display().to_string()], None, dir, Launch::TestThread);
    let e = &mut app.editor;
    assert!(e.settle().is_empty());
    assert_eq!(e.shown().unwrap().doc.path, None);
    e.push(Command::Edit(Which::Shown, Edit::SetKnob { id, knob, value }));
    assert!(e.settle().is_empty());
    assert!(e.shown().unwrap().doc.dirty());
    e.push(Command::Save);
    assert!(e.settle().iter().any(|r| r.contains("save it as one")));
    let mut others = graphs::set().graphs().into_iter();
    let another = others.find(|p| !p.ends_with(format!("{name}.rs"))).unwrap();
    let kept = fs::read(&another).unwrap();
    e.push(Command::SaveAs(another.display().to_string()));
    assert!(e.settle().iter().any(|r| r.contains("a copy never writes it")));
    assert_eq!((fs::read(&path).unwrap(), fs::read(&another).unwrap()), (before.clone(), kept));

    let set = made("elsewhere");
    let other = set.dir.join("one.rs");
    fs::write(&other, &before).unwrap();
    assert_eq!(Document::unbuilt(&other).unwrap().path, Some(other.clone()));
    let index = set.index(&Described::new(&library), &[("one".into(), built()[0].1.clone())]);
    fs::write(set.dir.join(graphs::FILE), index.unwrap()).unwrap();
    assert_eq!(Document::unbuilt(&other).unwrap().path, None);
}
