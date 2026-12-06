//! The shown graph's canvas: its nodes and wires, where they can be read, what is wrong with
//! them, selected and moved.
use egui::{Align2, Color32, CornerRadius, FontId, Galley, Id, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2, epaint::CubicBezierShape};
use mr_core::{EdgeHow, graph::End};

use super::{RED, colour, dot, hint, keys::{self, At}, knobs, library, lines};
use crate::{
    explain::{Key, Look, look},
    boundary,
    choose::Choice,
    command::{Ask, Asked, Camera, Command, Of, Which},
    describe,
    doc::{EdgeId, Edit, Item, OUTCOME, Timing},
    editor::Editor,
    explain::Pointed,
    gesture::{self, Drag, Held, Loose, Target},
    layout,
    routing::Router,
    scene::{self, BODY, BUILDING, CHIP, ROUNDS, UNCHANGED, Chip, Form, HEAD, KNOB, Lack, Line, Node, PAD, ROW, Scene, Shown, TITLE},
    session::State,
};

/// The zooms of a fitted graph: headers and port names are read whole. One larger than its room
/// at the least is shown from its inputs on.
const FITTED: std::ops::RangeInclusive<f32> = 0.75..=1.25;
/// Around a fitted graph.
const MARGIN: f32 = 18.0;
const ZOOMS: std::ops::RangeInclusive<f32> = 0.05..=5.0;

const BACK: Color32 = Color32::from_gray(22);
const BOX: Color32 = Color32::from_gray(36);
const HEADER: Color32 = Color32::from_gray(50);
const EDGE: Color32 = Color32::from_gray(84);
const TEXT: Color32 = Color32::from_gray(225);
const WEAK: Color32 = Color32::from_gray(160);
const NONE: Color32 = Color32::from_gray(150);

pub fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// A type's colour (`None`: not known).
pub fn type_colour(ty: Option<&str>) -> Color32 {
    ty.map_or(look(Key::Typed).line, |t| rgb(describe::colour(t)))
}

/// A kernel's colour, not a type's of the same name.
/// The heat map's one ramp, from a share of 0 (a cool violet) through red to 1 (amber): its
/// steps differ in lightness as well as hue, read on the canvas's dark ground.
fn heat_colour(share: f32) -> Color32 {
    let (cool, mid, hot) = (Color32::from_rgb(84, 64, 170), Color32::from_rgb(214, 64, 84), Color32::from_rgb(252, 186, 56));
    let t = share.clamp(0.0, 1.0);
    if t < 0.5 { cool.lerp_to_gamma(mid, 2.0 * t) } else { mid.lerp_to_gamma(hot, 2.0 * t - 1.0) }
}

fn kernel_colour(name: &str) -> Color32 {
    rgb(describe::colour(&format!("kernel {name}")))
}

/// What the canvas keeps of its own.
#[derive(Default)]
pub struct Canvas {
    /// What was selected when it was drawn.
    selected: Vec<Item>,
    /// A selecting rectangle's start.
    from: Option<Pos2>,
    /// The node being renamed, and what is typed.
    renaming: Option<(Item, String)>,
    /// A kernel's name being typed; a new one's.
    kernel: (String, String),
    new_kernel: String,
    /// The wire the pointer drags.
    held: Option<Held>,
    /// The ports drawn, with where.
    ports: Vec<PortAt>,
    /// Where it was drawn last.
    last: Option<Frame>,
    /// The wires' ways, kept between frames.
    router: Router,
    /// The scene drawn last, made again only when what it is made of changed.
    kept: scene::Kept,
    /// Where the open picker or menu is.
    asked: Option<Pos2>,
    /// Zoomed to another form, which lays the nodes out otherwise: the node nearest to the
    /// pointer, how far the pointer is from its middle, and where the pointer is.
    anchor: Option<(Item, Vec2, Pos2)>,
    /// The times per node of the last frames, while the run measures them.
    heat: scene::Heat,
    /// What the pointer is over, for the hint line.
    pub hovered: Option<hint::Under>,
}

/// A port drawn: what a wire dropped on it is dropped on.
struct PortAt {
    target: Target,
    at: Pos2,
    /// Where it is dropped on.
    rect: Rect,
}

/// What a wire dragged does to the ports.
#[derive(Clone, Copy, PartialEq)]
enum Lit {
    /// None is dragged.
    No,
    Fits,
    Not,
}

/// Where the canvas is drawn.
#[derive(Clone, Copy)]
struct Frame {
    rect: Rect,
    at: Pos2,
    zoom: f32,
}

impl Frame {
    fn screen(&self, [x, y]: [f32; 2]) -> Pos2 {
        self.rect.center() + (Pos2::new(x, y) - self.at) * self.zoom
    }

    fn world(&self, p: Pos2) -> Pos2 {
        self.at + (p - self.rect.center()) / self.zoom
    }

    fn rect(&self, at: [f32; 2], size: [f32; 2]) -> Rect {
        Rect::from_min_size(self.screen(at), Vec2::from(size) * self.zoom)
    }

    /// A font that is drawn `size` large at zoom 1.
    fn font(&self, size: f32) -> FontId {
        FontId::proportional(((size * self.zoom * 4.0).round() / 4.0).max(1.0))
    }
}

/// What was pointed at or done, to be made once everything is drawn.
#[derive(Default)]
struct Done(Vec<Command>);

impl Done {
    fn edit(&mut self, e: Edit) {
        self.0.push(Command::Edit(Which::Shown, e));
    }
}

/// A wire's points on the screen, its corners rounded.
fn path(line: &Line, frame: &Frame) -> Vec<Pos2> {
    layout::rounded(&line.way, layout::RADIUS).into_iter().map(|p| frame.screen(p)).collect()
}

/// The point `t` (0 to 1) of the way along `path`.
fn along(path: &[Pos2], t: f32) -> Pos2 {
    let total: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = total * t;
    for w in path.windows(2) {
        let d = w[0].distance(w[1]);
        if left <= d && d > 0.0 {
            return w[0].lerp(w[1], left / d);
        }
        left -= d;
    }
    path.last().copied().unwrap_or_default()
}

fn distance(path: &[Pos2], p: Pos2) -> f32 {
    let to = |w: &[Pos2]| {
        let d = w[1] - w[0];
        let t = if d.length_sq() > 0.0 { ((p - w[0]).dot(d) / d.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
        p.distance(w[0] + d * t)
    };
    path.windows(2).map(to).fold(f32::INFINITY, f32::min)
}

/// How an edge came out, in a word; none where its style says it.
fn outcome(how: &EdgeHow) -> Option<&'static str> {
    match how {
        EdgeHow::Fused => Some(OUTCOME.fused),
        EdgeHow::Stored(_) => Some(OUTCOME.stored),
        EdgeHow::CompiledIn => Some(OUTCOME.compiled_in),
        EdgeHow::Called => Some(OUTCOME.called),
        EdgeHow::Iterated | EdgeHow::Late | EdgeHow::Asynchronous { .. } => None,
    }
}

/// The words of a wire's badges.
fn badges(line: &Line) -> Vec<String> {
    let timing = match line.timing {
        Timing::InFrame => None,
        Timing::Late => Some(Timing::Late.word()),
        Timing::Async => Some(Timing::Async.word()),
        Timing::Iterated => Some(scene::ITERATED),
    };
    // Once per way it was made, each outcome once.
    let mut how: Vec<_> = line.how.iter().filter_map(|h| outcome(&h.how)).collect();
    how.sort_unstable();
    how.dedup();
    timing.into_iter().chain(how).map(str::to_string).chain(line.marks.iter().cloned()).collect()
}

/// A port in words, for the hint line.
fn port_words(input: bool, name: &str, ty: Option<&str>) -> String {
    format!("{} port {name} ({})", if input { "input" } else { "output" }, ty.unwrap_or("type not known"))
}

/// What hovering a port says.
fn port_tip(ui: &mut Ui, p: &describe::PortAbout) {
    ui.horizontal(|ui| {
        ui.strong(&p.name);
        let ty = p.ty.as_deref();
        ui.label(RichText::new(ty.unwrap_or("type not known")).color(type_colour(ty)));
    });
    p.notes.iter().for_each(|n| {
        ui.weak(n);
    });
}

fn wire_tip(ui: &mut Ui, line: &Line) {
    if let Item::Edge(id) = &line.item {
        ui.strong(id.to_string());
    }
    let ty = line.ty.as_deref();
    ui.label(RichText::new(ty.unwrap_or("type not known")).color(type_colour(ty)));
    for how in &line.how {
        // Made once per way: each by its own ends.
        if line.how.len() > 1 {
            ui.strong(&how.edge);
        }
        // What the program says of it, without its ends again.
        let said = how.to_string();
        let said = said.strip_prefix(&how.edge).map_or(said.as_str(), |s| s.trim_start_matches(": "));
        said.split("; ").for_each(|s| {
            ui.label(s);
        });
    }
    line.reasons.iter().for_each(|r| {
        ui.label(RichText::new(r).color(look(Key::Wrong).words));
    });
}

/// What of the editor the canvas draws.
struct Drawn<'a> {
    selected: &'a [Item],
    camera: &'a Camera,
    drag: Option<&'a Drag>,
    /// Whether the wire dragged fits; `None`: none is.
    fits: &'a dyn Fn(&Target) -> Option<Result<(), String>>,
    /// What the open menu or picker is of, where that is where it is drawn.
    menu: Option<&'a Of>,
    /// Per node, what the last frame ran of it ([`scene::ran`]).
    ran: &'a [(String, usize)],
    /// Per node, what it cost of the last frames, when they are measured ([`scene::Heat`]).
    costs: &'a [(String, scene::Cost)],
}

impl Canvas {
    /// Where the open picker or menu is, if at something drawn here.
    pub fn asked(&self, editor: &Editor) -> Option<Pos2> {
        let at = editor.asked.as_ref()?.1.at;
        match (at, self.last) {
            (Some(at), Some(frame)) => Some(frame.screen(at)),
            _ => self.asked,
        }
    }

    /// A node's id is to be typed where it is drawn.
    pub fn rename_item(&mut self, item: Item) {
        let (Item::Node(n) | Item::Input(n) | Item::Output(n)) = &item else { return };
        self.renaming = Some((item.clone(), n.clone()));
    }

    pub fn draw(&mut self, editor: &mut Editor, ui: &mut Ui) {
        let Some(open) = editor.shown() else {
            ui.centered_and_justified(|ui| ui.label("No graph is open: 📂 Open"));
            return;
        };
        let (graph, session) = (open.doc.graph(), &open.session);
        let form = match &open.camera {
            Camera::Fit => Form::Full,
            Camera::At { zoom, .. } | Camera::On { zoom, .. } => Form::at(*zoom),
        };
        let shown = Shown {
            graph,
            layout: &open.doc.layout,
            library: &editor.library,
            reasons: session.reasons(),
            failure: session.failure(),
            // Of a graph that does not compile none came out: what runs is another.
            status: session.status().filter(|_| session.reasons().is_empty()),
            building: session.building(),
            form,
            outside: editor.outside(open),
        };
        let painter = ui.painter().clone();
        let mut measure = |text: &str, size: f32, width: f32| painter.layout(text.into(), FontId::proportional(size), TEXT, width).size().into();
        let router = &mut self.router;
        let ppp = ui.ctx().pixels_per_point().to_bits();
        let scene = self.kept.scene(&shown, ppp, || {
            let scene = Scene::routed(&shown, &mut measure, router);
            (scene, !router.pending())
        });
        if self.router.pending() {
            ui.ctx().request_repaint();
        }
        let (state, selected, camera, id) = (session.state(), open.selected.clone(), open.camera.clone(), open.id);
        let drag = editor.drag.clone();
        let menu = match &editor.asked {
            Some((_, Ask { asked: Asked::Menu(of), at: None, .. })) => Some(of.clone()),
            Some((_, Ask { asked: Asked::Pick(choice), at: None, .. })) => match choice {
                Choice::Component { id } | Choice::Kernel { id } | Choice::Api { id } | Choice::Devices { id } => Some(Of::Item(Item::Node(id.clone()))),
                Choice::World { input: name } | Choice::InputType { name } => Some(Of::Item(Item::Input(name.clone()))),
                Choice::Goes { output: name } | Choice::OutputFrom { name } => Some(Of::Item(Item::Output(name.clone()))),
                _ => None,
            },
            _ => None,
        };
        let ran = shown.status.map_or(vec![], |s| scene::ran(graph, s));
        let timed = shown.outside.around.options.time_functions;
        self.heat.feed(shown.status.filter(|_| timed));
        let costs = self.heat.costs();
        let fits = |t: &Target| drag.as_ref().map(|d| gesture::fits(&editor.library, graph, &d.held, t));
        let mut done = Done::default();
        self.state(ui, (&state, timed), editor.paused, &scene, &mut done);
        self.kernels(ui, &scene, &mut done);
        let rect = ui.available_rect_before_wrap();
        ui.allocate_rect(rect, Sense::hover());
        self.asked = None;
        ui.push_id(("canvas", id), |ui| self.graph(ui, rect, &scene, &Drawn { selected: &selected, camera: &camera, drag: drag.as_ref(), fits: &fits, menu: menu.as_ref(), ran: &ran, costs: &costs }, &mut done));
        self.wire(ui, &editor.library, graph, &scene, drag.as_ref(), &mut done);
        if graph.nodes.is_empty() && graph.inputs.is_empty() && graph.outputs.is_empty() {
            hint::begin(ui, rect);
        }
        super::explain::point(ui, self.hovered.as_ref().and_then(|h| h.of.clone()));
        if editor.hints {
            hint::draw(ui, rect, keys::On::Canvas, self.hovered.as_ref());
        }
        done.0.into_iter().for_each(|c| editor.push(c));
    }

    /// The graph's state, and what belongs to nothing drawn. The state is one row whatever it
    /// says (cut, whole on hover): the canvas under it stays where it is when the state changes.
    fn state(&mut self, ui: &mut Ui, (state, timed): (&State, bool), paused: bool, scene: &Scene, done: &mut Done) {
        ui.add_space(3.0);
        let row = ui.spacing().interact_size.y;
        ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), row), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.set_height(row);
            ui.add_space(4.0);
            if ui.small_button("tidy").on_hover_text("every node to where the layout puts it").clicked() {
                done.0.extend([Command::Tidy, Command::Look(Camera::Fit)]);
            }
            let about = format!("each box tinted by its share of the frame's measured time, with its milliseconds, averaged over the last {} frames; while on, the run measures the time of each function (the option time functions)", scene::WINDOW);
            if ui.selectable_label(timed, "🔥 cost").on_hover_text(about).clicked() {
                done.0.push(boundary::timed(!timed));
            }
            if ui.small_button("fit").on_hover_text("the whole graph (double click on the background)").clicked() {
                done.0.push(Command::Look(Camera::Fit));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                dot(ui, state);
                if matches!(state, State::Failed(_)) && ui.small_button("↻ restart").clicked() {
                    done.0.push(Command::Restart(Which::Shown));
                }
                // Marked as the view's pictures are; the whole state on hover.
                match super::mark(state, paused) {
                    Some(m) => {
                        let label = RichText::new(m.label).color(Color32::BLACK).background_color(m.colour);
                        ui.add(egui::Label::new(label).truncate()).on_hover_text(state.to_string());
                    }
                    None => {
                        ui.add(egui::Label::new(RichText::new(state.to_string()).color(colour(state))).truncate());
                    }
                }
            });
        });
        for r in &scene.nowhere {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(22.0);
                ui.label(RichText::new(r).color(look(Key::Nowhere).words));
            });
        }
    }

    /// The kernels, each with its colour and its devices: the default one first.
    fn kernels(&mut self, ui: &mut Ui, scene: &Scene, done: &mut Done) {
        // A picker opened from the strip is under what opened it.
        let last = self.last;
        let under = |r: &egui::Response| last.map(|f| f.world(r.rect.left_bottom()).into());
        ui.horizontal_wrapped(|ui| {
            ui.add_space(4.0);
            let why = "A node of no kernel of its own is in the default kernel. It lives on the host's device, the one the system itself runs on: the graph does not say it and cannot change it.";
            let host = scene.host.as_deref().unwrap_or("none: no API of the library reaches the host");
            ui.label(RichText::new(format!("default kernel = {host}")).color(knobs::DIM)).on_hover_text(why);
            ui.add_space(8.0);
            for (name, on, reasons) in &scene.kernels {
                let (title, devices) = (format!("kernel {name}"), format!("= {}", on.join(",")));
                // A kernel goes to the next line whole.
                let wide = |t: &str| ui.painter().layout_no_wrap(t.into(), egui::TextStyle::Button.resolve(ui.style()), TEXT).size().x + 2.0 * ui.spacing().button_padding.x;
                if 10.0 + wide(&title) + wide(&devices) + 2.0 * ui.spacing().item_spacing.x > ui.available_size_before_wrap().x {
                    ui.end_row();
                }
                let (chip, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().rect_filled(chip, 2.0, kernel_colour(name));
                ui.menu_button(title, |ui| {
                    if self.kernel.0 != *name {
                        self.kernel = (name.clone(), name.clone());
                    }
                    ui.horizontal(|ui| {
                        ui.weak("name");
                        let field = ui.add(TextEdit::singleline(&mut self.kernel.1).desired_width(110.0));
                        let to = self.kernel.1.trim().to_string();
                        if field.lost_focus() && ui.input(|i| keys::TAKE.pressed(i)) && !to.is_empty() {
                            if to != *name {
                                done.edit(Edit::RenameKernel { name: name.clone(), to });
                            }
                            ui.close();
                        }
                    });
                    if ui.button("remove").on_hover_text("a node in it stays in it, and says so").clicked() {
                        done.edit(Edit::RemoveKernel { name: name.clone() });
                        ui.close();
                    }
                });
                let wrong = if reasons.is_empty() { knobs::BRIGHT } else { RED };
                let devices = ui.button(RichText::new(devices).color(wrong)).on_hover_text("the devices driving it");
                if devices.clicked() {
                    done.0.push(Command::Ask(Ask::pick(Choice::KernelDevices { name: name.clone() }, under(&devices))));
                }
                reasons.iter().for_each(|r| {
                    ui.label(RichText::new(r).color(RED));
                });
                ui.add_space(8.0);
            }
            let button = ui.menu_button("+ kernel", |ui| {
                let field = ui.add(TextEdit::singleline(&mut self.new_kernel).hint_text("name").desired_width(120.0));
                let enter = field.lost_focus() && ui.input(|i| keys::TAKE.pressed(i));
                let named = !self.new_kernel.trim().is_empty();
                (named && (ui.button("its device ⏵").clicked() || enter)).then(|| ui.close()).is_some()
            });
            if button.inner == Some(true) {
                let name = std::mem::take(&mut self.new_kernel).trim().to_string();
                done.0.push(Command::Ask(Ask::pick(Choice::NewKernel { name }, under(&button.response))));
            }
        });
        ui.add_space(2.0);
    }

    /// What is shown of the scene.
    fn frame(&mut self, rect: Rect, scene: &Scene, camera: &Camera, done: &mut Done) -> Frame {
        let [lo, hi] = scene.extent().unwrap_or([[0.0; 2]; 2]);
        let middle = Pos2::new((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
        let (at, zoom) = match camera {
            Camera::Fit => {
                let room = (rect.size() - Vec2::splat(2.0 * MARGIN)).max(Vec2::splat(10.0));
                let size = Vec2::new(hi[0] - lo[0], hi[1] - lo[1]).max(Vec2::splat(1.0));
                let zoom = (room / size).min_elem().clamp(*FITTED.start(), *FITTED.end());
                // From its inputs on, where it is larger than its room.
                let at = |i: usize, middle: f32| if size[i] * zoom <= room[i] { middle } else { lo[i] + room[i] / 2.0 / zoom };
                (Pos2::new(at(0, middle.x), at(1, middle.y)), zoom)
            }
            Camera::At { at, zoom } => {
                let kept = self.anchor.take().and_then(|(item, off, p)| Some((Pos2::from(scene.middle(&item)?) + off, p)));
                let at = kept.map_or(Pos2::from(*at), |(world, p)| world - (p - rect.center()) / *zoom);
                if kept.is_some() {
                    done.0.push(Command::Look(Camera::At { at: at.into(), zoom: *zoom }));
                }
                (at, *zoom)
            }
            Camera::On { item, zoom } => (item.as_ref().and_then(|i| scene.middle(i)).map_or(middle, Pos2::from), *zoom),
        };
        Frame { rect, at, zoom }
    }

    fn graph(&mut self, ui: &mut Ui, rect: Rect, scene: &Scene, drawn: &Drawn, done: &mut Done) {
        let selected = drawn.selected;
        let frame = self.frame(rect, scene, drawn.camera, done);
        self.last = Some(frame);
        self.selected = selected.to_vec();
        self.ports = port_places(scene, &frame);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(rect));
        let ui = &mut ui;
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        ui.painter().rect_filled(rect, 0.0, BACK);
        let back = ui.interact(rect, ui.id().with("background"), Sense::click_and_drag());
        let paths: Vec<Vec<Pos2>> = scene.lines.iter().map(|l| path(l, &frame)).collect();
        let boxes: Vec<Rect> = scene.nodes.iter().map(|n| frame.rect(n.at, n.size)).collect();

        // Nodes under the pointer come first: they are above the wires.
        let pointer = back.hover_pos().filter(|p| !boxes.iter().any(|b| b.contains(*p)));
        let near = pointer.and_then(|p| {
            let all = paths.iter().enumerate().map(|(i, path)| (distance(path, p), i));
            all.filter(|d| d.0 < 6.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|d| d.1)
        });
        self.hovered = back.contains_pointer().then(|| hint::Under::at(&[At::Background], "the background"));
        if let Some(line) = near.map(|i| &scene.lines[i]) {
            let ty = line.ty.as_deref().unwrap_or("type not known");
            let edge = match &line.item {
                Item::Edge(id) => format!(" {id}"),
                _ => String::new(),
            };
            self.hovered = Some(hint::Under::at(&[At::Wire], format!("a wire{edge} ({ty})")).of(Pointed::Item(line.item.clone())));
        }
        self.background(ui, &back, &frame, scene, near, &boxes, done);
        if let Some(c) = back.dnd_release_payload::<library::Dragged>()
            && let Some(p) = ui.input(|i| i.pointer.latest_pos())
        {
            done.0.push(Command::AddAt { component: c.0.clone(), at: frame.world(p).into() });
        }
        self.asked = drawn.menu.and_then(|of| match of {
            Of::Background(at) => Some(frame.screen(*at)),
            Of::Item(item) => {
                let wire = scene.lines.iter().position(|l| l.item == *item && matches!(item, Item::Edge(_)));
                let node = || scene.nodes.iter().position(|n| n.item == *item).map(|n| boxes[n].left_bottom());
                wire.map(|w| along(&paths[w], 0.5)).or_else(node)
            }
            Of::Port { end, output } => scene.place(end, *output).map(|p| frame.screen(p)),
        });
        // The edge whose end is dragged is drawn where it was, dim.
        let moved = drawn.drag.map(|d| match &d.held {
            Held::Edge { edge, .. } => Item::Edge(edge.clone()),
            Held::Shown { output } => Item::Output(output.clone()),
            Held::New(_) => Item::Node(String::new()),
        });

        for (i, line) in scene.lines.iter().enumerate() {
            let picked = selected.contains(&line.item);
            // Where a node is selected, its wires stand out.
            let of_picked = [line.ends.0, line.ends.1].iter().any(|n| selected.contains(&scene.nodes[*n].item));
            let dim = moved.as_ref() == Some(&line.item);
            wire(ui, line, &paths[i], &frame, picked, near == Some(i) || of_picked, dim);
        }
        self.badges(ui, scene, &paths, &boxes, &frame);
        for (node, r) in scene.nodes.iter().zip(&boxes) {
            self.node(ui, node, *r, &frame, drawn, scene, done);
        }
        if let Some(i) = near
            && !back.dragged()
        {
            back.on_hover_ui_at_pointer(|ui| wire_tip(ui, &scene.lines[i]));
        }
        if let Some(from) = self.from
            && let Some(to) = ui.input(|i| i.pointer.latest_pos())
        {
            let r = Rect::from_two_pos(from, to);
            let l = look(Key::Lasso);
            ui.painter().rect(r, 0.0, l.fill, Stroke::new(l.width, l.line), StrokeKind::Inside);
        }
    }

    /// Panning, zooming, selecting on the background.
    #[allow(clippy::too_many_arguments)]
    fn background(&mut self, ui: &mut Ui, back: &egui::Response, frame: &Frame, scene: &Scene, near: Option<usize>, boxes: &[Rect], done: &mut Done) {
        if ui.rect_contains_pointer(frame.rect) {
            let (wheel, pinch, at) = ui.input(|i| (keys::ZOOM.turned(i), keys::ZOOM.pinched(i), i.pointer.hover_pos()));
            let by = pinch * (wheel * 0.0025).exp();
            if by != 1.0
                && let Some(p) = at
            {
                let zoom = (frame.zoom * by).clamp(*ZOOMS.start(), *ZOOMS.end());
                // What is under the pointer stays there.
                let at = frame.world(p) - (p - frame.rect.center()) / zoom;
                if Form::at(zoom) != Form::at(frame.zoom) {
                    let far = |n: &&Node| frame.screen(middle(n)).distance(p);
                    let nearest = scene.nodes.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
                    self.anchor = nearest.map(|n| (n.item.clone(), frame.world(p) - Pos2::from(middle(n)), p));
                }
                done.0.push(Command::Look(Camera::At { at: at.into(), zoom }));
            }
        }
        let hand = |done: &mut Done, p: Pos2| {
            let at: [f32; 2] = frame.world(p).into();
            let of = match near {
                Some(i) => Of::Item(scene.lines[i].item.clone()),
                None => Of::Background(at),
            };
            done.0.push(Command::Ask(Ask::menu(of, Some(at))));
        };
        if keys::MENU.clicked_at_all(back)
            && let Some(p) = back.interact_pointer_pos()
        {
            if let Some(i) = near {
                done.0.push(Command::Pick { items: vec![scene.lines[i].item.clone()], add: false });
            }
            hand(done, p);
        }
        // A wire dragged by its nearer end.
        if keys::WIRE.started(back)
            && !keys::PICK_ALL.started(back)
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
            && !boxes.iter().any(|b| b.contains(p))
        {
            let all = scene.lines.iter().map(|l| (distance(&path(l, frame), p), l));
            if let Some((_, l)) = all.filter(|d| d.0 < 6.0).min_by(|a, b| a.0.total_cmp(&b.0)) {
                let target = p.distance(frame.screen(l.end)) < p.distance(frame.screen(l.start));
                self.held = match &l.item {
                    Item::Edge(edge) => Some(Held::Edge { edge: edge.clone(), target }),
                    Item::Output(name) => Some(Held::Shown { output: name.clone() }),
                    _ => None,
                };
            }
        }
        if keys::PICK_ALL.started(back) {
            self.from = ui.input(|i| i.pointer.press_origin());
        }
        if keys::PAN.dragged(back) && self.from.is_none() && self.held.is_none() && back.drag_delta() != Vec2::ZERO {
            let at = frame.at - back.drag_delta() / frame.zoom;
            done.0.push(Command::Look(Camera::At { at: at.into(), zoom: frame.zoom }));
        }
        if back.drag_stopped()
            && let Some(from) = self.from.take()
            && let Some(to) = ui.input(|i| i.pointer.latest_pos())
        {
            let r = Rect::from_two_pos(from, to);
            let nodes = scene.nodes.iter().zip(boxes).filter(|(_, b)| r.intersects(**b)).map(|(n, _)| n.item.clone());
            let mut items: Vec<Item> = nodes.collect();
            let ends = |l: &&Line| r.contains(frame.screen(l.start)) && r.contains(frame.screen(l.end));
            items.extend(scene.lines.iter().filter(ends).map(|l| l.item.clone()).filter(|i| matches!(i, Item::Edge(_))));
            done.0.push(Command::Pick { items, add: false });
        }
        if keys::FIT.clicked(back) && near.is_none() {
            done.0.push(Command::Look(Camera::Fit));
        } else if keys::PICK.clicked_at_all(back) {
            let also = keys::PICK_ALSO.clicked(back);
            ui.memory_mut(|m| m.stop_text_input());
            match near {
                Some(i) => done.0.push(Command::Pick { items: vec![scene.lines[i].item.clone()], add: also }),
                None if !also => done.0.push(Command::Pick { items: vec![], add: false }),
                None => {}
            }
        }
    }

    /// The badges of the wires and the reasons beside them, each where it covers no box and no
    /// other badge.
    fn badges(&self, ui: &Ui, scene: &Scene, paths: &[Vec<Pos2>], boxes: &[Rect], frame: &Frame) {
        let painter = ui.painter();
        let readable = Form::at(frame.zoom) == Form::Full;
        let mut taken: Vec<Rect> = boxes.iter().map(|b| b.expand(1.0)).collect();
        for (line, path) in scene.lines.iter().zip(paths) {
            let mut rows: Vec<(std::sync::Arc<Galley>, Color32)> = vec![];
            let words = badges(line);
            if readable && !words.is_empty() {
                let colour = type_colour(line.ty.as_deref());
                let one = painter.layout_no_wrap(words.join(" · "), frame.font(CHIP), colour);
                // More than fits between two columns goes under each other.
                match one.size().x > 62.0 * frame.zoom {
                    false => rows.push((one, colour)),
                    true => rows.extend(words.into_iter().map(|w| (painter.layout_no_wrap(w, frame.font(CHIP), colour), colour))),
                }
            }
            for r in &line.reasons {
                let font = FontId::proportional((BODY * frame.zoom).max(10.0));
                let red = look(Key::Wrong).words;
                rows.push((painter.layout(r.clone(), font, red, 200.0 * frame.zoom.max(0.8)), red));
            }
            if rows.is_empty() {
                continue;
            }
            let pad = Vec2::new(4.0, 1.0) * frame.zoom;
            let size = rows.iter().fold(Vec2::ZERO, |s, (g, _)| Vec2::new(s.x.max(g.size().x), s.y + g.size().y)) + 2.0 * pad;
            let on = |t: f32, off: f32| Rect::from_center_size(along(path, t) + Vec2::new(0.0, off), size);
            let off = 0.5 * size.y + 8.0 * frame.zoom;
            let offs = [0.0, off, -off, 1.8 * off, -1.8 * off, 2.8 * off, -2.8 * off];
            let spots = |offs: &[f32]| -> Vec<Rect> { offs.iter().flat_map(|off| (0..15).map(|k| on(0.5 + [0.066, -0.066][k % 2] * k.div_ceil(2) as f32, *off))).collect() };
            let clear = |r: &Rect| !taken.iter().any(|t| t.intersects(*r));
            let wires = |r: &Rect| paths.iter().any(|p| !std::ptr::eq(p, path) && p.iter().any(|p| r.contains(*p)) || p.windows(2).any(|w| r.contains(w[0].lerp(w[1], 0.5))) && !std::ptr::eq(p, path));
            // What the user marked and what is wrong are said anyhow; with no room for how it
            // came out, hovering says it.
            let must = !line.reasons.is_empty() || !line.marks.is_empty();
            let free = match must {
                false => spots(&[0.0]).into_iter().find(clear),
                true => {
                    let all = spots(&offs);
                    let found = all.iter().find(|r| clear(r) && !wires(r)).or(all.iter().find(|r| clear(r))).copied();
                    Some(found.unwrap_or_else(|| on(0.5, 0.0)))
                }
            };
            let Some(r) = free else { continue };
            // Beside its wire, it is joined to it.
            let on_it = path.iter().copied().min_by(|a, b| r.distance_sq_to_pos(*a).total_cmp(&r.distance_sq_to_pos(*b)));
            if let Some(p) = on_it.filter(|p| r.distance_to_pos(*p) > 2.0) {
                let colour = if line.reasons.is_empty() { type_colour(line.ty.as_deref()) } else { look(Key::Wrong).line };
                painter.line_segment([p, r.clamp(p)], Stroke::new(1.0, colour));
            }
            taken.push(r);
            let badge = look(Key::Outcome);
            let edge = if line.reasons.is_empty() { badge.line } else { look(Key::Wrong).line };
            painter.rect(r, 3.0 * frame.zoom, badge.fill, Stroke::new(badge.width, edge.gamma_multiply(0.7)), StrokeKind::Inside);
            let mut at = r.min + pad;
            for (g, colour) in rows {
                let next = at + Vec2::new(0.0, g.size().y);
                painter.galley(at, g, colour);
                at = next;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn node(&mut self, ui: &mut Ui, node: &Node, r: Rect, frame: &Frame, drawn: &Drawn, scene: &Scene, done: &mut Done) {
        let picked = drawn.selected.contains(&node.item);
        if !r.expand(40.0).intersects(frame.rect) {
            return;
        }
        let z = frame.zoom;
        let readable = Form::at(z) != Form::Header;
        let id = ui.id().with(format!("{:?}", node.item));
        let whole = ui.interact(r, id, Sense::click_and_drag());
        if whole.contains_pointer() {
            let kind = match node.item {
                Item::Input(_) => "input node",
                Item::Output(_) => "output node",
                _ => "node",
            };
            self.hovered = Some(hint::Under::at(&[At::Node], format!("{kind} {} ({})", node.title, node.subtitle)).of(Pointed::Item(node.item.clone())));
        }
        if keys::PICK.clicked_at_all(&whole) || keys::MOVE_NODE.started(&whole) && !picked {
            done.0.push(Command::Pick { items: vec![node.item.clone()], add: keys::PICK_ALSO.clicked(&whole) });
        }
        if keys::MENU.clicked_at_all(&whole) {
            if !picked {
                done.0.push(Command::Pick { items: vec![node.item.clone()], add: false });
            }
            let at = whole.interact_pointer_pos().map(|p| frame.world(p).into());
            done.0.push(Command::Ask(Ask::menu(Of::Item(node.item.clone()), at)));
        }
        if keys::MOVE_NODE.dragged(&whole) && whole.drag_delta() != Vec2::ZERO {
            let by = whole.drag_delta() / z;
            // What is selected goes along. Seen from where it is now, so nothing jumps.
            let all = scene.nodes.iter().filter(|n| n.item == node.item || picked && self.moves_with(n, done));
            let moved: Vec<Command> = all.map(|n| Command::Move { item: n.item.clone(), to: [n.at[0] + by.x, n.at[1] + by.y] }).collect();
            done.0.extend(moved);
            done.0.push(Command::Look(Camera::At { at: frame.at.into(), zoom: z }));
        }
        if keys::RENAME.clicked(&whole) {
            self.renaming = Some((node.item.clone(), node.title.clone()));
        }

        let painter = ui.painter().clone();
        let round = (5.0 * z).max(1.0) as u8;
        let outer = (16.0 * z).min(r.height() / 2.0) as u8;
        let corners = match node.item {
            Item::Input(_) => CornerRadius { nw: outer, sw: outer, ne: round, se: round },
            Item::Output(_) => CornerRadius { nw: round, sw: round, ne: outer, se: outer },
            _ => CornerRadius::same(round),
        };
        let failed = !node.failures.is_empty();
        let cost = match &node.item {
            Item::Node(id) | Item::Input(id) | Item::Output(id) => drawn.costs.iter().find(|c| c.0 == *id).map(|c| c.1),
            _ => None,
        };
        // Tinted by its share of the measured time; one not measured whole is not tinted.
        let heat = cost.filter(|c| c.unmeasured == 0).map(|c| (heat_colour(c.share), c.share));
        let (fill, header) = match node.item {
            _ if failed => (look(Key::FailedNode).fill, look(Key::FailedNode).head),
            _ if let Some((hot, share)) = heat => (BOX.lerp_to_gamma(hot, 0.2 + 0.45 * share), HEADER.lerp_to_gamma(hot, 0.3 + 0.5 * share)),
            Item::Node(_) => (BOX, HEADER),
            // An input or output in its type's colour.
            _ => {
                let ty = node.inputs.iter().chain(&node.outputs).next().and_then(|p| p.about.ty.as_deref());
                let tint = type_colour(ty);
                (BOX, HEADER.lerp_to_gamma(tint, 0.22))
            }
        };
        painter.rect_filled(r, corners, fill);
        let head = Rect::from_min_size(r.min, Vec2::new(r.width(), if readable { (HEAD - 3.0) * z } else { r.height() }).min(r.size()));
        let flat = if readable && head.height() < r.height() - 1.0 { CornerRadius { sw: 0, se: 0, ..corners } } else { corners };
        painter.rect_filled(head, flat, header);
        let edge = match () {
            _ if picked => Stroke::new(look(Key::Picked).width, if node.faulty { look(Key::NodeWrong).line } else { look(Key::Picked).line }),
            _ if node.faulty || failed || !node.known => Stroke::new(look(Key::NodeWrong).width, look(Key::NodeWrong).line),
            _ if whole.hovered() => Stroke::new(look(Key::Hovered).width, look(Key::Hovered).line),
            _ => Stroke::new(1.0, EDGE),
        };
        painter.rect_stroke(r, corners, edge, StrokeKind::Middle);
        if picked {
            let l = look(Key::Picked);
            painter.rect_stroke(r.expand(2.5), corners, Stroke::new(l.width * 0.75, l.line.gamma_multiply(0.7)), StrokeKind::Outside);
        }
        if readable {
            self.inside(ui, node, r, frame, (id, drawn), done);
        } else {
            alone(ui, node, r, frame);
        }
        if node.building {
            let l = look(Key::Building);
            let g = painter.layout_no_wrap(BUILDING.into(), frame.font(CHIP * Form::at(z).scale()), l.words);
            let chip = Rect::from_center_size(Pos2::new(r.right_top().x - PAD * z - g.size().x / 2.0, r.min.y - 1.0), g.size() + Vec2::new(8.0, 0.0) * z);
            painter.rect(chip, 3.0 * z, BACK, Stroke::new(l.width, l.line.gamma_multiply(0.6)), StrokeKind::Inside);
            painter.galley(chip.center() - g.size() / 2.0, g, l.words);
        }
        let ran = match &node.item {
            Item::Node(id) => drawn.ran.iter().find(|n| n.0 == *id).map(|n| n.1),
            _ => None,
        };
        // What the last frame ran: nothing (dimmed), or rounds of it; once is not said.
        let said = match ran {
            Some(0) => Some((UNCHANGED.to_string(), look(Key::Unchanged))),
            Some(k) if k > 1 => Some((format!("{ROUNDS} ×{k}"), look(Key::Rounds))),
            _ => None,
        };
        if node.dropped || ran == Some(0) {
            painter.rect_filled(r, corners, look(if node.dropped { Key::Dropped } else { Key::Unchanged }).fill);
        }
        if let Some((text, l)) = said {
            let g = painter.layout_no_wrap(text, frame.font(CHIP * Form::at(z).scale()), l.words);
            let chip = Rect::from_center_size(Pos2::new(r.min.x + PAD * z + g.size().x / 2.0, r.min.y - 1.0), g.size() + Vec2::new(8.0, 0.0) * z);
            painter.rect(chip, 3.0 * z, BACK, Stroke::new(l.width, l.line.gamma_multiply(0.6)), StrokeKind::Inside);
            painter.galley(chip.center() - g.size() / 2.0, g, l.words);
        }
        if let Some(c) = cost {
            let colour = if c.unmeasured == 0 { heat_colour(c.share).lerp_to_gamma(Color32::WHITE, 0.35) } else { NONE };
            let text = c.said();
            let g = painter.layout_no_wrap(text, frame.font(CHIP * Form::at(z).scale()), colour);
            let chip = Rect::from_center_size(Pos2::new(r.min.x + PAD * z + g.size().x / 2.0, r.max.y + 1.0), g.size() + Vec2::new(8.0, 0.0) * z);
            painter.rect(chip, 3.0 * z, BACK, Stroke::new(1.0, colour.gamma_multiply(0.6)), StrokeKind::Inside);
            painter.galley(chip.center() - g.size() / 2.0, g, colour);
        }
        for (ports, x, input) in [(&node.inputs, r.min.x, true), (&node.outputs, r.max.x, false)] {
            for p in ports {
                let target = target(&node.item, &p.about.name, input);
                let lit = match (drawn.fits)(&target) {
                    None => Lit::No,
                    Some(Ok(())) => Lit::Fits,
                    Some(Err(_)) => Lit::Not,
                };
                let at = Pos2::new(x, r.min.y + p.y * z);
                self.port(ui, p, at, frame, (input, readable, lit), r, id, (&target, scene), done);
            }
        }
        whole.on_hover_ui(|ui| {
            ui.strong(&node.title);
            ui.label(&node.subtitle);
            if !node.doc.is_empty() {
                ui.weak(&node.doc);
            }
        });
        self.rename(ui, node, r, frame, done);
    }

    /// A port's dot: a wire is dragged from it.
    #[allow(clippy::too_many_arguments)]
    fn port(&mut self, ui: &mut Ui, p: &crate::scene::Port, at: Pos2, frame: &Frame, (input, readable, lit): (bool, bool, Lit), r: Rect, id: Id, (target, scene): (&Target, &Scene), done: &mut Done) {
        let z = frame.zoom;
        let size = (4.5 * z).max(2.0);
        let dim = |c: Color32| if lit == Lit::Not { c.gamma_multiply(0.3) } else { c };
        let colour = dim(type_colour(p.about.ty.as_deref()));
        if lit == Lit::Fits {
            let t = look(Key::Target);
            ui.painter().circle(at, size + 4.0 * z.max(0.7), type_colour(p.about.ty.as_deref()).gamma_multiply(0.35), Stroke::new((t.width * z).max(1.0), t.line));
        }
        match ring(p.about.declared, p.lack).map(look) {
            Some(l) => {
                ui.painter().circle(at, size, l.fill, Stroke::new((l.width * z).max(1.0), dim(l.line)));
            }
            None => {
                ui.painter().circle(at, size, colour, Stroke::new(1.0, BACK));
            }
        }
        let dragged = ui.interact(Rect::from_center_size(at, Vec2::splat((20.0 * z).max(10.0))), id.with(("dot", input, &p.about.name)), Sense::click_and_drag());
        if dragged.hovered() && lit == Lit::No {
            let l = look(Key::PortHovered);
            ui.painter().circle_stroke(at, size + 2.0, Stroke::new(l.width, l.line));
        }
        if keys::WIRE.started(&dragged) {
            self.held = match target {
                Target::Out(end) => Some(Held::New(Loose::From(end.clone()))),
                // A bound input's wire is picked up by its end.
                Target::In(end) => {
                    let edges = scene.lines.iter().filter_map(|l| match &l.item {
                        Item::Edge(e) if e.to == *end => Some((l.timing == Timing::Iterated, e)),
                        _ => None,
                    });
                    let first = edges.min_by_key(|e| e.0).map(|e| Held::Edge { edge: e.1.clone(), target: true });
                    Some(first.unwrap_or(Held::New(Loose::Into(end.clone()))))
                }
                Target::Shown(output) => Some(Held::Shown { output: output.clone() }),
            };
        }
        let mut asked = keys::MENU.clicked_at_all(&dragged);
        let words = port_words(input, &p.about.name, p.about.ty.as_deref());
        if dragged.contains_pointer() {
            self.hovered = Some(hint::Under::at(&[At::Port], words.clone()).of(target.pointed()));
        }
        if !readable || p.about.name.is_empty() {
            dragged.on_hover_ui(|ui| port_tip(ui, &p.about));
        } else {
            let row = match input {
                true => Rect::from_min_max(at - Vec2::new(size, 7.0 * z), Pos2::new(r.center().x, at.y + 7.0 * z)),
                false => Rect::from_min_max(Pos2::new(r.center().x, at.y - 7.0 * z), at + Vec2::new(size, 7.0 * z)),
            };
            let named = ui.interact(row, id.with((input, &p.about.name)), Sense::hover());
            asked |= named.contains_pointer() && ui.input(|i| i.pointer.secondary_clicked());
            if named.contains_pointer() {
                self.hovered = Some(hint::Under::at(&[At::Port], words).of(target.pointed()));
            }
            named.on_hover_ui(|ui| port_tip(ui, &p.about));
        }
        let of = match target {
            Target::Out(end) => Some(Of::Port { end: end.clone(), output: true }),
            Target::In(end) => Some(Of::Port { end: end.clone(), output: false }),
            // An input node's menu is its own; its port's is an output's.
            Target::Shown(_) => None,
        };
        if let Some(of) = of.filter(|_| asked) {
            done.0.push(Command::Ask(Ask::menu(of, Some(frame.world(at).into()))));
        }
    }

    /// The wire dragged: drawn to where it is, dropped where the pointer lets go.
    fn wire(&mut self, ui: &mut Ui, library: &describe::Described, graph: &mr_core::Graph, scene: &Scene, drag: Option<&Drag>, done: &mut Done) {
        let Some(frame) = self.last else { return };
        if let Some(held) = self.held.clone() {
            let (at, released, escape) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_released(), keys::DROP_WIRE.pressed(i)));
            let lost = !ui.input(|i| i.pointer.primary_down());
            let Some(at) = at else { return };
            if released || lost || escape {
                self.held = None;
                done.0.push(Command::Drag(None));
                if released && !escape && frame.rect.contains(at) {
                    self.drop_wire(library, graph, scene, &frame, &held, at, done);
                }
            } else {
                done.0.push(Command::Drag(Some(Drag { held, to: frame.world(at).into() })));
            }
            ui.ctx().request_repaint();
        }
        let Some(Drag { held, to }) = drag else { return };
        let to = frame.screen(*to);
        let painter = ui.painter_at(frame.rect);
        let shown = |output: &String| graph.outputs.iter().find(|o| o.0 == *output);
        // From the end that stays; where it carries, to the right.
        let (end, output) = match held {
            Held::New(Loose::From(end)) => (end.clone(), true),
            Held::New(Loose::Into(end)) => (end.clone(), false),
            Held::Edge { edge, target: true } => (edge.from.clone(), true),
            Held::Edge { edge, target: false } => (edge.to.clone(), false),
            Held::Shown { output } => match shown(output) {
                Some(o) => (o.1.clone(), false),
                None => return,
            },
        };
        let from = match held {
            Held::Shown { output } => scene.nodes.iter().find(|n| n.item == Item::Output(output.clone())).map(|n| [n.at[0], n.at[1] + n.inputs[0].y]),
            _ => scene.place(&end, output),
        };
        let Some(from) = from.map(|p| frame.screen(p)) else { return };
        let carried = match held {
            Held::Shown { .. } => library.carried(graph, &end, true),
            _ => library.carried(graph, &end, output),
        };
        let colour = type_colour(carried.as_deref());
        let way = if output { 1.0 } else { -1.0 };
        let reach = Vec2::new(way * ((to.x - from.x).abs() * 0.5).max(30.0 * frame.zoom), 0.0);
        let width = look(Key::Dragged).width;
        let bezier = CubicBezierShape::from_points_stroke([from, from + reach, to - reach, to], false, Color32::TRANSPARENT, Stroke::new(width * frame.zoom.clamp(0.6, 1.6), colour));
        painter.add(bezier);
        painter.circle_filled(to, 4.0, colour);
        let port = self.under(to).map(|p| p.target.clone());
        let on_node = scene.nodes.iter().any(|n| frame.rect(n.at, n.size).contains(to));
        let drop = match &port {
            Some(t) => Some(gesture::fits(library, graph, held, t).map(|()| {
                match (held, t) {
                    (Held::Shown { .. }, _) | (_, Target::Shown(_)) => "the output node shows it",
                    (Held::Edge { .. }, _) => "rebind",
                    _ => "bind",
                }
                .to_string()
            })),
            None if on_node => None,
            None => Some(match held {
                Held::New(Loose::From(_)) => Ok("a new node taking it".to_string()),
                Held::New(Loose::Into(_)) => Ok("a new node giving it".into()),
                Held::Edge { .. } => Ok("unbind".into()),
                Held::Shown { .. } => Err("an output node always shows something: remove it by Delete".into()),
            }),
        };
        let what = match &port {
            Some(Target::In(end)) => port_words(true, &format!("{} of {}", end.port, end.node), library.carried(graph, end, false).as_deref()),
            Some(Target::Out(end)) => port_words(false, &format!("{} of {}", end.port, end.node), library.carried(graph, end, true).as_deref()),
            Some(Target::Shown(name)) => format!("output node {name}"),
            None if on_node => "a node".into(),
            None => "the background".into(),
        };
        self.hovered = Some(hint::Under { at: &[At::Dragged], what, drop: drop.clone(), of: None });
        let said = match (port, drop) {
            (Some(_), Some(Err(no))) => Some((no, look(Key::DropRefused))),
            (None, Some(Ok(text) | Err(text))) => Some((text, look(Key::DropSaid))),
            _ => None,
        };
        if let Some((text, l)) = said {
            let g = painter.layout(text, FontId::proportional(13.0), l.words, 300.0);
            // Beside the pointer, inside the canvas.
            let size = g.size() + Vec2::new(10.0, 6.0);
            let right = Rect::from_min_size(to + Vec2::new(16.0, 8.0), size);
            let at = if right.max.x <= frame.rect.max.x { right } else { Rect::from_min_size(to + Vec2::new(-16.0 - size.x, 8.0), size) };
            painter.rect(at, 4.0, l.fill, Stroke::new(l.width, l.line.gamma_multiply(0.6)), StrokeKind::Inside);
            painter.galley(at.min + Vec2::new(5.0, 3.0), g, l.words);
        }
    }

    /// The port a wire at `p` is dropped on: that whose dot is nearest.
    fn under(&self, p: Pos2) -> Option<&PortAt> {
        self.ports.iter().filter(|t| t.rect.contains(p)).min_by(|a, b| a.at.distance(p).total_cmp(&b.at.distance(p)))
    }

    #[allow(clippy::too_many_arguments)]
    fn drop_wire(&self, library: &describe::Described, graph: &mr_core::Graph, scene: &Scene, frame: &Frame, held: &Held, p: Pos2, done: &mut Done) {
        if let Some(port) = self.under(p) {
            if gesture::fits(library, graph, held, &port.target).is_ok()
                && let Some(e) = gesture::dropped(graph, held, &port.target)
            {
                done.edit(e);
            }
            return;
        }
        if scene.nodes.iter().any(|n| frame.rect(n.at, n.size).contains(p)) {
            return;
        }
        let at: [f32; 2] = frame.world(p).into();
        match held {
            Held::New(loose) => done.0.push(Command::Ask(Ask::pick(Choice::Node { at, wire: Some(loose.clone()) }, Some(at)))),
            Held::Edge { edge, .. } => done.edit(Edit::Unbind(edge.clone())),
            Held::Shown { .. } => {}
        }
    }

    /// Whether `n` is selected together with the node dragged (the selection as it was drawn).
    fn moves_with(&self, n: &Node, done: &Done) -> bool {
        let picked_anew = done.0.iter().any(|c| matches!(c, Command::Pick { .. }));
        !picked_anew && self.selected.contains(&n.item)
    }

    /// The field an id is renamed in.
    fn rename(&mut self, ui: &mut Ui, node: &Node, r: Rect, frame: &Frame, done: &mut Done) {
        let Some((_, typed)) = self.renaming.as_mut().filter(|(i, _)| *i == node.item) else { return };
        let field = Rect::from_min_size(r.min + Vec2::new(4.0, 2.0), Vec2::new((r.width() - 8.0).max(120.0), 22.0));
        let id = ui.id().with("renaming");
        let first = ui.data_mut(|d| !std::mem::replace(d.get_temp_mut_or(id, false), true));
        let edit = TextEdit::singleline(typed).id(id).font(FontId::proportional((TITLE * frame.zoom).clamp(12.0, 20.0)));
        let e = ui.put(field, edit);
        if first {
            e.request_focus();
        } else if e.lost_focus() || !e.has_focus() {
            let to = typed.trim().to_string();
            if !ui.input(|i| keys::CANCEL.pressed(i)) && to != node.title && !to.is_empty() {
                let from = node.title.clone();
                done.edit(match node.item {
                    Item::Input(_) => Edit::RenameInput { name: from, to },
                    Item::Output(_) => Edit::RenameOutput { name: from, to },
                    _ => Edit::RenameNode { id: from, to },
                });
            }
            self.renaming = None;
            ui.data_mut(|d| d.remove::<bool>(id));
        }
    }

    /// A node's texts and rows.
    fn inside(&mut self, ui: &mut Ui, node: &Node, r: Rect, frame: &Frame, (id, drawn): (Id, &Drawn), done: &mut Done) {
        let z = frame.zoom;
        let painter = ui.painter_at(r.expand(1.0));
        let at = |x: f32, y: f32| r.min + Vec2::new(x, y) * z;
        let mut x = PAD;
        if node.faulty || !node.known {
            painter.text(at(x, 12.5), Align2::LEFT_CENTER, scene::WARNING, frame.font(TITLE), look(Key::NodeWrong).words);
            x += 17.0;
        }
        painter.text(at(x, 12.5), Align2::LEFT_CENTER, &node.title, frame.font(TITLE), Color32::WHITE);
        let below = if node.known { WEAK } else { look(Key::NodeWrong).words };
        let words = painter.layout_no_wrap(node.under.clone(), frame.font(BODY), below);
        let row = Rect::from_min_size(at(PAD, 27.0) - Vec2::new(0.0, words.size().y / 2.0), words.size());
        let choice = match &node.item {
            Item::Node(n) => Choice::Component { id: n.clone() },
            Item::Input(n) => Choice::InputType { name: n.clone() },
            Item::Output(n) | Item::Edge(EdgeId { to: End { node: n, .. }, .. }) => Choice::OutputFrom { name: n.clone() },
        };
        let change = ui.interact(row, id.with("component"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if change.hovered() {
            painter.line_segment([row.left_bottom(), row.right_bottom()], Stroke::new(1.0, below));
        }
        painter.galley(row.min, words, below);
        if change.clicked() {
            done.0.push(Command::Ask(Ask::pick(choice, Some(frame.world(row.left_bottom()).into()))));
        }
        // The chips, from the right.
        let mut right = r.max.x - (PAD - 3.0) * z;
        let kernel = node.kernel.iter().map(|k| (None, k, Look { line: kernel_colour(k), words: kernel_colour(k), ..look(Key::Kernel) }));
        let chips = kernel.chain(node.chips.iter().map(|(c, text)| (Some(*c), text, look(Key::Chip))));
        for (what, text, l) in chips.collect::<Vec<_>>().into_iter().rev() {
            let g = painter.layout_no_wrap(text.clone(), frame.font(CHIP), l.words);
            let size = g.size() + Vec2::new(8.0, 2.0) * z;
            let chip = Rect::from_min_size(Pos2::new(right - size.x, r.min.y + 12.5 * z - size.y / 2.0), size);
            painter.rect(chip, 3.0 * z, l.fill, Stroke::new(l.width, l.line), StrokeKind::Inside);
            painter.galley(chip.min + Vec2::new(4.0, 1.0) * z, g, l.words);
            right = chip.min.x - 4.0 * z;
            let Item::Node(n) = &node.item else { continue };
            let choice = match what {
                None => Choice::Kernel { id: n.clone() },
                Some(Chip::Api) => Choice::Api { id: n.clone() },
                Some(Chip::Devices) => Choice::Devices { id: n.clone() },
                Some(Chip::Reference) => continue,
            };
            let r = ui.interact(chip, id.with(("chip", text)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if r.clicked() {
                done.0.push(Command::Ask(Ask::pick(choice, Some(frame.world(chip.left_bottom()).into()))));
            }
        }
        let room = r.width() - 2.0 * PAD * z;
        let refused = look(Key::RowRefused);
        for (said, colour) in said(node) {
            let g = painter.layout(said.text.clone(), frame.font(BODY), colour, room + 2.0);
            painter.galley(at(PAD, said.y), g, colour);
        }
        if matches!(node.item, Item::Node(_)) {
            for (ports, side, align) in [(&node.inputs, PAD, Align2::LEFT_CENTER), (&node.outputs, r.width() / z - PAD, Align2::RIGHT_CENTER)] {
                for p in ports {
                    let fits = (drawn.fits)(&target(&node.item, &p.about.name, align == Align2::LEFT_CENTER));
                    let colour = match p.lack {
                        _ if matches!(fits, Some(Err(_))) => look(Key::Unfitting).words,
                        _ => ring(p.about.declared, p.lack).map_or(TEXT, |k| look(k).words),
                    };
                    painter.text(at(side, p.y), align, &p.about.name, frame.font(BODY), colour);
                }
            }
        }
        if let Some((y, what, whole)) = &node.fold {
            let row = Rect::from_min_size(at(0.0, *y), Vec2::new(r.width(), ROW * z));
            let fold = ui.interact(row, id.with("fold"), Sense::click());
            let mark = look(Key::Fold);
            let colour = if fold.hovered() { Color32::WHITE } else { mark.words };
            painter.line_segment([row.left_top() + Vec2::new(PAD * z, 1.0), row.right_top() + Vec2::new(-PAD * z, 1.0)], Stroke::new(mark.width, mark.line));
            let mark = if node.folded { scene::CLOSED } else { scene::OPEN };
            painter.text(at(PAD, y + ROW / 2.0 + 1.0), Align2::LEFT_CENTER, format!("{mark} {what}"), frame.font(CHIP), colour);
            if fold.clicked() {
                done.0.push(Command::Fold { item: node.item.clone(), on: !node.folded });
            }
            if what != whole {
                fold.on_hover_text(whole);
            }
        }
        for k in &node.knobs {
            let rect = Rect::from_min_size(at(PAD - crate::scene::MARK, k.y), Vec2::new(r.width() - (2.0 * PAD - crate::scene::MARK) * z, KNOB * z));
            let row = knobs::Row {
                mark: "",
                marked: "",
                switch: false,
                value: k.value,
                default: k.decl.as_ref().map(|d| d.default),
                name: &k.name,
                doc: k.decl.as_ref().map_or("", |d| d.doc),
                modes: k.decl.as_ref().map_or(&[], |d| d.modes),
                refused: &k.refused,
            };
            let knobs::Did { set, bad, .. } = knobs::at(ui, rect, id.with(("knob", &k.name)), &row, z);
            if let (Some(set), Item::Node(id)) = (set, &node.item) {
                done.edit(Edit::SetKnob { id: id.clone(), knob: k.name.clone(), value: set.value() });
            }
            let mut y = k.y + KNOB;
            for reason in &k.refused {
                let g = painter.layout(reason.clone(), frame.font(BODY), refused.words, room - crate::scene::MARK * z + 2.0);
                let high = g.size().y / z + 3.0;
                painter.galley(at(PAD, y), g, refused.words);
                y += high;
            }
            if let Some(bad) = bad {
                let g = painter.layout(bad, frame.font(BODY), refused.words, room);
                let under = Rect::from_min_size(at(PAD, k.y + KNOB), g.size()).expand(2.0);
                painter.rect_filled(under, 2.0, refused.fill);
                painter.galley(at(PAD, k.y + KNOB), g, refused.words);
            }
        }
        for (k, (line, y)) in node.lines.iter().enumerate() {
            let high = match line {
                boundary::Line::Row(_) => KNOB,
                _ => node.lines.get(k + 1).map_or(node.size[1], |l| l.1) - y,
            };
            let left = PAD - crate::scene::MARK;
            let rect = Rect::from_min_size(at(left, *y), Vec2::new(r.width() - (left + PAD) * z, high * z));
            let name = match line {
                boundary::Line::Row(row) => row.name.clone(),
                _ => k.to_string(),
            };
            let place = frame.world(rect.left_bottom()).into();
            let did = lines::at(ui, rect, id.with(("line", name)), line, z, Some(place));
            done.0.extend(did.commands);
            let mut y = y + KNOB;
            if let boundary::Line::Row(row) = line {
                for reason in &row.refused {
                    let g = painter.layout(reason.clone(), frame.font(BODY), refused.words, room - crate::scene::MARK * z + 2.0);
                    let tall = g.size().y / z + 3.0;
                    painter.galley(at(PAD, y), g, refused.words);
                    y += tall;
                }
            }
            if let Some(bad) = did.bad {
                let g = painter.layout(bad, frame.font(BODY), refused.words, room);
                let under = Rect::from_min_size(at(PAD, y), g.size()).expand(2.0);
                painter.rect_filled(under, 2.0, refused.fill);
                painter.galley(at(PAD, y), g, refused.words);
            }
        }
    }
}

/// A node of which the header alone is drawn: its id and component, whole.
/// What a node says in its box, each in its mark's colour: its failures, then its reasons.
fn said(node: &Node) -> impl Iterator<Item = (&crate::scene::Said, Color32)> {
    let failed = node.failures.iter().map(|s| (s, look(Key::Failed).words));
    failed.chain(node.reasons.iter().map(|s| (s, look(Key::NodeWrong).words)))
}

fn alone(ui: &Ui, node: &Node, r: Rect, frame: &Frame) {
    let painter = ui.painter_at(r);
    let k = Form::Header.scale();
    let z = frame.zoom * k;
    let at = |x: f32, y: f32| r.min + Vec2::new(x, y) * z;
    let wrong = node.faulty || !node.known;
    let mut x = PAD;
    if wrong {
        painter.text(at(x, 12.5), Align2::LEFT_CENTER, scene::WARNING, frame.font(TITLE * k), look(Key::NodeWrong).words);
        x += 17.0;
    }
    painter.text(at(x, 12.5), Align2::LEFT_CENTER, &node.title, frame.font(TITLE * k), if wrong { look(Key::NodeWrong).words } else { Color32::WHITE });
    painter.text(at(PAD, 27.0), Align2::LEFT_CENTER, &node.under, frame.font(BODY * k), if node.known { WEAK } else { look(Key::NodeWrong).words });
    for (said, colour) in said(node) {
        let g = painter.layout(said.text.clone(), frame.font(BODY * k), colour, r.width() - 2.0 * PAD * z + 2.0);
        painter.galley(Pos2::new(r.min.x + PAD * z, r.min.y + said.y * frame.zoom), g, colour);
    }
}

fn middle(n: &Node) -> [f32; 2] {
    [n.at[0] + n.size[0] / 2.0, n.at[1] + n.size[1] / 2.0]
}

/// What a port of `item` is to a wire.
fn target(item: &Item, port: &str, input: bool) -> Target {
    match item {
        Item::Output(name) => Target::Shown(name.clone()),
        Item::Input(name) => Target::Out(End { node: name.clone(), port: mr_core::graph::INPUT_PORT.into() }),
        Item::Node(id) if input => Target::In(End { node: id.clone(), port: port.into() }),
        Item::Node(id) => Target::Out(End { node: id.clone(), port: port.into() }),
        Item::Edge(e) => Target::In(e.to.clone()),
    }
}

/// Where every port is, and where a wire is dropped on it.
fn port_places(scene: &Scene, frame: &Frame) -> Vec<PortAt> {
    let z = frame.zoom;
    let mut out = vec![];
    for n in &scene.nodes {
        let r = frame.rect(n.at, n.size);
        for (ports, x, input) in [(&n.inputs, r.min.x, true), (&n.outputs, r.max.x, false)] {
            for p in ports {
                let at = Pos2::new(x, r.min.y + p.y * z);
                // The dot and the half of its row.
                let (dot, high) = ((11.0 * z).max(8.0), (crate::scene::ROW / 2.0 * z).max(4.0));
                let far = if matches!(n.item, Item::Node(_)) { r.center().x } else if input { r.max.x } else { r.min.x };
                let (a, b) = if input { (at.x - dot, far) } else { (far, at.x + dot) };
                let rect = Rect::from_min_max(Pos2::new(a, at.y - high), Pos2::new(b, at.y + high));
                out.push(PortAt { target: target(&n.item, &p.about.name, input), at, rect });
            }
        }
    }
    out
}

/// A wire in its type's colour and its timing's style.
fn wire(ui: &Ui, line: &Line, path: &[Pos2], frame: &Frame, picked: bool, bright: bool, dim: bool) {
    let painter = ui.painter();
    let wrong = !line.reasons.is_empty();
    let colour = if wrong { look(Key::Wrong).line } else { type_colour(line.ty.as_deref()) };
    let colour = if dim { colour.gamma_multiply(0.3) } else { colour };
    let z = frame.zoom.clamp(0.6, 1.6);
    let timing = match line.timing {
        Timing::InFrame | Timing::Iterated => Key::InFrame,
        Timing::Late => Key::Late,
        Timing::Async => Key::Async,
    };
    let selected = look(Key::Selected);
    let wide = if picked || bright { selected.width } else { look(timing).width } * z;
    if picked {
        painter.add(Shape::line(path.to_vec(), Stroke::new(wide + 4.0, selected.line.gamma_multiply(0.45))));
    }
    // A line of the background's colour under it: crossing wires are told apart.
    painter.add(Shape::line(path.to_vec(), Stroke::new(wide + 2.5 * z, BACK.gamma_multiply(if picked { 0.0 } else { 0.85 }))));
    let stroke = Stroke::new(wide, colour);
    match line.timing {
        Timing::InFrame | Timing::Iterated => {
            painter.add(Shape::line(path.to_vec(), stroke));
        }
        Timing::Late => {
            painter.extend(Shape::dashed_line(path, stroke, 9.0 * z, 6.0 * z));
        }
        Timing::Async => {
            painter.extend(Shape::dotted_line(path, colour, 6.5 * z, wide * 0.75));
        }
    }
    // Where it goes.
    if let [.., a, b] = path
        && (*b - *a).length() > 0.0
    {
        let d = (*b - *a).normalized();
        let tip = *b - d * 4.0 * frame.zoom;
        let (back, side) = (tip - d * 6.5 * z, Vec2::new(-d.y, d.x) * 3.6 * z);
        let arrow = look(Key::Arrow);
        painter.add(Shape::convex_polygon(vec![tip, back + side, back - side], colour, Stroke::new(arrow.width, arrow.line)));
    }
}

/// The mark of a port, declared or not, lacking `lack`; none where it lacks nothing.
fn ring(declared: bool, lack: Lack) -> Option<Key> {
    match lack {
        _ if !declared => Some(Key::Undeclared),
        Lack::Nothing => None,
        Lack::Needed => Some(Key::Needed),
        Lack::Optional => Some(Key::Optional),
        Lack::OneOf => Some(Key::OneOf),
    }
}

/// A mark of [`crate::explain::MARKS`] drawn small in `r` by the canvas's own drawing and its
/// row's look, for the legend.
pub fn sample(ui: &Ui, r: Rect, mark: &crate::explain::Mark) {
    use crate::explain::Sample;
    let painter = ui.painter();
    painter.rect_filled(r, 2.0, BACK);
    let frame = Frame { rect: r, at: Pos2::ZERO, zoom: 1.0 };
    let path = [r.left_center() + Vec2::new(4.0, 0.0), r.right_center() - Vec2::new(4.0, 0.0)];
    let typed = Some("a type".to_string());
    let line = |ty: Option<String>, timing, reasons: Vec<String>| Line { item: Item::Node(String::new()), ty, timing, ends: (0, 0), marks: vec![], how: vec![], reasons, start: [0.0; 2], end: [0.0; 2], way: vec![] };
    let font = FontId::proportional(CHIP);
    let l = mark.look;
    match mark.sample {
        Sample::Ring => {
            painter.circle(r.center(), 4.5, l.fill, Stroke::new(l.width, l.line));
        }
        Sample::Target => {
            painter.circle(r.center(), 4.5 + 4.0, type_colour(typed.as_deref()).gamma_multiply(0.35), Stroke::new(l.width, l.line));
            painter.circle(r.center(), 4.5, type_colour(typed.as_deref()), Stroke::new(1.0, BACK));
        }
        Sample::Wire(t) => wire(ui, &line(typed, t, vec![]), &path, &frame, false, false, false),
        Sample::Arrow => wire(ui, &line(typed, Timing::InFrame, vec![]), &path, &frame, false, false, false),
        Sample::Untyped => wire(ui, &line(None, Timing::InFrame, vec![]), &path, &frame, false, false, false),
        Sample::Wrong => wire(ui, &line(typed, Timing::InFrame, vec![String::new()]), &path, &frame, false, false, false),
        Sample::Selected => wire(ui, &line(typed, Timing::InFrame, vec![]), &path, &frame, true, false, false),
        Sample::NodeWrong => {
            painter.rect(r.shrink(2.0), 3.0, l.fill, Stroke::new(l.width, l.line), StrokeKind::Inside);
            painter.text(r.center(), Align2::CENTER_CENTER, scene::WARNING, font, l.words);
        }
        Sample::Failed => {
            painter.text(r.center(), Align2::CENTER_CENTER, "failed", font, l.words);
        }
        Sample::Knob => {
            painter.text(r.center(), Align2::CENTER_CENTER, "0.5", font, l.words);
        }
        Sample::Fold => {
            painter.line_segment([r.left_top() + Vec2::new(4.0, 3.0), r.right_top() + Vec2::new(-4.0, 3.0)], Stroke::new(l.width, l.line));
            painter.text(r.center(), Align2::CENTER_CENTER, format!("{} knobs", scene::OPEN), font, l.words);
        }
        Sample::Node => {
            let b = r.shrink(3.0);
            let opaque = l.fill.a() == 255;
            painter.rect_filled(b, 3.0, if opaque { l.fill } else { BOX });
            let head = if l.head == Color32::TRANSPARENT { HEADER } else { l.head };
            painter.rect_filled(Rect::from_min_size(b.min, Vec2::new(b.width(), b.height() * 0.4)), 3.0, head);
            if !opaque {
                painter.rect_filled(b, 3.0, l.fill);
            }
            painter.rect_stroke(b, 3.0, Stroke::new(l.width, l.line), StrokeKind::Middle);
            if mark.key == Key::Picked {
                painter.rect_stroke(b.expand(2.0), 3.0, Stroke::new(l.width * 0.75, l.line.gamma_multiply(0.7)), StrokeKind::Outside);
            }
        }
        Sample::Above(words) | Sample::Chip(words) | Sample::Beside(words) => {
            let (fill, colour) = match mark.sample {
                Sample::Above(_) => (BACK, l.words),
                Sample::Chip(_) if l.words == Color32::TRANSPARENT => (l.fill, kernel_colour(words)),
                _ => (l.fill, l.words),
            };
            let edge = if matches!(mark.sample, Sample::Chip(_)) { colour } else { colour.gamma_multiply(0.6) };
            let g = painter.layout_no_wrap(words.to_string(), font, colour);
            let b = Rect::from_center_size(r.center(), g.size() + Vec2::new(8.0, 2.0));
            painter.rect(b, 3.0, fill, Stroke::new(l.width, edge), StrokeKind::Inside);
            painter.galley(b.min + Vec2::new(4.0, 1.0), g, colour);
        }
        Sample::Port => {
            painter.circle(r.left_center() + Vec2::new(8.0, 0.0), 4.5, type_colour(typed.as_deref()).gamma_multiply(0.3), Stroke::new(1.0, BACK));
            painter.text(r.left_center() + Vec2::new(18.0, 0.0), Align2::LEFT_CENTER, "port", font, l.words);
        }
        Sample::Words(words) => {
            painter.text(r.center(), Align2::CENTER_CENTER, words, font, l.words);
        }
        Sample::Badge(words) => {
            let colour = type_colour(typed.as_deref());
            let g = painter.layout_no_wrap(words.to_string(), font, colour);
            let b = Rect::from_center_size(r.center(), g.size() + Vec2::new(8.0, 2.0));
            painter.rect(b, 3.0, l.fill, Stroke::new(l.width, l.line.gamma_multiply(0.7)), StrokeKind::Inside);
            painter.galley(b.min + Vec2::new(4.0, 1.0), g, colour);
        }
    }
}
