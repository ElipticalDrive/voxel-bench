//! The boundary in the editor, without a window: fields typed and driven, worlds, where outputs
//! go and their features, options, isolation and the check, all by the commands of a script.
use mr_testing::{unfed, edge_between, graph, graph_text, rays, shown};
use std::{
    env, fs,
    path::PathBuf,
    process::{Command as Process, Stdio},
    time::{Duration, Instant},
};

use mr_core::{Graph, Options, Program, Status, Unmade, worker};
use mr_editor::{
    boundary::{self, Around, By, Checked, Line, Outside, Row, Sets},
    choose,
    command::{Ask, Asked, Command},
    doc::Item,
    editor::{Editor, Open},
    scene,
    session::{Launch, State},
};
use mr_parts::image::Image;

/// The spine's rays and its edges, found by the graph's shape: the rays' id, the camera's edge
/// into them (as `unbind` gives it), the rays' hits and the graph's output (the shading's).
fn spine_ids() -> (String, String, String, String) {
    let g = graph("spine.graph");
    let prim = rays(&g);
    let wire = edge_between(&g, &unfed(&g).id, &prim.id);
    let hits = edge_between(&g, &prim.id, &shown(&g).id);
    (prim.id.clone(), format!("{} {}", wire.from, wire.to), hits.from.to_string(), g.outputs[0].1.to_string())
}

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
/// Set for a worker process this test binary is.
const CHILD: &str = "MR_EDITOR_BOUNDARY_CHILD";

/// Serves as the worker process of these tests.
#[test]
fn child() {
    if env::var(CHILD).is_err() || !worker::asked_to_serve() {
        return;
    }
    worker::serve(|text| Program::compile_with(&Graph::parse(text)?, &mr_parts::library(), Options::default()).map_err(Unmade::from)).unwrap();
}

/// The editor's lines choosing the tests' world for the inputs of graph `g`.
fn world_lines(g: &mr_core::Graph) -> Vec<String> {
    mr_testing::worlds_chosen(g).iter().map(|(i, w)| format!("world {i} {w}")).collect()
}

/// An editor on a new graph of `text`, no world chosen.
fn unchosen(text: &str) -> Editor {
    let mut e = Editor::default();
    e.launch = Launch(|_| {
        let mut command = Process::new(env::current_exe().unwrap());
        command.args(["--exact", "child", "--nocapture", "--test-threads=1"]).env(CHILD, "1").stdout(Stdio::null());
        Ok(command)
    });
    make(&mut e, &["new", "check off", &format!("replace {}", text.replace('\n', "\\n"))]);
    e
}

/// [`unchosen`], the tests' world chosen for its inputs.
fn editor(text: &str) -> Editor {
    let mut e = unchosen(text);
    let worlds = world_lines(&Graph::parse(text).unwrap());
    make(&mut e, &worlds.iter().map(String::as_str).collect::<Vec<_>>());
    e
}

/// Makes the commands; none is refused.
fn make(e: &mut Editor, lines: &[&str]) {
    for l in lines {
        e.push(Command::parse(l).unwrap());
        assert_eq!(e.settle(), Vec::<String>::new(), "{l}");
    }
}

/// Why a command is refused.
fn refused(e: &mut Editor, line: &str) -> String {
    e.push(Command::parse(line).unwrap());
    let why = e.settle();
    assert_eq!(why.len(), 1, "{line}: {why:?}");
    why.join("")
}

fn open(e: &Editor) -> &Open {
    e.shown().unwrap()
}

/// Goes on, frames shown in a tile of `size`, until `done`.
fn until(e: &mut Editor, size: [u32; 2], what: &str, done: impl Fn(&Editor) -> bool) {
    let t = Instant::now();
    loop {
        e.graphs.iter_mut().for_each(|o| o.session.shown_at(size));
        e.frame();
        if done(e) {
            return;
        }
        let log: Vec<&str> = e.log.iter().map(|l| l.text.as_str()).collect();
        assert!(t.elapsed() < Duration::from_secs(120), "{what}: {}: {log:?}", open(e).session.state());
        std::thread::sleep(Duration::from_millis(1));
    }
}

const SIZE: [u32; 2] = [64, 40];

/// Until the newest program gave a frame, and another asked for after now.
fn settled(e: &mut Editor, size: [u32; 2]) -> Vec<u32> {
    until(e, size, "compiled", |e| e.compiled() && !open(e).session.outputs().is_empty());
    let n = open(e).session.counts().1;
    until(e, size, "two more frames", |e| open(e).session.counts().1 >= n + 2);
    open(e).session.outputs()[0].words.to_vec()
}

fn lines(e: &Editor, item: &str) -> Vec<Line> {
    let (o, g) = (open(e), open(e).doc.graph());
    match g.inputs.iter().find(|i| i.name == item) {
        Some(i) => boundary::input(g, &e.library, &e.outside(o), i),
        None => boundary::output(g, &e.library, &e.outside(o), item),
    }
}

fn row(lines: &[Line], name: &str) -> Row {
    let rows = lines.iter().filter_map(|l| if let Line::Row(r) = l { Some(r) } else { None });
    rows.clone().find(|r| r.name == name).unwrap_or_else(|| panic!("no row {name}: {lines:?}")).clone()
}

fn says(lines: &[Line], text: &str) -> bool {
    lines.iter().any(|l| matches!(l, Line::Said(t) if t == text) || matches!(l, Line::Pick { text: t, .. } if t == text))
}

#[test]
fn fields_are_driven_until_typed() {
    let mut e = editor(&graph_text("spine.graph"));
    let before = settled(&mut e, SIZE);
    assert_eq!(open(&e).session.outputs()[0].extent, Some(SIZE));
    // At first flown and following the view, the other fields typed.
    let by = |e: &Editor, f: &str| row(&lines(e, "view"), f).by.unwrap();
    let of = |e: &Editor| ["x", "y", "z", "tx", "ty", "tz", "w", "h", "fov", "shift"].map(|f| by(e, f));
    assert_eq!(of(&e), [By::Flown, By::Flown, By::Flown, By::Flown, By::Flown, By::Flown, By::View, By::View, By::Typed, By::Typed]);
    assert_eq!((row(&lines(&e, "view"), "w").value, row(&lines(&e, "view"), "fov").value), (64.0, 60.0));
    assert!(row(&lines(&e, "view"), "fov").other.is_none());
    // The pose reaches the program; so does the size, once it rested.
    make(&mut e, &["fly 3 0 2 0.2 0"]);
    let moved = settled(&mut e, SIZE);
    assert_ne!(moved, before);
    let eye = e.pose.unwrap().eye;
    assert_eq!(row(&lines(&e, "view"), "y").value as f32, eye[1] as f32);
    until(&mut e, [80, 30], "the size", |e| open(e).session.outputs()[0].extent == Some([80, 30]));
    until(&mut e, SIZE, "the size", |e| open(e).session.outputs()[0].extent == Some(SIZE));
    assert_eq!(settled(&mut e, SIZE), moved);
    // Switched by the mark to the value typed: it has the one it had, in the graph's text.
    e.push(row(&lines(&e, "view"), "y").other.unwrap());
    e.push(row(&lines(&e, "view"), "w").other.unwrap());
    assert!(e.frame().is_empty());
    let spec = |e: &Editor, f: &str| open(e).doc.graph().inputs[0].fields.iter().find(|g| g.0 == f).unwrap().1;
    assert_eq!((spec(&e, "y") as f32, spec(&e, "w")), (eye[1] as f32, 64.0));
    assert!(open(&e).doc.text().contains("w=64"));
    assert_eq!((by(&e, "y"), by(&e, "w"), by(&e, "h")), (By::Typed, By::Typed, By::View));
    assert_eq!(settled(&mut e, SIZE), moved);
    // It follows no longer; the others do.
    make(&mut e, &["fly 0 0 5 0 0"]);
    until(&mut e, [80, 30], "the height alone", |e| open(e).session.outputs()[0].extent == Some([64, 30]));
    assert_eq!(row(&lines(&e, "view"), "y").value as f32, eye[1] as f32);
    until(&mut e, SIZE, "the size", |e| open(e).session.outputs()[0].extent == Some(SIZE));
    let typed = settled(&mut e, SIZE);
    // A restart shows the same view.
    make(&mut e, &["restart"]);
    assert_eq!(settled(&mut e, SIZE), typed);
    // Typed over, then driven again: as flown all the time.
    make(&mut e, &["lock view y 30.5"]);
    assert_eq!(spec(&e, "y"), 30.5);
    assert_ne!(settled(&mut e, SIZE), typed);
    make(&mut e, &["drive view y", "drive view w"]);
    let compiled = open(&e).session.counts().0;
    let flown = settled(&mut e, SIZE);
    assert_eq!((row(&lines(&e, "view"), "y").value as f32, open(&e).session.counts().0), (e.pose.unwrap().eye[1] as f32, compiled));
    make(&mut e, &["fly 0 0 -5 0 0"]);
    assert_ne!(settled(&mut e, SIZE), flown);
    assert_eq!(settled(&mut e, SIZE), moved);
    // A value typed into a driven row types the field.
    e.push(row(&lines(&e, "view"), "fov").set(Some(45.0)));
    e.push(row(&lines(&e, "view"), "x").set(Some(1.5)));
    assert!(e.frame().is_empty());
    assert_eq!((spec(&e, "fov"), spec(&e, "x"), by(&e, "x")), (45.0, 1.5, By::Typed));
    // Renamed, it keeps who sets it.
    make(&mut e, &["rename-input view eye"]);
    assert_eq!(row(&lines(&e, "eye"), "x").by, Some(By::Typed));
    for no in ["lock eye nothing", "lock nothing x", "drive eye fov", "world eye test_world", "goes nothing view"] {
        assert!(!refused(&mut e, no).is_empty());
    }
}

/// With several worlds and none chosen, each input a world could feed offers the choice; a world
/// chosen for one input feeds every input of the graph it feeds that has none chosen; one chosen
/// after for one of them changes that one only; the graph runs.
#[test]
fn a_world_chosen_for_one_input_feeds_the_others_it_can() {
    let mut e = unchosen(&graph_text("spine.graph"));
    let tests = mr_testing::tests_world();
    let other = e.library.worlds.iter().map(|w| w.name).find(|w| *w != tests).expect("several worlds");
    for i in ["world", "colours", "lighting"] {
        assert!(says(&lines(&e, i), "world: none chosen"), "{i}: {:?}", lines(&e, i));
    }
    let chosen = |e: &Editor| {
        let mut all = open(e).around.worlds.clone();
        all.sort();
        all
    };
    let these = |w: [&str; 3]| ["colours", "lighting", "world"].into_iter().zip(w).map(|(i, w)| (i.to_string(), w.to_string())).collect::<Vec<_>>();
    // Chosen for one input: the others it feeds take it.
    make(&mut e, &[&format!("world lighting {other}")]);
    assert_eq!(chosen(&e), these([other, other, other]));
    assert!(says(&lines(&e, "colours"), &format!("world: {other}")) && says(&lines(&e, "colours"), "fed by the same world"));
    // Another for one of them: those chosen keep theirs.
    make(&mut e, &[&format!("world world {tests}")]);
    assert_eq!(chosen(&e), these([other, other, tests]));
    settled(&mut e, SIZE);
}

/// The toolbar's world menu: it lists every world feeding an input of the graph with the inputs
/// it feeds; one picked feeds every input it can, those chosen before included; a world that
/// feeds none is refused, naming those that do; the graph runs.
#[test]
fn one_world_picked_feeds_every_input_it_can() {
    let mut e = unchosen(&graph_text("spine.graph"));
    let tests = mr_testing::tests_world();
    let listed = boundary::feeders(open(&e).doc.graph(), &e.library);
    let feeding = |i: &str| e.library.feeding(&open(&e).doc.graph().inputs.iter().find(|n| n.name == i).unwrap().ty).len();
    for i in ["world", "colours", "lighting"] {
        assert_eq!(listed.iter().filter(|(_, fed)| fed.iter().any(|f| f == i)).count(), feeding(i), "{i}");
    }
    let other = listed.iter().map(|(w, _)| w.name).find(|w| *w != tests).expect("several worlds");
    let chosen = |e: &Editor| {
        let mut all = open(e).around.worlds.clone();
        all.sort();
        all
    };
    let all = |w: &str| ["colours", "lighting", "world"].map(|i| (i.to_string(), w.to_string())).to_vec();
    make(&mut e, &[&format!("world world {tests}"), &format!("worlds {other}")]);
    assert_eq!(chosen(&e), all(other));
    let said = refused(&mut e, "worlds no_such_world");
    assert!(said.contains("no world `no_such_world`") && said.contains(other), "{said}");
    assert_eq!(chosen(&e), all(other));
    make(&mut e, &[&format!("worlds {tests}")]);
    assert_eq!(chosen(&e), all(tests));
    settled(&mut e, SIZE);
}

/// The toolbar's inputs menu: every input some world feeds, each with exactly the worlds feeding
/// it; a world picked for one input (the lighting) feeds that input alone, the others keeping
/// theirs; the graph runs with its inputs from two worlds.
#[test]
fn a_world_picked_for_one_input_feeds_that_input_alone() {
    let mut e = editor(&graph_text("spine.graph"));
    let tests = mr_testing::tests_world();
    let graph = open(&e).doc.graph().clone();
    let listed = boundary::sources(&graph, &e.library);
    let mut names: Vec<_> = listed.iter().map(|(i, _)| i.as_str()).collect();
    names.sort();
    assert_eq!(names, ["colours", "lighting", "world"]);
    for (input, worlds) in &listed {
        let ty = &graph.inputs.iter().find(|i| &i.name == input).unwrap().ty;
        let feeding: Vec<_> = e.library.feeding(ty).iter().map(|w| w.name).collect();
        assert_eq!(worlds.iter().map(|w| w.name).collect::<Vec<_>>(), feeding, "{input}");
    }
    let lighting = &listed.iter().find(|(i, _)| i == "lighting").unwrap().1;
    let other = lighting.iter().map(|w| w.name).find(|w| *w != tests).expect("another world lights");
    make(&mut e, &[&format!("world lighting {other}")]);
    let mut chosen = open(&e).around.worlds.clone();
    chosen.sort();
    let want = [("colours", tests), ("lighting", other), ("world", tests)].map(|(i, w)| (i.to_string(), w.to_string()));
    assert_eq!(chosen, want.to_vec());
    settled(&mut e, SIZE);
}

#[test]
fn one_world_feeds_its_inputs() {
    let mut e = editor(&graph_text("spine.graph"));
    let before = settled(&mut e, SIZE);
    let world = e.library.worlds.iter().find(|w| w.name == mr_testing::tests_world()).unwrap().clone();
    let named = format!("world: {}", world.name);
    // Its settings once, on the first input it feeds; the others say so.
    let first = lines(&e, "world");
    assert!(says(&first, &named));
    for (name, default, _) in world.settings {
        let r = row(&first, name);
        assert_eq!((r.value, r.default, r.by), (*default, Some(*default), None));
    }
    for other in ["colours", "lighting"] {
        let l = lines(&e, other);
        assert!(says(&l, &named) && says(&l, "fed by the same world") && !l.iter().any(|l| matches!(l, Line::Row(_))), "{l:?}");
    }
    // The picker of its worlds.
    let Some(Line::Pick { choice, .. }) = first.first() else { panic!("{first:?}") };
    e.push(Command::Ask(Ask::pick(choice.clone(), None)));
    e.push(Command::Choose(world.name.into()));
    assert!(e.frame().is_empty() && e.asked.is_none());
    let (mut chosen, mut all) = (open(&e).around.worlds.clone(), mr_testing::worlds_chosen(&graph("spine.graph")));
    chosen.sort();
    all.sort();
    assert_eq!(chosen, all);
    settled(&mut e, SIZE);
    // A setting changed: another world, the whole of it given again; and back.
    let set = format!("setting {} size", world.name);
    make(&mut e, &[&format!("{set} 20")]);
    let small = settled(&mut e, SIZE);
    assert_ne!(small, before);
    assert_eq!(row(&lines(&e, "world"), "size").value, 20.0);
    make(&mut e, &["restart"]);
    assert_eq!(settled(&mut e, SIZE), small);
    make(&mut e, &[&format!("{set} -")]);
    assert_eq!(settled(&mut e, SIZE), before);
    // Its edits go on until paused, by the tick too.
    make(&mut e, &[&format!("setting {} edits 20", world.name), "fly 0 0 8 0 -0.4"]);
    let t = Instant::now();
    let mut seen = vec![];
    while seen.len() < 4 {
        assert!(t.elapsed() < Duration::from_secs(60));
        let w = settled(&mut e, SIZE);
        if seen.last() != Some(&w) {
            seen.push(w);
        }
    }
    e.push(row(&lines(&e, "world"), "paused").set(Some(1.0)));
    assert!(e.frame().is_empty() && e.held);
    let held = settled(&mut e, SIZE);
    for _ in 0..4 {
        assert_eq!(settled(&mut e, SIZE), held);
    }
    assert!(refused(&mut e, &format!("setting {} nothing 1", world.name)).contains("has no setting"));
    assert!(refused(&mut e, "world world nothing").contains("no world"));
    assert!(refused(&mut e, "setting nothing size 1").contains("no world"));
}

#[test]
fn inputs_nothing_feeds_or_reads_say_so() {
    let mut e = editor(&graph_text("spine.graph"));
    // Every stored type of the library names its fields: one it has not is what has none.
    make(&mut e, &["add-input nobodys SomeType"]);
    let l = lines(&e, "nobodys");
    assert!(says(&l, "empty value") && says(&l, "not read: dropped when compiled"), "{l:?}");
    assert!(!says(&lines(&e, "view"), "not read: dropped when compiled"));
    // Drawn so; a reason naming a field is on its row.
    make(&mut e, &["input-field view fov 70", "input-field view nothing 3"]);
    until(&mut e, SIZE, "the reason", |e| !open(e).session.reasons().is_empty());
    let o = open(&e);
    let mut opened = o.doc.layout.clone();
    opened.fold(Item::Input("view".into()), false);
    let shown = scene::Shown { graph: o.doc.graph(), layout: &opened, library: &e.library, reasons: o.session.reasons(), failure: None, status: None, building: &[], form: scene::Form::Full, outside: e.outside(o) };
    let s = scene::Scene::of(&shown, &mut |t, size, _| [t.len() as f32 * size * 0.5, size * 1.25]);
    let node = |name: &str| s.nodes.iter().find(|n| n.item == Item::Input(name.into())).unwrap();
    assert!(node("nobodys").dropped && !node("view").dropped);
    let all: Vec<Line> = node("view").lines.iter().map(|l| l.0.clone()).collect();
    assert!(row(&all, "nothing").refused.iter().any(|r| r.contains("has no field")) && row(&all, "fov").refused.is_empty());
}

#[test]
fn features_are_rows_of_outputs() {
    let mut e = editor(&graph_text("spine.graph"));
    let lit = settled(&mut e, SIZE);
    until(&mut e, SIZE, "the status", |e| open(e).session.status().is_some_and(|s| !s.features.is_empty()));
    let features = open(&e).session.status().unwrap().features.clone();
    let on = features[0].supported[0];
    // Requested by the view (its knob; not requested where unsaid); off it is another frame,
    // and said in the graph, on the view.
    let r = row(&lines(&e, "image"), on);
    assert_eq!((r.value, r.default), (1.0, Some(0.0)));
    e.push(r.set(Some(0.0)));
    assert!(e.frame().is_empty());
    assert!(open(&e).doc.text().contains(&format!(" {on}=0\n")), "{}", open(&e).doc.text());
    until(&mut e, SIZE, "the other frame", |e| e.compiled() && *open(e).session.outputs()[0].words != lit);
    assert_eq!(row(&lines(&e, "image"), on).value, 0.0);
    assert!(says(&lines(&e, "image"), &format!("left out: {on}")));
    until(&mut e, SIZE, "built", |e| open(e).session.state() != State::Building);
    assert_eq!(open(&e).session.state(), State::Runs { left_out: vec![format!("{on} (image)")] });
    e.push(row(&lines(&e, "image"), on).set(Some(1.0)));
    e.frame();
    assert_eq!(settled(&mut e, SIZE), lit);
    // Those nothing on the path gives are listed.
    let g = open(&e).doc.graph().clone();
    make(&mut e, &[&format!("add-output seen {}", spine_ids().2)]);
    until(&mut e, SIZE, "the second output", |e| e.compiled() && open(e).session.status().is_some_and(|s| s.features.len() == 2));
    assert_ne!(*open(&e).doc.graph(), g);
    assert!(says(&lines(&e, "seen"), &format!("{on}: not supported here")), "{:?}", lines(&e, "seen"));
}

/// Two views over one world, `near` requesting the lighting and `far` not, each seen through
/// a spine of its own into an output of its own.
const TWO_VIEWS: &str = "input near : camera data w=64 h=40 lighting=1\ninput far : camera data w=64 h=40 lighting=0\n\
     input world : world changes\ninput colours : materials\ninput lighting : lights\n\
     node store = dense_grid\nnode walk = dda\nedge world -> store.changes\nedge store.volume -> walk.volume\n\
     node cam_n = pinhole_camera\nnode prim_n = primary\nnode shade_n = face_shade\n\
     edge near -> cam_n.view\nedge cam_n.camera -> prim_n.camera\nedge walk.query -> prim_n.query\n\
     edge near -> prim_n.view\nedge prim_n.hits -> shade_n.hits\nedge colours -> shade_n.materials\n\
     edge lighting -> shade_n.lights\nedge near -> shade_n.view\n\
     node cam_f = pinhole_camera\nnode prim_f = primary\nnode shade_f = face_shade\n\
     edge far -> cam_f.view\nedge cam_f.camera -> prim_f.camera\nedge walk.query -> prim_f.query\n\
     edge far -> prim_f.view\nedge prim_f.hits -> shade_f.hits\nedge colours -> shade_f.materials\n\
     edge lighting -> shade_f.lights\nedge far -> shade_f.view\n\
     output lit = shade_n.colour\noutput flat = shade_f.colour\n";

#[test]
fn each_output_shows_the_features_of_its_own_view() {
    let mut e = editor(TWO_VIEWS);
    until(&mut e, SIZE, "the status", |e| open(e).session.status().is_some_and(|s| s.features.len() == 2));
    let views: Vec<_> = open(&e).session.status().unwrap().features.iter().map(|f| (f.output.clone(), f.views.clone())).collect();
    let named = |o: &str, v: &str| (o.to_string(), vec![v.to_string()]);
    assert_eq!(views, [named("lit", "near"), named("flat", "far")]);
    // Nothing is made twice for a feature: every edge of the graph is made once, but the one
    // the far view's lighting, not requested, leaves out.
    let made = &open(&e).session.status().unwrap().made_from;
    let edges = open(&e).doc.graph().edges.iter().map(|g| format!("{} -> {}", g.from, g.to));
    let kept: Vec<String> = edges.filter(|g| g != "lighting.value -> shade_f.lights").collect();
    assert_eq!(*made, kept);
    // Each output's row is its own view's knob, its `left out` line its own view's.
    let sets = |input: &str| Sets::Field { input: input.into(), field: "lighting".into(), driven: false };
    let (lit, flat) = (row(&lines(&e, "lit"), "lighting"), row(&lines(&e, "flat"), "lighting"));
    assert_eq!((lit.value, lit.sets.clone()), (1.0, sets("near")));
    assert_eq!((flat.value, flat.sets.clone()), (0.0, sets("far")));
    assert!(!says(&lines(&e, "lit"), "left out: lighting"), "{:?}", lines(&e, "lit"));
    assert!(says(&lines(&e, "flat"), "left out: lighting"), "{:?}", lines(&e, "flat"));
    // Each view input shows its own knob.
    assert_eq!(row(&lines(&e, "near"), "lighting").value, 1.0);
    assert_eq!(row(&lines(&e, "far"), "lighting").value, 0.0);
    // Setting the far output's row sets the far view's field alone.
    e.push(flat.set(Some(1.0)));
    assert!(e.frame().is_empty());
    let text = open(&e).doc.text();
    assert!(text.contains("input far : camera data w=64 h=40 lighting=1\n"), "{text}");
    assert!(text.contains("input near : camera data w=64 h=40 lighting=1\n"), "{text}");
    until(&mut e, SIZE, "compiled anew", |e| e.compiled() && open(e).session.status().is_some_and(|s| s.features.iter().all(|f| f.left_out.is_empty())));
    assert_eq!(row(&lines(&e, "flat"), "lighting").value, 1.0);
    assert!(!says(&lines(&e, "flat"), "left out: lighting"), "{:?}", lines(&e, "flat"));
}

#[cfg(unix)]
#[test]
fn an_output_is_written_once_off_the_ui_thread() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("write-one-held");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let held = dir.join("hits");
    assert!(Process::new("mkfifo").arg(&held).status().unwrap().success());
    let mut e = editor(&(graph_text("spine.graph") + &format!("output hits = {}\n", spine_ids().2)));
    settled(&mut e, SIZE);
    make(&mut e, &[&format!("goes hits file {}", held.display()), "pause"]);
    until(&mut e, SIZE, "idle", |e| !open(e).session.busy());
    let hits = open(&e).session.outputs().iter().find(|o| o.name == "hits").unwrap().words.clone();
    e.push(Command::parse("write-one hits").unwrap());
    // Frames go on while nobody reads the file.
    let during: Vec<String> = (0..20).flat_map(|_| e.frame()).collect();
    let words = e.files.words();
    // Read before any assertion: a test that fails with the write held never ends.
    let bytes = fs::read(&held).unwrap();
    assert!(during.is_empty(), "{during:?}");
    assert_eq!(words, ["writing hits"]);
    assert_eq!(mr_parts::sink::words_of(&bytes), *hits);
    assert!(e.settle().is_empty());
    assert!(says(&lines(&e, "hits"), &format!("wrote {}", held.display())));
    // One that cannot be written is refused once it failed.
    make(&mut e, &[&format!("goes hits file {}/x", held.display())]);
    let why = refused(&mut e, "write-one hits");
    assert!(why.contains("output `hits`"), "{why}");
}

#[test]
fn outputs_go_where_they_are_told() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("outputs");
    let _ = fs::remove_dir_all(&dir);
    let (ppm, words) = (dir.join("image.ppm"), dir.join("hits"));
    fs::create_dir_all(&dir).unwrap();
    let mut e = editor(&(graph_text("spine.graph") + &format!("output hits = {}\n", spine_ids().2)));
    settled(&mut e, SIZE);
    assert!(says(&lines(&e, "image"), "to view") && says(&lines(&e, "hits"), "to view"));
    assert!(refused(&mut e, "goes seen view").contains("no output node or observed edge"));
    assert!(refused(&mut e, "write-one image").contains("goes to no file"));
    // By the picker, the path typed in it.
    let typed = format!("file {}", ppm.display());
    make(&mut e, &[&format!("ask goes image filter {typed}")]);
    let Some((_, Ask { asked: Asked::Pick(choice), filter, .. })) = e.asked.clone() else { panic!() };
    let groups = choose::filtered(&choose::groups(&e.offer(&filter), &choice), &filter);
    assert_eq!(groups.iter().flat_map(|g| &g.entries).map(|e| e.key.as_str()).collect::<Vec<_>>(), [typed.as_str()]);
    make(&mut e, &[&format!("choose {typed}"), &format!("goes hits file {}", words.display())]);
    assert!(says(&lines(&e, "image"), &format!("to {typed}")) && says(&lines(&e, "image"), "nothing written yet"));
    settled(&mut e, SIZE);
    assert!(!ppm.exists());
    // Once.
    make(&mut e, &["write-one image", "write-one hits"]);
    let shown = mr_parts::show(&open(&e).session.outputs()[0], Some(SIZE)).unwrap();
    let saved = |image: &Image| {
        image.save_ppm(&dir.join("again.ppm")).unwrap();
        fs::read(dir.join("again.ppm")).unwrap()
    };
    assert_eq!(fs::read(&ppm).unwrap(), saved(&shown));
    let hits = open(&e).session.outputs().iter().find(|o| o.name == "hits").unwrap().words.clone();
    assert_eq!(mr_parts::sink::words_of(&fs::read(&words).unwrap()), *hits);
    assert!(says(&lines(&e, "image"), &format!("wrote {}", ppm.display())));
    fs::remove_file(&ppm).unwrap();
    settled(&mut e, SIZE);
    assert!(!ppm.exists());
    // Every frame, while ticked.
    e.push(row(&lines(&e, "image"), "write").set(Some(1.0)));
    e.frame();
    until(&mut e, SIZE, "a file", |_| ppm.exists());
    make(&mut e, &["fly 4 0 2 0.3 0"]);
    settled(&mut e, SIZE);
    make(&mut e, &["pause"]);
    until(&mut e, SIZE, "idle", |e| !open(e).session.busy());
    assert_eq!(fs::read(&ppm).unwrap(), saved(&mr_parts::show(&open(&e).session.outputs()[0], Some(SIZE)).unwrap()));
    make(&mut e, &["run", "write image off"]);
    settled(&mut e, SIZE);
    fs::remove_file(&ppm).unwrap();
    settled(&mut e, SIZE);
    assert!(!ppm.exists());
    // What cannot be written is said, once.
    make(&mut e, &[&format!("goes hits file {}/hits/x", words.display()), "write hits on"]);
    settled(&mut e, SIZE);
    settled(&mut e, SIZE);
    assert_eq!(e.log.iter().filter(|l| l.text.starts_with("output hits: not written")).count(), 1);
    // An output renamed goes where it went.
    make(&mut e, &["rename-output image picture"]);
    assert!(says(&lines(&e, "picture"), &format!("to {typed}")));
}

/// What both isolations report alike (what a build took, and from where, is as it happened;
/// so is what the last frame ran, of a status told after some frame: the one after a swap runs
/// everything).
fn alike(s: &Status) -> Status {
    let (ran, units) = (vec![], 0);
    Status { builds: vec![], swap_checks: vec![], waits: 0, relayed: 0, dropped: 0, ran, units, ..s.clone() }
}

/// A storage a knob remakes is filled again from the world through the session, as at the first
/// frame: for each knob the spine's storage declares, each value other than its default, the
/// image after the knob is set live equals the image of the graph made with the value, and
/// setting it back gives the image before; so too while the world is held, and in a process.
#[test]
fn a_storage_remade_by_a_knob_is_filled_again_from_the_world() {
    let g = graph("spine.graph");
    let store = mr_testing::storage(&g).clone();
    let knobs = mr_parts::library().component(&store.component).expect("the storage's component").knobs;
    let mut cases = vec![];
    for k in &knobs {
        for value in mr_testing::other_values(k) {
            let mut fresh = g.clone();
            fresh.nodes.iter_mut().find(|n| n.id == store.id).unwrap().knobs.push((k.name.into(), value));
            cases.push((k.name, k.default, value, settled(&mut editor(&fresh.to_string()), SIZE)));
        }
    }
    assert!(!cases.is_empty(), "{} declares no knob", store.component);
    let mut e = editor(&g.to_string());
    let before = settled(&mut e, SIZE);
    let tried = |e: &mut Editor, how: &str| {
        for (knob, default, value, expected) in &cases {
            make(e, &[&format!("knob {} {knob} {value}", store.id)]);
            assert!(settled(e, SIZE) == *expected, "{how}: knob `{knob}` at {value}");
            make(e, &[&format!("knob {} {knob} {default}", store.id)]);
            assert!(settled(e, SIZE) == before, "{how}: knob `{knob}` back at {default}");
        }
    };
    tried(&mut e, "by thread");
    e.push(row(&lines(&e, mr_testing::world(&g)), "paused").set(Some(1.0)));
    assert!(e.frame().is_empty() && e.held);
    tried(&mut e, "the world held");
    make(&mut e, &["isolate process"]);
    assert_eq!(settled(&mut e, SIZE), before);
    tried(&mut e, "in a process, the world held");
}

#[test]
fn options_and_isolation_compile_anew() {
    let mut e = editor(&graph_text("spine.graph"));
    let by_thread = settled(&mut e, SIZE);
    let done = |e: &mut Editor| {
        settled(e, SIZE);
        until(e, SIZE, "built", |e| open(e).session.status().is_some_and(|s| s.building.is_empty() && s.made));
        let n = open(e).session.counts().1;
        until(e, SIZE, "more frames", |e| open(e).session.counts().1 > n + 2);
    };
    // Every option is a row with its doc, its default the core's.
    let (run, _) = boundary::page(&Outside::of(&Around::default()));
    for (words, k) in Options::KNOBS.iter().map(|o| (o.words, &o.knob)) {
        assert!(!words.contains('_'), "{words}");
        let r = row(&run, words);
        assert_eq!((Some(r.value), r.default, r.doc.as_str()), (Options::default().get(k.name), Some(k.default), k.doc));
        assert!(matches!(r.sets, Sets::Option(n) if n == k.name));
    }
    done(&mut e);
    let before = open(&e).session.counts().0;
    let edges = open(&e).session.status().unwrap().edges.clone();
    make(&mut e, &["option fuse 0"]);
    assert_eq!(open(&e).session.counts().0, before + 1);
    done(&mut e);
    assert_ne!(open(&e).session.status().unwrap().edges, edges);
    assert_eq!(*open(&e).session.outputs()[0].words, by_thread);
    assert!(refused(&mut e, "option fuse 2").contains("off"));
    assert!(refused(&mut e, "option nothing 1").contains("no option"));
    make(&mut e, &["option fuse -"]);
    done(&mut e);
    let thread = alike(open(&e).session.status().unwrap());
    // In a process: the same frames, the same report.
    make(&mut e, &["isolate process"]);
    done(&mut e);
    assert_eq!(*open(&e).session.outputs()[0].words, by_thread);
    assert_eq!(alike(open(&e).session.status().unwrap()), thread);
    // Knobs go to it; the reasons come with their places.
    let compiled = open(&e).session.counts().0;
    let (prim, wire, ..) = spine_ids();
    make(&mut e, &[&format!("knob {prim} tmax 1")]);
    until(&mut e, SIZE, "the knob", |e| *open(e).session.outputs()[0].words != by_thread);
    assert_eq!(open(&e).session.counts().0, compiled);
    make(&mut e, &[&format!("unbind {wire}")]);
    until(&mut e, SIZE, "the reasons", |e| !open(e).session.reasons().is_empty());
    let reasons = open(&e).session.reasons().to_vec();
    assert!(matches!(open(&e).session.state(), State::NotAsShown(_)) && reasons.iter().any(|r| r.at.contains(&prim)));
    make(&mut e, &["isolate thread"]);
    until(&mut e, SIZE, "the reasons", |e| e.compiled());
    assert_eq!(open(&e).session.reasons(), reasons);
}

#[test]
fn a_frame_is_checked_against_the_reference() {
    let mut e = editor(&graph_text("spine.graph"));
    make(&mut e, &[&format!("reference {ROOT}/graphs/reference.graph")]);
    settled(&mut e, SIZE);
    assert!(open(&e).session.checked().is_none());
    let done = |e: &mut Editor| -> Vec<(String, usize, usize)> {
        until(e, SIZE, "the check", |e| open(e).session.checked().is_some_and(|c| *c != Checked::Asked));
        match open(e).session.checked().unwrap() {
            Checked::Done { outputs, .. } => outputs.clone(),
            c => panic!("{c}"),
        }
    };
    let all = (SIZE[0] * SIZE[1]) as usize;
    make(&mut e, &["fly 2 1 3 0.3 -0.1"]);
    settled(&mut e, SIZE);
    make(&mut e, &["check now"]);
    assert_eq!(done(&mut e), [("image".into(), all, all)]);
    assert!(e.log.iter().any(|l| l.text.contains("frames compared with the reference renderer")));
    let (_, page) = boundary::page(&e.outside(open(&e)));
    assert!(says(&page, "as the reference: image 100 %"), "{page:?}");
    // Broken by a knob.
    make(&mut e, &[&format!("knob {} tmax 3", spine_ids().0)]);
    settled(&mut e, SIZE);
    make(&mut e, &["check now"]);
    let broken = done(&mut e);
    assert!(broken[0].1 < broken[0].2, "{broken:?}");
    // On, the first frame after each compile is checked; what was said of the last is gone.
    make(&mut e, &[&format!("knob {} tmax -", spine_ids().0), "check on", "restart"]);
    until(&mut e, SIZE, "compiled", |e| e.compiled());
    assert_eq!(done(&mut e), [("image".into(), all, all)]);
    // A world edited all along: the reference is given every value.
    let world = mr_testing::tests_world();
    make(&mut e, &[&format!("setting {world} edits 20"), "check off"]);
    settled(&mut e, SIZE);
    make(&mut e, &["check now"]);
    assert_eq!(done(&mut e), [("image".into(), all, all)]);
    // Another reference; one that is none.
    make(&mut e, &["reference nothing.graph", "check now"]);
    until(&mut e, SIZE, "why not", |e| matches!(open(e).session.checked(), Some(Checked::Not(_))));
    assert_eq!((boundary::percent(99_999, 100_000).as_str(), boundary::percent(5, 5).as_str()), ("99.99 %", "100 %"));
    assert_eq!(boundary::percent(0, 0), "no score (none compared)");
}

#[cfg(unix)]
#[test]
fn the_reference_is_read_off_the_ui_thread() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("reference-held");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let held = dir.join("reference.graph");
    assert!(Process::new("mkfifo").arg(&held).status().unwrap().success());
    let mut e = editor(&graph_text("spine.graph"));
    make(&mut e, &[&format!("reference {}", held.display())]);
    settled(&mut e, SIZE);
    make(&mut e, &["check now"]);
    // Frames go on while nobody writes the reference.
    let during: Vec<String> = (0..20).flat_map(|_| e.frame()).collect();
    let asked = open(&e).session.checked().cloned();
    // Written before any assertion: a test that fails with the read held never ends.
    fs::write(&held, fs::read(format!("{ROOT}/graphs/reference.graph")).unwrap()).unwrap();
    assert!(during.is_empty(), "{during:?}");
    assert_eq!(asked, Some(Checked::Asked));
    until(&mut e, SIZE, "the check", |e| open(e).session.checked().is_some_and(|c| *c != Checked::Asked));
    let all = (SIZE[0] * SIZE[1]) as usize;
    match open(&e).session.checked().unwrap() {
        Checked::Done { outputs, .. } => assert_eq!(*outputs, [("image".to_string(), all, all)]),
        c => panic!("{c}"),
    }
}

#[test]
fn a_check_names_the_corner_cases_the_reference_is_set_to() {
    let mut e = editor(&graph_text("spine.graph"));
    make(&mut e, &[&format!("reference {ROOT}/graphs/reference.graph")]);
    let odd = [SIZE[0] + 1, SIZE[1]];
    settled(&mut e, odd);
    make(&mut e, &["check now"]);
    until(&mut e, odd, "the check", |e| open(e).session.checked().is_some_and(|c| *c != Checked::Asked));
    let Checked::Done { outputs, cases, .. } = open(&e).session.checked().unwrap() else { panic!("not done") };
    assert!(outputs[0].1 == outputs[0].2, "{outputs:?}");
    assert_eq!(*cases, ["contact = step (set on cells)", "crossing = xyz (set on cells)"]);
    let (_, page) = boundary::page(&e.outside(open(&e)));
    assert!(says(&page, "corner case contact = step (set on cells)"), "{page:?}");
    let groups = mr_editor::report::groups(open(&e), &e.library, None);
    assert!(groups.iter().any(|g| g.summary.contains("contact = step")));
    assert_eq!(e.log.iter().filter(|l| l.text.contains("contact = step")).count(), 1);
}

/// The world of known pictures, among those the editor offers for pictures.
fn textured(e: &Editor) -> &'static str {
    let one = mr_testing::pictured_by_side();
    assert!(e.library.feeding("pictures").iter().any(|w| w.name == one), "{one}");
    one
}

/// Blocks seen by primary rays over the dda, shaded per face with pictures; every input fed by
/// the world of known pictures.
fn pictured() -> Editor {
    let text = "input view : camera data w=64 h=40 x=2 y=1.5 z=-4 tx=2 ty=0.5 tz=0.5 lighting=1 textures=1\n\
         input cells : world changes\ninput colours : materials\ninput lighting : lights\n\
         input pictures : pictures\n\
         node cam = pinhole_camera\nnode store = dense_grid\nnode walk = dda\nnode prim = primary\nnode shade = face_shade\n\
         edge view -> cam.view\nedge cells -> store.changes\nedge store.volume -> walk.volume\n\
         edge cam.camera -> prim.camera\nedge walk.query -> prim.query\nedge view -> prim.view\n\
         edge prim.hits -> shade.hits\nedge colours -> shade.materials\nedge lighting -> shade.lights\n\
         edge view -> shade.view\nedge pictures -> shade.pictures\noutput image = shade.colour\n";
    let mut e = unchosen(text);
    let world = textured(&e);
    let inputs: Vec<String> = boundary::sources(open(&e).doc.graph(), &e.library).into_iter().map(|(i, _)| i).collect();
    for i in inputs {
        make(&mut e, &[&format!("world {i} {world}")]);
    }
    e
}

#[test]
fn textures_are_a_feature_of_outputs_fed_by_the_textured_world() {
    let mut e = pictured();
    // The world is listed for the pictures, its knobs shown.
    let sources = boundary::sources(open(&e).doc.graph(), &e.library);
    assert!(sources.iter().any(|(i, w)| i == "pictures" && w.iter().any(|w| w.name == textured(&e))), "{:?}", sources.iter().map(|s| &s.0).collect::<Vec<_>>());
    // One of its inputs holds its settings, the others say they are fed by the same world.
    let inputs: Vec<String> = sources.iter().map(|s| s.0.clone()).collect();
    let rows = |i: &String| lines(&e, i).into_iter().filter_map(|l| if let Line::Row(r) = l { Some(r) } else { None }).collect::<Vec<_>>();
    let held: Vec<Vec<Row>> = inputs.iter().map(rows).filter(|r| r.iter().any(|r| r.name == "size")).collect();
    assert_eq!(held.len(), 1, "{inputs:?}");
    assert_eq!(held[0].iter().take(3).map(|r| (r.name.as_str(), r.value)).collect::<Vec<_>>(), [("size", 3.0), ("edits", 0.0), ("seed", 0.0)]);
    let lit = settled(&mut e, SIZE);
    until(&mut e, SIZE, "the status", |e| open(e).session.status().is_some_and(|s| !s.features.is_empty()));
    // Requested by the view: its knob, not requested where unsaid.
    let r = row(&lines(&e, "image"), "textures");
    assert_eq!((r.value, r.default), (1.0, Some(0.0)));
    // Off: rebuilt, another frame, the view's knob said so.
    e.push(r.set(Some(0.0)));
    assert!(e.frame().is_empty());
    assert!(open(&e).doc.text().contains("lighting=1 textures=0\n"), "{}", open(&e).doc.text());
    until(&mut e, SIZE, "the other frame", |e| e.compiled() && *open(e).session.outputs()[0].words != lit);
    assert_eq!(row(&lines(&e, "image"), "textures").value, 0.0);
    assert!(says(&lines(&e, "image"), "left out: textures"), "{:?}", lines(&e, "image"));
    e.push(row(&lines(&e, "image"), "textures").set(Some(1.0)));
    e.frame();
    assert_eq!(settled(&mut e, SIZE), lit);
}

#[test]
fn a_graph_fed_no_pictures_says_textures_are_not_supported() {
    let mut e = editor(&graph_text("spine.graph"));
    settled(&mut e, SIZE);
    until(&mut e, SIZE, "the status", |e| open(e).session.status().is_some_and(|s| !s.features.is_empty()));
    let l = lines(&e, "image");
    assert!(says(&l, "textures: not supported here"), "{l:?}");
}
