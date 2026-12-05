//! The status, the library and the log without a window: what their models list of running
//! graphs and of the whole library, and their groups, filters and names by commands.
use std::{
    collections::BTreeSet,
    fs,
    time::{Duration, Instant},
};

use mr_editor::{
    App,
    catalogue::{self, COMPONENTS, Scores, WORLDS},
    command::Command,
    doc::Item,
    editor::{Editor, Open},
    prefs,
    report::{self, Cell, Group},
    said::Kind,
    scene,
    session::State,
};
use mr_parts::flown::Pose;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn make(e: &mut Editor, lines: &[&str]) {
    for l in lines {
        e.push(Command::parse(l).unwrap());
        assert_eq!(e.settle(), Vec::<String>::new(), "{l}");
    }
}

fn refused(e: &mut Editor, line: &str) -> String {
    e.push(Command::parse(line).unwrap());
    e.settle().join("")
}

fn open(e: &Editor) -> &Open {
    e.shown().unwrap()
}

/// The editor's lines choosing the tests' world for the inputs of graph `g`.
fn world_lines(g: &mr_core::Graph) -> Vec<String> {
    mr_testing::worlds_chosen(g).iter().map(|(i, w)| format!("world {i} {w}")).collect()
}

fn editor(name: &str, more: &[&str]) -> Editor {
    let mut e = Editor::default();
    let path = format!("open {ROOT}/graphs/{name}");
    make(&mut e, &["pause", &path, "check off"]);
    let worlds = world_lines(&mr_testing::graph(name));
    make(&mut e, &worlds.iter().map(String::as_str).collect::<Vec<_>>());
    make(&mut e, more);
    make(&mut e, &["run"]);
    e
}

fn until(e: &mut Editor, what: &str, done: impl Fn(&Editor) -> bool) {
    let t = Instant::now();
    loop {
        e.graphs.iter_mut().for_each(|o| o.session.shown_at([64, 40]));
        e.frame();
        if done(e) {
            return;
        }
        let log: Vec<&str> = e.log.iter().map(|l| l.text.as_str()).collect();
        assert!(t.elapsed() < Duration::from_secs(120), "{what}: {}: {log:?}", open(e).session.state());
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn group(e: &Editor, key: &str) -> Option<Group> {
    report::groups(open(e), &e.library, e.disk.now()).into_iter().find(|g| g.key == key)
}

fn rows(e: &Editor, key: &str) -> Vec<Vec<Cell>> {
    group(e, key).map_or(vec![], |g| g.rows)
}

/// The lines of the log of `kind`.
fn said(e: &Editor, kind: Kind) -> Vec<String> {
    e.log.iter().filter(|l| l.kind == kind).map(|l| l.text.clone()).collect()
}

#[test]
fn the_status_lists_what_the_program_reports() {
    for name in ["spine.graph", "spine-async.graph"] {
        let mut e = editor(name, &[]);
        until(&mut e, "frames", |e| open(e).session.status().is_some() && open(e).session.over(Duration::from_secs(1)).is_some());
        let (g, status) = (open(&e).doc.graph().clone(), open(&e).session.status().unwrap().clone());
        let placed = rows(&e, "placement");
        for n in &g.nodes {
            let mine: Vec<_> = placed.iter().filter(|r| r[0].item == Some(Item::Node(n.id.clone()))).collect();
            let engines = status.placement.iter().find(|p| p.0 == n.id).unwrap().1.join(", ");
            assert!(mine.len() == 1 && mine[0][1].text == n.component && mine[0][3].text == engines, "{}: {mine:?}", n.id);
        }
        let edges = rows(&e, "edges");
        for x in &g.edges {
            let id = mr_editor::doc::EdgeId::of(x);
            assert_eq!(edges.iter().filter(|r| r[0].item == Some(Item::Edge(id.clone()))).count(), 1, "{id}");
        }
        assert_eq!(edges.len(), status.edges.len());
        assert_eq!(rows(&e, "async").len(), status.arrived.iter().chain(&status.replaced).map(|s| &s.0).collect::<BTreeSet<_>>().len());
        assert_eq!(rows(&e, "features").len(), g.outputs.len());
        // Every row has a cell per column.
        for g in report::groups(open(&e), &e.library, None) {
            g.rows.iter().for_each(|r| assert_eq!(r.len(), g.columns.len(), "{}", g.key));
        }
        // Judged once a rate is wanted.
        assert!(rows(&e, "judged").is_empty());
        make(&mut e, &["want 5"]);
        until(&mut e, "a judgement", |e| !rows(e, "judged").is_empty());
        assert!(rows(&e, "judged")[0][0].text.contains("64x40"));
    }
}

#[test]
fn builds_and_swap_checks_appear_as_they_finish() {
    let mut e = editor("spine.graph", &["option swap_checks 2"]);
    until(&mut e, "a build and its swap check", |e| {
        open(e).session.status().is_some_and(|s| s.building.is_empty() && !s.builds.is_empty() && !s.swap_checks.is_empty()) && !said(e, Kind::Swap).is_empty()
    });
    let status = open(&e).session.status().unwrap().clone();
    assert_eq!(rows(&e, "builds").len(), status.builds.len());
    assert_eq!(rows(&e, "swaps").len(), status.swap_checks.len());
    assert!(rows(&e, "builds").iter().chain(&rows(&e, "swaps")).all(|r| r[0].item.is_some()));
    // Each is said once, with where it is.
    assert_eq!(said(&e, Kind::Build).len(), status.builds.len(), "{:?}", said(&e, Kind::Build));
    assert_eq!(said(&e, Kind::Swap).len(), status.swap_checks.len());
    let built = e.log.iter().find(|l| l.kind == Kind::Build).unwrap();
    assert_eq!(built.place, status.builds[0].function);
}

#[test]
fn a_failure_appears_and_clears_on_restart() {
    let mut e = editor("columns.graph", &[]);
    until(&mut e, "a frame", |e| !open(e).session.outputs().is_empty());
    assert!(group(&e, "reasons").is_none());
    let level = Pose { pitch: 0.0, ..e.pose.unwrap() };
    e.pose = Some(Pose { pitch: -0.5, ..level });
    until(&mut e, "the failure", |e| matches!(open(e).session.state(), State::Failed(_)));
    let why = rows(&e, "reasons");
    assert!(why.len() == 1 && why[0][0].item.is_some() && why[0][1].text.starts_with("refused"), "{why:?}");
    assert_eq!(said(&e, Kind::Failure).len(), 1);
    e.pose = Some(level);
    make(&mut e, &["restart"]);
    until(&mut e, "the restart", |e| e.compiled() && matches!(open(e).session.state(), State::Runs { .. } | State::Building));
    assert!(group(&e, "reasons").is_none());
    assert_eq!(said(&e, Kind::Restart).len(), 1);
}

#[test]
fn the_library_lists_everything_once() {
    let e = Editor::default();
    let lib = mr_parts::library();
    let of = |filter: &str, section: &str| catalogue::sections(&e.library, filter).into_iter().find(|s| s.0 == section).unwrap().1;
    let mut names: Vec<String> = of("", COMPONENTS).iter().flat_map(|g| g.entries.iter().map(|e| e.key.clone())).collect();
    names.sort();
    let mut declared: Vec<String> = lib.components().iter().map(|c| c.0.to_string()).collect();
    declared.sort();
    assert_eq!(names, declared);
    for g in of("", COMPONENTS) {
        assert!(e.library.node_types.iter().any(|t| t.name == g.name), "{}", g.name);
    }
    let worlds: Vec<String> = of("", WORLDS).iter().flat_map(|g| g.entries.iter().map(|e| e.key.clone())).collect();
    assert_eq!(worlds, mr_parts::worlds().iter().map(|w| w.0.to_string()).collect::<Vec<_>>());
    assert_eq!(e.library.api_facts.len(), lib.apis().len());
    // Every port's type is listed with the port.
    for (name, make) in lib.components() {
        for p in &make().inputs {
            let port = format!("{name}.{}", p.name);
            assert_eq!(e.library.edge_types.iter().filter(|t| t.taken.contains(&port)).count(), 1, "{port}");
        }
    }
    // Filtered by words anywhere.
    let one = declared[0].as_str();
    assert!(of(one, COMPONENTS).iter().any(|g| g.entries.iter().any(|e| e.key == one)));
    assert!(of("no such words anywhere at all", COMPONENTS).is_empty());
    // A score is its component's alone.
    let scores = Scores::parse("a vs b (x)\tout\t3/4\tk=1\nab vs b (x)\tout\t4/4\n");
    let mine = scores.of("a").unwrap();
    assert_eq!((mine.len(), mine[0].0, mine[0].1.len()), (1, "a vs b (x)", 1));
    assert!(Scores::parse("broken").of("a").is_err());
    let files = fs::read_dir(format!("{ROOT}/{}", mr_core::guard::NODE_SCORES)).unwrap();
    let recorded = Scores::parse(&files.map(|f| fs::read_to_string(f.unwrap().path()).unwrap()).collect::<String>());
    assert!(declared.iter().any(|c| !recorded.of(c).unwrap().is_empty()));
}

#[test]
fn the_log_is_filtered_and_copied() {
    let mut e = editor("spine.graph", &[]);
    until(&mut e, "a frame", |e| !open(e).session.outputs().is_empty());
    let node = open(&e).doc.graph().nodes[0].id.clone();
    assert!(!refused(&mut e, "undo").is_empty());
    let lines = |e: &Editor, k: Kind| e.lines().filter(|l| l.kind == k).count();
    assert_eq!((lines(&e, Kind::Compiled), lines(&e, Kind::Command)), (1, 1));
    make(&mut e, &["log-kind commands off"]);
    assert_eq!((lines(&e, Kind::Compiled), lines(&e, Kind::Command)), (1, 0));
    make(&mut e, &["copy-log"]);
    let copied = e.to_clipboard.take().unwrap();
    assert!(copied.contains("compiled") && !copied.contains("commands"), "{copied}");
    assert_eq!(copied.lines().count(), e.lines().map(|l| l.text.lines().count()).sum::<usize>());
    make(&mut e, &["log-kind commands on"]);
    assert_eq!(lines(&e, Kind::Command), 1);
    assert!(Command::parse("log-kind some off").is_err());
    // A knob refused is said with its node.
    let k = format!("knob {node} nothing 1");
    make(&mut e, &[&k]);
    until(&mut e, "the refusal", |e| !said(e, Kind::Refused).is_empty() || !said(e, Kind::Reason).is_empty());
    assert!(e.log.iter().any(|l| matches!(l.kind, Kind::Refused | Kind::Reason) && l.place.starts_with(&node)));
    // An item of a graph named is selected, its graph shown.
    let name = open(&e).doc.name();
    make(&mut e, &["new", &format!("pick node {node} of {name}")]);
    assert_eq!((open(&e).doc.name(), open(&e).selected.clone()), (name.clone(), vec![Item::Node(node)]));
    assert!(refused(&mut e, &format!("pick node nothing_there of {name}")).contains("has no"));
}

#[test]
fn groups_are_remembered_and_a_component_is_added_where_it_is_dropped() {
    let mut e = editor("spine.graph", &["section status/builds off", "section library/type a b on", "filter some words"]);
    assert!(!e.section("status/builds", true) && e.section("library/type a b", false) && e.section("status/edges", true));
    assert_eq!(e.filter, "some words");
    assert_eq!(prefs::read_sections(&prefs::sections(&e.sections)).unwrap(), e.sections);
    assert!(prefs::read_sections("maybe x").is_err());
    let (component, n) = (e.library.components()[0].0, open(&e).doc.graph().nodes.len());
    make(&mut e, &[&format!("add-at {component} 120 -40")]);
    let nodes = &open(&e).doc.graph().nodes;
    assert_eq!((nodes.len(), nodes[n].component.as_str()), (n + 1, component));
    assert_eq!(open(&e).selected, vec![Item::Node(nodes[n].id.clone())]);
    assert!(refused(&mut e, "add-at nothing_there 0 0").contains("nothing_there"));
}

/// The texts `app` paints, every pane in view.
fn painted(app: &mut App, ctx: &egui::Context, time: f64, events: Vec<egui::Event>) -> Vec<(String, egui::Rect)> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1600.0))),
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
fn a_name_clicked_in_the_status_is_selected() {
    let ctx = egui::Context::default();
    let mut app = App::new(&[format!("{ROOT}/graphs/spine.graph")], None);
    let mut lines = vec!["check off", "dock status centre", "dock graph bottom", "show library", "show log"];
    lines.extend(["section status/frames off", "section status/counts off", "section status/builds off"]);
    app.logic(&ctx);
    lines.iter().for_each(|l| app.editor.push(Command::parse(l).unwrap()));
    let (t, mut time) = (Instant::now(), 0.0);
    let mut frame = |app: &mut App, events| {
        time += 1.0 / 60.0;
        std::thread::sleep(Duration::from_millis(2));
        painted(app, &ctx, time, events)
    };
    while !app.editor.shown().is_some_and(|o| o.session.status().is_some_and(|s| !s.placement.is_empty())) {
        assert!(t.elapsed() < Duration::from_secs(120));
        frame(&mut app, vec![]);
    }
    for _ in 0..60 {
        frame(&mut app, vec![]);
    }
    let texts = frame(&mut app, vec![]);
    let node = app.editor.shown().unwrap().doc.graph().nodes[0].id.clone();
    // The placement's row: the node's id in the status pane, beside its component.
    let component = app.editor.shown().unwrap().doc.graph().nodes[0].component.clone();
    let row = texts.iter().find(|a| a.0 == node && texts.iter().any(|b| b.0 == component && (b.1.center().y - a.1.center().y).abs() < 6.0 && b.1.left() > a.1.right()));
    let at = row.unwrap_or_else(|| panic!("no row of {node}: {:?}", texts.iter().map(|t| &t.0).collect::<Vec<_>>())).1.center();
    let click = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(&mut app, vec![egui::Event::PointerMoved(at)]);
    frame(&mut app, vec![click(true)]);
    frame(&mut app, vec![click(false)]);
    frame(&mut app, vec![]);
    assert_eq!(app.editor.shown().unwrap().selected, vec![Item::Node(node)]);
}

/// What the last frame ran, as the canvas marks it on the boxes: each node the program places
/// is listed with the most times one of its functions ran, as the status's functions give it;
/// once nothing the spine reads changes, a frame runs some node not at all (listed with 0,
/// drawn dimmed as unchanged).
#[test]
fn the_canvas_marks_what_the_last_frame_ran() {
    let mut e = editor("spine.graph", &[]);
    let listed = |e: &Editor| open(e).session.status().map(|s| (scene::ran(open(e).doc.graph(), s), s.ran.clone()));
    until(&mut e, "a frame ran", |e| listed(e).is_some_and(|(_, ran)| !ran.is_empty()));
    let (nodes, ran) = listed(&e).unwrap();
    let ids: BTreeSet<_> = open(&e).doc.graph().nodes.iter().map(|n| n.id.clone()).collect();
    assert_eq!(nodes.iter().map(|n| n.0.clone()).collect::<BTreeSet<_>>(), ids, "every node is placed");
    for (id, most) in &nodes {
        let theirs = ran.iter().filter(|r| r.rsplit_once('.').unwrap().0 == id).count();
        assert!(*most <= theirs && (*most > 0) == (theirs > 0), "{id}: {most} of {ran:?}");
    }
    until(&mut e, "a node unchanged", |e| listed(e).is_some_and(|(nodes, _)| nodes.iter().any(|n| n.1 == 0)));
}
