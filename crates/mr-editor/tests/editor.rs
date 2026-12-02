//! The editor without a window: every edit on every shipped graph made, undone and made again,
//! its text form read back; a session through edits, knobs, failures and a restart; the
//! script's text form; the UI drawn by a context of no surface, a tile flown by its keys; the
//! canvas's layout, where reasons land, knobs typed on a node.
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

use mr_core::{Graph, Invalid, Need, Program, graph::{EdgeSpec, End}};
use mr_editor::{
    App,
    command::{Command, Which},
    describe::{self, Described},
    doc::{Content, Document, EdgeId, Edit, Item, Layout, Timing, apply},
    layout::Way,
    scene::{Node, Scene, Shown},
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
    s.tick(drive, &mut vec![]);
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
    painted(app, ctx, time, events).into_iter().map(|t| t.0 + "\n").collect()
}

/// The same, each text with where it is painted.
fn painted(app: &mut App, ctx: &egui::Context, time: f64, events: Vec<egui::Event>) -> Vec<(String, egui::Rect)> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))),
        time: Some(time),
        events,
        focused: true,
        ..Default::default()
    };
    app.logic(ctx);
    let out = ctx.run_ui(input, |ui| app.draw(ui));
    let mut texts = vec![];
    fn gather(s: &egui::Shape, to: &mut Vec<(String, egui::Rect)>) {
        match s {
            egui::Shape::Text(t) => to.push((t.galley.text().to_string(), t.visual_bounding_rect())),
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
    let steps = script::parse(&format!("show text\nwait compiled\nadd-node extra some_component\nwait compiled\nopen {ROOT}/graphs/reference.graph\nselect spine")).unwrap();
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
    let at = egui::pos2(1000.0, 250.0);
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

/// The size text takes, as a measure needs no fonts for.
fn measure(text: &str, size: f32, width: f32) -> [f32; 2] {
    let wide = text.chars().count() as f32 * size * 0.55;
    [wide.min(width), (wide / width).ceil().max(1.0) * size * 1.25]
}

fn scene(g: &Graph, layout: &Layout, library: &Described, reasons: &[Invalid]) -> Scene {
    Scene::of(&Shown { graph: g, layout, library, reasons, failure: None, edges: &[], rebuilding: &[] }, &mut measure)
}

/// Whether two boxes are nearer than `gap`.
fn near(a: &Node, b: &Node, gap: f32) -> bool {
    (0..2).all(|i| a.at[i] < b.at[i] + b.size[i] + gap && b.at[i] < a.at[i] + a.size[i] + gap)
}

#[test]
fn every_shipped_graph_is_laid_out() {
    let library = Described::new(&mr_parts::library());
    let none = Layout::default();
    for path in shipped() {
        let g = Document::open(&path).unwrap().0.graph().clone();
        let s = scene(&g, &none, &library, &[]);
        let name = path.display();
        assert_eq!((s.nodes.len(), s.lines.len()), (g.inputs.len() + g.nodes.len() + g.outputs.len(), g.edges.len() + g.outputs.len()), "{name}");
        // The same again, whatever else was laid out.
        let again = scene(&g, &none, &library, &[]);
        assert!(s.nodes.iter().zip(&again.nodes).all(|(a, b)| a.at == b.at) && s.lines.iter().zip(&again.lines).all(|(a, b)| a.way == b.way), "{name}");
        for (i, a) in s.nodes.iter().enumerate() {
            for b in &s.nodes[i + 1..] {
                assert!(!near(a, b, 1.0), "{name}: {} and {} overlap", a.title, b.title);
            }
            assert!(a.known && !a.faulty, "{name}: {}", a.title);
        }
        for l in &s.lines {
            assert!(l.ty.is_some(), "{name}: {:?}", l.item);
            if l.timing != Timing::InFrame {
                continue;
            }
            assert!(l.start[0] < l.end[0], "{name}: {:?}", l.item);
            // It goes rightwards throughout, level where it crosses a column's boxes.
            let Way::Across(points) = &l.way else { panic!("{name}: {:?}", l.item) };
            assert!(points.windows(2).all(|w| w[0][0] <= w[1][0]), "{name}: {points:?}");
            for w in points.windows(2).filter(|w| w[0][1] == w[1][1]) {
                for n in s.nodes.iter().enumerate().filter(|(i, _)| *i != l.ends.0 && *i != l.ends.1).map(|(_, n)| n) {
                    let through = w[0][0] < n.at[0] + n.size[0] && n.at[0] < w[1][0] && n.at[1] < w[0][1] && w[0][1] < n.at[1] + n.size[1];
                    assert!(!through, "{name}: {:?} goes through {}", l.item, n.title);
                }
            }
        }
        // Moved by hand, a node is where it was put, the others where they were.
        let first = s.nodes[0].item.clone();
        let mut moved = Layout::default();
        moved.place(first.clone(), [-500.0, 70.0]);
        let m = scene(&g, &moved, &library, &[]);
        assert_eq!(m.nodes[0].at, [-500.0, 70.0]);
        assert!(m.nodes.iter().zip(&s.nodes).skip(1).all(|(a, b)| a.at == b.at), "{name}");
    }
}

/// A cycle in the frame, a node of no component, an edge to nothing: still laid out.
#[test]
fn any_graph_is_laid_out() {
    let library = Described::new(&mr_parts::library());
    let g = Graph::parse("node a = c\nnode b = c\nedge a.o -> b.i\nedge b.o -> a.i\nedge a.o -> a.j\nedge z.o -> a.k\noutput p = q.r\n").unwrap();
    let s = scene(&g, &Layout::default(), &library, &[]);
    assert_eq!((s.nodes.len(), s.lines.len()), (3, 3));
    assert!(!near(&s.nodes[0], &s.nodes[1], 1.0) && s.nodes.iter().take(2).all(|n| !n.known));
    assert_eq!(s.nodes[0].inputs.iter().map(|p| p.about.name.as_str()).collect::<Vec<_>>(), ["i", "j", "k"]);
    assert!(scene(&Graph::default(), &Layout::default(), &library, &[]).nodes.is_empty());
}

#[test]
fn reasons_land_on_the_nodes_and_edges_at_fault() {
    let library = Described::new(&mr_parts::library());
    let lib = mr_parts::library();
    let mut seen = 0;
    for path in shipped() {
        let g = Document::open(&path).unwrap().0.graph().clone();
        let (node, kept) = (&g.nodes[0].id, &g.edges[0]);
        let other = g.edges.iter().find(|e| library.edge_type(&g, e) != library.edge_type(&g, kept)).unwrap();
        let wrong = Edit::Rebind { edge: id(kept), to: EdgeId { from: other.from.clone(), to: kept.to.clone() } };
        let mut broken: Vec<(Edit, Item)> = vec![
            (wrong, Item::Edge(EdgeId { from: other.from.clone(), to: kept.to.clone() })),
            (Edit::SetKernel { id: node.clone(), kernel: Some("nowhere".into()) }, Item::Node(node.clone())),
            (Edit::SetComponent { id: node.clone(), component: "some_component".into() }, Item::Node(node.clone())),
            (Edit::SetKnob { id: node.clone(), knob: "some_knob".into(), value: Some(1.0) }, Item::Node(node.clone())),
            (Edit::SetEdgeKnob { edge: id(kept), knob: "some_knob".into(), value: Some(1.0) }, Item::Edge(id(kept))),
            (Edit::SetInputType { name: g.inputs[0].name.clone(), ty: "SomeType".into() }, Item::Input(g.inputs[0].name.clone())),
            (Edit::SetOutputFrom { name: g.outputs[0].0.clone(), from: end(node, "nothing") }, Item::Node(node.clone())),
        ];
        // The first edge whose input must be bound, taken out.
        let needed = g.edges.iter().find(|e| {
            let about = g.nodes.iter().find(|n| n.id == e.to.node).map(|n| library.node(&g, n));
            let one = g.edges.iter().filter(|f| f.to == e.to).count() == 1;
            one && about.is_some_and(|a| a.inputs.iter().any(|p| p.name == e.to.port && p.need == Need::Always))
        });
        broken.extend(needed.map(|e| (Edit::Unbind(id(e)), Item::Node(e.to.node.clone()))));
        for (edit, at) in broken {
            let broken = apply(&Content { header: String::new(), graph: g.clone() }, &edit).unwrap().graph;
            let Err(reasons) = Program::compile(&broken, &lib) else { panic!("{}: {edit:?} compiles", path.display()) };
            let s = scene(&broken, &Layout::default(), &library, &reasons);
            assert_eq!(s.nowhere, Vec::<String>::new(), "{}: {edit:?}", path.display());
            let node = s.nodes.iter().any(|n| n.item == at && n.faulty);
            let edge = s.lines.iter().any(|l| l.item == at && !l.reasons.is_empty());
            assert!(node || edge, "{}: {edit:?}: {reasons:?}", path.display());
            // Every reason is written somewhere, whole.
            for r in &reasons {
                let said = |t: &String| t.ends_with(&r.reason);
                let on_nodes = s.nodes.iter().flat_map(|n| n.reasons.iter().map(|s| &s.text).chain(n.knobs.iter().flat_map(|k| &k.refused)));
                assert!(on_nodes.chain(s.lines.iter().flat_map(|l| &l.reasons)).any(said), "{r}");
                seen += 1;
            }
        }
    }
    assert!(seen > 100, "{seen}");
}

#[test]
fn a_type_has_one_colour_and_types_have_different_ones() {
    let library = Described::new(&mr_parts::library());
    let mut types: Vec<String> = vec![];
    for path in shipped() {
        let g = Document::open(&path).unwrap().0.graph().clone();
        types.extend(g.edges.iter().filter_map(|e| library.edge_type(&g, e)));
    }
    types.sort();
    types.dedup();
    let mut colours: Vec<_> = types.iter().map(|t| describe::colour(t)).collect();
    colours.sort();
    colours.dedup();
    assert_eq!(colours.len(), types.len());
}

/// Clicks, typed text and keys as a window gives them.
fn click(at: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }
}

#[test]
fn a_knob_typed_on_a_node_is_set_live_and_a_refused_one_shown() {
    let ctx = egui::Context::default();
    let steps = script::parse("hide inspector\nwait compiled\nzoom 1.5 node prim").unwrap();
    let mut app = App::new(&[format!("{ROOT}/graphs/spine.graph")], Some(Script::new(steps)));
    let t = Instant::now();
    let mut time = 0.0;
    let mut frame = |app: &mut App, events| {
        assert!(t.elapsed() < Duration::from_secs(120));
        time += 1.0 / 60.0;
        std::thread::sleep(Duration::from_millis(1));
        painted(app, &ctx, time, events)
    };
    // Where a text is drawn, the value of the knob left of its name.
    let find = |texts: &[(String, egui::Rect)], text: &str| texts.iter().find(|t| t.0 == text).map(|t| t.1);
    let value = loop {
        let texts = frame(&mut app, vec![]);
        if let Some(name) = find(&texts, "tmax")
            && app.editor.compiled()
            && !app.editor.shown().unwrap().session.outputs().is_empty()
            && app.editor.shown().unwrap().session.size().is_some()
        {
            break find(&texts, "1000").unwrap_or(name).center();
        }
    };
    let words = |app: &App| app.editor.shown().unwrap().session.outputs()[0].words.clone();
    let key = |key, pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
    let mut typed = |app: &mut App, text: &str, end: egui::Key| {
        frame(app, vec![egui::Event::PointerMoved(value)]);
        frame(app, vec![click(value, true)]);
        frame(app, vec![click(value, false)]);
        frame(app, vec![]);
        frame(app, vec![egui::Event::Text(text.into())]);
        frame(app, vec![key(end, true), key(end, false)]);
        frame(app, vec![]);
        frame(app, vec![])
    };
    let text = |app: &App| app.editor.shown().unwrap().doc.text();
    let before = words(&app);
    let was = text(&app);
    // Cancelled, nothing is set.
    typed(&mut app, "3", egui::Key::Escape);
    assert_eq!(text(&app), was);
    // No number: shown refused, nothing is set.
    let texts = typed(&mut app, "far", egui::Key::Enter);
    assert!(texts.iter().any(|t| t.0 == "`far` is not a number"), "{texts:?}");
    assert_eq!(text(&app), was);
    // Set: in the graph's text, in the running frame, by the same program.
    typed(&mut app, "1", egui::Key::Enter);
    assert!(text(&app).contains("node prim = primary tmax=1\n"), "{}", text(&app));
    while words(&app) == before {
        app.logic(&ctx);
        std::thread::sleep(Duration::from_millis(1));
        assert!(t.elapsed() < Duration::from_secs(120));
    }
    assert_eq!(app.editor.shown().unwrap().session.counts().0, 1);
    // One the program refuses: red on its node, the reason under its row, the graph as typed.
    app.editor.push(Command::parse("knob prim some_knob 3").unwrap());
    let texts = loop {
        app.logic(&ctx);
        if app.editor.compiled() && !app.editor.shown().unwrap().session.reasons().is_empty() {
            break typed(&mut app, "1", egui::Key::Escape);
        }
        std::thread::sleep(Duration::from_millis(1));
        assert!(t.elapsed() < Duration::from_secs(120));
    };
    assert!(texts.iter().any(|t| t.0 == "`primary` has no knob `some_knob`"), "{texts:?}");
    assert!(text(&app).contains("some_knob=3"));
}

#[test]
fn the_canvas_selects_moves_and_removes() {
    let mut app = App::new(&[format!("{ROOT}/graphs/spine.graph")], None);
    let run = |app: &mut App, lines: &[&str]| -> Vec<String> {
        lines.iter().for_each(|l| app.editor.push(Command::parse(l).unwrap()));
        app.editor.frame()
    };
    assert!(run(&mut app, &["pick node prim", "pick-also edge cam.camera prim.camera", "pick-also node walk", "pick-also node walk"]).is_empty());
    let prim = Item::Node("prim".into());
    let open = |app: &App| app.editor.shown().unwrap().selected.clone();
    assert_eq!(open(&app).len(), 2);
    // Moved and folded, renamed with its arrangement, tidied.
    assert!(run(&mut app, &["move node prim 10 -20", "fold node prim on", "rename-node prim first"]).is_empty());
    let first = Item::Node("first".into());
    assert!(open(&app).contains(&first));
    let layout = |app: &App| app.editor.shown().unwrap().doc.layout.clone();
    assert!(layout(&app).moved.contains(&(first.clone(), [10.0, -20.0])) && layout(&app).folded.contains(&first));
    assert!(run(&mut app, &["tidy", "undo"]).is_empty());
    assert!(layout(&app).moved.is_empty() && layout(&app).folded.contains(&prim));
    // Removed as one edit.
    let text = app.editor.shown().unwrap().doc.text();
    assert!(run(&mut app, &["pick node prim", "pick-also edge cam.camera prim.camera", "delete"]).is_empty());
    let g = app.editor.shown().unwrap().doc.graph().clone();
    assert!(!g.nodes.iter().any(|n| n.id == "prim") && !g.edges.iter().any(|e| e.to.node == "prim"));
    assert!(open(&app).is_empty());
    assert!(run(&mut app, &["undo"]).is_empty());
    assert_eq!(app.editor.shown().unwrap().doc.text(), text);
    // Refused: what the graph has not.
    assert_eq!(run(&mut app, &["pick node nothing", "move node nothing 1 1", "delete"]).len(), 3);
}
