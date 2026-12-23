//! A program's Rust source not built in, opened, runs in the worker of its host: what it shows
//! is what the same structure shows run here, its own component known to the editor. Its source
//! edited, the host is built anew and its worker swapped in once it gave a frame, the old one
//! giving frames until then, the knobs set live set again (said where its nodes no longer take
//! them); a source that does not build keeps the old one running, cargo's diagnostic its
//! reason. A structural edit of its document is refused, naming the line that made the node.
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use mr_core::{Graph, structure::Build};
use mr_editor::{
    boundary::Around,
    doc::{Document, Edit},
    said::Said,
    session::{Drive, Launch, Leaving, Session, State},
};

#[path = "../../mr-parts/tests/sources/own.rs"]
mod own;

const SIZE: [u32; 2] = [48, 30];

/// A copy of the test source with a component of its own, in a directory of its own.
fn scratch() -> PathBuf {
    // One place for every run, so its host is the one built before.
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("hosted");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("posterized.rs");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mr-parts/tests/sources/own.rs");
    fs::copy(source, &file).unwrap();
    file
}

/// Ticks `s` until `done`; what it said meanwhile.
fn until(s: &mut Session, drive: &Drive, what: &str, done: impl Fn(&Session) -> bool) -> Vec<Said> {
    let t = Instant::now();
    let mut said = vec![];
    while !done(s) {
        assert!(t.elapsed() < Duration::from_secs(400), "{what}: {}: {said:?}", s.state());
        s.tick(drive, &mut said);
        std::thread::sleep(Duration::from_millis(2));
    }
    said
}

/// The words of output `name` of what `s` shows.
fn words(s: &Session, name: &str) -> Vec<u32> {
    s.outputs().iter().find(|o| o.name == name).unwrap_or_else(|| panic!("no output `{name}`")).words.to_vec()
}

/// `posterized` is `image` taken to `levels` levels by the source's own code.
fn posterized(s: &Session, levels: u32) -> bool {
    let want: Vec<u32> = words(s, "image").iter().map(|w| own::level(f32::from_bits(*w), levels).to_bits()).collect();
    words(s, "posterized") == want
}

/// Writes `file` anew, `from` replaced by `to` in it; its time of change is later than before.
fn edit(file: &Path, from: &str, to: &str) {
    let text = fs::read_to_string(file).unwrap();
    assert!(text.contains(from), "{from}");
    std::thread::sleep(Duration::from_millis(20));
    fs::write(file, text.replacen(from, to, 1)).unwrap();
}

/// The node knob `knob` of node `node` of `g`.
fn knob(g: &Graph, node: &str, knob: &str) -> Option<f64> {
    g.nodes.iter().find(|n| n.id == node)?.knobs.iter().find(|k| k.0 == knob).map(|k| k.1)
}

#[test]
fn a_source_runs_in_its_host_and_is_swapped_anew_when_edited() {
    let file = scratch();
    let (mut doc, _) = Document::open(&file).unwrap();
    assert_eq!(doc.hosted(), Some(file.canonicalize().unwrap().as_path()));
    let here = mr_parts::assembled(|s| own::Renderer.build(s)).unwrap();
    assert_eq!(*doc.graph(), here.graph);
    let around = Around { world: mr_testing::worlds_chosen(&here.graph).first().map(|c| c.1.clone()), ..Around::default() };

    // A structural edit is refused at the line that made the node; a knob is taken.
    let text = fs::read_to_string(&file).unwrap();
    let line = text.lines().position(|l| l.contains("s.own_node(")).unwrap() + 1;
    let refused = doc.edit(&Edit::RemoveNode { id: "levels".into() }).unwrap_err();
    assert!(refused.contains(&format!("posterized.rs:{line}:")), "{refused}");
    let refused = doc.edit(&Edit::AddNode { id: "more".into(), component: "face_shade".into() }).unwrap_err();
    assert!(refused.starts_with(&file.canonicalize().unwrap().display().to_string()), "{refused}");

    // Run in its host's worker, it shows what the same structure shows run here.
    // Paused, each gives the first frame of its program and one asked for, of the size shown,
    // alone: the same frames.
    let drive = Drive { launch: Launch::TestThread, held: true, ..Drive::default() };
    let paused = Drive { paused: true, ..drive };
    let leaving = Leaving::default();
    let source = doc.take_source().expect("run by its host");
    let mut s = Session::hosted("posterized", source, &around, &paused, leaving.clone());
    let mut direct = Session::with_library("here", &here.graph, here.library.clone(), &around, &paused, leaving.clone());
    for s in [&mut s, &mut direct] {
        s.shown_at(SIZE);
        until(s, &paused, "a frame", |s| s.counts().1 == 1);
        s.jump();
        until(s, &paused, "a frame of its size", |s| s.counts().1 == 2);
        assert_eq!(s.outputs()[0].extent, Some(SIZE));
    }
    assert_eq!((words(&s, "image"), words(&s, "posterized")), (words(&direct, "image"), words(&direct, "posterized")));
    assert!(posterized(&s, own::LEVELS));
    drop(direct);
    // Its own component is known by its declaration.
    let held = s.library().component("own_levels").expect("declared");
    assert_eq!(held.knobs[0].name, "levels");

    // A knob set live: the same program.
    let mut set = doc.graph().clone();
    set.nodes.iter_mut().find(|n| n.id == "levels").unwrap().knobs = vec![("levels".into(), 3.0)];
    s.follow(&set, &drive);
    until(&mut s, &drive, "the knob's frame", |s| posterized(s, 3));
    assert_eq!(s.counts().0, 1);

    // Its source edited: built anew, the old one giving frames meanwhile, then swapped in with
    // the knob set again.
    edit(&file, ".field(\"lighting\", 1)", ".field(\"lighting\", 0)");
    until(&mut s, &drive, "the build", |s| matches!(s.state(), State::Compiling { runs: true }));
    let frames = s.counts().1;
    until(&mut s, &drive, "frames of the old one", |s| s.counts().1 > frames + 1 || s.counts().0 == 2);
    assert!(s.counts().1 > frames + 1, "no frame while built anew");
    until(&mut s, &drive, "the swap", |s| s.counts().0 == 2 && !matches!(s.state(), State::Compiling { .. }));
    let rebuilt = s.rebuilt().expect("its structure, built anew");
    let lighting = rebuilt.graph.inputs.iter().find(|i| i.name == "view").unwrap().fields.iter().find(|f| f.0 == "lighting").unwrap().1;
    assert_eq!((lighting, knob(&rebuilt.graph, "levels", "levels")), (0.0, Some(3.0)));
    until(&mut s, &drive, "a frame of the new one", |s| posterized(s, 3));
    doc.rebuilt(rebuilt.graph);
    assert_eq!(knob(doc.graph(), "levels", "levels"), Some(3.0));

    // A source that does not build: the program running stays, the diagnostic its reason.
    edit(&file, "let levels = s.own_node(", "let levels = s.own_node(42, ");
    until(&mut s, &drive, "the diagnostic", |s| !s.reasons().is_empty());
    assert!(s.reasons().iter().any(|r| r.at.contains("posterized.rs:")), "{:?}", s.reasons());
    assert_eq!(s.state(), State::NotAsShown(s.reasons().len()));
    let frames = s.counts().1;
    until(&mut s, &drive, "frames of the old one", |s| s.counts().1 > frames + 1);

    // Built again, its node renamed: the knob set live is said not set again.
    edit(&file, "s.own_node(42, \"own_levels\", component).named(\"levels\")", "s.own_node(\"own_levels\", component).named(\"steps\")");
    let said = until(&mut s, &drive, "the swap", |s| s.counts().0 == 3 && !matches!(s.state(), State::Compiling { .. }));
    assert!(said.iter().any(|l| l.text.contains("knob levels of node levels")), "{said:?}");
    assert!(s.reasons().is_empty());
    let rebuilt = s.rebuilt().expect("built anew");
    assert_eq!(knob(&rebuilt.graph, "steps", "levels"), Some(own::LEVELS as f64));
    drop(s);
    leaving.wait();
}
