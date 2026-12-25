//! What the editor's test binaries share: a window's user (`Hand`), who drives the app by a
//! pointer and keys without a window, and the shapes and texts seen.
#![allow(dead_code)]
use std::{fs, path::PathBuf, time::Instant};

use egui::{Color32, Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect, Vec2, pos2, vec2};
use mr_editor::{
    App,
    command::{Asked, Camera, Command},
    doc::Item,
    script::{self, Script},
    said::Said,
    session::{Drive, Launch, Session, State},
};
use std::time::Duration;

use mr_core::{BuiltStructure, Invalid};
use mr_editor::layout::{self, MARGIN};
use mr_seeded as seeded;
use mr_editor::{
    boundary::{Around, Outside},
    describe::Described,
    doc::Layout,
    scene::{Form, Scene, Shown},
};

pub const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
pub const LEFT: PointerButton = PointerButton::Primary;
pub const RIGHT: PointerButton = PointerButton::Secondary;
pub const MIDDLE: PointerButton = PointerButton::Middle;
pub const CTRL: Modifiers = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };


/// A shape of a frame's draw list, whatever its kind: the colour it is filled with, the colour
/// and width of its stroke, and, of a text, its words and the colours its sections are given.
#[derive(Clone, Debug)]
pub struct Painted {
    pub bounds: Rect,
    pub fill: Option<Color32>,
    pub stroke: Option<(Color32, f32)>,
    pub text: Option<(String, Vec<Color32>)>,
}

impl Painted {
    /// Every shape of `shapes`, a list's own shapes flattened.
    pub fn gather(s: &egui::Shape, to: &mut Vec<Painted>) {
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
    pub fn lacks(shapes: &[Painted], look: &mr_editor::explain::Look, zoom: f32, on: Rect) -> Vec<String> {
        let shapes: Vec<&Painted> = shapes.iter().filter(|p| p.bounds.intersects(on)).collect();
        let clear = Color32::TRANSPARENT;
        let mut lacking = vec![];
        let wide = |s: &(Color32, f32)| (s.1 - look.width * zoom).abs() < 0.02 * zoom.max(1.0);
        if look.line != clear && !shapes.iter().any(|p| p.stroke.is_some_and(|s| s.0 == look.line && (look.width == 0.0 || wide(&s)))) {
            lacking.push(format!("a stroke {:?} of width {}", look.line, look.width * zoom));
        }
        if look.dots > 0.0 {
            let across = 2.0 * look.dots * look.width * zoom;
            let dotted = |p: &&Painted| p.fill.is_some() && p.stroke.is_none() && (p.bounds.width() - across).abs() < 0.02 * zoom.max(1.0);
            if !shapes.iter().any(dotted) {
                lacking.push(format!("dots filled, {across} across"));
            }
        } else if look.line == clear && look.width > 0.0 && !shapes.iter().any(|p| p.stroke.is_some_and(|s| wide(&s))) {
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
pub struct Hand {
    pub app: App,
    pub ctx: egui::Context,
    pub time: f64,
    pub start: Instant,
    pub mods: Modifiers,
    pub texts: Vec<(String, Rect)>,
    /// The texts seen with the rectangle each is clipped to.
    pub clipped: Vec<(String, Rect, Rect)>,
    /// Every shape of the last frame's draw list.
    pub shapes: Vec<Painted>,
    pub size: Vec2,
    pub cursor: egui::CursorIcon,
    /// The program's file (shared, or the test's own: written anew at its start).
    pub file: PathBuf,
}

impl Hand {
    /// With the source of a shipped program open (shared: [`source`]), after `script`'s
    /// commands.
    pub fn new(graph: &str, script: &str) -> Hand {
        Hand::of(source(graph).into(), graph, script)
    }

    /// The same with a file of the test's own ([`own_source`]): one it saves.
    pub fn own(graph: &str, script: &str) -> Hand {
        Hand::of(own_source(graph).into(), graph, script)
    }

    /// [`Hand::new`], the source changed first (shared too: [`shared`]).
    pub fn changed(graph: &str, change: impl Fn(String) -> String, script: &str) -> Hand {
        let file = shared(&format!("{graph}-changed-"), &change(program_text(graph).into()));
        Hand::of(file.into(), graph, script)
    }

    fn of(file: PathBuf, graph: &str, script: &str) -> Hand {
        // One every shipped program gives all it uses of: its view says nothing beyond its own.
        let fed = !world_lines(&mr_testing::structure(graph)).is_empty();
        let worlds = if fed { "world forest\n" } else { "" };
        let steps = script::parse(&format!("{worlds}{script}")).unwrap();
        let app = App::new(&[file.to_string_lossy().into_owned()], Some(Script::new(steps)), Launch::TestThread);
        let mut h = Hand { app, ctx: egui::Context::default(), time: 0.0, start: Instant::now(), mods: Modifiers::NONE, texts: vec![], clipped: vec![], shapes: vec![], size: vec2(1200.0, 800.0), cursor: egui::CursorIcon::Default, file };
        h.frames(4);
        h
    }

    pub fn frame(&mut self, events: Vec<Event>) {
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
    pub fn frames(&mut self, n: usize) {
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
    pub fn at_rest(&self) -> bool {
        let states = self.app.editor.graphs.iter().map(|o| o.session.state());
        self.app.editor.compiled() && !states.into_iter().any(|s| matches!(s, State::Building | State::Compiling { .. }))
    }

    /// Until every program is made and nothing is built.
    pub fn settle(&mut self) {
        self.frames(3);
        self.frames(8);
    }

    /// Where a text is painted first.
    pub fn seen(&self, text: &str) -> Option<Rect> {
        self.texts.iter().find(|t| t.0 == text).map(|t| t.1)
    }

    pub fn find(&self, text: &str) -> Rect {
        self.seen(text).unwrap_or_else(|| panic!("no `{text}` in {:?}", self.texts.iter().map(|t| &t.0).collect::<Vec<_>>()))
    }

    /// Where a text is painted last: in what is above the rest.
    pub fn top(&self, text: &str) -> Pos2 {
        self.texts.iter().rfind(|t| t.0 == text).unwrap_or_else(|| panic!("no `{text}` in {:?}", self.texts.iter().map(|t| &t.0).collect::<Vec<_>>())).1.center()
    }

    /// The port `name` of `node`, its dot: left of its name.
    pub fn input(&self, node: &str, name: &str) -> Pos2 {
        let r = self.near(node, name);
        pos2(r.min.x - 8.0, r.center().y)
    }

    /// An output's dot: right of its name.
    pub fn output(&self, node: &str, name: &str) -> Pos2 {
        let r = self.near(node, name);
        pos2(r.max.x + 8.0, r.center().y)
    }

    /// The text `name` below the title `node` nearest to it.
    pub fn near(&self, node: &str, name: &str) -> Rect {
        let n = self.find(node);
        let below = self.texts.iter().filter(|t| t.0 == name && t.1.min.y > n.max.y && (t.1.min.x - n.min.x).abs() < 160.0);
        below.map(|t| t.1).min_by(|a, b| a.center().distance(n.center()).total_cmp(&b.center().distance(n.center()))).unwrap_or_else(|| panic!("no {name} under {node}"))
    }

    /// The box of the node titled `node` (the smallest stroked shape around its title), with
    /// what is drawn on its edges: chips over its top, rings on its ports, a halo.
    pub fn node_box(&self, node: &str) -> Rect {
        let title = self.find(node);
        let around = self.shapes.iter().filter(|p| p.stroke.is_some() && p.text.is_none() && p.bounds.contains_rect(title));
        around.map(|p| p.bounds).min_by(|a, b| a.area().total_cmp(&b.area())).unwrap_or_else(|| panic!("no box around {node}")).expand(14.0)
    }

    /// The input port `name` of `node`: its dot and its name.
    pub fn port_box(&self, node: &str, name: &str) -> Rect {
        Rect::from_two_pos(self.input(node, name), self.near(node, name).max).expand(10.0)
    }

    /// The wire from the output `from` (node, port) to the input `to`, dot to dot.
    pub fn wire_box(&self, from: (&str, &str), to: (&str, &str)) -> Rect {
        Rect::from_two_pos(self.output(from.0, from.1), self.input(to.0, to.1)).expand(8.0)
    }

    /// The row of the knob `name` of `node`: across the node's box, from the top of its name to
    /// a line under it, where what is said of its value is written.
    pub fn row_box(&self, node: &str, name: &str) -> Rect {
        let (named, b) = (self.near(node, name), self.node_box(node));
        Rect::from_min_max(pos2(b.min.x, named.min.y), pos2(b.max.x, named.max.y + named.height()))
    }

    /// The whole frame: a mark of the window, not of one thing drawn.
    pub fn window(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, self.size)
    }

    pub fn button(&mut self, pos: Pos2, button: PointerButton, pressed: bool) {
        let modifiers = self.mods;
        self.frame(vec![Event::PointerButton { pos, button, pressed, modifiers }]);
    }

    pub fn at(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
    }

    pub fn click_by(&mut self, p: Pos2, by: PointerButton) {
        // Not a double click of the last.
        self.time += 1.0;
        self.at(p);
        self.button(p, by, true);
        self.button(p, by, false);
        self.frames(5);
    }

    pub fn click(&mut self, p: Pos2) {
        self.click_by(p, LEFT);
    }

    /// Clicks the text painted last.
    pub fn press(&mut self, text: &str) {
        let p = self.top(text);
        self.click(p);
    }

    pub fn menu(&mut self, p: Pos2) {
        self.click_by(p, RIGHT);
    }

    pub fn double(&mut self, p: Pos2) {
        self.time += 1.0;
        self.at(p);
        for pressed in [true, false, true, false] {
            self.button(p, LEFT, pressed);
        }
        self.frames(5);
    }

    pub fn drag(&mut self, from: Pos2, to: Pos2, by: PointerButton) {
        self.time += 1.0;
        self.at(from);
        self.button(from, by, true);
        (1..=6).for_each(|k| self.at(from.lerp(to, k as f32 / 6.0)));
        self.frames(1);
        self.button(to, by, false);
        self.frames(5);
    }

    pub fn wheel(&mut self, p: Pos2, by: f32) {
        self.at(p);
        let modifiers = self.mods;
        self.frame(vec![Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(0.0, by), phase: egui::TouchPhase::Move, modifiers }]);
        self.frames(40);
    }

    /// Pressed, held for `frames` frames and let go.
    pub fn hold(&mut self, key: Key, frames: usize) {
        let modifiers = self.mods;
        self.frame(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
        self.frames(frames);
        self.frame(vec![Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers }]);
        self.frames(3);
    }

    pub fn key(&mut self, key: Key) {
        self.hold(key, 0);
    }

    pub fn ctrl(&mut self, key: Key) {
        self.mods = CTRL;
        self.key(key);
        self.mods = Modifiers::NONE;
        self.frames(1);
    }

    pub fn write(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.into())]);
        self.frames(2);
    }

    pub fn run(&mut self, line: &str) {
        self.app.editor.push(Command::parse(line).unwrap());
        self.frames(6);
    }

    pub fn text(&self) -> String {
        self.app.editor.shown().unwrap().doc.text()
    }

    pub fn graph(&self) -> mr_core::BuiltStructure {
        self.app.editor.shown().unwrap().doc.graph().clone()
    }

    /// The component of `node`.
    pub fn component(&self, node: &str) -> String {
        self.graph().nodes.iter().find(|n| n.id == node).unwrap().component.clone()
    }

    /// The first edge from `from`.
    pub fn edge_from(&self, from: &str) -> mr_core::structure::EdgeSpec {
        self.graph().edges.iter().find(|e| e.from.node == from).unwrap().clone()
    }

    pub fn camera(&self) -> Camera {
        self.app.editor.shown().unwrap().camera.clone()
    }

    pub fn zoom(&self) -> f32 {
        match self.camera() {
            Camera::At { zoom, .. } | Camera::On { zoom, .. } => zoom,
            Camera::Fit => panic!("fitted"),
        }
    }

    pub fn selected(&self) -> Vec<Item> {
        self.app.editor.shown().unwrap().selected.clone()
    }

    pub fn asked(&self) -> Option<&Asked> {
        self.app.editor.asked.as_ref().map(|a| &a.1.asked)
    }
}

/// The source of the shipped program `name` in a file every test shares (written where it
/// differs): a document edited on the canvas as it is, no copy made first; its host is built once for all. A test that saves takes a file of its own ([`own_source`]).
pub fn source(name: &str) -> String {
    shared(&format!("{name}-"), program_text(name))
}

/// A directory of the test's own (by its thread's name) in this process: the same test run beside
/// it by another process writes over no file saved here before it is built.
fn own_dir() -> PathBuf {
    let test: String = std::thread::current().name().unwrap_or("test").chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("own").join(format!("{test}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// The source of the shipped program `name` in a file of the test's own ([`own_dir`]).
pub fn own_source(name: &str) -> String {
    let file = own_dir().join(format!("{name}.rs"));
    fs::write(&file, program_text(name)).unwrap();
    file.to_string_lossy().into_owned()
}

/// The text of the shipped program `name`'s source.
pub fn program_text(name: &str) -> &'static str {
    mr_parts::program(name).unwrap_or_else(|| panic!("no program {name}")).text
}

/// [`source_of`], in a file of the test's own ([`own_dir`]): one it may save into.
pub fn own_source_of(g: &BuiltStructure) -> String {
    let file = own_dir().join("made.rs");
    fs::write(&file, made_text(g)).unwrap();
    file.to_string_lossy().into_owned()
}

/// A program's source building `g`, written by the canvas's own edits into a new program's
/// (no host built for it), in a file every test shares.
pub fn source_of(g: &BuiltStructure) -> String {
    shared("made-", &made_text(g))
}

/// The text of a program building `g`, made by the canvas's edits ([`source_of`]).
pub fn made_text(g: &BuiltStructure) -> String {
    made(g).text()
}

/// A new program's source (no host built for it) into which the canvas's own edits put `g`, in
/// a file of its own.
pub fn made(g: &BuiltStructure) -> mr_editor::doc::Document {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("making");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{}-{}.rs", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    fs::write(&file, mr_editor::doc::NEW).unwrap();
    let mut doc = mr_editor::doc::Document::unbuilt(&file).unwrap();
    doc.edit(&mr_editor::doc::Edit::Insert(Box::new(g.clone()))).unwrap_or_else(|e| panic!("{e}\n{g}"));
    doc
}

/// Writes `text` to the pipe `path` at every read (a program's file is read again as its host
/// is built), from a thread of its own: each time a while after the last, its reader having
/// read it to its end (written again at once, the pipe still open, a reader would read it twice).
#[cfg(unix)]
pub fn serve(path: &std::path::Path, text: impl AsRef<[u8]>) {
    let (path, text) = (path.to_path_buf(), text.as_ref().to_vec());
    // A reader that leaves before the end fails that write alone.
    std::thread::spawn(move || loop {
        let _ = fs::write(&path, &text);
        std::thread::sleep(std::time::Duration::from_millis(200));
    });
}

/// `text` in a file every test shares, named by what it holds (written where it differs).
pub fn shared(stem: &str, text: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("sources");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{stem}{:016x}.rs", h.finish()));
    if fs::read_to_string(&file).ok().as_deref() != Some(text) {
        // Written beside, then moved: a reader never sees half of it; the name is this call's own,
        // as tests of one process write the same text at once.
        static PARTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = PARTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let part = dir.join(format!("{}.{}.{n}.part", file.file_name().unwrap().to_string_lossy(), std::process::id()));
        fs::write(&part, text).unwrap();
        fs::rename(&part, &file).unwrap();
    }
    file.to_string_lossy().into_owned()
}

/// The shipped renderers, by name.
pub fn shipped() -> Vec<PathBuf> {
    let all: Vec<PathBuf> = mr_parts::programs().iter().map(|p| p.name.into()).collect();
    assert!(!all.is_empty());
    all
}


/// /// The size text takes, as a measure needs no fonts for.
pub fn measure(text: &str, size: f32, width: f32) -> [f32; 2] {
    let wide = text.chars().count() as f32 * size * 0.55;
    [wide.min(width), (wide / width).ceil().max(1.0) * size * 1.25]
}


pub fn scene(g: &BuiltStructure, layout: &Layout, library: &Described, reasons: &[Invalid]) -> Scene {
    Scene::of(&Shown { graph: g, layout, library, reasons, failure: None, status: None, building: &[], form: Form::Full, outside: Outside::of(&chosen(g)) }, &mut measure)
}


/// What the program around `g` says: the tests' world feeds its inputs.
pub fn chosen(g: &BuiltStructure) -> Around {
    Around { world: mr_testing::worlds_chosen(g).first().map(|c| c.1.clone()), ..Around::default() }
}


/// A wire from a box's right edge to a box's left edge, `a` and `b` of the way down.
pub fn wire(boxes: &[layout::Rect], from: usize, a: f32, to: usize, b: f32) -> [[f32; 2]; 2] {
    let (f, t) = (boxes[from], boxes[to]);
    [[f[1][0], f[0][1] + (f[1][1] - f[0][1]) * a], [t[0][0], t[0][1] + (t[1][1] - t[0][1]) * b]]
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> layout::Rect {
    [[x, y], [x + w, y + h]]
}

/// Boxes strewn anywhere, apart by at least two margins, and wires between them any way round.
pub fn strewn(seed: u64, count: usize, wires: usize) -> (Vec<layout::Rect>, Vec<[[f32; 2]; 2]>) {
    scattered(seed, count, wires, true)
}

/// The same, the boxes apart or anywhere (over each other too).
pub fn scattered(seed: u64, count: usize, wires: usize, keep_apart: bool) -> (Vec<layout::Rect>, Vec<[[f32; 2]; 2]>) {
    let mut s = seed;
    seeded::next(&mut s);
    let mut next = |n: f32| seeded::next(&mut s) as f32 / (1u64 << 31) as f32 * n;
    let mut boxes: Vec<layout::Rect> = vec![];
    while boxes.len() < count {
        // More than 40 take more room, as much per box.
        let room = (count as f32 / 40.0).max(1.0).sqrt();
        let r = rect(next(900.0 * room), next(700.0 * room), 60.0 + next(140.0), 30.0 + next(120.0));
        let apart = |o: &layout::Rect| (0..2).any(|i| r[1][i] + 2.0 * MARGIN + 1.0 < o[0][i] || o[1][i] + 2.0 * MARGIN + 1.0 < r[0][i]);
        if !keep_apart || boxes.iter().all(apart) {
            boxes.push(r);
        }
    }
    let ends = (0..wires).map(|_| {
        let (f, t) = (next(count as f32) as usize, next(count as f32) as usize);
        wire(&boxes, f, 0.1 + next(0.8), t, 0.1 + next(0.8))
    });
    (boxes.clone(), ends.collect())
}

/// The editor's lines choosing the tests' world for the inputs of program `g`.
pub fn world_lines(g: &mr_core::BuiltStructure) -> Vec<String> {
    mr_testing::worlds_chosen(g).iter().take(1).map(|(_, w)| format!("world {w}")).collect()
}

/// The editor's lines for the shipped program `name`: the tests' world chosen for its inputs, what
/// that world uses and the program lacks said not to be asked for first.
pub fn shipped_lines(name: &str) -> Vec<String> {
    let g = mr_testing::structure(name);
    let uses = mr_testing::world_uses();
    let off = g.inputs.iter().flat_map(|i| i.fields.iter().map(move |f| (&i.name, f)));
    let off = off.filter(|(_, f)| f.1 == 0.0 && uses.contains(f.0.as_str())).map(|(i, f)| format!("input-field {i} {} 0", f.0));
    off.chain(world_lines(&g)).collect()
}

/// Makes the commands; none is refused.
pub fn make(e: &mut mr_editor::editor::Editor, lines: &[&str]) {
    for l in lines {
        e.push(Command::parse(l).unwrap());
        assert_eq!(e.settle(), Vec::<String>::new(), "{l}");
    }
}

/// The texts of the frame `app` paints in a window of `size`, each with where it is painted.
pub fn painted_at(size: Vec2, app: &mut App, ctx: &egui::Context, time: f64, events: Vec<Event>) -> Vec<(String, Rect)> {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        time: Some(time),
        events,
        focused: true,
        ..Default::default()
    };
    app.logic(ctx);
    // What a frame asked of a file is there by the next.
    if app.editor.files.busy() {
        app.editor.settle();
    }
    let out = ctx.run_ui(input, |ui| app.draw(ui));
    let mut texts = vec![];
    fn gather(s: &egui::Shape, to: &mut Vec<(String, Rect)>) {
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

/// Ticks `s` until `done`; what it said meanwhile. A test waiting over 400 s fails saying what it
/// waited for, the session's state and what was said.
pub fn until(s: &mut Session, drive: &Drive, what: &str, done: impl Fn(&Session) -> bool) -> Vec<Said> {
    let t = Instant::now();
    let mut said = vec![];
    // Ticked before the first asking: `drive` reaches the session first (a session not yet told
    // it is paused rests between two frames, and the next comes after `done` said yes).
    s.tick(drive, &mut said);
    while !done(s) {
        assert!(t.elapsed() < Duration::from_secs(400), "{what}: {}: {said:?}", s.state());
        std::thread::sleep(Duration::from_millis(1));
        s.tick(drive, &mut said);
    }
    said
}

/// Goes on, the frames of every open program shown in a tile of `size`, until `done`; a test
/// waiting over ten minutes fails saying what it waited for, the shown session's state and the
/// log.
pub fn until_shown(e: &mut mr_editor::editor::Editor, size: [u32; 2], what: &str, done: impl Fn(&mr_editor::editor::Editor) -> bool) {
    let t = Instant::now();
    loop {
        e.graphs.iter_mut().for_each(|o| o.session.shown_at(size));
        e.frame();
        if done(e) {
            return;
        }
        let log: Vec<&str> = e.log.iter().map(|l| l.text.as_str()).collect();
        let state = e.shown().map_or("nothing shown".to_string(), |o| o.session.state().to_string());
        assert!(t.elapsed() < Duration::from_secs(600), "{what}: {state}: {log:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
}
