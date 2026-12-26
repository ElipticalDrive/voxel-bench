//! A program's Rust source not built in, opened, runs in the worker of its host: what it shows
//! is what the same structure shows run here, its own component known to the editor. Its source
//! edited, the host is built anew and its worker swapped in once it gave a frame, the old one
//! giving frames until then, the knobs set live set again (said where its nodes no longer take
//! them); a source that does not build keeps the old one running, cargo's diagnostic its
//! reason. A structural edit of its document is refused, naming the line that made the node.
//! The document is the source's text: typed, saved (which builds it), drafted, copied, its
//! file's changes on disk under the text typed held apart; a source that does not build opens
//! all the same, nothing running until it builds; the first edit of a shipped program is made in
//! the user's own copy of it.
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use mr_core::{BuiltStructure, structure::Build};
use mr_editor::{
    App,
    boundary::Around,
    command::{Asked, Command, Of, Which},
    choose::Choice,
    doc::{Document, Edit, EdgeId, Item, Made, Typing},
    editor::{Open, Running},
    session::{Drive, Launch, Leaving, Session, State},
};

#[path = "../../mr-parts/tests/sources/own.rs"]
mod own;
use crate::common;
use common::{Hand, until};

const SIZE: [u32; 2] = [48, 30];

/// A copy of the test source with a component of its own, named `name`, in a directory of its
/// own.
fn scratch(name: &str) -> PathBuf {
    scratch_of("own", name)
}

/// [`scratch`], of the test source `source`.
fn scratch_of(source: &str, name: &str) -> PathBuf {
    // One place for every run, so its host is the one built before.
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("hosted");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{name}.rs"));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../mr-parts/tests/sources/{source}.rs"));
    fs::copy(source, &file).unwrap();
    file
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
fn knob(g: &BuiltStructure, node: &str, knob: &str) -> Option<f64> {
    g.nodes.iter().find(|n| n.id == node)?.knobs.iter().find(|k| k.0 == knob).map(|k| k.1)
}

#[test]
fn the_node_defining_a_component_is_kept_while_another_node_has_it() {
    // By `own_node`, and by `add` of a value of the program's own.
    let cases = [("kept-own", "own", "posterized", "s.own_node("), ("kept-added", "own_conversion", "bright", "s.add(Brighten { by: 2.0 })")];
    for (name, source, output, defining) in cases {
        let file = scratch_of(source, name);
        let mut doc = Document::open(&file).unwrap();
        // The node the output shows.
        let node = doc.graph().outputs.iter().find(|o| o.0 == output).unwrap().1.node.clone();
        let node = node.as_str();
        let component = doc.graph().nodes.iter().find(|n| n.id == node).unwrap().component.clone();
        doc.edit(&Edit::RemoveOutput { name: output.into() }).unwrap();
        let alone = doc.text().to_string();
        doc.edit(&Edit::AddNode { id: "again".into(), component: component.clone() }).unwrap();
        let text = doc.text().to_string();
        let at = format!("{name}.rs:{}: `again` is a node of `{component}`, which is defined there", line(&text, defining));
        for edit in [Edit::RemoveNode { id: node.into() }, Edit::SetComponent { id: node.into(), component: "vignette".into() }] {
            let refused = doc.edit(&edit).unwrap_err();
            assert!(refused.contains(&at), "{refused}");
            assert_eq!(doc.text(), text);
        }
        // Both taken out at once, nothing has it left.
        doc.edit(&Edit::Several(vec![Edit::RemoveNode { id: node.into() }, Edit::RemoveNode { id: "again".into() }])).unwrap();
        assert!(!doc.text().contains(defining), "{}", doc.text());
        assert!(doc.undo());
        // With no other node of it: taken out; a change of its component is refused as before,
        // for what the call itself says.
        assert!(doc.undo());
        assert_eq!(doc.text(), alone);
        let changed = doc.edit(&Edit::SetComponent { id: node.into(), component: "vignette".into() }).unwrap_err();
        assert!(!changed.contains("defined there"), "{changed}");
        doc.edit(&Edit::RemoveNode { id: node.into() }).unwrap();
        assert!(!doc.text().contains(defining), "{}", doc.text());
    }
}

#[test]
fn a_source_runs_in_its_host_and_is_swapped_anew_when_edited() {
    let file = scratch("posterized");
    let mut doc = Document::open(&file).unwrap();
    assert_eq!(doc.hosted(), Some(file.canonicalize().unwrap().as_path()));
    let here = mr_parts::assembled(|s| own::Renderer.build(s)).unwrap();
    assert_eq!(*doc.graph(), here.structure);
    let around = Around { world: mr_testing::worlds_chosen(&here.structure).first().map(|c| c.1.clone()), ..Around::default() };

    // A structural edit the source cannot take plainly is refused at its line; a knob is taken.
    let text = fs::read_to_string(&file).unwrap();
    let line = text.lines().position(|l| l.contains("s.own_node(")).unwrap() + 1;
    let refused = doc.edit(&Edit::SetComponent { id: "levels".into(), component: "face_shade".into() }).unwrap_err();
    assert!(refused.contains(&format!("posterized.rs:{line}:")), "{refused}");
    let used = text.lines().position(|l| l.contains("s.output(levels")).unwrap() + 1;
    let refused = doc.edit(&Edit::RemoveNode { id: "levels".into() }).unwrap_err();
    assert!(refused.contains(&format!("posterized.rs:{used}: `levels` is used there")), "{refused}");
    // The description is the source's head comment.
    doc.edit(&Edit::Describe("Another.\n\nAnd more.".into())).unwrap();
    let after: String = text.split_inclusive('\n').skip_while(|l| l.starts_with("//!")).collect();
    assert_eq!(doc.text(), format!("//! Another.\n//!\n//! And more.\n{after}"));
    assert!(doc.undo());
    assert_eq!(doc.text(), text);

    // Run in its host's worker, it shows what the same structure shows run here.
    // Paused, each gives the first frame of its program and one asked for, of the size shown,
    // alone: the same frames.
    let drive = Drive { launch: Launch::TestThread, held: true, ..Drive::default() };
    let paused = Drive { paused: true, ..drive };
    let leaving = Leaving::default();
    let source = doc.take_source().expect("run by its host");
    let mut s = Session::hosted("posterized", source, &around, &paused, leaving.clone());
    let mut direct = Session::with_library("here", &here.structure, here.library.clone(), &around, &paused, leaving.clone());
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
    doc.rebuilt(rebuilt.graph, &rebuilt.text);
    assert_eq!(knob(doc.graph(), "levels", "levels"), Some(3.0));

    // A source that does not build: the program running stays, the diagnostic its reason.
    edit(&file, "let levels = s.own_node(", "let levels = s.own_node(42, ");
    until(&mut s, &drive, "the diagnostic", |s| !s.reasons().is_empty());
    assert!(s.reasons().iter().any(|r| r.at.contains("posterized.rs:")), "{:?}", s.reasons());
    assert_eq!(s.state(), State::NotAsShown(s.reasons().len()));
    let frames = s.counts().1;
    until(&mut s, &drive, "frames of the old one", |s| s.counts().1 > frames + 1);

    // Built again, its node renamed: the knob set live is said not set again.
    // (The program may have been started anew meanwhile: the swap is the next start.)
    let started = s.counts().0;
    edit(&file, "s.own_node(42, \"own_levels\", component).named(\"levels\")", "s.own_node(\"own_levels\", component).named(\"steps\")");
    let said = until(&mut s, &drive, "the swap", |s| s.counts().0 == started + 1 && !matches!(s.state(), State::Compiling { .. }));
    assert!(said.iter().any(|l| l.text.contains("knob levels of node levels")), "{said:?}");
    assert!(s.reasons().is_empty());
    let rebuilt = s.rebuilt().expect("built anew");
    assert_eq!(knob(&rebuilt.graph, "steps", "levels"), Some(own::LEVELS as f64));
    drop(s);
    leaving.wait();
}

#[test]
fn a_source_opened_with_settings_keeps_them_in_every_worker_started_for_it() {
    // `open PATH SETTING...`: its knob set by the settings, not its own.
    let file = scratch("settled");
    let (path, settings) = mr_editor::doc::opened(&format!("{} levels.levels=6", file.display())).unwrap();
    let mut doc = Document::open_with(&path, &settings).unwrap();
    assert_eq!(knob(doc.graph(), "levels", "levels"), Some(6.0));
    let here = mr_parts::assembled(|s| own::Renderer.build(s)).unwrap();
    let around = Around { world: mr_testing::worlds_chosen(&here.structure).first().map(|c| c.1.clone()), ..Around::default() };
    let drive = Drive { launch: Launch::TestThread, held: true, ..Drive::default() };
    let leaving = Leaving::default();
    let mut s = Session::hosted("settled", doc.take_source().expect("run by its host"), &around, &drive, leaving.clone());
    s.shown_at(SIZE);
    until(&mut s, &drive, "a frame", |s| s.counts().1 > 0);
    until(&mut s, &drive, "a frame of six levels", |s| posterized(s, 6));

    // Restarted, its worker is handed the structure shown: the settings stay.
    s.restart(&drive);
    until(&mut s, &drive, "the restart", |s| s.counts().0 == 2 && !matches!(s.state(), State::Compiling { .. }));
    until(&mut s, &drive, "a frame of the restarted one", |s| posterized(s, 6));

    // Its source edited: the worker of the host built anew is given them too.
    edit(&file, ".field(\"lighting\", 1)", ".field(\"lighting\", 0)");
    until(&mut s, &drive, "the swap", |s| s.counts().0 == 3 && !matches!(s.state(), State::Compiling { .. }));
    let rebuilt = s.rebuilt().expect("its structure, built anew");
    assert_eq!(knob(&rebuilt.graph, "levels", "levels"), Some(6.0));
    until(&mut s, &drive, "a frame of the new one", |s| posterized(s, 6));
    drop(s);
    leaving.wait();
}

/// A source fed a world using what it lacks: refused where its view asks, though the structure its
/// host built says nothing of it; said not to be asked for it runs, and no more once back at the
/// default.
#[test]
fn a_source_is_asked_for_what_its_world_uses() {
    let ctx = egui::Context::default();
    let file = scratch("asked");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("hosted-asked");
    let _ = fs::remove_dir_all(&dir);
    let mut app = App::kept(&[file.display().to_string()], None, dir, Launch::TestThread);
    settle(&mut app, &ctx, "opened", |a| a.editor.graphs.len() == 1);
    let say = |app: &mut App, line: &str| app.editor.push(Command::parse(line).unwrap());
    let refused = |a: &App, feature: &str| {
        let named = format!("`{feature}`");
        of(a, &file).session.reasons().iter().any(|r| r.at.split(", ").any(|p| p == "view") && r.reason.contains(&named))
    };
    say(&mut app, "world glass_shell");
    settle(&mut app, &ctx, "refused", |a| refused(a, "transparency") && refused(a, "textures"));
    say(&mut app, "input-field view textures 0");
    say(&mut app, "input-field view transparency 0");
    settle(&mut app, &ctx, "running", |a| of(a, &file).session.reasons().is_empty() && of(a, &file).session.counts().1 > 0);
    assert!(!of(&app, &file).doc.dirty());
    say(&mut app, "input-field view transparency -");
    settle(&mut app, &ctx, "refused again", |a| refused(a, "transparency") && !refused(a, "textures"));
}

/// A program opened with settings is there again the next time with them.
#[test]
fn what_is_kept_of_a_program_holds_its_settings() {
    let ctx = egui::Context::default();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("hosted-kept");
    let _ = fs::remove_dir_all(&dir);
    let start = || App::kept(&[], None, dir.clone(), Launch::TestThread);
    let mut app = start();
    common::make(&mut app.editor, &["open spine walk=brute_walk"]);
    let was = app.editor.shown().unwrap().doc.graph().clone();
    assert!(was.nodes.iter().any(|n| n.component == "brute_walk"));
    app.editor.push(Command::Quit);
    app.logic(&ctx);
    drop(app);
    assert_eq!(*start().editor.shown().unwrap().doc.graph(), was);
}

/// The line (from 1) of `text` holding `what`.
fn line(text: &str, what: &str) -> u32 {
    text.lines().position(|l| l.contains(what)).unwrap_or_else(|| panic!("no line holds {what}")) as u32 + 1
}

/// A frame of `app` drawn in a window: the texts it shows.
fn frame(app: &mut App, ctx: &egui::Context) -> Vec<String> {
    let time = ctx.input(|i| i.time) + 1.0 / 60.0;
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))), time: Some(time), focused: true, max_texture_side: Some(16384), ..Default::default() };
    app.logic(ctx);
    app.editor.settle();
    let out = ctx.run_ui(input, |ui| app.draw(ui));
    let mut shapes = vec![];
    out.shapes.iter().for_each(|s| common::Painted::gather(&s.shape, &mut shapes));
    out.drop_without_applying_deltas();
    shapes.into_iter().filter_map(|p| p.text.map(|t| t.0)).collect()
}

/// Lets `app` go on, drawn, until `done`.
fn settle(app: &mut App, ctx: &egui::Context, what: &str, done: impl Fn(&App) -> bool) {
    let t = Instant::now();
    while !done(app) {
        let state = app.editor.shown().map(|o| o.session.state().to_string());
        let log: Vec<&str> = app.editor.log.iter().rev().take(12).map(|l| l.text.as_str()).collect();
        assert!(t.elapsed() < Duration::from_secs(400), "{what}: {state:?}, refused {:?}, log {log:?}", app.editor.refused);
        frame(app, ctx);
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The program open of the file `file`.
fn of<'a>(app: &'a App, file: &Path) -> &'a Open {
    app.editor.graphs.iter().find(|o| o.doc.path.as_ref().is_some_and(|p| p.canonicalize().ok() == file.canonicalize().ok())).expect("open")
}

/// `app` killed: never told to leave; waits until its drafts' lock is free.
fn killed(app: App, dir: &Path) {
    drop(app);
    let held = || {
        let locks = fs::read_dir(dir.join("drafts")).into_iter().flatten().flatten();
        locks.filter_map(|d| fs::File::open(d.path().join("lock")).ok()).any(|l| l.try_lock().is_err())
    };
    let began = Instant::now();
    while held() {
        assert!(began.elapsed() < Duration::from_secs(10), "a dropped editor's lock stays held");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The lighting of input `view` of `g`.
fn lighting(g: &BuiltStructure) -> f64 {
    g.inputs.iter().find(|i| i.name == "view").unwrap().fields.iter().find(|f| f.0 == "lighting").unwrap().1
}

#[test]
fn a_source_is_the_document_typed_saved_drafted_and_its_lines_are_its_nodes() {
    let ctx = egui::Context::default();
    let file = scratch("typed");
    let first = fs::read_to_string(&file).unwrap();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("hosted-config");
    let _ = fs::remove_dir_all(&dir);
    let mut app = App::kept(&[file.display().to_string()], None, dir.clone(), Launch::TestThread);
    settle(&mut app, &ctx, "opened", |a| a.editor.graphs.len() == 1);
    let open = of(&app, &file);
    let code = open.doc.code().expect("a program's source");
    assert_eq!((code.text.as_str(), code.shipped, open.doc.dirty()), (first.as_str(), false, false));
    settle(&mut app, &ctx, "running", |a| of(a, &file).running() == Some(Running::AsShown));

    // A node to the line that made it, and the line to its node; a line of an edge to it.
    let made = line(&first, "s.own_node(");
    let open = of(&app, &file);
    assert_eq!(open.doc.lines_of(&[Item::Node("levels".into())]), [made]);
    assert_eq!(open.doc.made_on(made), [Item::Node("levels".into())]);
    let read = line(&first, "levels.read(\"colour\"");
    assert!(matches!(&open.doc.made_on(read)[..], [Item::Edge(e)] if e.to.node == "levels"), "{:?}", open.doc.made_on(read));
    // Copied, what is selected is the source's lines that made it.
    app.editor.push(Command::Pick { items: vec![Item::Node("levels".into())], add: false });
    app.editor.push(Command::Copy);
    // Made, not yet drawn (drawn, it is the window's).
    app.logic(&ctx);
    assert_eq!(app.editor.to_clipboard.as_deref(), first.lines().nth(made as usize - 1));

    // Typed, not saved: a draft, what runs is the file's; the editor killed, it is there again.
    // Shown as its text: the pane says what runs.
    assert!(frame(&mut app, &ctx).iter().any(|t| t == "runs as shown"));
    let lit = first.replacen(".field(\"lighting\", 1)", ".field(\"lighting\", 0)", 1);
    app.editor.push(Command::Code(Which::Shown, Typing::Text(lit.clone())));
    settle(&mut app, &ctx, "typed", |a| of(a, &file).doc.dirty());
    assert_eq!(of(&app, &file).running(), Some(Running::Unsaved));
    app.logic(&ctx);
    killed(app, &dir);
    let mut app = App::kept(&[], None, dir.clone(), Launch::TestThread);
    settle(&mut app, &ctx, "opened again", |a| a.editor.graphs.len() == 1);
    let open = of(&app, &file);
    assert_eq!((open.doc.code().unwrap().text.as_str(), open.doc.dirty()), (lit.as_str(), true));
    assert_eq!(fs::read_to_string(&file).unwrap(), first);

    // Saved: built and swapped in, the new structure shown, what runs is what is shown.
    app.editor.push(Command::Save);
    settle(&mut app, &ctx, "the swap", |a| lighting(of(a, &file).doc.graph()) == 0.0);
    assert_eq!(fs::read_to_string(&file).unwrap(), lit);
    settle(&mut app, &ctx, "as shown", |a| of(a, &file).running() == Some(Running::AsShown));

    // A text that does not build, saved: the old program runs, the diagnostic at its line.
    let broken = lit.replacen("let levels = s.own_node(", "let levels = s.own_node(42, ", 1);
    app.editor.push(Command::Code(Which::Shown, Typing::Text(broken)));
    app.editor.push(Command::Save);
    settle(&mut app, &ctx, "the diagnostic", |a| matches!(of(a, &file).running(), Some(Running::Broken(_))));
    let open = of(&app, &file);
    let said = open.doc.diagnosed(open.session.reasons());
    assert!(said.iter().any(|d| d.0 == made), "{said:?} not at line {made}");
    assert_eq!(lighting(open.doc.graph()), 0.0);
    let frames = open.session.counts().1;
    settle(&mut app, &ctx, "frames of the old one", |a| of(a, &file).session.counts().1 > frames + 1);
    let shown = frame(&mut app, &ctx);
    assert!(shown.iter().any(|t| t.starts_with(&format!("line {made}: "))), "{shown:?}");

    // Its file changed on disk under unsaved text: said, neither side lost, saving refused until
    // the user chose; the file's taken, or the text typed kept and saved over it.
    let mine = lit.replacen(".field(\"w\", 320)", ".field(\"w\", 321)", 1);
    app.editor.push(Command::Code(Which::Shown, Typing::Text(mine.clone())));
    settle(&mut app, &ctx, "typed", |a| of(a, &file).doc.code().unwrap().text == mine);
    std::thread::sleep(Duration::from_millis(20));
    let theirs = lit.replacen(".field(\"w\", 320)", ".field(\"w\", 322)", 1);
    fs::write(&file, &theirs).unwrap();
    settle(&mut app, &ctx, "the change seen", |a| of(a, &file).doc.code().unwrap().changed.is_some());
    let code = of(&app, &file).doc.code().unwrap();
    assert_eq!((code.text.as_str(), code.changed.as_deref()), (mine.as_str(), Some(theirs.as_str())));
    assert!(app.editor.log.iter().any(|l| l.text.contains("changed on disk")));
    app.editor.refused = None;
    app.editor.push(Command::Save);
    settle(&mut app, &ctx, "refused", |a| a.editor.refused.is_some());
    assert!(app.editor.refused.as_ref().unwrap().contains("changed on disk"), "{:?}", app.editor.refused);
    assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
    app.editor.push(Command::Code(Which::Shown, Typing::Mine));
    app.editor.push(Command::Save);
    settle(&mut app, &ctx, "mine saved", |a| fs::read_to_string(&file).unwrap() == mine && !of(a, &file).doc.dirty());
    app.editor.push(Command::Code(Which::Shown, Typing::Text(lit.clone())));
    settle(&mut app, &ctx, "typed", |a| of(a, &file).doc.dirty());
    std::thread::sleep(Duration::from_millis(20));
    fs::write(&file, &theirs).unwrap();
    settle(&mut app, &ctx, "the change seen", |a| of(a, &file).doc.code().unwrap().changed.is_some());
    app.editor.push(Command::Code(Which::Shown, Typing::File));
    settle(&mut app, &ctx, "the file's taken", |a| !of(a, &file).doc.dirty());
    assert_eq!(of(&app, &file).doc.code().unwrap().text, theirs);

    // A shipped program's source, written to a file of the user's, that is opened, is their own;
    // never saved as any file but a program's.
    app.editor.push(Command::Open { path: "spine".into(), beside: false });
    settle(&mut app, &ctx, "spine", |a| a.editor.graphs.len() == 2);
    let shipped = app.editor.shown().unwrap().doc.code().expect("its source").clone();
    assert!(shipped.shipped);
    assert_eq!(shipped.text, mr_parts::program("spine").unwrap().text);
    app.editor.refused = None;
    app.editor.push(Command::SaveAs(file.with_file_name("spine-mine.txt").display().to_string()));
    settle(&mut app, &ctx, "refused", |a| a.editor.refused.as_ref().is_some_and(|r| r.contains(".rs")));
    assert!(!file.with_file_name("spine-mine.txt").exists());
    let copy = file.with_file_name("spine-mine.rs");
    let _ = fs::remove_file(&copy);
    app.editor.push(Command::SaveAs(copy.display().to_string()));
    settle(&mut app, &ctx, "the copy opened", |a| a.editor.graphs.len() == 3);
    assert_eq!(fs::read_to_string(&copy).unwrap(), shipped.text);
    let own = of(&app, &copy);
    assert_eq!((own.doc.code().map(|c| c.shipped), own.doc.hosted().is_some()), (Some(false), true));
    assert_eq!(own.doc.graph().nodes.len(), mr_testing::structure("spine").nodes.len());
}

/// The first edit of a shipped program, by a command or typed, makes the user's own copy: its
/// source in a new file where their programs are, no file there written over, opened in its
/// place with how it was fed and shown, and the edit made there, unsaved, said once. A second
/// edit is of that copy. An edit that cannot be made of the program makes none.
#[test]
fn the_first_edit_of_a_shipped_program_makes_the_users_own_copy() {
    let ctx = egui::Context::default();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("hosted-first-edit");
    let _ = fs::remove_dir_all(&dir);
    let mut app = App::kept(&["spine".into()], None, dir.clone(), Launch::TestThread);
    let programs = app.editor.programs.clone();
    settle(&mut app, &ctx, "opened", |a| a.editor.graphs.len() == 1);
    // A file of the user's of that name, which stays theirs.
    fs::write(programs.join("spine.rs"), "// Not to be written.\n").unwrap();
    let files = || fs::read_dir(&programs).unwrap().count();
    let text = mr_parts::program("spine").unwrap().text;
    let id = app.editor.shown().unwrap().id;
    let parse = |line: &str| Command::parse(line).unwrap();

    app.editor.push(parse("rename-node nobody mine"));
    settle(&mut app, &ctx, "refused", |a| a.editor.refused.is_some());
    assert!(app.editor.refused.as_ref().unwrap().contains("nobody"), "{:?}", app.editor.refused);
    assert_eq!((files(), app.editor.shown().unwrap().doc.shipped()), (1, Some("spine")));

    let node = app.editor.shown().unwrap().doc.graph().nodes[0].id.clone();
    for line in ["world canyons", "goes image nowhere"] {
        app.editor.push(parse(line));
    }
    let around = {
        frame(&mut app, &ctx);
        app.editor.shown().unwrap().around.clone()
    };
    // Two at once: the second waits, and is of the same copy.
    app.editor.push(parse(&format!("rename-node {node} mine")));
    app.editor.push(parse("rename-output image picture"));
    let own = programs.join("spine2.rs");
    settle(&mut app, &ctx, "both made", |a| a.editor.shown().unwrap().doc.graph().outputs.iter().any(|o| o.0 == "picture"));
    let open = app.editor.shown().unwrap();
    assert_eq!((open.id, app.editor.graphs.len(), files()), (id, 1, 2));
    assert_eq!(open.doc.path.as_deref(), Some(own.as_path()));
    assert!(open.doc.graph().nodes.iter().any(|n| n.id == "mine") && open.doc.dirty());
    assert_eq!(open.around.world, around.world);
    assert_eq!(app.editor.refused, None);
    let code = open.doc.code().unwrap();
    assert!(code.text.contains(".named(\"mine\")") && code.text.contains(".named(\"picture\")"), "{}", code.text);
    assert_eq!(fs::read_to_string(&own).unwrap(), text, "the edits are unsaved");
    assert_eq!(fs::read_to_string(programs.join("spine.rs")).unwrap(), "// Not to be written.\n");
    let said = |app: &App| app.editor.log.iter().filter(|l| l.text.contains("your own copy")).count();
    assert_eq!(said(&app), 1);
    // Undone, the copy is the program as it was shipped.
    app.editor.push(Command::Undo);
    app.editor.push(Command::Undo);
    settle(&mut app, &ctx, "undone", |a| !a.editor.shown().unwrap().doc.dirty());

    // Typed: the same.
    app.editor.push(Command::Open { path: "spine".into(), beside: true });
    settle(&mut app, &ctx, "another", |a| a.editor.graphs.len() == 2);
    let id = app.editor.shown().unwrap().id;
    let typed = format!("{text}// Mine.\n");
    app.editor.push(Command::Code(Which::Id(id), Typing::Text(format!("{text}// M"))));
    app.editor.push(Command::Code(Which::Id(id), Typing::Text(typed.clone())));
    settle(&mut app, &ctx, "typed", |a| a.editor.shown().unwrap().doc.code().unwrap().text == typed);
    let open = app.editor.shown().unwrap();
    assert_eq!((open.id, open.doc.path.clone(), files()), (id, Some(programs.join("spine3.rs")), 3));
    assert_eq!((said(&app), app.editor.refused.clone()), (2, None));
}

#[test]
fn a_source_that_does_not_build_opens_all_the_same() {
    let ctx = egui::Context::default();
    let file = scratch("broken");
    let good = fs::read_to_string(&file).unwrap();
    let made = line(&good, "s.own_node(");
    let broken = good.replacen("let levels = s.own_node(", "let levels = s.own_node(42, ", 1);
    fs::write(&file, &broken).unwrap();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("hosted-broken");
    let _ = fs::remove_dir_all(&dir);
    let mut app = App::kept(&[file.display().to_string()], None, dir.clone(), Launch::TestThread);
    settle(&mut app, &ctx, "opened", |a| a.editor.graphs.len() == 1);

    // Its text, its reasons at their lines and in the log; no node, nothing runs.
    let open = of(&app, &file);
    assert_eq!((open.doc.code().unwrap().text.as_str(), open.doc.dirty()), (broken.as_str(), false));
    assert_eq!(open.doc.graph(), &BuiltStructure::default());
    assert!(matches!(open.running(), Some(Running::Unbuilt(_))), "{:?}", open.running());
    assert!(matches!(open.session.state(), State::NothingRuns(n) if n > 0), "{}", open.session.state());
    let said = open.doc.diagnosed(open.session.reasons());
    assert!(said.iter().any(|d| d.0 == made), "{said:?} not at line {made}");
    assert!(app.editor.log.iter().any(|l| l.text.starts_with("does not build: ")));
    let shown = frame(&mut app, &ctx);
    assert!(shown.iter().any(|t| t.starts_with(&format!("line {made}: "))), "{shown:?}");
    assert!(shown.iter().any(|t| t.ends_with("nothing runs until it builds")), "{shown:?}");
    assert_eq!(of(&app, &file).session.counts().0, 0);

    // Typed, not saved: its draft; the editor killed, it is there again over the file that does
    // not build.
    app.editor.push(Command::Code(Which::Shown, Typing::Text(good.clone())));
    settle(&mut app, &ctx, "typed", |a| of(a, &file).doc.dirty());
    assert_eq!(of(&app, &file).running(), Some(Running::Unsaved));
    app.logic(&ctx);
    killed(app, &dir);
    let mut app = App::kept(&[], None, dir.clone(), Launch::TestThread);
    settle(&mut app, &ctx, "opened again", |a| a.editor.graphs.len() == 1);
    let open = of(&app, &file);
    assert_eq!((open.doc.code().unwrap().text.as_str(), open.doc.dirty()), (good.as_str(), true));
    assert!(open.doc.graph().nodes.is_empty());

    // Saved, it builds: its program runs, its structure the document's.
    app.editor.push(Command::Save);
    settle(&mut app, &ctx, "built", |a| of(a, &file).running() == Some(Running::AsShown));
    let open = of(&app, &file);
    assert!(open.doc.graph().nodes.iter().any(|n| n.id == "levels"));
    assert!(open.session.reasons().is_empty());
    settle(&mut app, &ctx, "its frames", |a| of(a, &file).session.counts().1 > 0);
}

/// The value of knob `knob` of node `node` of what `app` shows.
fn shown_knob(app: &App, file: &Path, node: &str, name: &str) -> Option<f64> {
    knob(of(app, file).doc.graph(), node, name)
}

#[test]
fn an_edit_of_the_structure_is_an_edit_of_the_source() {
    let ctx = egui::Context::default();
    let file = scratch("edited");
    let first = fs::read_to_string(&file).unwrap();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("hosted-edits");
    let _ = fs::remove_dir_all(&dir);
    let mut app = App::kept(&[file.display().to_string()], None, dir.clone(), Launch::TestThread);
    settle(&mut app, &ctx, "opened", |a| a.editor.graphs.len() == 1);
    settle(&mut app, &ctx, "running", |a| of(a, &file).running() == Some(Running::AsShown));
    let text = |app: &App| of(app, &file).doc.code().unwrap().text.clone();
    let edit = |app: &mut App, e: Edit| {
        app.editor.refused = None;
        app.editor.push(Command::Edit(Which::Shown, e));
        app.logic(&ctx);
    };
    let set = |node: &str, knob: &str, value: f64| Edit::SetKnob { id: node.into(), knob: knob.into(), value: Some(value) };

    // A knob no call states: set live, and a call added after those naming its node.
    edit(&mut app, set("raster", "density", 500.0));
    let raster = "s.node(\"face_grid\").named(\"raster\")";
    let added = first.replacen(raster, &format!("{raster}.knob(\"density\", 500)"), 1);
    assert_eq!((text(&app), shown_knob(&app, &file, "raster", "density")), (added, Some(500.0)), "{:?}", app.editor.refused);
    assert_eq!(of(&app, &file).running(), Some(Running::Live));
    assert!(frame(&mut app, &ctx).iter().any(|t| t == "runs as shown, the knobs set live; not saved"));
    // Its literal replaced; a mode by its name.
    edit(&mut app, set("raster", "density", 250.5));
    let exposed = "s.node(\"exposed_faces\").named(\"exposed\")";
    edit(&mut app, Edit::SetKnobMode { id: "exposed".into(), knob: "update".into(), mode: "rebuild".into() });
    let written = first.replacen(raster, &format!("{raster}.knob(\"density\", 250.5)"), 1).replacen(exposed, &format!("{exposed}.knob(\"update\", \"rebuild\")"), 1);
    assert_eq!(text(&app), written);
    assert_eq!(shown_knob(&app, &file, "exposed", "update"), Some(0.0));
    // Taken back: the text and the value.
    app.editor.push(Command::Undo);
    app.logic(&ctx);
    assert_eq!(text(&app), first.replacen(raster, &format!("{raster}.knob(\"density\", 250.5)"), 1));
    assert_eq!(shown_knob(&app, &file, "exposed", "update"), None);
    app.editor.push(Command::Redo);
    app.logic(&ctx);
    assert_eq!(text(&app), written);

    // A knob whose value is computed: set live, not written, the line computing it said.
    edit(&mut app, set("levels", "levels", 3.0));
    let made = line(&first, "s.own_node(");
    let code = of(&app, &file).doc.code().unwrap();
    assert_eq!(code.text, written);
    let said = code.said.clone().expect("said where it is computed");
    assert!(said.contains(&format!("line {made}: ")), "{said}");
    assert!(frame(&mut app, &ctx).contains(&said));
    assert_eq!(shown_knob(&app, &file, "levels", "levels"), Some(3.0));

    // Saved and built, opened again: the values written.
    app.editor.push(Command::Save);
    settle(&mut app, &ctx, "built anew", |a| of(a, &file).running() == Some(Running::AsShown) && of(a, &file).session.counts().0 == 2);
    assert_eq!(fs::read_to_string(&file).unwrap(), written);
    app.logic(&ctx);
    killed(app, &dir);
    let mut app = App::kept(&[], None, dir.clone(), Launch::TestThread);
    settle(&mut app, &ctx, "opened again", |a| a.editor.graphs.len() == 1);
    let values = [("raster", "density"), ("exposed", "update"), ("levels", "levels")].map(|(n, k)| shown_knob(&app, &file, n, k));
    assert_eq!(values, [Some(250.5), Some(0.0), Some(own::LEVELS as f64)]);

    // A node added, bound, renamed; an edge rebound, taken out and bound again: each statement
    // added at the end of the function building the structure, as a paste puts it.
    let posterized = "        s.output(levels.out(\"colour\")).named(\"posterized\");\n";
    let last = |t: &str, line: &str| {
        let close = t.find(posterized).unwrap() + posterized.len();
        let close = close + t[close..].find("    }\n").unwrap();
        format!("{}        {line}\n{}", &t[..close], &t[close..])
    };
    edit(&mut app, Edit::AddNode { id: "more".into(), component: "face_shade".into() });
    let more = "let more = s.node(\"face_shade\").named(\"more\");";
    let added = last(&written, more);
    assert_eq!(text(&app), added, "{:?}", app.editor.refused);
    assert!(of(&app, &file).doc.graph().nodes.iter().any(|n| n.id == "more"), "shown at once");
    assert_eq!(of(&app, &file).running(), Some(Running::Unsaved));
    let end = |node: &str, port: &str| mr_core::structure::End { node: node.into(), port: port.into() };
    let input = |name: &str| end(name, mr_core::structure::INPUT_PORT);
    let into = [(end("raster", "hits"), "hits"), (input("world"), "materials"), (input("world"), "sky"), (input("view"), "view")];
    for (from, port) in &into {
        edit(&mut app, Edit::Bind(EdgeId { from: from.clone(), to: end("more", port) }));
    }
    let reads = ["more.read(\"hits\", raster.out(\"hits\"));", "more.read(\"materials\", world);", "more.read(\"sky\", world);", "more.read(\"view\", view);"];
    let bound = reads.iter().fold(added.clone(), |t, r| last(&t, r));
    assert_eq!(text(&app), bound, "{:?}", app.editor.refused);
    edit(&mut app, Edit::RenameNode { id: "cam".into(), to: "eye".into() });
    let renamed = bound.replacen(".named(\"cam\")", ".named(\"eye\")", 1);
    assert_eq!(text(&app), renamed);
    // Rebound: taken out where it was, bound at the end; taken back.
    let view = EdgeId { from: input("view"), to: end("levels", "view") };
    let colour = EdgeId { from: end("shade", "colour"), to: end("levels", "colour") };
    edit(&mut app, Edit::Rebind { edge: colour.clone(), to: EdgeId { from: end("raster", "hits"), to: end("levels", "colour") } });
    let rebound = last(&renamed.replacen("        levels.read(\"colour\", shade.out(\"colour\"));\n", "", 1), "levels.read(\"colour\", raster.out(\"hits\"));");
    assert_eq!(text(&app), rebound, "{:?}", app.editor.refused);
    app.editor.push(Command::Undo);
    app.logic(&ctx);
    assert_eq!(text(&app), renamed);
    let unbound = |t: &str| t.replacen("        levels.read(\"view\", view);\n", "", 1);
    edit(&mut app, Edit::Unbind(view.clone()));
    assert_eq!(text(&app), unbound(&renamed));
    edit(&mut app, Edit::Bind(view));
    assert_eq!(text(&app), last(&unbound(&renamed), "levels.read(\"view\", view);"), "{:?}", app.editor.refused);

    // Saved and built: the node added is there; removed, its edges with it, the text is as
    // before it was added.
    app.editor.push(Command::Save);
    settle(&mut app, &ctx, "built anew", |a| of(a, &file).running() == Some(Running::AsShown) && of(a, &file).doc.graph().nodes.iter().any(|n| n.id == "more"));
    assert!(of(&app, &file).doc.graph().nodes.iter().any(|n| n.id == "eye"));
    edit(&mut app, Edit::RemoveNode { id: "more".into() });
    let removed = last(&unbound(&written).replacen(".named(\"cam\")", ".named(\"eye\")", 1), "levels.read(\"view\", view);");
    assert_eq!(text(&app), removed, "{:?}", app.editor.refused);

    // Source lines pasted at the end of the function building the structure, on its
    // structure, a name bound and a name given there already made free; taken back; a line
    // using a name bound nowhere refused at its line.
    edit(&mut app, Edit::Paste("let cam = t.node(\"pinhole_camera\").named(\"eye\");\ncam.read(\"view\", view);".into()));
    let put = last(&last(&removed, "let cam2 = s.node(\"pinhole_camera\").named(\"eye2\");"), "cam2.read(\"view\", view);");
    assert_eq!(text(&app), put, "{:?}", app.editor.refused);
    app.editor.push(Command::Undo);
    app.logic(&ctx);
    assert_eq!(text(&app), removed);
    edit(&mut app, Edit::Paste("let more = s.node(\"face_shade\");\nmore.read(\"hits\", nowhere.out(\"hits\"));".into()));
    assert!(app.editor.refused.as_ref().is_some_and(|r| r.starts_with("line 2 of what is pasted: `nowhere`")), "{:?}", app.editor.refused);
    assert_eq!(text(&app), removed);

    // A node duplicated: added with its knobs; one of the program's own component refused at
    // the line making it.
    let undone = |app: &mut App, to: &str| {
        while text(app) != to {
            app.editor.push(Command::Undo);
            app.logic(&ctx);
        }
    };
    edit(&mut app, Edit::DuplicateNode { id: "raster".into(), to: "raster2".into() });
    let copy = "let raster2 = s.node(\"face_grid\").named(\"raster2\").knob(\"density\", 250.5);";
    assert_eq!(text(&app), last(&removed, copy), "{:?}", app.editor.refused);
    undone(&mut app, &removed);
    edit(&mut app, Edit::DuplicateNode { id: "levels".into(), to: "levels2".into() });
    let own_at = format!(":{}: ", line(&removed, "s.own_node("));
    assert!(app.editor.refused.as_ref().is_some_and(|r| r.contains(&own_at)), "{:?}", app.editor.refused);
    assert_eq!(text(&app), removed);

    // A unit renamed, also one added since it was built: its `named`, the nodes' text as it
    // is. Removed while used: refused at the line using it.
    edit(&mut app, Edit::AddUnit { name: "gpu".into(), devices: vec!["gpu".into()] });
    edit(&mut app, Edit::SetUnit { id: "raster".into(), unit: Some("gpu".into()) });
    let put_on = text(&app);
    edit(&mut app, Edit::RenameUnit { name: "gpu".into(), to: "card".into() });
    let renamed_unit = put_on.replacen(".named(\"gpu\")", ".named(\"card\")", 1);
    assert_eq!(text(&app), renamed_unit, "{:?}", app.editor.refused);
    edit(&mut app, Edit::RemoveUnit { name: "card".into() });
    let used_at = format!(":{}: `gpu` is used there", line(&renamed_unit, ".within(gpu)"));
    assert!(app.editor.refused.as_ref().is_some_and(|r| r.contains(&used_at)), "{:?}", app.editor.refused);
    edit(&mut app, Edit::SetUnit { id: "raster".into(), unit: None });
    edit(&mut app, Edit::RemoveUnit { name: "card".into() });
    assert_eq!(text(&app), removed, "{:?}", app.editor.refused);

    // A gate taken off its edge, the others kept.
    let gated = EdgeId { from: input("view"), to: end("shade", "view") };
    edit(&mut app, Edit::AddGate { edge: gated.clone() });
    let one = text(&app);
    edit(&mut app, Edit::AddGate { edge: gated.clone() });
    edit(&mut app, Edit::RemoveGate { edge: gated.clone(), gate: 1 });
    assert_eq!(text(&app), one, "{:?}", app.editor.refused);
    edit(&mut app, Edit::RemoveGate { edge: gated, gate: 0 });
    assert_eq!(text(&app), removed, "{:?}", app.editor.refused);

    // What an output shows: its argument; of a node bound after it, refused at its line.
    edit(&mut app, Edit::SetOutputFrom { name: "image".into(), from: end("raster", "hits") });
    let shown = removed.replacen("s.output(shade.out(\"colour\")).named(\"image\")", "s.output(raster.out(\"hits\")).named(\"image\")", 1);
    assert_eq!(text(&app), shown, "{:?}", app.editor.refused);
    undone(&mut app, &removed);
    edit(&mut app, Edit::AddNode { id: "late".into(), component: "face_shade".into() });
    let added = text(&app);
    edit(&mut app, Edit::SetOutputFrom { name: "image".into(), from: end("late", "colour") });
    let at_output = format!(":{}: `late` is not bound before", line(&added, ".named(\"image\")"));
    assert!(app.editor.refused.as_ref().is_some_and(|r| r.contains(&at_output)), "{:?}", app.editor.refused);
    assert_eq!(text(&app), added);
    undone(&mut app, &removed);

    // Typing and edits by commands on one history, undone and made again in the order made.
    let typed = removed.replacen(".field(\"w\", 320)", ".field(\"w\", 321)", 1);
    app.editor.push(Command::Code(Which::Shown, Typing::Text(typed.clone())));
    edit(&mut app, set("raster", "density", 9.0));
    let knobbed = typed.replacen("250.5", "9.0", 1);
    assert_eq!(text(&app), knobbed, "{:?}", app.editor.refused);
    for want in [&typed, &removed] {
        app.editor.push(Command::Undo);
        app.logic(&ctx);
        assert_eq!(text(&app), *want);
    }
    assert_eq!(shown_knob(&app, &file, "raster", "density"), Some(250.5));
    for want in [&typed, &knobbed] {
        app.editor.push(Command::Redo);
        app.logic(&ctx);
        assert_eq!(text(&app), *want);
    }

    // The same by the window's keys: a letter typed in the source pane, then Ctrl+Z there twice
    // undoes the typing and the edit by a command before it, the document's steps, not the text
    // field's own; Ctrl+Shift+Z makes both again.
    let time = ctx.input(|i| i.time) + 1.0;
    let (texts, clipped, shapes) = (vec![], vec![], vec![]);
    let mods = egui::Modifiers::NONE;
    let size = egui::vec2(1200.0, 800.0);
    // Its directory is removed with it: this test's own, never the sources' (every test's).
    let mut hand = common::Hand { app, ctx, time, start: Instant::now(), mods, texts, clipped, shapes, pictures: vec![], size, cursor: egui::CursorIcon::Default, file: dir.join("hand") };
    hand.frames(2);
    let field = hand.find(&knobbed);
    hand.click(field.min + egui::vec2(30.0, 6.0));
    hand.frame(vec![egui::Event::Text("x".into())]);
    hand.frames(2);
    let lettered = text(&hand.app);
    assert_eq!(lettered.len(), knobbed.len() + 1, "{lettered}");
    hand.mods = egui::Modifiers::COMMAND;
    for want in [&knobbed, &typed] {
        hand.hold(egui::Key::Z, 1);
        assert_eq!(text(&hand.app), *want);
    }
    assert_eq!(shown_knob(&hand.app, &file, "raster", "density"), Some(250.5));
    hand.mods = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    for want in [&knobbed, &lettered] {
        hand.hold(egui::Key::Z, 1);
        assert_eq!(text(&hand.app), *want);
    }
}

/// A node of a conversion the program defines is shown unchecked, of the type the program
/// defines, refused by nothing; a node the library's checks compare is not.
#[test]
fn a_conversion_of_the_program_is_shown_unchecked() {
    let ctx = egui::Context::default();
    let file = scratch_of("own_conversion", "converted");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("hosted-converted");
    let _ = fs::remove_dir_all(&dir);
    let mut app = App::kept(&[file.display().to_string()], None, dir, Launch::TestThread);
    settle(&mut app, &ctx, "running", |a| a.editor.shown().is_some_and(|o| o.running() == Some(Running::AsShown)));
    let mut shown = |node: &str| {
        app.editor.push(Command::Pick { items: vec![Item::Node(node.into())], add: false });
        frame(&mut app, &ctx);
        frame(&mut app, &ctx)
    };
    for node in ["brighten", "brighten2"] {
        let texts = shown(node);
        assert!(texts.iter().any(|t| t == "unchecked") && texts.iter().any(|t| t == "Brightened"), "{texts:?}");
        assert!(!texts.iter().any(|t| t.contains("states no node type")), "{texts:?}");
    }
    let texts = shown("shade");
    assert!(!texts.iter().any(|t| t == "unchecked") && texts.iter().any(|t| t == "technique"), "{texts:?}");
}

/// A source's program that can be handed the chain's nodes shows its first frame with them; one
/// whose structure cannot be handed (it holds what only the system sets) is shown without, saying
/// so, and runs on.
#[test]
fn a_sources_program_shows_the_chain_or_says_it_does_not() {
    let file = scratch("chained");
    let effect = mr_editor::chain::Effect::new("temporal_accumulate", &[]);
    let chain = mr_editor::chain::Setting { effects: vec![effect], refines: Some("image".into()), ..Default::default() };
    let drive = Drive { chain: &chain, launch: Launch::TestThread, held: true, ..Drive::default() };
    for handed in [true, false] {
        let mut doc = Document::open(&file).unwrap();
        let mut source = doc.take_source().expect("run by its host");
        source.reported.structure.checked = !handed;
        let around = Around { world: mr_testing::worlds_chosen(doc.graph()).first().map(|c| c.1.clone()), ..Around::default() };
        let mut s = Session::hosted("chained", source, &around, &drive, Leaving::default());
        s.shown_at(SIZE);
        let said = until(&mut s, &drive, "a frame, at rest", |s| !s.outputs().is_empty() && matches!(s.state(), State::Runs { .. } | State::Building));
        let bare = s.outputs().iter().any(|o| o.name == "image bare");
        let not: Vec<_> = said.iter().filter(|w| w.text.contains("the chain of post effects is not shown")).collect();
        assert_eq!((bare, not.len()), (handed, usize::from(!handed)), "{said:?}");
        let frames = s.counts().1;
        until(&mut s, &drive, "more frames", |s| s.counts().1 > frames + 1);
    }
}

/// Beside each line that makes a node stand its component, swapped at a click, its knobs, its time
/// and errors, what it reads and who reads it, each a way to the line of that; an edge is observed
/// there. What a loop makes stands side by side at its line; it, and what another file makes, shows
/// its place and is not changed there.
#[test]
fn beside_each_line_stands_what_it_makes() {
    let extra = common::shared("extra-", "use mr_core::structure::{Input, Structure};\nuse mr_parts::parts::PinholeCamera;\n\n/// Another camera.\npub fn extra(s: &Structure, view: Input) {\n    s.add(PinholeCamera).named(\"far\").read(\"view\", view);\n}\n");
    let change = |text: String| {
        let text = text.replacen("/// The renderer.", &format!("#[path = {extra:?}]\nmod extra;\n\n/// The renderer."), 1);
        let more = "        for name in [\"one\", \"two\"] {\n            s.add(PinholeCamera).named(name).read(\"view\", view);\n        }\n        extra::extra(s, view);\n";
        common::keyed(text.replacen("        s.output(", &format!("{more}        s.output("), 1))
    };
    let mut h = Hand::changed("spine", change, "collapse left on\ncollapse right on\ncollapse bottom on");
    h.size = egui::vec2(2000.0, 900.0);
    h.settle();
    let text = h.app.editor.shown().unwrap().doc.code().unwrap().text.clone();
    let lines = |of: &str| line(&text, of);

    // Each plain node at its line, with its component.
    let nodes = h.graph().nodes;
    let plain: Vec<_> = nodes.iter().filter(|n| !["one", "two", "far"].contains(&n.id.as_str())).collect();
    assert_eq!((plain.len(), nodes.len()), (5, 8));
    for n in &plain {
        let at = lines(&format!(".named(\"{}\")", n.id));
        for words in [n.id.clone(), format!("{} ⏷", n.component)] {
            let stands = h.beside(at, &words);
            assert!(h.band(at).contains(stands.center().y), "{words} at {stands:?}, not in {:?} of line {at}", h.band(at));
        }
    }
    // Both of the loop's side by side at its line, the third with its place.
    let made = lines("named(name)");
    assert!(h.beside(made, "one").right() < h.beside(made, "two").left());
    assert!(h.texts.iter().any(|t| t.0.starts_with("extra-") && t.0.ends_with(".rs:6")), "{:?}", h.texts);
    let hand = h.app.editor.shown().unwrap().doc.by_hand(&Made::Item(Item::Node("two".into())));
    assert!(hand.unwrap().contains(&format!(":{made}: one call there makes several")));
    h.click(h.beside(made, "pinhole_camera ⏷").center());
    assert!(h.asked().is_none(), "{:?}", h.asked());

    // A component swapped: its picker, opened there, writes it into its line.
    let walk = lines(".named(\"walk\")");
    let was = h.component("walk");
    let at = h.beside(walk, &format!("{was} ⏷")).center();
    h.click(at);
    assert_eq!(h.asked(), Some(&Asked::Pick(Choice::Component { id: "walk".into() })));
    h.frames(2);
    let library = &h.app.editor.library;
    let ty = library.component(&was).unwrap().node_type.map(|t| t.0);
    let other = library.components().into_iter().find(|(n, c)| **n != was && c.node_type.map(|t| t.0) == ty).unwrap().0.to_string();
    h.run(&format!("choose {other}"));
    assert_eq!(h.component("walk"), other);
    let now = h.app.editor.shown().unwrap().doc.code().unwrap().text.clone();
    let changed: Vec<usize> = text.lines().zip(now.lines()).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i + 1).collect();
    assert_eq!(changed, [walk as usize]);
    h.run("undo");

    // What reads it: a click goes there, and that alone is selected, in full.
    let prim = lines(".named(\"prim\")");
    h.click(h.beside(walk, "prim").center());
    h.frames(4);
    assert_eq!(h.selected(), [Item::Node("prim".into())]);

    // An edge observed from a node at its end, and no more at another click; one whose value has
    // no stored form says so.
    let edge = h.graph().edges.into_iter().find(|e| e.from.node == "prim" && e.to.node == "shade").unwrap();
    let after = |h: &Hand, words: &str| {
        let to = h.beside(prim, &edge.to.to_string());
        let there = h.clipped.iter().find(|t| t.0 == words && (t.1.center().y - to.center().y).abs() < 6.0 && t.1.left() > to.right());
        there.unwrap_or_else(|| panic!("no {words} beside the edge at {to:?}: {:?}", h.clipped)).1.center()
    };
    let observed = |h: &Hand| h.graph().edges.into_iter().find(|e| EdgeId::of(e) == EdgeId::of(&edge)).unwrap().observe;
    assert!(h.texts.iter().any(|t| t.0 == "not 👁"));
    let at = after(&h, "👁");
    h.click(at);
    h.settle();
    let name = observed(&h).expect("observed");
    let at = after(&h, &format!("👁 {name}"));
    h.click(at);
    h.settle();
    assert_eq!(observed(&h), None);

    // A knob set in its row is written into the line.
    let knob = h.graph().nodes.iter().find(|n| n.id == "prim").map(|n| n.component.clone()).unwrap();
    assert!(h.app.editor.library.component(&knob).unwrap().knobs.iter().any(|k| k.name == "seed"));
    h.click(h.beside(prim, "1").center());
    h.ctrl(egui::Key::A);
    h.write("7");
    h.key(egui::Key::Enter);
    h.settle();
    let now = h.app.editor.shown().unwrap().doc.code().unwrap().text.clone();
    assert!(now.lines().nth(prim as usize - 1).unwrap().contains(".knob(\"seed\", 7"), "{now}");

    // Named anew from its menu, in place.
    h.menu(h.beside(prim, "prim").center());
    assert_eq!(h.asked(), Some(&Asked::Menu(Of::Item(Item::Node("prim".into())))));
    h.press("rename");
    h.ctrl(egui::Key::A);
    h.write("first");
    h.key(egui::Key::Enter);
    h.settle();
    let now = h.app.editor.shown().unwrap().doc.code().unwrap().text.clone();
    assert!(now.lines().nth(prim as usize - 1).unwrap().contains(".named(\"first\")"), "{now}");

    // Its time, once measured.
    h.press("🔥 cost");
    let t = Instant::now();
    while !h.texts.iter().any(|t| t.0.contains(" ms") && t.0.ends_with('%') && h.band(prim).contains(t.1.center().y)) {
        assert!(t.elapsed() < Duration::from_secs(120), "no time beside: {:?}", h.texts);
        h.frame(vec![]);
    }
}

/// A program that does not compile: what the compile says of a node stands at the line that makes
/// the node, marked beside it, and goes with the line as text is typed over it.
#[test]
fn a_fault_stands_at_the_line_of_what_it_names() {
    let mut h = Hand::changed("spine", |text| text.replacen("        store.changes(world);\n", "", 1), "collapse left on");
    h.settle();
    let open = h.app.editor.shown().unwrap();
    let store = Made::Item(Item::Node("store".into()));
    let made = open.doc.line_of(&store).unwrap();
    assert_eq!(made, line(&open.doc.code().unwrap().text, ".named(\"store\")"));
    let said = open.doc.diagnosed(open.session.reasons());
    assert!(!said.is_empty() && said.iter().all(|d| d.0 == made), "{said:?} not at line {made}: {:?}", open.session.reasons());
    assert!(h.band(made).contains(h.beside(made, "⚠").center().y));
    assert!(h.texts.iter().any(|t| t.0 == format!("line {made}: {}", said[0].1)), "{:?}", h.texts);

    let typed = format!("// More.\n{}", open.doc.code().unwrap().text);
    h.app.editor.push(Command::Code(Which::Shown, Typing::Text(typed)));
    h.frames(3);
    let doc = &h.app.editor.shown().unwrap().doc;
    assert_eq!((doc.line_of(&store), doc.made_on(made + 1)), (Some(made + 1), vec![Item::Node("store".into())]));
    assert!(h.band(made + 1).contains(h.beside(made + 1, "⚠").center().y));
}

/// The spine's source, its image darkened by `count` vignettes one after another, each made by the
/// one call of a loop; `more` said of each in the loop.
fn darkened(count: usize, more: &str) -> impl Fn(String) -> String {
    let looped = format!("        let mut last = shade.colour;\n        for k in 0..{count} {{\n            let dark = s.add(Vignette).named(&format!(\"dark_{{k}}\"));\n            dark.colour(last);\n            {more}\n            last = dark.colour;\n        }}\n");
    move |text| {
        let text = text.replacen("Primary}", "Primary, Vignette}", 1);
        text.replacen("        s.output(shade.colour)", &format!("{looped}        s.output(last)"), 1)
    }
}

/// A program of [`darkened`] in a file of the test's own, in a window wide enough, and the line of
/// its call.
fn looped(count: usize, more: &str) -> (Hand, u32) {
    let mut h = Hand::own_changed("spine", darkened(count, more), "collapse left on\ncollapse right on\ncollapse bottom on");
    h.size = egui::vec2(2000.0, 900.0);
    h.settle();
    let made = line(&h.app.editor.shown().unwrap().doc.text(), "s.add(Vignette)");
    (h, made)
}

/// The knob `strength` of each vignette, in the order made.
fn strengths(h: &Hand) -> Vec<Option<f64>> {
    let g = h.graph();
    let dark = g.nodes.iter().filter(|n| n.component == "vignette");
    dark.map(|n| knob(&g, &n.id, "strength")).collect()
}

/// Types `value` into the row of the knob `strength` standing at or below line `made`.
fn strengthen(h: &mut Hand, made: u32, value: &str) {
    let name = h.beside(made, "strength");
    h.click(egui::pos2(name.min.x - 100.0, name.center().y));
    h.ctrl(egui::Key::A);
    h.write(value);
    h.key(egui::Key::Enter);
    h.settle();
}

/// The milliseconds the words of a time beside a line say.
fn ms(words: &str) -> Option<f64> {
    words.split_once(" ms · ").filter(|w| w.1.ends_with('%'))?.0.parse().ok()
}

/// What the call of a loop makes stands side by side at its line, in the order made, each with its
/// knobs and time: a knob set on one is that one's, set on all of them (the count clicked) all's,
/// each set live, the source kept and the line where it is written said.
#[test]
fn what_a_loop_makes_stands_side_by_side_at_its_line() {
    let (mut h, made) = looped(3, "dark.view(view);");
    let open = h.app.editor.shown().unwrap();
    let was = (open.doc.text(), open.session.counts().0);
    let cells: Vec<egui::Rect> = (0..3).map(|k| h.beside(made, &format!("dark_{k}"))).collect();
    assert!(h.band(made).contains(h.beside(made, "3 ×").center().y));
    for two in cells.windows(2) {
        assert!((two[0].center().y - two[1].center().y).abs() < 1.0 && two[0].right() < two[1].left(), "{cells:?}");
    }
    let knobs = h.texts.iter().filter(|t| t.0.starts_with("strength ") && cells.iter().any(|c| t.1.left() >= c.left())).count();
    assert_eq!(knobs, 3);

    // One of them selected: its knob is its own.
    h.click(cells[1].center());
    assert_eq!(h.selected(), [Item::Node("dark_1".into())]);
    strengthen(&mut h, made, "0.25");
    assert_eq!(strengths(&h), [None, Some(0.25), None]);
    // All of them, by the count: where they differ the row says so; set, it is every one's.
    h.click(h.beside(made, "3 ×").center());
    assert_eq!(h.selected(), [0, 1, 2].map(|k| Item::Node(format!("dark_{k}"))));
    h.beside(made, "≠");
    strengthen(&mut h, made, "0.5");
    assert_eq!(strengths(&h), [Some(0.5); 3]);
    assert!(!h.texts.iter().any(|t| t.0 == "≠"));
    // Live, no program made for it; the source says nothing of it: which line would, said.
    let open = h.app.editor.shown().unwrap();
    assert_eq!((open.doc.text(), open.session.counts().0), was);
    let said = open.doc.code().unwrap().said.clone().expect("not written");
    assert!(said.contains("strength of 3 nodes (dark_0 to dark_2)") && said.contains(&format!("line {made}: ")), "{said}");
    // A click on it leads there, and so does the mark of what is edited by hand.
    for words in [said.as_str(), "by hand"] {
        h.run("pick node cam");
        h.click(h.find(words).center());
        assert_eq!(h.app.editor.refused, None);
        let field = h.ctx.memory(|m| m.focused()).unwrap_or_else(|| panic!("no caret after a click on {words}"));
        let at = egui::TextEdit::load_state(&h.ctx, field).unwrap().cursor.char_range().unwrap().primary.index.0;
        let text = h.app.editor.shown().unwrap().doc.text();
        assert_eq!(text.chars().take(at).filter(|c| *c == '\n').count() as u32 + 1, made, "{words}");
    }
    // One step of the history.
    h.run("undo");
    assert_eq!(strengths(&h), [None, Some(0.25), None]);
}

/// The count of a loop changed in the source, saved: what it makes now stands there, the editor and
/// the knobs set live kept. More than a few are one group: their count, their time summed, a knob
/// set on it all's, opened and folded by a click.
#[test]
fn many_made_by_one_line_are_a_group_opened_by_a_click() {
    let (mut h, made) = looped(3, "dark.view(view);");
    h.click(h.beside(made, "dark_1").center());
    strengthen(&mut h, made, "0.25");
    let text = h.app.editor.shown().unwrap().doc.text();
    h.app.editor.push(Command::Code(Which::Shown, Typing::Text(text.replacen("0..3", "0..50", 1))));
    h.app.editor.push(Command::Save);
    while h.graph().nodes.len() < 50 {
        h.frame(vec![]);
    }
    h.settle();
    let mut kept = vec![None; 50];
    kept[1] = Some(0.25);
    assert_eq!(strengths(&h), kept);

    // Folded, but for the one selected.
    h.run("pick node cam");
    h.settle();
    let head = h.beside(made, "50 ×");
    assert!(h.band(made).contains(head.center().y));
    assert_eq!(cells(&h), [""; 0]);
    h.run("pick node dark_30");
    h.settle();
    strengthen(&mut h, made, "0.75");
    kept[30] = Some(0.75);
    assert_eq!(strengths(&h), kept);
    h.click(h.beside(made, "50 ×").center());
    strengthen(&mut h, made, "0.125");
    assert_eq!(strengths(&h), [Some(0.125); 50]);

    // Nothing changing, no frame runs any of them.
    let t = Instant::now();
    while !h.texts.iter().any(|t| t.0 == "◌ unchanged" && (t.1.center().y - h.beside(made, "50 ×").center().y).abs() < 2.0) {
        assert!(t.elapsed() < Duration::from_secs(60), "not said unchanged: {:?}", h.texts);
        h.frame(vec![]);
    }
    // Their time together, while the first of them is changed at each frame.
    h.press("🔥 cost");
    let time = |h: &Hand| {
        let at = h.beside(made, "50 ×").center().y;
        h.texts.iter().filter(|t| (t.1.center().y - at).abs() < 2.0).find_map(|t| ms(&t.0))
    };
    let t = Instant::now();
    while time(&h).is_none() {
        assert!(t.elapsed() < Duration::from_secs(120), "no time beside: {:?}", h.texts);
        let value = Some(if strengths(&h)[0] == Some(0.125) { 0.25 } else { 0.125 });
        h.app.editor.push(Command::Edit(Which::Shown, Edit::SetKnob { id: "dark_0".into(), knob: "strength".into(), value }));
        h.frame(vec![]);
    }

    // Opened: every one of them in the order made, rows of them under each other; folded again.
    h.click(h.beside(made, "⏵").center());
    h.size.y = 6000.0;
    h.frames(4);
    assert_eq!(cells(&h), (0..50).map(|k| format!("dark_{k}")).collect::<Vec<_>>());
    h.click(h.beside(made, "▼").center());
    h.beside(made, "⏵");
    assert_eq!(cells(&h), [""; 0]);
}

/// The vignettes that stand beside the lines each by itself (its name, its component after it), as
/// read: rows from the top, each from the left.
fn cells(h: &Hand) -> Vec<String> {
    let mut own: Vec<(i32, f32, String)> = vec![];
    for (name, at) in h.texts.iter().filter(|t| t.0.starts_with("dark_")) {
        let after = h.texts.iter().filter(|t| (t.1.center().y - at.center().y).abs() < 2.0 && t.1.left() > at.left());
        if after.min_by(|a, b| a.1.left().total_cmp(&b.1.left())).is_some_and(|t| t.0 == "vignette ⏷") {
            own.push((at.center().y.round() as i32, at.left(), name.clone()));
        }
    }
    own.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    own.into_iter().map(|c| c.2).collect()
}

/// What is wrong with one of many is shown on their group, and opened on that one alone.
#[test]
fn a_fault_of_one_of_many_is_shown_on_their_group() {
    let (mut h, made) = looped(12, "if k != 7 { dark.view(view); }");
    let open = h.app.editor.shown().unwrap();
    assert!(open.session.reasons().iter().any(|r| r.at.contains("dark_7")), "{:?}", open.session.reasons());
    assert_eq!(open.doc.diagnosed(open.session.reasons()).iter().filter(|d| d.0 != made).count(), 0);
    let marks = |h: &Hand| h.texts.iter().filter(|t| t.0 == "⚠" && t.1.left() > h.size.x * 0.5).map(|t| t.1).collect::<Vec<_>>();
    let head = h.beside(made, "12 ×");
    let folded = marks(&h);
    assert_eq!(folded.len(), 1, "{folded:?}");
    assert!((folded[0].center().y - head.center().y).abs() < 2.0);
    h.click(h.beside(made, "⏵").center());
    let name = h.beside(made, "dark_7");
    let opened = marks(&h);
    assert_eq!(opened.len(), 2, "{opened:?}");
    assert!(opened.iter().any(|m| (m.center().y - name.center().y).abs() < 2.0 && m.right() <= name.left()), "{opened:?}, {name:?}");
}
