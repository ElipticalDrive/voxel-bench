//! The editor without a window: every edit on every shipped graph made, undone and made again,
//! its text form read back; a session through edits, knobs, failures and a restart; the
//! script's text form; the UI drawn by a context of no surface, a tile flown by its keys.
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

use mr_core::{Graph, graph::{EdgeSpec, End}};
use mr_editor::{
    App,
    command::{Command, Which},
    doc::{Content, Document, EdgeId, Edit, Timing, apply},
    script::{self, Script, Step},
    session::{Drive, Leaving, Session, State},
};
use mr_parts::flown::Pose;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn shipped() -> Vec<PathBuf> {
    let mut all: Vec<_> = fs::read_dir(format!("{ROOT}/graphs")).unwrap().map(|e| e.unwrap().path()).collect();
    all.retain(|p| p.extension().is_some_and(|x| x == "graph"));
    all.sort();
    assert!(!all.is_empty());
    all
}

fn graph(name: &str) -> Graph {
    Graph::parse(&fs::read_to_string(format!("{ROOT}/graphs/{name}")).unwrap()).unwrap()
}

fn end(node: &str, port: &str) -> End {
    End { node: node.into(), port: port.into() }
}

fn id(e: &EdgeSpec) -> EdgeId {
    EdgeId { from: e.from.clone(), to: e.to.clone() }
}

/// Edits of every kind on `g`, each possible on it alone, and with what it needs before it.
fn edits(g: &Graph) -> Vec<Vec<Edit>> {
    let s = str::to_string;
    let (node, edge) = (&g.nodes[0], &g.edges[0]);
    let (n, e) = (node.id.clone(), id(edge));
    let plain = id(g.edges.iter().find(|e| e.fuse.is_none() && Timing::of(e) == Timing::InFrame).unwrap());
    let (i, o) = (g.inputs[0].name.clone(), g.outputs[0].0.clone());
    let gate = Edit::AddGate { edge: e.clone() };
    let kernel = Edit::AddKernel { name: s("kk"), devices: vec![s("a"), s("b")] };
    vec![
        vec![Edit::AddNode { id: s("nn"), component: s("some_component") }],
        vec![Edit::RemoveNode { id: n.clone() }],
        vec![Edit::RenameNode { id: n.clone(), to: s("nn") }],
        vec![Edit::DuplicateNode { id: n.clone(), to: s("nn") }],
        vec![Edit::SetComponent { id: n.clone(), component: s("some_component") }],
        vec![Edit::SetKernel { id: n.clone(), kernel: Some(s("kk")) }, Edit::SetKernel { id: n.clone(), kernel: None }],
        vec![Edit::SetApi { id: n.clone(), api: Some(s("aa")) }, Edit::SetApi { id: n.clone(), api: None }],
        vec![Edit::SetDevices { id: n.clone(), on: vec![s("a"), s("b")] }, Edit::SetDevices { id: n.clone(), on: vec![] }],
        vec![
            Edit::SetKnob { id: n.clone(), knob: s("kn"), value: Some(0.1) },
            Edit::SetKnob { id: n.clone(), knob: s("kn"), value: Some(f64::INFINITY) },
            Edit::SetKnob { id: n.clone(), knob: s("kn"), value: None },
        ],
        vec![Edit::Bind(EdgeId { from: end(&n, "x"), to: end(&n, "y") })],
        vec![Edit::Unbind(e.clone())],
        vec![Edit::Rebind { edge: e.clone(), to: EdgeId { from: end(&n, "x"), to: e.to.clone() } }],
        [Timing::Late, Timing::Async, Timing::Iterated, Timing::InFrame]
            .map(|timing| Edit::SetTiming { edge: plain.clone(), timing })
            .to_vec(),
        [Some(true), Some(false), None].map(|fuse| Edit::SetFusion { edge: plain.clone(), fuse }).to_vec(),
        vec![Edit::SetEdgeKnob { edge: e.clone(), knob: s("waiting"), value: Some(3.0) }],
        vec![gate.clone(), Edit::RemoveGate { edge: e.clone(), gate: 0 }],
        vec![gate, Edit::SetGateKnob { edge: e.clone(), gate: 0, knob: s("latency"), value: Some(20.0) }],
        vec![Edit::Observe { edge: e.clone(), name: Some(s("seen")) }, Edit::Observe { edge: e, name: None }],
        vec![kernel.clone(), Edit::SetKernel { id: n.clone(), kernel: Some(s("kk")) }, Edit::RenameKernel { name: s("kk"), to: s("ll") }],
        vec![kernel.clone(), Edit::SetKernelDevices { name: s("kk"), devices: vec![s("c")] }],
        vec![kernel, Edit::RemoveKernel { name: s("kk") }],
        vec![Edit::AddInput { name: s("ii"), ty: s("SomeType") }],
        vec![Edit::RemoveInput { name: i.clone() }],
        vec![Edit::RenameInput { name: i.clone(), to: s("ii") }],
        vec![Edit::SetInputType { name: i.clone(), ty: s("Arc<Vec<Some>>") }],
        vec![Edit::SetField { name: i.clone(), field: s("ff"), value: Some(-2.5) }, Edit::SetField { name: i, field: s("ff"), value: None }],
        vec![Edit::AddOutput { name: s("oo"), from: end(&n, "x") }, Edit::SetOutputKnob { name: s("oo"), knob: s("ff"), value: Some(0.0) }],
        vec![Edit::AddOutput { name: s("oo"), from: end(&n, "x") }, Edit::SetOutputKnob { name: s("oo"), knob: s("ff"), value: Some(0.0) }, Edit::SetOutputKnob { name: o.clone(), knob: s("ff"), value: Some(1.0) }],
        vec![Edit::SetOutputKnob { name: o.clone(), knob: s("ff"), value: Some(0.0) }, Edit::RenameOutput { name: o.clone(), to: s("oo") }],
        vec![Edit::SetOutputKnob { name: o.clone(), knob: s("ff"), value: Some(0.0) }, Edit::SetOutputKnob { name: o.clone(), knob: s("ff"), value: None }],
        vec![Edit::SetOutputKnob { name: o.clone(), knob: s("ff"), value: Some(0.0) }, Edit::RemoveOutput { name: o.clone() }],
        vec![Edit::SetOutputFrom { name: o, from: end(&n, "x") }],
        vec![Edit::Describe(s("What it is.\n\nAnd more."))],
        vec![Edit::Replace(s("# Another.\nnode a = some_component k=2\noutput o = a.x\n"))],
        vec![Edit::Several(vec![Edit::AddNode { id: s("nn"), component: s("c") }, Edit::Bind(EdgeId { from: end("nn", "x"), to: end(&n, "y") })])],
    ]
}

#[test]
fn every_edit_is_exact_and_undone() {
    for path in shipped() {
        let (mut doc, _) = Document::open(&path).unwrap();
        let text = doc.text();
        assert!(!doc.dirty() && text.starts_with(doc.content().header.as_str()), "{}", path.display());
        assert!(fs::read_to_string(&path).unwrap().starts_with(&doc.content().header));
        for group in edits(&doc.graph().clone()) {
            let mut texts = vec![text.clone()];
            for e in &group {
                doc.edit(e).unwrap_or_else(|why| panic!("{}: {e:?}: {why}", path.display()));
                let now = doc.text();
                assert_ne!(Some(&now), texts.last(), "{e:?} changed nothing");
                assert_eq!(Content::parse(&now).as_ref(), Ok(doc.content()), "{e:?}: the text reads back");
                texts.push(now);
            }
            for t in texts.iter().rev().skip(1) {
                assert!(doc.undo());
                assert_eq!(doc.text(), *t, "{group:?}");
            }
            assert!(!doc.dirty());
            for t in &texts[1..] {
                assert!(doc.redo());
                assert_eq!(doc.text(), *t, "{group:?}");
            }
            for _ in &group {
                doc.undo();
            }
            assert_eq!(doc.text(), text);
        }
    }
}

/// What an edit says, and nothing else.
#[test]
fn edits_drop_and_rename_only_what_they_say() {
    let content = Content::parse("# A graph.\n\nkernel k = a\ninput i : T\nnode a = c in k x=1\nnode b = c\nedge i -> a.in\nedge a.out -> b.in late\noutput o = b.out f=0\noutput p = a.out\n").unwrap();
    let after = |e: Edit| apply(&content, &e).map(|c| c.text());
    let s = str::to_string;
    let lead = "# A graph.\n\ninput i : T\nkernel k = a\n";
    assert_eq!(content.description(), "A graph.");
    assert_eq!(after(Edit::RemoveNode { id: s("a") }).unwrap(), format!("{lead}node b = c\noutput o = b.out f=0\noutput p = a.out\n"));
    assert_eq!(
        after(Edit::RenameNode { id: s("a"), to: s("n") }).unwrap(),
        format!("{lead}node n = c in k x=1\nnode b = c\nedge i.value -> n.in\nedge n.out -> b.in late\noutput o = b.out f=0\noutput p = n.out\n")
    );
    // Refused: nothing to make it on, a taken name, what the text form cannot say.
    let edge = EdgeId { from: end("a", "out"), to: end("b", "in") };
    for refused in [
        Edit::RemoveNode { id: s("z") },
        Edit::RenameNode { id: s("a"), to: s("b") },
        Edit::RenameNode { id: s("a"), to: s("i") },
        Edit::AddInput { name: s("a"), ty: s("T") },
        Edit::AddNode { id: s("two words"), component: s("c") },
        Edit::AddNode { id: s("n#"), component: s("c") },
        Edit::SetFusion { edge: edge.clone(), fuse: Some(true) },
        Edit::Bind(edge.clone()),
        Edit::RemoveGate { edge: edge.clone(), gate: 0 },
        Edit::Observe { edge, name: Some(s("gate")) },
        Edit::Replace(s("node a")),
        Edit::Several(vec![Edit::RemoveNode { id: s("a") }, Edit::RemoveNode { id: s("a") }]),
    ] {
        assert!(after(refused.clone()).is_err(), "{refused:?}");
    }
}

#[test]
fn a_document_keeps_its_leading_comment_when_saved() {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("saved.graph");
    fs::write(&path, "# One.\n# Two.\nnode a = c # dropped\n").unwrap();
    let (mut doc, lost) = Document::open(&path).unwrap();
    assert!(lost.unwrap().contains("1 later line"));
    doc.edit(&Edit::AddOutput { name: "o".into(), from: end("a", "x") }).unwrap();
    assert!(doc.dirty());
    doc.save().unwrap();
    assert!(!doc.dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "# One.\n# Two.\nnode a = c\noutput o = a.x\n");
    doc.undo();
    assert!(doc.dirty());
}

/// Ticks `s` until `done`.
fn until(s: &mut Session, drive: &Drive, what: &str, done: impl Fn(&Session) -> bool) -> Vec<String> {
    let t = Instant::now();
    let mut said = vec![];
    while !done(s) {
        assert!(t.elapsed() < Duration::from_secs(120), "{what}: {}: {said:?}", s.state());
        s.tick(drive, &mut said);
        std::thread::sleep(Duration::from_millis(1));
    }
    said
}

/// A frame asked for after now was given.
fn another(s: &mut Session, drive: &Drive) {
    let n = s.counts().1;
    until(s, drive, "two more frames", |s| s.counts().1 >= n + 2);
}

fn edited(g: &Graph, e: &str) -> Graph {
    let Command::Edit(_, e) = Command::parse(e).unwrap() else { panic!("{e} is no edit") };
    apply(&Content { header: String::new(), graph: g.clone() }, &e).unwrap().graph
}

#[test]
fn a_session_follows_its_graph() {
    let drive = Drive::default();
    let g = graph("spine.graph");
    let mut s = Session::start("spine", &g, &drive, Leaving::default());
    s.shown_at([64, 40]);
    assert_eq!(s.state(), State::Compiling { runs: false });
    until(&mut s, &drive, "a frame", |s| !s.outputs().is_empty());
    assert_eq!(s.outputs()[0].extent, Some([64, 40]));
    assert!(matches!(s.state(), State::Runs { .. } | State::Building));
    another(&mut s, &drive);

    // A knob set live: no new program, another frame.
    let before = s.outputs()[0].words.clone();
    let near = edited(&g, "knob prim tmax 1");
    s.follow(&near, &drive);
    until(&mut s, &drive, "the knob's frame", |s| s.outputs()[0].words != before);
    assert_eq!(s.counts().0, 1);
    // Taken out of the text, it has its default again.
    s.follow(&g, &drive);
    until(&mut s, &drive, "the default's frame", |s| s.outputs()[0].words == before);
    assert_eq!(s.counts().0, 1);

    // An edit that does not compile: the old program goes on, the reasons are kept.
    let broken = edited(&g, "unbind cam.camera prim.camera");
    s.follow(&broken, &drive);
    assert_eq!(s.state(), State::Compiling { runs: true });
    until(&mut s, &drive, "the reasons", |s| !s.reasons().is_empty());
    assert_eq!(s.state(), State::NotAsShown(s.reasons().len()));
    assert!(s.reasons().iter().any(|r| r.at.contains("prim")), "{:?}", s.reasons());
    another(&mut s, &drive);
    assert_eq!((s.counts().0, &s.outputs()[0].words), (2, &before));
    // A knob then compiles anew, what runs being another graph's program.
    let broken = edited(&broken, "knob prim tmax 5");
    s.follow(&broken, &drive);
    assert_eq!((s.counts().0, s.state()), (3, State::Compiling { runs: true }));

    // One that compiles.
    let more = edited(&g, "add-output hits prim.hits");
    s.follow(&more, &drive);
    until(&mut s, &drive, "the second output", |s| s.outputs().len() == 2);
    assert!(s.reasons().is_empty());
    assert!(matches!(s.state(), State::Runs { .. } | State::Building));

    // Resized once it rested.
    s.shown_at([32, 20]);
    assert_eq!(s.size(), Some([64, 40]));
    until(&mut s, &drive, "the new size", |s| s.outputs()[0].extent == Some([32, 20]));

    // Paused, no more frames come.
    let paused = Drive { paused: true, ..drive };
    until(&mut s, &paused, "idle", |s| !s.busy());
    let n = s.counts().1;
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(50) {
        s.tick(&paused, &mut vec![]);
    }
    assert_eq!(s.counts().1, n);
}

#[test]
fn a_failure_is_kept_until_restart() {
    let g = graph("columns.graph");
    let level = mr_editor::boundary::pose(&g, &mr_parts::library()).unwrap();
    let level = Pose { pitch: 0.0, ..level };
    let drive = Drive { pose: Some(&level), ..Drive::default() };
    let mut s = Session::start("columns", &g, &drive, Leaving::default());
    s.shown_at([64, 40]);
    until(&mut s, &drive, "a frame", |s| !s.outputs().is_empty());
    // The march refuses a camera that is not level.
    let down = Pose { pitch: -0.5, ..level };
    let tilted = Drive { pose: Some(&down), ..Drive::default() };
    until(&mut s, &tilted, "the failure", |s| matches!(s.state(), State::Failed(_)));
    let State::Failed(why) = s.state() else { unreachable!() };
    assert!(why.reason.starts_with("refused"), "{why}");
    // Level again, and a knob set: still failed, nothing asked of it.
    let t = Instant::now();
    let n = s.counts();
    s.follow(&edited(&g, "knob march tilt 1"), &drive);
    while t.elapsed() < Duration::from_millis(200) {
        s.tick(&drive, &mut vec![]);
    }
    assert_eq!((s.state(), s.counts()), (State::Failed(why), n));
    // Restarted, the knob is in it: it draws the tilted view.
    s.restart(&tilted);
    until(&mut s, &tilted, "the restart", |s| matches!(s.state(), State::Runs { .. } | State::Building));
    another(&mut s, &tilted);
}

/// The commands the script's documentation shows.
fn documented() -> Vec<String> {
    let text = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/script.rs")).unwrap();
    let block = text.split("//! ```").nth(1).unwrap();
    block.lines().skip(1).filter_map(|l| l.strip_prefix("//! ")).map(str::to_string).collect()
}

#[test]
fn the_script_parses_every_command_it_documents() {
    let lines = documented();
    assert!(lines.len() > 60, "{lines:?}");
    for l in &lines {
        Step::parse(l).unwrap_or_else(|e| panic!("{e}"));
    }
    assert_eq!(script::parse(&lines.join("\n")).unwrap().len(), lines.len());
    assert_eq!(
        Step::parse(r"replace # A.\nnode a = c").unwrap(),
        Step::Command(Command::Edit(Which::Shown, Edit::Replace("# A.\nnode a = c".into())))
    );
    for bad in ["nothing", "wait", "wait x", "wait -1 s", "knob a b x", "timing a.o b.i soon", "open", "fly 1 2"] {
        assert!(Step::parse(bad).is_err(), "{bad}");
    }
    assert!(script::parse("undo\n# said\n\nnothing").unwrap_err().starts_with("line 4"));
    for e in fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/scripts")).unwrap() {
        script::parse(&fs::read_to_string(e.unwrap().path()).unwrap()).unwrap();
    }
}

/// A frame of `app` drawn by `ctx`, given `events`; the texts it paints.
fn drawn(app: &mut App, ctx: &egui::Context, time: f64, events: Vec<egui::Event>) -> String {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))),
        time: Some(time),
        events,
        focused: true,
        ..Default::default()
    };
    app.logic(ctx);
    let out = ctx.run_ui(input, |ui| app.draw(ui));
    let mut texts = String::new();
    fn gather(s: &egui::Shape, to: &mut String) {
        match s {
            egui::Shape::Text(t) => *to += &format!("{}\n", t.galley.text()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| gather(s, to)),
            _ => {}
        }
    }
    out.shapes.iter().for_each(|s| gather(&s.shape, &mut texts));
    out.drop_without_applying_deltas();
    texts
}

#[test]
fn the_ui_draws_and_flies_without_a_window() {
    let ctx = egui::Context::default();
    let steps = script::parse(&format!("wait compiled\nadd-node extra some_component\nwait compiled\nopen {ROOT}/graphs/reference.graph\nselect spine")).unwrap();
    let mut app = App::new(&[format!("{ROOT}/graphs/spine.graph")], Some(Script::new(steps)));
    let t = Instant::now();
    let mut time = 0.0;
    let mut frame = |app: &mut App, events| {
        time += 1.0 / 60.0;
        std::thread::sleep(Duration::from_millis(1));
        drawn(app, &ctx, time, events)
    };
    // The spine runs, the edit is said with its reason, the other graph is beside it.
    loop {
        assert!(t.elapsed() < Duration::from_secs(120));
        let texts = frame(&mut app, vec![]);
        if app.editor.graphs.len() == 2 && app.editor.compiled() && texts.contains("reference · ") {
            assert!(texts.contains("spine · image"), "{texts}");
            assert!(texts.contains("does not compile (1 reason); still running the last graph that did"), "{texts}");
            assert!(texts.contains("no component `some_component`") || texts.contains("some_component"), "{texts}");
            assert!(texts.contains("node extra = some_component"), "{texts}");
            break;
        }
    }
    // A click gives a tile the keyboard, W moves the pose, Esc gives it back.
    let at = egui::pos2(900.0, 300.0);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let key = |key, pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
    let eye = app.editor.pose.unwrap().eye;
    frame(&mut app, vec![key(egui::Key::W, true)]);
    frame(&mut app, vec![key(egui::Key::W, false)]);
    assert_eq!(app.editor.pose.unwrap().eye, eye, "no tile has the keyboard");
    frame(&mut app, vec![egui::Event::PointerMoved(at)]);
    frame(&mut app, vec![button(true)]);
    frame(&mut app, vec![button(false)]);
    let texts = frame(&mut app, vec![]);
    assert!(texts.contains("Esc gives the keyboard back"), "{texts}");
    frame(&mut app, vec![key(egui::Key::W, true)]);
    frame(&mut app, vec![]);
    frame(&mut app, vec![key(egui::Key::W, false)]);
    frame(&mut app, vec![]);
    let moved = app.editor.pose.unwrap().eye;
    assert_ne!(moved, eye);
    frame(&mut app, vec![key(egui::Key::Escape, true), key(egui::Key::Escape, false)]);
    frame(&mut app, vec![]);
    let texts = frame(&mut app, vec![]);
    assert!(!texts.contains("Esc gives the keyboard back"), "{texts}");
    frame(&mut app, vec![key(egui::Key::W, true)]);
    frame(&mut app, vec![]);
    assert_eq!(app.editor.pose.unwrap().eye, moved);
}
