//! The editor by its pointer and keys, without a window: the canvas panned, zoomed, its nodes
//! dragged, selected and renamed, its menus with every entry, wires and the picker, copying,
//! values typed, a tile flown by every key, saving, tabs, the question before unsaved edits are
//! dropped, the kernels' strip.
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

use egui::{Color32, Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect, Vec2, pos2, vec2};
use mr_editor::{
    App,
    command::{Asked, Camera, Command, Of},
    choose::Choice,
    doc::{FUSIONS, Item, Timing, row_label},
    docks::{self, Group, Place},
    script::{self, Script},
    session::State,
    ui::panes::Pane,
};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const LEFT: PointerButton = PointerButton::Primary;
const RIGHT: PointerButton = PointerButton::Secondary;
const MIDDLE: PointerButton = PointerButton::Middle;
const CTRL: Modifiers = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };

/// A shape of a frame's draw list, whatever its kind: the colour it is filled with, the colour
/// and width of its stroke, and, of a text, its words and the colours its sections are given.
#[derive(Clone, Debug)]
struct Painted {
    bounds: Rect,
    fill: Option<Color32>,
    stroke: Option<(Color32, f32)>,
    text: Option<(String, Vec<Color32>)>,
}

impl Painted {
    /// Every shape of `shapes`, a list's own shapes flattened.
    fn gather(s: &egui::Shape, to: &mut Vec<Painted>) {
        use egui::{Shape, epaint::ColorMode};
        let solid = |c: &ColorMode| match c {
            ColorMode::Solid(c) => *c,
            ColorMode::UV(_) => Color32::TRANSPARENT,
        };
        let some = |c: Color32| (c != Color32::TRANSPARENT).then_some(c);
        let line = |s: &egui::Stroke| (s.width > 0.0 && s.color != Color32::TRANSPARENT).then_some((s.color, s.width));
        let path = |s: &egui::epaint::PathStroke| (s.width > 0.0).then_some((solid(&s.color), s.width)).filter(|s| s.0 != Color32::TRANSPARENT);
        let mut shape = |bounds: Rect, fill: Color32, stroke: Option<(Color32, f32)>| to.push(Painted { bounds, fill: some(fill), stroke, text: None });
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| Painted::gather(s, to)),
            Shape::Rect(r) => shape(r.rect, r.fill, line(&r.stroke)),
            Shape::Circle(c) => shape(Rect::from_center_size(c.center, Vec2::splat(2.0 * c.radius)), c.fill, line(&c.stroke)),
            Shape::LineSegment { points, stroke } => shape(Rect::from_two_pos(points[0], points[1]), Color32::TRANSPARENT, line(stroke)),
            Shape::Path(p) => shape(Rect::from_points(&p.points), p.fill, path(&p.stroke)),
            Shape::CubicBezier(b) => shape(b.visual_bounding_rect(), b.fill, path(&b.stroke)),
            Shape::QuadraticBezier(b) => shape(b.visual_bounding_rect(), b.fill, path(&b.stroke)),
            Shape::Text(t) => {
                let mut colours: Vec<Color32> = t.galley.job.sections.iter().map(|s| s.format.color).collect();
                colours.iter_mut().for_each(|c| *c = if *c == Color32::PLACEHOLDER { t.fallback_color } else { *c });
                colours.extend(t.override_text_color);
                to.push(Painted { bounds: t.visual_bounding_rect(), fill: None, stroke: None, text: Some((t.galley.text().to_string(), colours)) });
            }
            _ => {}
        }
    }

    /// What of `look` the draw list `shapes` does not show, each part named: a line's colour (a
    /// stroke of it), the width of the line (a stroke of that width, at `zoom`, in the line's
    /// colour where it states one), the words' colour (a text), the fill and the header's colour
    /// (a shape filled with them). Whatever the look leaves unstated is not asked for. Only the
    /// shapes meeting `on`, the rectangle of the marked thing, count.
    fn lacks(shapes: &[Painted], look: &mr_editor::explain::Look, zoom: f32, on: Rect) -> Vec<String> {
        let shapes: Vec<&Painted> = shapes.iter().filter(|p| p.bounds.intersects(on)).collect();
        let clear = Color32::TRANSPARENT;
        let mut lacking = vec![];
        let wide = |s: &(Color32, f32)| (s.1 - look.width * zoom).abs() < 0.02 * zoom.max(1.0);
        if look.line != clear && !shapes.iter().any(|p| p.stroke.is_some_and(|s| s.0 == look.line && (look.width == 0.0 || wide(&s)))) {
            lacking.push(format!("a stroke {:?} of width {}", look.line, look.width * zoom));
        }
        if look.line == clear && look.width > 0.0 && !shapes.iter().any(|p| p.stroke.is_some_and(|s| wide(&s))) {
            lacking.push(format!("a stroke of width {}", look.width * zoom));
        }
        if look.words != clear && !shapes.iter().any(|p| p.text.as_ref().is_some_and(|t| t.1.contains(&look.words))) {
            lacking.push(format!("words {:?}", look.words));
        }
        for (what, c) in [("a fill", look.fill), ("a header", look.head)] {
            if c != clear && !shapes.iter().any(|p| p.fill == Some(c)) {
                lacking.push(format!("{what} {c:?}"));
            }
        }
        lacking
    }
}

/// A window's user: a pointer, keys, and the texts seen.
struct Hand {
    app: App,
    ctx: egui::Context,
    time: f64,
    start: Instant,
    mods: Modifiers,
    texts: Vec<(String, Rect)>,
    /// The texts seen with the rectangle each is clipped to.
    clipped: Vec<(String, Rect, Rect)>,
    /// Every shape of the last frame's draw list.
    shapes: Vec<Painted>,
    size: Vec2,
    cursor: egui::CursorIcon,
    /// The copy of the graph.
    file: PathBuf,
}

impl Hand {
    /// With a copy of a shipped graph open, after `script`'s commands.
    fn new(graph: &str, script: &str) -> Hand {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("mr-editor-pointer-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(graph);
        fs::copy(format!("{ROOT}/graphs/{graph}"), &file).unwrap();
        let worlds: String = mr_testing::worlds_chosen(&mr_testing::graph(graph)).iter().take(1).map(|(_, w)| format!("world {w}\n")).collect();
        let steps = script::parse(&format!("check off\n{worlds}{script}")).unwrap();
        let app = App::new(&[file.to_string_lossy().into_owned()], Some(Script::new(steps)));
        let mut h = Hand { app, ctx: egui::Context::default(), time: 0.0, start: Instant::now(), mods: Modifiers::NONE, texts: vec![], clipped: vec![], shapes: vec![], size: vec2(1200.0, 800.0), cursor: egui::CursorIcon::Default, file };
        h.frames(4);
        h
    }

    fn frame(&mut self, events: Vec<Event>) {
        assert!(self.start.elapsed() < Duration::from_secs(240));
        self.time += 1.0 / 60.0;
        std::thread::sleep(Duration::from_millis(1));
        let events = std::iter::once(Event::ModifiersChanged(self.mods)).chain(events).collect();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            focused: true,
            max_texture_side: Some(16384),
            ..Default::default()
        };
        self.app.logic(&self.ctx);
        // What a frame asked of a file is there by the next.
        if self.app.editor.files.busy() {
            self.app.editor.settle();
        }
        let app = &mut self.app;
        let out = self.ctx.run_ui(input, |ui| app.draw(ui));
        self.cursor = out.platform_output.cursor_icon;
        self.shapes.clear();
        out.shapes.iter().for_each(|s| Painted::gather(&s.shape, &mut self.shapes));
        self.clipped.clear();
        for s in &out.shapes {
            let mut one = vec![];
            Painted::gather(&s.shape, &mut one);
            self.clipped.extend(one.into_iter().filter_map(|p| p.text.map(|t| (t.0, p.bounds, s.clip_rect))));
        }
        self.texts = self.shapes.iter().filter_map(|p| p.text.as_ref().map(|t| (t.0.clone(), p.bounds))).collect();
        out.drop_without_applying_deltas();
    }

    /// `n` frames, then more until every program is made and nothing is built: a node's box
    /// changes size when a program lands, so a place read before it is not where the pointer
    /// finds the box after.
    fn frames(&mut self, n: usize) {
        (0..n).for_each(|_| self.frame(vec![]));
        let mut waited = false;
        while !self.at_rest() {
            waited = true;
            self.frame(vec![]);
        }
        if waited {
            (0..3).for_each(|_| self.frame(vec![]));
        }
    }

    /// Every program is made and nothing is built.
    fn at_rest(&self) -> bool {
        let states = self.app.editor.graphs.iter().map(|o| o.session.state());
        self.app.editor.compiled() && !states.into_iter().any(|s| matches!(s, State::Building | State::Compiling { .. }))
    }

    /// Until every program is made and nothing is built.
    fn settle(&mut self) {
        self.frames(3);
        self.frames(8);
    }

    /// Where a text is painted first.
    fn seen(&self, text: &str) -> Option<Rect> {
        self.texts.iter().find(|t| t.0 == text).map(|t| t.1)
    }

    fn find(&self, text: &str) -> Rect {
        self.seen(text).unwrap_or_else(|| panic!("no `{text}` in {:?}", self.texts.iter().map(|t| &t.0).collect::<Vec<_>>()))
    }

    /// Where a text is painted last: in what is above the rest.
    fn top(&self, text: &str) -> Pos2 {
        self.texts.iter().rfind(|t| t.0 == text).unwrap_or_else(|| panic!("no `{text}` in {:?}", self.texts.iter().map(|t| &t.0).collect::<Vec<_>>())).1.center()
    }

    /// The port `name` of `node`, its dot: left of its name.
    fn input(&self, node: &str, name: &str) -> Pos2 {
        let r = self.near(node, name);
        pos2(r.min.x - 8.0, r.center().y)
    }

    /// An output's dot: right of its name.
    fn output(&self, node: &str, name: &str) -> Pos2 {
        let r = self.near(node, name);
        pos2(r.max.x + 8.0, r.center().y)
    }

    /// The text `name` below the title `node` nearest to it.
    fn near(&self, node: &str, name: &str) -> Rect {
        let n = self.find(node);
        let below = self.texts.iter().filter(|t| t.0 == name && t.1.min.y > n.max.y && (t.1.min.x - n.min.x).abs() < 160.0);
        below.map(|t| t.1).min_by(|a, b| a.center().distance(n.center()).total_cmp(&b.center().distance(n.center()))).unwrap_or_else(|| panic!("no {name} under {node}"))
    }

    /// The box of the node titled `node` (the smallest stroked shape around its title), with
    /// what is drawn on its edges: chips over its top, rings on its ports, a halo.
    fn node_box(&self, node: &str) -> Rect {
        let title = self.find(node);
        let around = self.shapes.iter().filter(|p| p.stroke.is_some() && p.text.is_none() && p.bounds.contains_rect(title));
        around.map(|p| p.bounds).min_by(|a, b| a.area().total_cmp(&b.area())).unwrap_or_else(|| panic!("no box around {node}")).expand(14.0)
    }

    /// The input port `name` of `node`: its dot and its name.
    fn port_box(&self, node: &str, name: &str) -> Rect {
        Rect::from_two_pos(self.input(node, name), self.near(node, name).max).expand(10.0)
    }

    /// The wire from the output `from` (node, port) to the input `to`, dot to dot.
    fn wire_box(&self, from: (&str, &str), to: (&str, &str)) -> Rect {
        Rect::from_two_pos(self.output(from.0, from.1), self.input(to.0, to.1)).expand(8.0)
    }

    /// The row of the knob `name` of `node`: across the node's box, from the top of its name to
    /// a line under it, where what is said of its value is written.
    fn row_box(&self, node: &str, name: &str) -> Rect {
        let (named, b) = (self.near(node, name), self.node_box(node));
        Rect::from_min_max(pos2(b.min.x, named.min.y), pos2(b.max.x, named.max.y + named.height()))
    }

    /// The whole frame: a mark of the window, not of one thing drawn.
    fn window(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, self.size)
    }

    fn button(&mut self, pos: Pos2, button: PointerButton, pressed: bool) {
        let modifiers = self.mods;
        self.frame(vec![Event::PointerButton { pos, button, pressed, modifiers }]);
    }

    fn at(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
    }

    fn click_by(&mut self, p: Pos2, by: PointerButton) {
        // Not a double click of the last.
        self.time += 1.0;
        self.at(p);
        self.button(p, by, true);
        self.button(p, by, false);
        self.frames(5);
    }

    fn click(&mut self, p: Pos2) {
        self.click_by(p, LEFT);
    }

    /// Clicks the text painted last.
    fn press(&mut self, text: &str) {
        let p = self.top(text);
        self.click(p);
    }

    fn menu(&mut self, p: Pos2) {
        self.click_by(p, RIGHT);
    }

    fn double(&mut self, p: Pos2) {
        self.time += 1.0;
        self.at(p);
        for pressed in [true, false, true, false] {
            self.button(p, LEFT, pressed);
        }
        self.frames(5);
    }

    fn drag(&mut self, from: Pos2, to: Pos2, by: PointerButton) {
        self.time += 1.0;
        self.at(from);
        self.button(from, by, true);
        (1..=6).for_each(|k| self.at(from.lerp(to, k as f32 / 6.0)));
        self.frames(1);
        self.button(to, by, false);
        self.frames(5);
    }

    fn wheel(&mut self, p: Pos2, by: f32) {
        self.at(p);
        let modifiers = self.mods;
        self.frame(vec![Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(0.0, by), phase: egui::TouchPhase::Move, modifiers }]);
        self.frames(40);
    }

    /// Pressed, held for `frames` frames and let go.
    fn hold(&mut self, key: Key, frames: usize) {
        let modifiers = self.mods;
        self.frame(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
        self.frames(frames);
        self.frame(vec![Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers }]);
        self.frames(3);
    }

    fn key(&mut self, key: Key) {
        self.hold(key, 0);
    }

    fn ctrl(&mut self, key: Key) {
        self.mods = CTRL;
        self.key(key);
        self.mods = Modifiers::NONE;
        self.frames(1);
    }

    fn write(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.into())]);
        self.frames(2);
    }

    fn run(&mut self, line: &str) {
        self.app.editor.push(Command::parse(line).unwrap());
        self.frames(6);
    }

    fn text(&self) -> String {
        self.app.editor.shown().unwrap().doc.text()
    }

    fn graph(&self) -> mr_core::Graph {
        self.app.editor.shown().unwrap().doc.graph().clone()
    }

    /// The component of `node`.
    fn component(&self, node: &str) -> String {
        self.graph().nodes.iter().find(|n| n.id == node).unwrap().component.clone()
    }

    /// The first edge from `from`.
    fn edge_from(&self, from: &str) -> mr_core::graph::EdgeSpec {
        self.graph().edges.iter().find(|e| e.from.node == from).unwrap().clone()
    }

    fn camera(&self) -> Camera {
        self.app.editor.shown().unwrap().camera.clone()
    }

    fn zoom(&self) -> f32 {
        match self.camera() {
            Camera::At { zoom, .. } | Camera::On { zoom, .. } => zoom,
            Camera::Fit => panic!("fitted"),
        }
    }

    fn selected(&self) -> Vec<Item> {
        self.app.editor.shown().unwrap().selected.clone()
    }

    fn asked(&self) -> Option<&Asked> {
        self.app.editor.asked.as_ref().map(|a| &a.1.asked)
    }
}

impl Drop for Hand {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.file.parent().unwrap());
    }
}

/// A fit keeps what is drawn readable, a larger graph from its inputs on.
#[test]
fn a_fit_stays_readable() {
    let mut h = Hand::new("spine-mesh.graph", "wait compiled");
    h.settle();
    for share in [0.2, 0.5, 0.7] {
        h.run(&format!("dock-size right {share}"));
        h.run("fit");
        // Below 0.75 the body's text would be lower than at that zoom.
        let name = h.find(&h.component("tris"));
        assert!(name.height() > 6.0 && name.min.x > 0.0, "{share}: {name:?}");
        for input in ["world", "mesh", "view"] {
            assert!(h.find(input).min.x > 12.0, "{share}: {input}");
        }
    }
}

/// Nothing is there at the canvas's bottom.
const EMPTY: Pos2 = pos2(600.0, 730.0);
/// Every other pane out of the canvas's way.
const CANVAS: &str = "collapse right on\nwait compiled";

fn node(name: &str) -> Item {
    Item::Node(name.into())
}

/// A node of the spine, found by the graph's shape.
fn spine(find: for<'a> fn(&'a mr_core::Graph) -> &'a mr_core::graph::NodeSpec) -> mr_core::graph::NodeSpec {
    find(&mr_testing::graph("spine.graph")).clone()
}

/// The spine's rays, walk, camera and storage.
fn prim_id() -> String {
    spine(mr_testing::rays).id
}

fn walk_id() -> String {
    spine(mr_testing::walk).id
}

fn cam_id() -> String {
    spine(mr_testing::unfed).id
}

fn store_id() -> String {
    spine(mr_testing::storage).id
}

#[test]
fn the_canvas_is_panned_and_zoomed_about_the_pointer() {
    // The rays: found by the graph's shape.
    let prim = mr_testing::rays(&mr_testing::graph("spine.graph")).id.clone();
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    for by in [LEFT, MIDDLE, RIGHT] {
        let was = h.find(&prim).center();
        h.drag(EMPTY, EMPTY + vec2(50.0, -20.0), by);
        let moved = h.find(&prim).center() - was;
        assert!((moved - vec2(50.0, -20.0)).length() < 2.0, "{by:?}: {moved:?}");
        assert!(h.asked().is_none(), "{by:?}");
    }
    // What is under the pointer stays there, in every form; the zoom goes both ways.
    for by in [150.0, -300.0, -100.0, -100.0, -100.0, 100.0, 100.0, 300.0] {
        let p = h.find(&prim).center();
        let was = h.zoom();
        h.wheel(p, by);
        assert!((h.zoom() > was) == (by > 0.0), "{by}: {was} to {}", h.zoom());
        let now = h.find(&prim).center();
        // Nothing is nearer to the pointer than the title it was on (in another form, its node).
        assert!((now - p).length() < 30.0, "{by}: {p:?} to {now:?} at {}", h.zoom());
    }
    h.double(EMPTY);
    assert_eq!(h.camera(), Camera::Fit);
    // Scrolling elsewhere zooms nothing.
    h.wheel(pos2(600.0, 10.0), 100.0);
    assert_eq!(h.camera(), Camera::Fit);
}

#[test]
fn nodes_are_selected_and_dragged() {
    // The rays: found by the graph's shape.
    let prim = mr_testing::rays(&mr_testing::graph("spine.graph")).id.clone();
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    let p = h.find(&prim).center();
    h.click(p);
    assert_eq!(h.selected(), [node(&prim)]);
    h.mods = Modifiers::SHIFT;
    let w = h.find(&walk_id()).center();
    h.click(w);
    assert_eq!(h.selected(), [node(&prim), node(&walk_id())]);
    h.click(w);
    assert_eq!(h.selected(), [node(&prim)]);
    h.mods = Modifiers::NONE;
    h.click(EMPTY);
    assert!(h.selected().is_empty());
    // Dragged alone.
    let cam = h.find(&cam_id()).center();
    h.drag(p, p + vec2(40.0, -60.0), LEFT);
    assert!((h.find(&prim).center() - p - vec2(40.0, -60.0)).length() < 2.0);
    assert!((h.find(&cam_id()).center() - cam).length() < 2.0);
    let layout = |h: &Hand| h.app.editor.shown().unwrap().doc.layout.clone();
    assert_eq!(layout(&h).moved.iter().map(|m| m.0.clone()).collect::<Vec<_>>(), [node(&prim)]);
    // A rectangle with Shift, what it holds goes along with one of it.
    h.run("tidy");
    h.click(EMPTY);
    let (cam, store) = (h.find(&cam_id()), h.find(&store_id()));
    h.mods = Modifiers::SHIFT;
    let from = pos2(cam.min.x - 20.0, cam.min.y - 25.0);
    h.drag(from, pos2(store.max.x + 6.0, store.max.y + 4.0), LEFT);
    h.mods = Modifiers::NONE;
    let picked = h.selected();
    assert!(picked.contains(&node(&cam_id())) && picked.contains(&node(&store_id())) && !picked.contains(&node(&walk_id())), "{picked:?}");
    let (cam, store) = (h.find(&cam_id()).center(), h.find(&store_id()).center());
    h.drag(cam, cam + vec2(10.0, -50.0), LEFT);
    assert!((h.find(&cam_id()).center() - cam - vec2(10.0, -50.0)).length() < 2.0);
    assert!((h.find(&store_id()).center() - store - vec2(10.0, -50.0)).length() < 2.0);
    // A fold is opened by a click.
    let fold = h.texts.iter().find(|t| t.0.starts_with("⏵ flown")).unwrap().1.center();
    h.click(fold);
    assert!(!layout(&h).is_folded(&Item::Input("view".into())) && h.seen("fov").is_some());
}

#[test]
fn a_double_click_renames() {
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    let has = |h: &Hand, n: &str| h.graph().nodes.iter().any(|m| m.id == n);
    let p = h.find(&walk_id()).center();
    h.double(p);
    h.write("er");
    h.key(Key::Enter);
    assert!(has(&h, &format!("{}er", walk_id())) && !has(&h, &walk_id()), "{}", h.text());
    h.settle();
    let p = h.find(&format!("{}er", walk_id())).center();
    h.double(p);
    h.write("s");
    h.key(Key::Escape);
    assert!(has(&h, &format!("{}er", walk_id())), "{}", h.text());
    // Left for something else, what was typed is taken.
    h.double(p);
    h.write("s");
    h.click(EMPTY);
    assert!(has(&h, &format!("{}ers", walk_id())), "{}", h.text());
    h.settle();
    let p = h.find("world").center();
    h.double(p);
    h.write("s");
    h.key(Key::Enter);
    assert!(h.graph().inputs.iter().any(|i| i.name == "worlds"));
}

#[test]
fn the_menus_of_background_and_node_do_what_they_say() {
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    let was = h.text();
    let undo = |h: &mut Hand| {
        h.run("undo");
        h.settle();
        assert_eq!(h.text(), was);
    };
    // The background: pickers, pasting.
    for (entry, picks) in [("add a node ⏵", 0), ("add an input node ⏵", 1), ("add an output node ⏵", 2)] {
        h.menu(EMPTY);
        assert!(matches!(h.asked(), Some(Asked::Menu(Of::Background(_)))), "{:?}", h.asked());
        h.press(entry);
        let right = match h.asked() {
            Some(Asked::Pick(Choice::Node { wire: None, .. })) => picks == 0,
            Some(Asked::Pick(Choice::Input { .. })) => picks == 1,
            Some(Asked::Pick(Choice::Output { .. })) => picks == 2,
            _ => false,
        };
        assert!(right, "{entry}: {:?}", h.asked());
        h.key(Key::Enter);
        assert!(h.asked().is_none());
        assert_ne!(h.text(), was, "{entry}");
        undo(&mut h);
    }
    h.run(&format!("pick node {}", walk_id()));
    h.frame(vec![Event::Copy]);
    h.frames(3);
    h.menu(EMPTY);
    h.press("paste");
    assert_eq!(h.graph().nodes.len(), 6);
    undo(&mut h);
    // A node's.
    let menu = |h: &mut Hand, n: &str| {
        let p = h.find(n).center();
        h.menu(p);
        assert_eq!(h.asked(), Some(&Asked::Menu(Of::Item(node(n)))));
    };
    for (entry, filter) in [(format!("component: {} ⏵", spine(mr_testing::walk).component), "ray"), ("kernel: the default one ⏵".into(), ""), ("API: not stated ⏵".into(), "")] {
        menu(&mut h, &walk_id());
        h.press(&entry);
        assert!(matches!(h.asked(), Some(Asked::Pick(_))), "{entry}");
        h.write(filter);
        h.key(Key::Escape);
        assert!(h.asked().is_none() && h.text() == was, "{entry}");
    }
    menu(&mut h, &walk_id());
    h.press("rename");
    h.write("er");
    h.key(Key::Enter);
    assert!(h.graph().nodes.iter().any(|n| n.id == format!("{}er", walk_id())), "{}", h.text());
    undo(&mut h);
    menu(&mut h, &walk_id());
    h.press("copy");
    menu(&mut h, &walk_id());
    h.press("duplicate");
    assert_eq!(h.graph().nodes.len(), 6);
    undo(&mut h);
    menu(&mut h, &walk_id());
    h.press("remove");
    assert!(!h.graph().nodes.iter().any(|n| n.id == walk_id()));
    undo(&mut h);
    // An input's, an output's.
    let p = h.find("view").center();
    h.menu(p);
    h.press("type ⏵");
    assert!(matches!(h.asked(), Some(Asked::Pick(Choice::InputType { .. }))), "{:?}", h.asked());
    h.key(Key::Escape);
    let p = h.find("image").center();
    h.menu(p);
    h.press("shows ⏵");
    assert!(matches!(h.asked(), Some(Asked::Pick(Choice::OutputFrom { .. }))), "{:?}", h.asked());
    h.key(Key::Escape);
    let p = h.find("image").center();
    h.menu(p);
    h.press("remove");
    assert!(h.graph().outputs.is_empty());
    undo(&mut h);
    // A menu clicked past closes, doing nothing.
    menu(&mut h, &walk_id());
    h.click(EMPTY);
    assert!(h.asked().is_none() && h.text() == was);
}

#[test]
fn the_menus_of_edge_and_port_do_what_they_say() {
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    let was = h.text();
    let edge = |h: &Hand| h.graph().edges.iter().find(|e| e.to.node == "shade" && e.to.port == "hits").unwrap().clone();
    let menu = |h: &mut Hand| {
        // The wire is under its badge.
        let a = h.output(&prim_id(), "hits");
        let b = h.input("shade", "hits");
        h.menu(a.lerp(b, 0.5));
        assert!(matches!(h.asked(), Some(Asked::Menu(Of::Item(Item::Edge(e)))) if e.to.node == "shade" && e.to.port == "hits"), "{:?}", h.asked());
    };
    let undo = |h: &mut Hand| {
        h.run("undo");
        h.settle();
        assert_eq!(h.text(), was);
    };
    // The entries are the script's tables, row by row in order; each sets its row's value.
    let labels = |rows: Vec<(&str, &str)>| rows.into_iter().map(|(w, l)| row_label(w, l)).collect::<Vec<_>>();
    let timings = labels(Timing::ALL.iter().map(|t| (t.1, t.2)).collect());
    let fusions = labels(FUSIONS.iter().map(|f| (f.1, f.2)).collect());
    menu(&mut h);
    let shown = h.texts.iter().map(|t| &t.0).filter(|t| timings.contains(t) || fusions.contains(t)).collect::<Vec<_>>();
    assert_eq!(shown, timings.iter().chain(&fusions).collect::<Vec<_>>());
    h.key(Key::Escape);
    let choose = |h: &mut Hand, entry: &str| {
        menu(h);
        h.press(entry);
        let now = edge(h);
        h.key(Key::Escape);
        assert!(h.asked().is_none(), "{entry}");
        if h.text() != was {
            undo(h);
        }
        now
    };
    for (row, entry) in Timing::ALL.iter().zip(&timings) {
        assert_eq!(Timing::of(&choose(&mut h, entry)), row.0, "{entry}");
    }
    for (row, entry) in FUSIONS.iter().zip(&fusions) {
        assert_eq!(choose(&mut h, entry).fuse, row.0, "{entry}");
    }
    menu(&mut h);
    h.press("add a gate");
    assert_eq!(edge(&h).gates.len(), 1);
    h.key(Key::Escape);
    undo(&mut h);
    menu(&mut h);
    h.press("not observed");
    h.write("seen");
    h.key(Key::Enter);
    assert_eq!(edge(&h).observe.as_deref(), Some("seen"));
    h.key(Key::Escape);
    undo(&mut h);
    menu(&mut h);
    h.press("show in the view");
    assert!(edge(&h).observe.is_some());
    assert!(h.asked().is_none());
    // It opened the view's dock, which lies over the canvas.
    assert!(h.app.editor.docks.visible(Pane::VIEW));
    h.run("collapse right on");
    undo(&mut h);
    menu(&mut h);
    h.press("remove");
    assert!(!h.graph().edges.iter().any(|e| e.to.node == "shade" && e.to.port == "hits"));
    undo(&mut h);
    // A wire's click picks it; Delete removes it.
    let (a, b) = (h.output(&prim_id(), "hits"), h.input("shade", "hits"));
    h.click(a.lerp(b, 0.5));
    assert!(matches!(h.selected().as_slice(), [Item::Edge(_)]));
    h.key(Key::Delete);
    assert!(!h.graph().edges.iter().any(|e| e.to.port == "hits"));
    undo(&mut h);
    // Ports: by their dot, by their name.
    let dot = h.output(&prim_id(), "hits");
    let name = h.near(&prim_id(), "hits").center();
    for p in [dot, name] {
        h.menu(p);
        assert!(matches!(h.asked(), Some(Asked::Menu(Of::Port { output: true, .. }))), "{:?}", h.asked());
        h.press("output");
        assert_eq!(h.graph().outputs.len(), 2);
        undo(&mut h);
    }
    h.menu(dot);
    h.press("show in the view");
    assert!(h.graph().edges.iter().any(|e| e.observe.is_some()) || h.graph().outputs.len() > 1);
    h.run("collapse right on");
    undo(&mut h);
    h.menu(dot);
    h.press("unbind shade.hits");
    assert!(!h.graph().edges.iter().any(|e| e.to.port == "hits"));
    undo(&mut h);
    let dot = h.input("shade", "hits");
    h.menu(dot);
    assert!(matches!(h.asked(), Some(Asked::Menu(Of::Port { output: false, .. }))), "{:?}", h.asked());
    h.press(&format!("unbind {}.hits", prim_id()));
    assert!(!h.graph().edges.iter().any(|e| e.to.port == "hits"));
    undo(&mut h);
}

#[test]
fn wires_are_dragged_and_the_picker_goes_by_keys() {
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    let was = h.text();
    // Port to port: cam's view unbound, bound again from the input.
    h.run("unbind view cam.view");
    h.settle();
    let from = {
        let v = h.find("view");
        // The input node's dot is on its right side, at its header's middle.
        let boxed = h.texts.iter().find(|t| t.0.starts_with("⏵ flown")).unwrap().1;
        pos2(boxed.max.x + 10.0, v.max.y + 1.0)
    };
    let to = h.input(&cam_id(), "view");
    h.drag(from, to, LEFT);
    assert!(h.graph().edges.iter().any(|e| e.from.node == "view" && e.to.node == cam_id()), "{}", h.text());
    h.run("undo");
    h.run("undo");
    h.settle();
    assert_eq!(h.text(), was);
    // Dropped on a port that does not fit: nothing, said why beside the pointer.
    let (carried, taken) = (h.edge_from(&cam_id()), h.edge_from("world"));
    let (a, b) = (h.output(&cam_id(), &carried.from.port), h.input(&taken.to.node, &taken.to.port));
    h.drag(a, b, LEFT);
    assert_eq!(h.text(), was);
    // Dropped on empty canvas: the picker of what takes it.
    h.drag(a, EMPTY, LEFT);
    assert!(matches!(h.asked(), Some(Asked::Pick(Choice::Node { wire: Some(_), .. }))), "{:?}", h.asked());
    // Escape closes it, nothing made.
    h.key(Key::Escape);
    assert!(h.asked().is_none());
    assert_eq!(h.text(), was);
    // Arrows and Enter.
    h.drag(a, EMPTY, LEFT);
    h.key(Key::ArrowDown);
    h.key(Key::ArrowDown);
    h.key(Key::ArrowUp);
    h.key(Key::Enter);
    assert!(h.asked().is_none());
    let made = h.graph().nodes.last().unwrap().clone();
    assert_eq!(h.graph().nodes.len(), 6);
    assert!(h.graph().edges.iter().any(|e| e.from.node == cam_id() && e.to.node == made.id), "{}", h.text());
    h.run("undo");
    h.settle();
    assert_eq!(h.text(), was);
    // Filtered; a click picks.
    h.menu(EMPTY);
    h.press("add a node ⏵");
    let stored = h.component(&store_id());
    h.write(&stored);
    h.press(&stored);
    assert_eq!(h.graph().nodes.last().unwrap().component, stored);
    // Escape while a wire is dragged lets it go.
    h.run("undo");
    h.settle();
    let a = h.output(&cam_id(), &carried.from.port);
    h.time += 1.0;
    h.at(a);
    h.button(a, LEFT, true);
    h.at(a + vec2(60.0, 60.0));
    h.frames(2);
    assert!(h.app.editor.drag.is_some());
    h.key(Key::Escape);
    assert!(h.app.editor.drag.is_none());
    h.button(EMPTY, LEFT, false);
    h.frames(3);
    assert!(h.asked().is_none());
    assert_eq!(h.text(), was);
}

#[test]
fn copied_pasted_duplicated_and_deleted_by_keys() {
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    let was = h.text();
    let p = h.find(&walk_id()).center();
    h.click(p);
    h.frame(vec![Event::Copy]);
    h.frames(2);
    let text = format!("node {} = {}\n", walk_id(), spine(mr_testing::walk).component);
    h.frame(vec![Event::Paste(text)]);
    h.frames(6);
    assert_eq!(h.graph().nodes.len(), 6, "{}", h.text());
    h.ctrl(Key::Z);
    assert_eq!(h.text(), was);
    let p = h.find(&walk_id()).center();
    h.click(p);
    h.ctrl(Key::D);
    assert_eq!(h.graph().nodes.len(), 6, "{}", h.text());
    h.ctrl(Key::Z);
    h.ctrl(Key::Y);
    assert_eq!(h.graph().nodes.len(), 6);
    h.ctrl(Key::Z);
    assert_eq!(h.text(), was);
    let p = h.find(&walk_id()).center();
    h.click(p);
    h.key(Key::Delete);
    assert_eq!(h.graph().nodes.len(), 4);
    h.ctrl(Key::Z);
    assert_eq!(h.text(), was);
}

#[test]
fn a_value_is_typed_taken_and_put_back() {
    let mut h = Hand::new("spine.graph", &format!("zoom 1.2 node {}\n{CANVAS}", prim_id()));
    h.settle();
    let value = |h: &Hand| {
        // The value left of its name.
        let name = h.find("tmax");
        pos2(name.min.x - 40.0, name.center().y)
    };
    let knobs = |h: &Hand| h.graph().nodes.iter().find(|n| n.id == prim_id()).unwrap().knobs.clone();
    let typed = |h: &mut Hand, text: &str| {
        let p = value(h);
        h.click(p);
        h.write(text);
    };
    typed(&mut h, "7");
    h.key(Key::Enter);
    assert_eq!(knobs(&h), [("tmax".to_string(), 7.0)]);
    typed(&mut h, "9");
    h.key(Key::Escape);
    assert_eq!(knobs(&h), [("tmax".to_string(), 7.0)]);
    // A click elsewhere takes it.
    typed(&mut h, "9");
    h.click(EMPTY);
    assert_eq!(knobs(&h), [("tmax".to_string(), 9.0)]);
    // Back to its default, by the value and by its name.
    let p = value(&h);
    h.menu(p);
    h.press("back to default");
    assert!(knobs(&h).is_empty(), "{}", h.text());
    typed(&mut h, "9");
    h.key(Key::Enter);
    let p = h.find("tmax").center();
    h.menu(p);
    h.press("back to default");
    assert!(knobs(&h).is_empty());
}

#[test]
fn a_tile_is_flown_by_every_key() {
    let mut h = Hand::new("spine.graph", "wait compiled");
    h.settle();
    let tile = pos2(1000.0, 300.0);
    let pose = |h: &Hand| h.app.editor.pose.unwrap();
    let eye = pose(&h).eye;
    h.hold(Key::W, 4);
    assert_eq!(pose(&h).eye, eye, "no tile has the keyboard");
    h.click(tile);
    assert!(h.seen("flying at 12.0/s · Esc gives the keyboard back").is_some() || h.texts.iter().any(|t| t.0.starts_with("flying at")));
    // Where it goes and turns.
    let gone = |h: &mut Hand, key: Option<Key>, mods: Modifiers| -> ([f64; 3], f64, f64) {
        let was = pose(h);
        h.mods = mods;
        match key {
            Some(k) => h.hold(k, 5),
            None => h.frames(5),
        }
        h.mods = Modifiers::NONE;
        h.frames(2);
        let now = pose(h);
        let d = [0, 1, 2].map(|i| now.eye[i] - was.eye[i]);
        (d, now.yaw - was.yaw, now.pitch - was.pitch)
    };
    let length = |d: [f64; 3]| d.iter().map(|v| v * v).sum::<f64>().sqrt();
    let dot = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| a[i] * b[i]).sum::<f64>();
    let (w, ..) = gone(&mut h, Some(Key::W), Modifiers::NONE);
    let (s, ..) = gone(&mut h, Some(Key::S), Modifiers::NONE);
    let (a, ..) = gone(&mut h, Some(Key::A), Modifiers::NONE);
    let (d, ..) = gone(&mut h, Some(Key::D), Modifiers::NONE);
    let (up, ..) = gone(&mut h, Some(Key::Space), Modifiers::NONE);
    let (down, ..) = gone(&mut h, None, Modifiers::SHIFT);
    for (one, other) in [(w, s), (a, d), (up, down)] {
        assert!(length(one) > 0.0 && dot(one, other) < 0.0, "{one:?} {other:?}");
    }
    assert!(up[1] > 0.0 && down[1] < 0.0);
    let (fast, ..) = gone(&mut h, Some(Key::W), CTRL);
    assert!(length(fast) > 3.0 * length(w), "{fast:?} {w:?}");
    let fastback = gone(&mut h, Some(Key::S), CTRL).0;
    assert!(dot(fastback, w) < 0.0 && length(fastback) > 3.0 * length(w), "{fastback:?}");
    assert!(!h.app.editor.shown().unwrap().doc.dirty());
    let turns = [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown].map(|k| gone(&mut h, Some(k), Modifiers::NONE));
    assert!(turns[0].1 * turns[1].1 < 0.0 && turns[2].2 * turns[3].2 < 0.0, "{turns:?}");
    // Looking by dragging, the speed by the wheel.
    let yaw = pose(&h).yaw;
    h.drag(tile, tile + vec2(60.0, 0.0), LEFT);
    assert_ne!(pose(&h).yaw, yaw);
    let speed = h.app.editor.speed;
    h.wheel(tile, 80.0);
    assert!(h.app.editor.speed > speed);
    // The others.
    let view = |h: &Hand| (h.app.editor.view.large, h.app.editor.view.exact, h.app.editor.view.overlays, h.app.editor.held);
    h.key(Key::Num1);
    assert_eq!(view(&h).0, Some(0));
    h.key(Key::Num1);
    assert_eq!(view(&h).0, None);
    h.key(Key::Tab);
    assert_eq!(view(&h).0, Some(0));
    h.key(Key::Escape);
    assert_eq!(view(&h).0, None);
    assert!(h.seen("flying at").is_some() || h.texts.iter().any(|t| t.0.starts_with("flying at")));
    let was = view(&h);
    [Key::Z, Key::O, Key::P].iter().for_each(|k| h.key(*k));
    let now = view(&h);
    assert_eq!((now.1, now.2, now.3), (!was.1, !was.2, !was.3));
    [Key::Z, Key::O, Key::P].iter().for_each(|k| h.key(*k));
    let started = h.app.editor.shown().unwrap().session.counts().0;
    h.key(Key::R);
    assert_eq!(h.app.editor.shown().unwrap().session.counts().0, started + 1);
    h.settle();
    h.key(Key::C);
    assert!(h.app.editor.shown().unwrap().session.checked().is_some());
    // Escape gives the keyboard back.
    h.key(Key::Escape);
    let eye = pose(&h).eye;
    h.hold(Key::W, 4);
    assert_eq!(pose(&h).eye, eye);
    assert!(!h.texts.iter().any(|t| t.0.starts_with("flying at")));
}

#[test]
fn saving_is_by_ctrl_s_unless_a_tile_has_the_keyboard() {
    let mut h = Hand::new("spine.graph", "wait compiled");
    h.settle();
    let file = h.file.clone();
    let disk = || fs::read_to_string(&file).unwrap();
    let was = disk();
    h.run(&format!("knob {} tmax 5", prim_id()));
    h.ctrl(Key::S);
    assert!(disk().contains("tmax=5") && !h.app.editor.shown().unwrap().doc.dirty());
    h.run(&format!("knob {} tmax 6", prim_id()));
    let eye = h.app.editor.pose.unwrap().eye;
    h.click(pos2(1000.0, 300.0));
    h.mods = CTRL;
    h.hold(Key::S, 4);
    h.mods = Modifiers::NONE;
    h.frames(2);
    assert!(disk().contains("tmax=5") && h.app.editor.pose.unwrap().eye != eye);
    h.key(Key::Escape);
    h.ctrl(Key::S);
    assert!(disk().contains("tmax=6") && disk() != was);
}

#[test]
fn unsaved_edits_are_asked_about() {
    let mut h = Hand::new("spine.graph", "wait compiled");
    h.settle();
    let file = h.file.clone();
    let disk = || fs::read_to_string(&file).unwrap();
    let was = disk();
    h.run(&format!("knob {} tmax 5", prim_id()));
    // Cancelled, and by Escape: still open, unsaved.
    let close = |h: &mut Hand| {
        let p = h.find("✖").center();
        h.click(p);
        assert!(h.seen("Unsaved edits").is_some());
    };
    close(&mut h);
    h.press("Cancel");
    assert!(h.seen("Unsaved edits").is_none() && h.app.editor.graphs.len() == 1 && disk() == was);
    close(&mut h);
    h.key(Key::Escape);
    assert!(h.seen("Unsaved edits").is_none() && h.app.editor.graphs.len() == 1 && disk() == was);
    close(&mut h);
    h.press("Save");
    assert!(h.app.editor.graphs.is_empty() && disk().contains("tmax=5"));
    // Discarded.
    h.app.editor.push(Command::Open { path: file.to_string_lossy().into_owned(), beside: false });
    h.frames(3);
    h.settle();
    h.run(&format!("knob {} tmax 6", prim_id()));
    close(&mut h);
    h.press("Discard");
    assert!(h.app.editor.graphs.is_empty() && disk().contains("tmax=5"));
    // Quitting asks the same.
    h.app.editor.push(Command::Open { path: file.to_string_lossy().into_owned(), beside: false });
    h.frames(3);
    h.run(&format!("knob {} tmax 6", prim_id()));
    h.app.editor.push(Command::Quit);
    h.frames(5);
    assert!(h.seen("Unsaved edits").is_some() && !h.app.editor.leave);
    h.press("Cancel");
    assert!(!h.app.editor.leave && h.seen("Unsaved edits").is_none());
    h.app.editor.push(Command::Quit);
    h.frames(5);
    h.press("Discard");
    assert!(h.app.editor.leave && disk().contains("tmax=5"));
}

#[test]
fn tabs_go_to_docks_and_the_centre() {
    let mut h = Hand::new("spine.graph", "wait compiled");
    h.settle();
    let pane = |n: &str| Pane::named(n).unwrap();
    let to = |h: &mut Hand, n: &str, p: Pos2| {
        let from = h.find(pane(n).label().as_str()).center();
        h.drag(from, p, LEFT);
        h.app.editor.docks.place(pane(n))
    };
    assert_eq!(to(&mut h, "inspector", pos2(3.0, 300.0)), Place::Group(Group::Left));
    h.run("collapse left off");
    assert_eq!(to(&mut h, "inspector", pos2(1000.0, 200.0)), Place::Group(Group::Right));
    // Over the centre's pane: a window of its own. With none there: the centre.
    h.run("dock graph left");
    assert_eq!(to(&mut h, "inspector", pos2(600.0, 400.0)), Place::Centre);
    // Back in a dock by its tab's menu.
    let tab = h.find(pane("inspector").label().as_str()).center();
    h.menu(tab);
    assert!(h.texts.iter().any(|t| t.0.contains("Open in a window of its own")));
}

#[test]
fn a_kernel_wraps_whole() {
    let mut h = Hand::new("spine.graph", "collapse right on\nwait compiled");
    h.size = vec2(700.0, 800.0);
    for k in ["gpu", "second", "third", "fourth", "fifth"] {
        h.app.editor.push(Command::parse(&format!("add-kernel {k} gpu")).unwrap());
    }
    h.frames(10);
    let names: Vec<&str> = vec!["gpu", "second", "third", "fourth", "fifth"];
    let mut rows = vec![];
    for k in names {
        let name = h.find(&format!("kernel {k}"));
        // Its devices are right of its name, on its line.
        let devices = h.texts.iter().filter(|t| t.0 == "= gpu" && t.1.min.x > name.max.x && (t.1.center().y - name.center().y).abs() < 6.0);
        assert!(devices.count() > 0, "{k}");
        rows.push(name.center().y.round() as i32);
    }
    rows.dedup();
    assert!(rows.len() > 1, "{rows:?}");
}

/// How long a frame of the window may take.
const FRAME: Duration = Duration::from_millis(30);

/// A frame of many pixels is made into a picture beside the window: the frames drawn meanwhile,
/// and the one it is taken in, are as short as any.
#[test]
fn a_large_frame_is_shown_without_the_window_waiting() {
    let mut h = Hand::new("spine.graph", "");
    h.size = vec2(6000.0, 4500.0);
    h.run("dock view centre");
    h.settle();
    let pixels = |h: &Hand| h.app.editor.graphs[0].session.outputs().first().and_then(|o| o.extent).map_or(0, |[x, y]| x as u64 * y as u64);
    while pixels(&h) < 10_000_000 {
        std::thread::sleep(Duration::from_millis(20));
        h.frames(1);
    }
    h.run("pause");
    h.frames(60);
    let output = h.app.editor.graphs[0].session.outputs()[0].name.clone();
    let mut worst: Vec<Duration> = vec![];
    for look in ["table", "image", "table", "image", "table", "image", "table", "image"] {
        h.app.editor.push(Command::parse(&format!("show-as {output} {look}")).unwrap());
        let mut most = Duration::ZERO;
        for _ in 0..40 {
            let t = Instant::now();
            h.frame(vec![]);
            most = most.max(t.elapsed());
            std::thread::sleep(Duration::from_millis(5));
        }
        if look == "image" {
            worst.push(most);
        }
    }
    // The least of them: what else the machine does lengthens some.
    let least = *worst.iter().min().unwrap();
    assert!(least < FRAME, "{worst:?}");
}

/// The window is gone at once, its renderer in the middle of a frame.
#[test]
fn closing_does_not_wait_for_a_renderer() {
    let mut h = Hand::new("reference.graph", "");
    h.settle();
    let t = Instant::now();
    while h.app.editor.graphs[0].session.counts().1 == 0 || t.elapsed() < Duration::from_millis(500) {
        h.frames(1);
    }
    let mut app = std::mem::replace(&mut h.app, App::new(&[], None));
    let leaving = app.editor.hand_over();
    let t = Instant::now();
    drop(app);
    let closed = t.elapsed();
    let t = Instant::now();
    leaving.wait();
    assert!(closed < Duration::from_millis(100), "{closed:?}");
    assert!(t.elapsed() > closed, "no frame was under way");
}

/// A button that asks for a choice does so also while a menu is open (the click closes it). The
/// graph files' window is a window of its own: the editor's buttons stay beside it.
#[test]
fn a_button_works_while_a_picker_or_menu_is_open() {
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    let file = |h: &Hand| match h.asked() {
        Some(Asked::Pick(Choice::File { beside })) => Some(*beside),
        _ => None,
    };
    for (button, beside) in [("📂 Open", false), ("+", true)] {
        h.menu(EMPTY);
        assert!(matches!(h.asked(), Some(Asked::Menu(Of::Background(_)))));
        h.press(button);
        assert_eq!(file(&h), Some(beside), "{button}");
        h.run("dismiss");
    }
    // Beside it, where nothing is asked: none is open.
    h.menu(EMPTY);
    h.click(EMPTY - vec2(200.0, 0.0));
    assert!(h.asked().is_none());
}

/// The bars between the panes: pressed they stay, dragged they go as far as the pointer, from
/// wherever they were taken; only pointed at, they do nothing.
#[test]
fn the_bars_between_panes_go_with_the_pointer() {
    let mut h = Hand::new("spine.graph", "wait compiled\nshow log\ndock inspector left");
    h.settle();
    const SIDES: [docks::Side; 3] = [docks::Side::Left, docks::Side::Right, docks::Side::Bottom];
    let sizes = |h: &Hand| {
        let d = &h.app.editor.docks;
        [d.size(SIDES[0]), d.size(SIDES[1]), d.size(SIDES[2]), d.split()]
    };
    let pointed = |h: &mut Hand, from: Pos2, along: Vec2, icon: egui::CursorIcon| {
        // The bar's places, by the cursor over them.
        (0..1200).map(|k| from + along * (k as f32)).filter(|p| {
            h.at(*p);
            h.cursor == icon
        }).collect::<Vec<_>>()
    };
    use egui::CursorIcon::{ResizeHorizontal, ResizeVertical};
    let was = sizes(&h);
    let across = pointed(&mut h, pos2(0.0, 300.0), vec2(1.0, 0.0), ResizeHorizontal);
    let down = pointed(&mut h, pos2(600.0, 0.0), vec2(0.0, 1.0), ResizeVertical);
    let split = pointed(&mut h, pos2(1000.0, 0.0), vec2(0.0, 1.0), ResizeVertical);
    assert_eq!(sizes(&h), was, "pointed at");
    let left: Vec<Pos2> = across.iter().copied().filter(|p| p.x < 500.0).collect();
    let right: Vec<Pos2> = across.iter().copied().filter(|p| p.x > 500.0).collect();
    let split: Vec<Pos2> = split.into_iter().filter(|p| p.y < 500.0).collect();
    let width = 1200.0;
    let mut moved = vec![];
    for (which, places, by) in [(0, &left, vec2(30.0, 0.0)), (1, &right, vec2(-30.0, 0.0)), (2, &down, vec2(0.0, -30.0)), (3, &split, vec2(0.0, 30.0))] {
        for p in [places[0], places[places.len() / 2], places[places.len() - 1]] {
            let was = sizes(&h);
            h.at(p);
            h.button(p, LEFT, true);
            h.frames(3);
            assert!((sizes(&h)[which] - was[which]).abs() < 1e-3, "{which} pressed at {p:?}: {was:?} {:?}", sizes(&h));
            h.button(p, LEFT, false);
            h.frames(2);
            let was = sizes(&h);
            h.drag(p, p + by, LEFT);
            let by_now = sizes(&h)[which] - was[which];
            moved.push(by_now);
            assert!(by_now > 0.0, "{which}");
            if which < 2 {
                assert!((by_now * width - 30.0).abs() < 1.5, "{which} dragged at {p:?}: {}", by_now * width);
            }
            h.drag(p + by, p, LEFT);
            assert!((sizes(&h)[which] - was[which]).abs() < 2e-3, "{which} back: {was:?} {:?}", sizes(&h));
        }
    }
    assert_eq!(moved.len(), 12);
}

/// Beside the plot of the frames' times nothing offers to be dragged: it is not zoomed.
#[test]
fn the_plot_of_times_offers_no_drag() {
    let mut h = Hand::new("spine.graph", "wait compiled\nshow status");
    h.settle();
    let icons: Vec<egui::CursorIcon> = (450..800).map(|y| {
        h.at(pos2(1150.0, y as f32));
        h.cursor
    }).collect();
    let plot = icons.iter().position(|c| *c == egui::CursorIcon::Crosshair).expect("no plot");
    assert!(!icons[plot..].iter().any(|c| matches!(c, egui::CursorIcon::ResizeHorizontal | egui::CursorIcon::ResizeVertical)));
}

/// The question where to save is closed by Escape and by a click beside it, as the others are.
#[test]
fn the_question_where_to_save_is_left() {
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    for by_key in [true, false] {
        h.press("Save as");
        assert!(h.seen("Cancel").is_some());
        match by_key {
            true => h.key(Key::Escape),
            false => h.click(pos2(20.0, 780.0)),
        }
        h.frames(3);
        assert!(h.seen("Cancel").is_none(), "{by_key}");
    }
}

/// A value of several modes is clicked for the list of them; its right click offers its default.
#[test]
fn a_value_of_modes_opens_its_list() {
    let mut h = Hand::new("spine.graph", "wait compiled\nshow inspector");
    h.settle();
    let process = |h: &Hand| h.app.editor.shown().unwrap().around.process;
    h.press("thread");
    assert!(h.seen("process").is_some(), "no list");
    h.press("process");
    assert!(process(&h));
    let p = h.top("process");
    h.menu(p);
    h.press("back to default");
    assert!(!process(&h));
}

/// A node's box changes size when a program lands: the harness's frames wait for it, so a place
/// read after an edit is where the box stays.
#[test]
fn a_place_read_after_an_edit_is_where_the_box_stays() {
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    let p = h.find(&walk_id()).center();
    h.click(p);
    h.ctrl(Key::D);
    h.ctrl(Key::Z);
    let read = h.find(&walk_id());
    h.settle();
    assert_eq!(h.find(&walk_id()), read);
}

/// The Knobs pane lists every node with its knobs; a value typed there is the same edit as on
/// the canvas (undone alike), and the filter keeps what has its words.
#[test]
fn every_knob_is_in_the_knobs_pane() {
    let mut h = Hand::new("spine.graph", "wait compiled\nshow knobs");
    h.settle();
    // The texts painted together under the pane's filter: the pane.
    let f = h.find("filter: node, component or knob");
    let pane = |h: &Hand| -> Vec<(String, Rect)> {
        let inside = |t: &&(String, Rect)| t.1.min.y > f.max.y && t.1.min.x >= f.min.x - 10.0;
        h.texts.iter().skip_while(|t| !inside(t)).take_while(inside).cloned().collect()
    };
    let has = |h: &Hand, text: &str| pane(h).iter().any(|t| t.0 == text);
    let g = h.graph();
    for n in &g.nodes {
        let knobs = h.app.editor.library.node(&g, n).component.map_or(0, |c| c.knobs.len());
        assert_eq!(has(&h, &n.id) && has(&h, &n.component), knobs > 0, "{}", n.id);
    }
    let knobs = |h: &Hand| h.graph().nodes.iter().find(|n| n.id == prim_id()).unwrap().knobs.clone();
    let name = pane(&h).into_iter().find(|t| t.0 == "tmax").unwrap().1;
    h.click(pos2(name.min.x - 40.0, name.center().y));
    h.write("7");
    h.key(Key::Enter);
    assert_eq!(knobs(&h), [("tmax".to_string(), 7.0)]);
    h.ctrl(Key::Z);
    assert!(knobs(&h).is_empty(), "{}", h.text());
    // A filter none has: nothing; the knob's name: it alone.
    h.click(f.center());
    h.write("nothing-has-this");
    assert!(!has(&h, &prim_id()) && has(&h, "No knob is as the filter says."));
}

/// A tab dragged onto another's left half goes before it, onto its right half after it, in its
/// own group or another.
#[test]
fn tabs_are_dragged_into_another_order() {
    let mut h = Hand::new("spine.graph", "wait compiled");
    h.settle();
    let pane = |n: &str| Pane::named(n).unwrap();
    let names = |h: &Hand, g| h.app.editor.docks.tabs(g).panes.iter().map(|p| p.name()).collect::<Vec<_>>();
    let tab = |h: &Hand, n: &str| h.find(pane(n).label().as_str());
    let first = names(&h, Group::RightLower)[0];
    let keys = tab(&h, "keys").center();
    let onto = tab(&h, first);
    h.drag(keys, pos2(onto.min.x + 3.0, onto.center().y), LEFT);
    assert_eq!(names(&h, Group::RightLower)[..2], ["keys", first]);
    let keys = tab(&h, "keys").center();
    let onto = tab(&h, first);
    h.drag(keys, pos2(onto.max.x - 3.0, onto.center().y), LEFT);
    assert_eq!(names(&h, Group::RightLower)[..2], [first, "keys"]);
    // Into the upper group, before its tab.
    let keys = tab(&h, "keys").center();
    let onto = tab(&h, "view");
    h.drag(keys, pos2(onto.min.x + 3.0, onto.center().y), LEFT);
    assert_eq!(names(&h, Group::Right), ["keys", "view"]);
}

/// 📂 Open, a node type typed, Enter: the first graph file listed with a node of it opens (a
/// shipped one, as a copy).
#[test]
fn the_open_picker_opens_the_first_graph_file_typed_for() {
    let library = mr_editor::describe::Described::new(&mr_parts::library());
    let ty_of = |n: &mr_core::graph::NodeSpec| library.component(&n.component).and_then(|a| a.node_type).map(|t| t.0.to_string());
    let mut shipped: Vec<PathBuf> = fs::read_dir(format!("{ROOT}/graphs")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "graph")).collect();
    shipped.sort();
    let graphs: Vec<(PathBuf, mr_core::Graph)> = shipped.iter().map(|p| (p.clone(), mr_editor::choose::head(p).unwrap().graph)).collect();
    let has = |g: &mr_core::Graph, ty: &str| g.nodes.iter().any(|n| ty_of(n).as_deref() == Some(ty));
    // A node type the spine has not whose name no description of a file without it holds.
    let spine = mr_testing::graph("spine.graph");
    let types: std::collections::BTreeSet<String> = graphs.iter().flat_map(|g| g.1.nodes.iter().filter_map(ty_of)).collect();
    let said = |ty: &str| graphs.iter().any(|(p, g)| !has(g, ty) && fs::read_to_string(p).unwrap().to_lowercase().contains(&ty.to_lowercase()));
    let ty = types.iter().find(|t| !has(&spine, t) && !said(t)).expect("a node type to type").clone();
    let mut h = Hand::new("spine.graph", "");
    h.click(h.find("📂 Open").center());
    assert!(matches!(h.asked(), Some(Asked::Pick(Choice::File { .. }))));
    h.write(&ty);
    for _ in 0..200 {
        if h.app.editor.heads.len() >= shipped.len() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        h.frames(1);
    }
    h.frames(2);
    h.key(Key::Enter);
    h.frames(4);
    let doc = &h.app.editor.shown().unwrap().doc;
    assert_eq!(doc.path, None, "{ty}");
    // The first listed is the first of the tree of kinds, whichever file that is: one with the type.
    assert!(graphs.iter().any(|g| has(&g.1, &ty) && &g.1 == doc.graph()), "{ty}");
}

/// The hint line names what the pointer is over and lists what the Keys table has for it,
/// held keys and a drag change it, an empty graph says how to begin, the preference hides it.
#[test]
fn the_hint_line_says_what_can_be_done_where_the_pointer_is() {
    use mr_editor::ui::keys::{self, At, On};
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    // The line painted that starts with `what`.
    let line = |h: &Hand, what: &str| h.texts.iter().map(|t| t.0.clone()).find(|t| t.starts_with(what)).unwrap_or_else(|| panic!("no line of `{what}` in {:?}", h.texts.iter().map(|t| &t.0).collect::<Vec<_>>()));
    // Each gesture the table has there, made with nothing held, by its words.
    let lists = |said: &str, at: At| {
        let there = keys::ALL.iter().filter(|g| g.on == On::Canvas && (g.at.is_empty() || g.at.contains(&at)) && !g.at.contains(&At::Dragged));
        let plain = there.filter(|g| g.by.iter().any(|b| !matches!(b, keys::By::Key(m, _) | keys::By::Click(m, _) | keys::By::Drag(m, _) if !m.is_none()) && !matches!(b, keys::By::Copy | keys::By::Paste)));
        for g in plain {
            assert!(said.contains(g.doc), "{at:?}: no `{}` in `{said}`", g.doc);
        }
    };
    let cam = cam_id();
    h.at(h.find(&cam).center());
    h.frames(2);
    lists(&line(&h, &format!("node {cam}")), At::Node);
    let carried = h.edge_from(&cam);
    let out = h.output(&cam, &carried.from.port);
    h.at(out);
    h.frames(2);
    lists(&line(&h, &format!("output port {}", carried.from.port)), At::Port);
    // Cam's wire: sought up and down from its ends' middle.
    let mid = out.lerp(h.input(&carried.to.node, &carried.to.port), 0.5);
    for dy in (0..100).map(|k| if k % 2 == 0 { k * 2 } else { -k * 2 }) {
        h.at(mid + vec2(0.0, dy as f32));
        if h.texts.iter().any(|t| t.0.starts_with("a wire")) {
            break;
        }
    }
    lists(&line(&h, "a wire"), At::Wire);
    h.at(EMPTY);
    h.frames(2);
    let back = line(&h, "the background");
    lists(&back, At::Background);
    assert!(back.contains("hold Shift"), "{back}");
    // Shift held: what it does there.
    h.mods = Modifiers::SHIFT;
    h.frames(2);
    assert!(line(&h, "the background").contains(keys::PICK_ALL.doc));
    h.mods = Modifiers::NONE;
    // Dragging from the output port: over nothing a new node, over a port that does not fit why.
    h.time += 1.0;
    h.at(out);
    h.button(out, LEFT, true);
    h.at(out + vec2(40.0, 40.0));
    h.at(EMPTY);
    h.frames(2);
    let dragging = line(&h, "the background");
    assert!(dragging.contains("let go: a new node taking it") && dragging.contains(keys::DROP_WIRE.doc), "{dragging}");
    let taken = h.edge_from("world");
    h.at(h.input(&taken.to.node, &taken.to.port));
    h.frames(2);
    assert!(line(&h, &format!("input port {}", taken.to.port)).contains("does not fit: carries"));
    h.key(Key::Escape);
    h.button(EMPTY, LEFT, false);
    h.frames(3);
    // Over a tile of the view: what the pointer does there; its keys once it has the keyboard.
    h.run("collapse right off");
    h.frames(2);
    let tile = pos2(1000.0, 300.0);
    h.at(tile);
    h.frames(2);
    let over = line(&h, "a tile of the view");
    assert!(over.contains(keys::LOOK.doc) && !over.contains(keys::AHEAD.doc), "{over}");
    h.click(tile);
    let flying = line(&h, "a tile of the view");
    assert!(flying.contains(keys::AHEAD.doc) && flying.contains(keys::LEAVE.doc), "{flying}");
    h.key(Key::Escape);
    h.run("collapse right on");
    // A tab, resting under the pointer, lists the table's gestures of a tab.
    h.at(h.find("✏ Graph").center());
    h.frames(60);
    assert!(h.texts.iter().any(|t| t.0.contains(&format!("{}: {}", keys::MOVE_PANE.names(), keys::MOVE_PANE.doc))), "{:?}", h.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    // A knob's row (the first painted, on the canvas or in the Knobs pane): its gestures.
    h.run("collapse right off");
    h.run("front knobs");
    h.frames(2);
    let knob = h.texts.iter().find(|t| t.0 == "tmax").map(|t| t.1).unwrap();
    h.at(knob.center());
    h.frames(2);
    let row = line(&h, "the row of tmax");
    assert!(row.contains(keys::TYPE.doc) && row.contains(keys::DEFAULT.doc) && !row.contains(keys::TAKE.doc), "{row}");
    h.run("collapse right on");
    // A picker's entry: the table's gestures of a picker.
    h.run("palette");
    h.frames(3);
    h.at(h.find("open PATH").center());
    h.frames(2);
    let entry = line(&h, "open PATH  ·  ");
    assert!(entry.contains(keys::CHOOSE.doc) && entry.contains(keys::CLOSE.doc), "{entry}");
    h.key(Key::Escape);
    // Hidden by the preference.
    h.run("hints off");
    h.at(EMPTY);
    h.frames(2);
    assert!(!h.texts.iter().any(|t| t.0.starts_with("the background")));
    // A new graph says how to begin.
    h.run("new");
    h.frames(3);
    let begin = line(&h, "An empty graph");
    assert!(begin.contains(keys::MENU.doc) && begin.contains(keys::ADD.doc), "{begin}");
    // Panes with nothing to list say how it gets there.
    h.run("collapse right off");
    h.run("collapse bottom off");
    for (pane, said) in [("knobs", "add a node"), ("inputs", "add an input node")] {
        h.run(&format!("front {pane}"));
        h.frames(2);
        let reached = format!("{} on the canvas's background: {said})", keys::MENU.names());
        assert!(h.texts.iter().any(|t| t.0.contains(&reached)), "{pane}: {:?}", h.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    }
}

/// The Explain pane says what the pointer is over, not the selection: a node, a port, a wire, a
/// value's row; the selection again once the pointer is over nothing.
#[test]
fn the_explain_pane_says_what_the_pointer_is_over() {
    let prim = prim_id();
    let mut h = Hand::new("spine.graph", &format!("zoom 1.2 node {prim}\nshow explain\npick node {prim}\nwait compiled"));
    h.settle();
    let says = |h: &Hand, what: &str| h.texts.iter().any(|t| t.0.starts_with(what));
    let shown = |h: &Hand| h.texts.iter().map(|t| t.0.clone()).collect::<Vec<_>>();
    let selected = format!("Node `{prim}` is a");
    h.at(EMPTY);
    h.frames(2);
    assert!(says(&h, &selected), "the selection: {:?}", shown(&h));
    let cam = walk_id();
    let pointed = format!("Node `{cam}` is a");
    h.at(h.find(&cam).center());
    h.frames(2);
    assert!(says(&h, &pointed) && !says(&h, &selected), "{:?}", shown(&h));
    let carried = h.edge_from(&cam);
    let out = h.output(&cam, &carried.from.port);
    h.at(out);
    h.frames(2);
    assert!(says(&h, &format!("Output `{}` gives", carried.from.port)) && !says(&h, &pointed), "{:?}", shown(&h));
    let mid = out.lerp(h.input(&carried.to.node, &carried.to.port), 0.5);
    for dy in (0..100).map(|k| if k % 2 == 0 { k * 2 } else { -k * 2 }) {
        h.at(mid + vec2(0.0, dy as f32));
        if says(&h, "The wire from") {
            break;
        }
    }
    assert!(says(&h, "The wire from"), "{:?}", shown(&h));
    let name = h.find("tmax");
    h.at(pos2(name.min.x - 40.0, name.center().y));
    h.frames(2);
    assert!(says(&h, "Value `tmax` =") && !says(&h, &selected), "{:?}", shown(&h));
    h.at(EMPTY);
    h.frames(2);
    assert!(says(&h, &selected), "{:?}", shown(&h));
}

/// Over a name in the Status, Log or Cost list (a node's, an edge's, a line naming one), the hint
/// line names it and lists what the Keys table has for a list's name.
#[test]
fn the_hint_line_over_a_collapsed_docks_strip_and_the_dock_peeked() {
    use mr_editor::ui::keys::{self, At, On};
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    let docs: Vec<_> = keys::ALL.iter().filter(|g| g.on == On::Panes && g.at.contains(&At::Strip)).map(|g| g.doc).collect();
    assert!(docs.len() >= 2, "{docs:?}");
    // The pointer rests on the right dock's strip until the dock peeks open.
    let strip = pos2(h.size.x - 4.0, h.size.y / 2.0);
    (0..40).for_each(|_| h.at(strip));
    let line = h.texts.iter().find(|t| t.0.starts_with("the right dock, collapsed: ")).map(|t| t.0.clone());
    let line = line.unwrap_or_else(|| panic!("no hint line over the peeked dock in {:?}", h.texts.iter().map(|t| &t.0).collect::<Vec<_>>()));
    let panes = h.app.editor.docks.tabs(mr_editor::docks::Group::Right).panes.clone();
    assert!(panes.iter().all(|p| line.contains(&p.label())), "{line}");
    assert!(docs.iter().all(|d| line.contains(d)), "{line}");
    // The keys of the command a click on the strip runs are among them.
    assert!(keys::of("collapse").iter().all(|k| line.contains(k.as_str())), "{line}");
}

#[test]
fn the_hint_line_over_a_name_in_the_status_log_and_cost_lists() {
    use mr_editor::ui::keys::{self, At, On};
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    let removed = cam_id();
    h.run(&format!("remove-node {removed}"));
    h.run("collapse right off");
    h.run("collapse bottom off");
    let docs: Vec<_> = keys::ALL.iter().filter(|g| g.on == On::Lists && g.at.contains(&At::Named)).map(|g| g.doc).collect();
    assert!(!docs.is_empty());
    let mut found = vec![];
    for pane in ["status", "log", "cost"] {
        h.run(&format!("front {pane}"));
        h.frames(3);
        let names: Vec<_> = h.texts.iter().filter(|t| t.1.min.x > 0.0).cloned().collect();
        for (text, at) in names {
            h.at(at.center());
            h.frames(2);
            let said = format!("{text}  ·  ");
            if let Some(line) = h.texts.iter().find(|t| t.0.starts_with(&said)) {
                assert!(docs.iter().all(|d| line.0.contains(d)), "{pane}: {}", line.0);
                found.push(pane);
                break;
            }
        }
    }
    assert_eq!(found, ["status", "log", "cost"], "a name with its hint line in every list");
}

/// A mark's look is looked for only on the thing it marks: a stroke of its colour and width
/// elsewhere in the frame does not count.
#[test]
fn a_mark_is_looked_for_on_its_thing_alone() {
    let look = mr_editor::explain::look(mr_editor::explain::Key::Building);
    let thing = Rect::from_min_size(pos2(100.0, 100.0), vec2(80.0, 40.0));
    let stroke = |at: Rect| Painted { bounds: at, fill: None, stroke: Some((look.line, look.width)), text: None };
    let words = Painted { bounds: thing.shrink(10.0), fill: None, stroke: None, text: Some(("w".into(), vec![look.words])) };
    let elsewhere = [words.clone(), stroke(thing.translate(vec2(400.0, 0.0)))];
    assert_eq!(Painted::lacks(&elsewhere, &look, 1.0, thing).len(), 1, "a stroke outside the thing was counted");
    assert!(Painted::lacks(&elsewhere, &look, 1.0, thing.translate(vec2(400.0, 0.0))).len() == 1, "words outside the thing were counted");
    assert!(Painted::lacks(&[words, stroke(thing)], &look, 1.0, thing).is_empty(), "the thing's own stroke and words not counted");
}

/// Every mark of the table is painted as its row says, by a scripted state of the editor: the
/// draw list of a frame holds a stroke, words or a fill of each colour the row's look states
/// (and a stroke of its width); the test fails for a mark no state here reaches.
#[test]
fn every_mark_is_painted_as_its_row_says() {
    use mr_editor::explain::{Key as Mark, MARKS};
    let mut shown: Vec<Mark> = vec![];
    let mut problems: Vec<(Mark, String)> = vec![];
    let mut check = |h: &Hand, scene: &str, keys: &[Mark], on: Rect| {
        for k in keys {
            let lacks = Painted::lacks(&h.shapes, &mr_editor::explain::look(*k), 1.0, on);
            if !lacks.is_empty() {
                problems.push((*k, format!("{k:?} in {scene}: lacks {lacks:?}")));
            }
            shown.push(*k);
        }
    };
    let prim = prim_id();
    let mut h = Hand::new("spine.graph", &format!("{CANVAS}\nzoom 1"));
    h.settle();
    let cam = cam_id();
    let carried = h.edge_from(&cam);
    check(&h, "a graph at rest", &[Mark::InFrame, Mark::Arrow], h.wire_box((&carried.from.node, &carried.from.port), (&carried.to.node, &carried.to.port)));
    check(&h, "a graph at rest", &[Mark::Fold, Mark::KnobDefault], h.node_box(&prim));
    h.run(&format!("pick node {prim}"));
    h.settle();
    check(&h, "a node picked", &[Mark::Picked], h.node_box(&prim));
    h.at(h.find(&cam).center());
    h.frames(2);
    check(&h, "a node pointed at", &[Mark::Hovered], h.node_box(&cam));
    // A wire dragged from an output over an input that takes it, then one that does not.
    let taken = h.edge_from("world");
    let (a, fit) = (h.output(&cam, &carried.from.port), h.input(&carried.to.node, &carried.to.port));
    h.time += 1.0;
    h.at(a);
    h.button(a, LEFT, true);
    h.at(a + vec2(40.0, 40.0));
    h.frames(2);
    check(&h, "a wire dragged", &[Mark::Dragged], Rect::from_two_pos(a, a + vec2(40.0, 40.0)).expand(8.0));
    check(&h, "a wire dragged", &[Mark::Target], h.port_box(&carried.to.node, &carried.to.port));
    check(&h, "a wire dragged", &[Mark::Unfitting], h.port_box(&taken.to.node, &taken.to.port));
    // Words beside the dragged wire's end: what is around the pointer.
    let beside = |p: Pos2| Rect::from_center_size(p, vec2(240.0, 80.0));
    let refusing = h.input(&taken.to.node, &taken.to.port);
    h.at(refusing);
    h.frames(2);
    check(&h, "a wire dragged over a port that refuses it", &[Mark::DropRefused], beside(refusing));
    h.at(fit);
    h.frames(2);
    h.at(EMPTY);
    h.frames(2);
    check(&h, "a wire dragged over the background", &[Mark::DropSaid], beside(EMPTY));
    h.key(Key::Escape);
    h.button(EMPTY, LEFT, false);
    h.frames(3);
    h.at(fit);
    h.frames(2);
    check(&h, "the pointer over a port, no wire dragged", &[Mark::PortHovered], h.port_box(&carried.to.node, &carried.to.port));
    // A box dragged on the background.
    h.time += 1.0;
    h.at(EMPTY);
    h.mods = Modifiers::SHIFT;
    h.button(EMPTY, LEFT, true);
    (1..=4).for_each(|k| h.at(EMPTY + vec2(30.0, -20.0) * k as f32));
    h.frames(1);
    check(&h, "a box dragged", &[Mark::Lasso], Rect::from_two_pos(EMPTY, EMPTY + vec2(120.0, -80.0)));
    h.button(EMPTY, LEFT, false);
    h.mods = Modifiers::NONE;
    h.frames(3);
    // A port with nothing bound.
    h.run(&format!("unbind view {cam}.view"));
    h.settle();
    check(&h, "an input unbound", &[Mark::Needed], h.port_box(&cam, "view"));
    h.run(&format!("on {prim} 0"));
    h.settle();
    check(&h, "a node with devices stated", &[Mark::Chip], h.node_box(&prim));
    // Marks reached by a state a script makes of a fresh copy of the spine, by the commands of the
    // row, one line each: the draw list of the settled frame must hold each mark of the row as
    // its look says, on the thing the row names.
    type On = fn(&Hand) -> Rect;
    let both: On = |h| h.node_box("cam").union(h.node_box("prim"));
    let wire: On = |h| {
        let edges = h.graph().edges;
        let e = edges.iter().find(|e| e.from.node == cam_id() && e.to.node == prim_id()).unwrap();
        h.wire_box((&e.from.node, &e.from.port), (&e.to.node, &e.to.port))
    };
    let node: On = |h| h.node_box("prim");
    let by_script: &[(&[Mark], &[&str], On)] = &[
        (&[Mark::Typed, Mark::Undeclared, Mark::NodeWrong, Mark::Wrong], &["bind cam.nowhere prim.nothing"], both),
        (&[Mark::Late], &["timing cam.camera prim.camera late"], wire),
        (&[Mark::Async], &["timing cam.camera prim.camera async"], wire),
        (&[Mark::Selected], &["pick edge cam.camera prim.camera"], wire),
        (&[Mark::KnobChanged], &["knob prim tmax 500"], node),
        (&[Mark::Gates], &["add-gate cam.camera prim.camera"], wire),
        (&[Mark::Observed], &["observe cam.camera prim.camera seen"], wire),
        (&[Mark::Fusion, Mark::Outcome], &["fusion cam.camera prim.camera fuse"], wire),
        (&[Mark::Dropped], &["unbind world store.changes", "unbind world shade.materials", "unbind world shade.lights"], |h| h.node_box("world")),
        (&[Mark::Kernel], &["add-kernel k0 0", "kernel prim k0"], node),
        (&[Mark::Nowhere], &["add-kernel k0 nodevice"], |h| h.window()),
    ];
    for (keys, lines, on) in by_script {
        let mut h = Hand::new("spine.graph", &format!("{CANVAS}\nzoom 1"));
        h.settle();
        lines.iter().for_each(|l| h.run(l));
        h.settle();
        check(&h, &lines.join("; "), keys, on(&h));
    }
    // A value typed into a knob's row that is no number: clicked, typed and taken, as a user does.
    let mut h = Hand::new("spine.graph", &format!("{CANVAS}\nzoom 1"));
    h.settle();
    let name = h.near(&prim, "tmax");
    h.click(pos2(name.min.x - 40.0, name.center().y));
    h.write("nonsense");
    h.key(Key::Enter);
    check(&h, "a value typed that is no number", &[Mark::RowRefused], h.row_box(&prim, "tmax"));
    // A program that fails: columns' march refuses a camera that is not level (the spine's does
    // not), as tests/inside.rs sets the pose.
    let mut h = Hand::new("columns.graph", &format!("{CANVAS}\nzoom 1"));
    h.settle();
    let level = h.app.editor.pose.unwrap();
    h.app.editor.pose = Some(mr_parts::flown::Pose { pitch: -0.5, ..level });
    let failed = |h: &Hand| matches!(h.app.editor.shown().unwrap().session.state(), State::Failed(_));
    for _ in 0..600 {
        if failed(&h) {
            break;
        }
        h.frames(1);
    }
    assert!(failed(&h), "columns' program did not fail");
    h.frames(3);
    let State::Failed(why) = h.app.editor.shown().unwrap().session.state() else { unreachable!() };
    let at = why.at.split('.').next().unwrap().to_string();
    check(&h, "a program that failed", &[Mark::FailedNode], h.node_box(&at));
    check(&h, "a program that failed", &[Mark::Failed], h.window());
    // Inputs no shipped component declares: a node of the test's own component, `prim`'s with
    // an optional input and one of a group more, nothing bound to it.
    let mut h = Hand::new("spine.graph", &format!("{CANVAS}\nzoom 1"));
    h.settle();
    let mut library = mr_parts::library();
    let component = h.graph().nodes.iter().find(|n| n.id == prim).unwrap().component.clone();
    let shipped = library.component(&component).unwrap();
    library.components_mut().push((
        "two_ways",
        mr_core::component_maker(move || {
            let mut c = shipped.clone();
            let like = c.inputs[0].clone();
            c.inputs.push(mr_core::Port { name: "maybe", ..like.clone() }.optional());
            c.inputs.push(mr_core::Port { name: "either", ..like }.one_of("pair"));
            c
        }),
    ));
    h.app.editor.library = mr_editor::describe::Described::new(&library);
    h.run("add-node ways two_ways");
    h.settle();
    check(&h, "a node with an optional input unbound", &[Mark::Optional], h.port_box("ways", "maybe"));
    check(&h, "a node with one of a group unbound", &[Mark::OneOf], h.port_box("ways", "either"));
    // Marks of what a program does as it runs, by a graph and the commands of the row: frame by
    // frame until the state is there, the draw list of that frame holding each mark of the row on
    // the node in that state.
    type Holds = fn(&Hand) -> Option<String>;
    fn ran(h: &Hand) -> Vec<(String, usize)> {
        let shown = h.app.editor.shown().unwrap();
        shown.session.status().map_or(vec![], |s| mr_editor::scene::ran(shown.doc.graph(), s))
    }
    let building: Holds = |h| h.app.editor.shown().unwrap().session.building().first().map(|b| b.split('.').next().unwrap().to_string());
    let rounds: Holds = |h| ran(h).into_iter().find(|n| n.1 > 1).map(|n| n.0);
    let unchanged: Holds = |h| ran(h).into_iter().find(|n| n.1 == 0).map(|n| n.0);
    let by_run: &[(&[Mark], &str, &[&str], Holds)] = &[
        (&[Mark::Building], "spine.graph", &["option swap_checks 2"], building),
        (&[Mark::Rounds], "discover.graph", &[], rounds),
        (&[Mark::Unchanged], "spine.graph", &[], unchanged),
    ];
    for (keys, graph, lines, holds) in by_run {
        let mut h = Hand::new(graph, &format!("{CANVAS}\nzoom 1"));
        h.settle();
        lines.iter().for_each(|l| h.app.editor.push(Command::parse(l).unwrap()));
        for _ in 0..2000 {
            h.frame(vec![]);
            if holds(&h).is_some() {
                break;
            }
        }
        let held = holds(&h).unwrap_or_else(|| panic!("{keys:?}: {graph} with {lines:?} never in its state"));
        check(&h, &format!("{graph}; {}", lines.join("; ")), keys, h.node_box(&held));
    }
    for m in MARKS.iter() {
        assert!(shown.contains(&m.key), "{:?} is painted by no scene", m.key);
    }
    // Rows whose look the draw list of the scene does not show: the edge of the words beside a
    // dragged wire and of the chips saying building, rounds or unchanged over a node is drawn at
    // 0.6 of the row's colour, a selected wire's white is a halo of 0.45 alpha around a wire in
    // its type's colour (docs/editor.md states none of these in numbers), an asynchronous wire's
    // dots are filled circles of 1.5 times the row's width, no stroke of it (seen only while
    // another wire crossed its box): the test fails when one is mended, so that the entry goes.
    let disputed = [Mark::DropRefused, Mark::DropSaid, Mark::Async, Mark::Selected, Mark::Building, Mark::Rounds, Mark::Unchanged];
    let keys: Vec<Mark> = problems.iter().map(|p| p.0).collect();
    assert_eq!(keys, disputed, "{problems:#?}");
}

/// In the text form the switch above the graph pane, clicked, shows the canvas and the text in
/// turn, and the toggle `all notes` turns on and off, the document unchanged by either.
#[test]
fn the_switch_and_the_notes_toggle_clicked_leave_the_document_unchanged() {
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    let doc = |h: &Hand| {
        let o = h.app.editor.shown().unwrap();
        (o.doc.text(), o.doc.version(), o.doc.dirty())
    };
    let before = doc(&h);
    assert!(!h.app.editor.shown().unwrap().as_text);
    for (label, as_text) in [("📄 text", true), ("✏ graph", false), ("📄 text", true)] {
        h.press(label);
        assert_eq!(h.app.editor.shown().unwrap().as_text, as_text, "{label}");
        assert_eq!(h.texts.iter().any(|t| t.0 == before.0), as_text, "{label}");
        assert_eq!(doc(&h), before, "{label}");
    }
    let all = h.app.editor.notes_all;
    for on in [!all, all] {
        h.press("all notes");
        assert_eq!(h.app.editor.notes_all, on);
        assert_eq!(doc(&h), before);
    }
}

/// A line of the text form whose note reaches past the pane's right edge: the pane, scrolled
/// sideways as far as it goes, shows the note's right end; the text is where it was before.
#[test]
fn a_note_wider_than_the_pane_is_reached_by_scrolling_sideways() {
    let mut h = Hand::new("spine.graph", CANVAS);
    h.size = vec2(900.0, 800.0);
    h.settle();
    for c in ["notes all", "form text"] {
        h.app.editor.push(Command::parse(c).unwrap());
    }
    h.settle();
    let text = h.app.editor.shown().unwrap().doc.text();
    while !h.clipped.iter().any(|t| t.0 == text) {
        h.frame(vec![]);
    }
    let (galley, room) = h.clipped.iter().find(|t| t.0 == text).map(|t| (t.1, t.2)).unwrap();
    // The notes: the texts painted in the text's room beside its lines.
    let beside = |t: &&(String, Rect, Rect)| t.0 != text && t.2.intersects(room) && t.1.min.x > galley.min.x && galley.y_range().contains(t.1.center().y);
    let wide = h.clipped.iter().filter(beside).max_by(|a, b| a.1.max.x.total_cmp(&b.1.max.x)).cloned();
    let wide = wide.unwrap_or_else(|| panic!("no note beside {galley:?}"));
    assert!(wide.1.max.x > wide.2.max.x, "no note reaches past the pane: {wide:?}");
    h.at(room.center());
    for _ in 0..10 {
        let modifiers = h.mods;
        h.frame(vec![Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(-400.0, 0.0), phase: egui::TouchPhase::Move, modifiers }]);
    }
    h.frames(10);
    // The same note, moved sideways only, its right end in the room.
    let seen = h.clipped.iter().find(|t| t.0 == wide.0 && t.1.min.y == wide.1.min.y).expect("the note still painted");
    assert!(seen.1.max.x <= seen.2.max.x + 0.5 && seen.1.min.x < wide.1.min.x, "{seen:?}, before {wide:?}");
    assert_eq!(seen.1.width(), wide.1.width());
}

/// The rectangles of the areas of the order `order` shown last frame: of tips at
/// `Order::Tooltip`, of menus and pickers at `Order::Foreground`.
fn areas(h: &Hand, order: egui::Order) -> Vec<Rect> {
    h.ctx.memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.order == order).filter_map(|l| m.area_rect(l.id)).collect())
}

/// Resting on the canvas's nodes, ports and wires paints no tip there: the hint line says it.
#[test]
fn a_tip_never_covers_the_canvas() {
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    let cam = cam_id();
    let carried = h.edge_from(&cam);
    let doc = h.app.editor.library.component(&h.component(&cam)).map(|c| c.doc.to_string()).unwrap_or_default();
    let out = h.output(&cam, &carried.from.port);
    let wire = out.lerp(h.input(&carried.to.node, &carried.to.port), 0.5);
    let canvas = Rect::from_min_max(pos2(0.0, h.find(&cam).min.y.min(wire.y) - 40.0), pos2(h.size.x, h.size.y));
    for (what, at, says) in [("node", h.find(&cam).center(), doc.clone()), ("port", out, format!("output port {}", carried.from.port))] {
        h.at(at);
        h.frames(60);
        let tips = areas(&h, egui::Order::Tooltip);
        assert!(tips.iter().all(|t| !t.intersects(canvas)), "{what}: a tip at {tips:?}");
        let first = says.lines().next().unwrap_or_default();
        assert!(h.texts.iter().any(|t| t.0.contains(first)), "{what}: no `{first}` in the hint line");
    }
    // Cam's wire: sought up and down from its ends' middle.
    for dy in (0..100).map(|k| if k % 2 == 0 { k * 2 } else { -k * 2 }) {
        h.at(wire + vec2(0.0, dy as f32));
        if h.texts.iter().any(|t| t.0.starts_with("a wire")) {
            break;
        }
    }
    h.frames(60);
    assert!(h.texts.iter().any(|t| t.0.starts_with("a wire")), "no wire in the hint line");
    let tips = areas(&h, egui::Order::Tooltip);
    assert!(tips.iter().all(|t| !t.intersects(canvas)), "wire: a tip at {tips:?}");
}

/// A row of a menu or picker has its tip beside the whole of it, over none of its rows.
#[test]
fn a_tip_in_a_menu_covers_none_of_its_rows() {
    let mut h = Hand::new("spine.graph", CANVAS);
    h.settle();
    h.menu(EMPTY);
    h.press("add a node ⏵");
    let Some(Asked::Pick(choice)) = h.asked().cloned() else { panic!("no picker: {:?}", h.asked()) };
    let groups = h.app.editor.groups("", &choice);
    let entry = groups.iter().flat_map(|g| &g.entries).find(|e| !e.doc.is_empty() && h.seen(&e.text).is_some()).expect("an entry with a description, shown").clone();
    h.at(h.find(&entry.text).center());
    h.frames(60);
    let tips = areas(&h, egui::Order::Tooltip);
    let menus = areas(&h, egui::Order::Foreground);
    assert!(!tips.is_empty(), "no tip over {}", entry.text);
    assert!(!menus.is_empty());
    for t in &tips {
        assert!(menus.iter().all(|m| !t.intersects(*m)), "the tip {t:?} over the picker {menus:?}");
    }
}

/// Open shows the graph files in a window of their own: typed for, one is opened by Enter and
/// by a double click, and the tab shows it; Escape closes it, opening nothing.
#[test]
fn the_graph_files_are_a_window_of_their_own() {
    let mut shipped: Vec<PathBuf> = fs::read_dir(format!("{ROOT}/graphs")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "graph")).collect();
    shipped.sort();
    let spine = mr_testing::graph("spine.graph");
    let other = shipped.iter().map(|p| (p.clone(), mr_editor::choose::head(p).unwrap().graph)).find(|g| g.1 != spine).expect("a graph file not the spine's");
    let stem = other.0.file_stem().unwrap().to_string_lossy().into_owned();
    let mut h = Hand::new("spine.graph", "");
    let open = |h: &mut Hand| {
        h.click(h.find("📂 Open").center());
        assert!(matches!(h.asked(), Some(Asked::Pick(Choice::File { .. }))));
        assert!(h.seen("MultiRenderer: open").is_some(), "no window of graph files");
    };
    // Escape: closed, nothing opened.
    open(&mut h);
    h.key(Key::Escape);
    h.frames(4);
    assert!(h.asked().is_none());
    assert!(h.seen("MultiRenderer: open").is_none());
    assert_eq!(h.app.editor.shown().unwrap().doc.graph(), &spine);
    // Typed for and Enter.
    open(&mut h);
    h.write(&stem);
    for _ in 0..200 {
        if h.app.editor.heads.len() >= shipped.len() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        h.frames(1);
    }
    h.frames(2);
    h.key(Key::Enter);
    h.frames(4);
    assert!(h.asked().is_none());
    assert_eq!(h.app.editor.shown().unwrap().doc.graph(), &other.1, "{stem}");
    assert!(h.texts.iter().any(|t| t.0.contains(&stem)), "no tab of {stem}");
    // A double click on its row.
    let file = h.file.display().to_string();
    h.run(&format!("open {file}"));
    h.frames(4);
    assert_eq!(h.app.editor.shown().unwrap().doc.graph(), &spine);
    open(&mut h);
    h.write(&stem);
    h.frames(4);
    let title = h.find("MultiRenderer: open");
    // Its row names its file; within the window, under its title.
    let window = areas(&h, egui::Order::Middle).into_iter().find(|w| w.contains_rect(title)).expect("the window");
    let file = format!("{stem}.graph");
    let rows: Vec<_> = h.texts.iter().filter(|t| t.0.ends_with(&file) && window.contains_rect(t.1) && t.1.min.y > title.max.y).collect();
    let row = rows.first().unwrap_or_else(|| panic!("no row of {stem} in {:?}", h.texts)).1;
    h.click(row.center());
    assert!(matches!(h.asked(), Some(Asked::Pick(_))), "a click keys it, opening nothing");
    h.double(row.center());
    assert!(h.asked().is_none());
    assert_eq!(h.app.editor.shown().unwrap().doc.graph(), &other.1, "{stem}");
}

/// A knob's row offers a slider over the range its component declares, and only then: a drag
/// past its right end sets the highest value of the range, a value typed past the range is kept
/// as typed. The sentences explaining a row say the range where one is declared, else none.
#[test]
fn a_knob_with_a_declared_range_offers_a_slider_over_it() {
    let mut h = Hand::new("spine.graph", "wait compiled\nshow knobs");
    let lib = &h.app.editor.library;
    let ranged = |n: &str| lib.component(n).and_then(|c| c.knobs.iter().find(|k| k.range.is_some()).cloned());
    let (component, knob) = lib.components().iter().find_map(|(n, _)| ranged(n).map(|k| (n.to_string(), k))).expect("a knob declaring a range");
    let (low, high) = knob.range.unwrap();
    let g = h.graph();
    let prim = g.nodes.iter().find(|n| n.id == prim_id()).unwrap();
    assert!(lib.node(&g, prim).component.unwrap().knobs.iter().all(|k| k.range.is_none()));
    // The explaining sentences.
    let said = |range| {
        let row = mr_editor::ui::knobs::Row { mark: "", marked: "", switch: false, value: knob.default, default: Some(knob.default), name: knob.name, doc: knob.doc, modes: knob.modes, range, refused: &[] };
        mr_editor::explain::row(&row)
    };
    assert!(said(knob.range).contains(&mr_editor::explain::range_said((low, high))), "{:?}", said(knob.range));
    assert!(!said(None).iter().any(|s| s.contains("range")), "{:?}", said(None));
    let tip = mr_editor::ui::knobs::slider_tip(low, high);
    let tipped = |h: &Hand| h.texts.iter().any(|t| t.0.starts_with("drag over its range"));
    // A row without a range: the value's field and the name, nothing between.
    h.settle();
    let f = h.find("filter: node, component or knob");
    let name = |h: &Hand, text: &str| h.texts.iter().find(|t| t.0 == text && t.1.min.y > f.max.y && t.1.min.x >= f.min.x - 10.0).unwrap().1;
    let tmax = name(&h, "tmax");
    h.at(pos2(tmax.min.x - 20.0, tmax.center().y));
    h.frames(60);
    assert!(!tipped(&h));
    // A row with one: the slider between them.
    h.run(&format!("add-node ranged {component}"));
    h.click(f.center());
    h.write("ranged");
    h.settle();
    let at = name(&h, knob.name);
    let value = |h: &Hand| h.graph().nodes.iter().find(|n| n.id == "ranged").unwrap().knobs.iter().find(|k| k.0 == knob.name).map(|k| k.1);
    let slider = pos2(at.min.x - 30.0, at.center().y);
    h.at(slider);
    h.frames(60);
    assert!(h.texts.iter().any(|t| t.0 == tip), "{:?}", h.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    h.drag(slider, pos2(at.min.x + 40.0, at.center().y), PointerButton::Primary);
    h.settle();
    assert_eq!(value(&h), Some(high));
    let past = high * 10.0 + 1.0;
    h.click(pos2(at.min.x - 100.0, at.center().y));
    h.write(&past.to_string());
    h.key(Key::Enter);
    h.settle();
    assert_eq!(value(&h), Some(past));
}
