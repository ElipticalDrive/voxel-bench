//! The shown graph's canvas: its nodes and wires, where they can be read, what is wrong with
//! them, selected and moved.
use std::collections::HashMap;

use egui::{Align2, Color32, CornerRadius, FontId, Galley, Id, Key, PointerButton, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2, epaint::CubicBezierShape};
use mr_core::EdgeHow;

use super::{ORANGE, RED, colour, dot, knobs};
use crate::{
    command::{Camera, Command, Which},
    describe,
    doc::{Edit, Item, Timing},
    editor::Editor,
    layout::Way,
    scene::{BODY, CHIP, HEAD, KNOB, Lack, Line, Node, PAD, ROW, Scene, Shown, TITLE},
    session::State,
};

/// Below this zoom a node's inside cannot be read: its header alone is drawn, larger.
const READABLE: f32 = 0.66;
/// The most a fitted graph is enlarged.
const FITTED: f32 = 1.25;
const ZOOMS: std::ops::RangeInclusive<f32> = 0.05..=5.0;

const BACK: Color32 = Color32::from_gray(22);
const BOX: Color32 = Color32::from_gray(36);
const HEADER: Color32 = Color32::from_gray(50);
const EDGE: Color32 = Color32::from_gray(84);
const PICKED: Color32 = Color32::from_rgb(255, 255, 255);
const TEXT: Color32 = Color32::from_gray(225);
const WEAK: Color32 = Color32::from_gray(160);
const NONE: Color32 = Color32::from_gray(150);

pub fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// A type's colour (`None`: not known).
pub fn type_colour(ty: Option<&str>) -> Color32 {
    ty.map_or(NONE, |t| rgb(describe::colour(t)))
}

/// A kernel's colour, not a type's of the same name.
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
    /// A kernel's devices being typed; a new kernel's name and devices.
    devices: HashMap<String, String>,
    kernel: (String, String),
}

/// Where the canvas is drawn.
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

/// A wire's points on the screen.
fn path(line: &Line, frame: &Frame) -> Vec<Pos2> {
    let mut out = vec![frame.screen(line.start)];
    let curve = |out: &mut Vec<Pos2>, to: Pos2| {
        let from = out[out.len() - 1];
        if (to.y - from.y).abs() < 0.5 || to.x - from.x < 0.5 {
            return out.push(to);
        }
        let reach = Vec2::new(((to.x - from.x) * 0.5).max(1.0), 0.0);
        let bezier = CubicBezierShape::from_points_stroke([from, from + reach, to - reach, to], false, Color32::TRANSPARENT, Stroke::NONE);
        out.extend(bezier.flatten(Some(0.25)).into_iter().skip(1));
    };
    match &line.way {
        Way::Across(points) => points.iter().skip(1).for_each(|p| curve(&mut out, frame.screen(*p))),
        Way::Around { right, lane, left } => {
            let corners = [[*right, line.start[1]], [*right, *lane], [*left, *lane], [*left, line.end[1]], line.end];
            let corners: Vec<Pos2> = corners.iter().map(|p| frame.screen(*p)).collect();
            for (k, c) in corners.iter().enumerate() {
                let from = out[out.len() - 1];
                let Some(next) = corners.get(k + 1) else {
                    out.push(*c);
                    break;
                };
                // The corner rounded.
                let r = (8.0 * frame.zoom).min(from.distance(*c) / 2.0).min(c.distance(*next) / 2.0);
                let (a, b) = (*c - (*c - from).normalized() * r, *c + (*next - *c).normalized() * r);
                out.push(a);
                out.extend((1..=6).map(|i| {
                    let t = i as f32 / 6.0;
                    let (p, q) = (a.lerp(*c, t), c.lerp(b, t));
                    p.lerp(q, t)
                }));
            }
        }
    }
    out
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
        EdgeHow::Fused => Some("fused"),
        EdgeHow::Stored(_) => Some("stored"),
        EdgeHow::CompiledIn => Some("compiled in"),
        EdgeHow::Called => Some("called"),
        EdgeHow::Iterated | EdgeHow::Late | EdgeHow::Asynchronous { .. } => None,
    }
}

/// The words of a wire's badges.
fn badges(line: &Line) -> Vec<String> {
    let timing = match line.timing {
        Timing::InFrame => None,
        Timing::Late => Some("late"),
        Timing::Async => Some("async"),
        Timing::Iterated => Some("↻ iterated"),
    };
    let how = line.how.as_ref().and_then(|h| outcome(&h.how));
    timing.into_iter().chain(how).map(str::to_string).chain(line.marks.iter().cloned()).collect()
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
    if let Some(how) = &line.how {
        // What the program says of it, without its ends again.
        let said = how.to_string();
        let said = said.strip_prefix(&how.edge).map_or(said.as_str(), |s| s.trim_start_matches(": "));
        said.split("; ").for_each(|s| {
            ui.label(s);
        });
    }
    line.reasons.iter().for_each(|r| {
        ui.label(RichText::new(r).color(RED));
    });
}

impl Canvas {
    pub fn draw(&mut self, editor: &mut Editor, ui: &mut Ui) {
        let Some(open) = editor.shown() else {
            ui.centered_and_justified(|ui| ui.label("No graph is open: 📂 Open"));
            return;
        };
        let (graph, session) = (open.doc.graph(), &open.session);
        let shown = Shown {
            graph,
            layout: &open.doc.layout,
            library: &editor.library,
            reasons: session.reasons(),
            failure: session.failure(),
            // Of a graph that does not compile none came out: what runs is another.
            edges: session.status().filter(|_| session.reasons().is_empty()).map_or(&[], |s| &s.edges),
            rebuilding: session.rebuilding(),
        };
        let painter = ui.painter().clone();
        let mut measure = |text: &str, size: f32, width: f32| painter.layout(text.into(), FontId::proportional(size), TEXT, width).size().into();
        let scene = Scene::of(&shown, &mut measure);
        let (state, selected, camera, id) = (session.state(), open.selected.clone(), open.camera.clone(), open.id);
        let mut done = Done::default();
        self.state(ui, &state, &scene, &mut done);
        self.kernels(ui, id, &scene, &mut done);
        let rect = ui.available_rect_before_wrap();
        ui.allocate_rect(rect, Sense::hover());
        ui.push_id(("canvas", id), |ui| self.graph(ui, rect, &scene, &selected, &camera, &mut done));
        done.0.into_iter().for_each(|c| editor.push(c));
    }

    /// The graph's state, and what belongs to nothing drawn.
    fn state(&mut self, ui: &mut Ui, state: &State, scene: &Scene, done: &mut Done) {
        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(4.0);
            dot(ui, state);
            ui.label(RichText::new(state.to_string()).color(colour(state)));
            if matches!(state, State::Failed(_)) && ui.button("↻ restart").clicked() {
                done.0.push(Command::Restart(Which::Shown));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("tidy").on_hover_text("every node to where the layout puts it").clicked() {
                    done.0.extend([Command::Tidy, Command::Look(Camera::Fit)]);
                }
                if ui.small_button("fit").on_hover_text("the whole graph (double click on the background)").clicked() {
                    done.0.push(Command::Look(Camera::Fit));
                }
            });
        });
        for r in &scene.nowhere {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(22.0);
                ui.label(RichText::new(r).color(RED));
            });
        }
    }

    /// The kernels, each with its colour and its devices.
    fn kernels(&mut self, ui: &mut Ui, graph: u64, scene: &Scene, done: &mut Done) {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(4.0);
            for (name, on, reasons) in &scene.kernels {
                let (chip, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().rect_filled(chip, 2.0, kernel_colour(name));
                ui.label(format!("kernel {name} ="));
                let key = format!("{graph} {name}");
                let now = on.join(",");
                let field = Id::new(("devices", &key));
                // Kept while it is typed in.
                let mut typed = self.devices.remove(&key).unwrap_or_else(|| now.clone());
                let wrong = (!reasons.is_empty()).then_some(RED);
                let r = ui.add(TextEdit::singleline(&mut typed).id(field).desired_width(64.0).text_color_opt(wrong)).on_hover_text("the devices driving it, between commas");
                if r.lost_focus() && !ui.input(|i| i.key_pressed(Key::Escape)) && typed != now {
                    let devices = typed.split(',').map(|d| d.trim().to_string()).collect();
                    done.edit(Edit::SetKernelDevices { name: name.clone(), devices });
                } else if r.has_focus() {
                    self.devices.insert(key, typed);
                }
                reasons.iter().for_each(|r| {
                    ui.label(RichText::new(r).color(RED));
                });
                ui.add_space(8.0);
            }
            ui.menu_button("+ kernel", |ui| {
                ui.add(TextEdit::singleline(&mut self.kernel.0).hint_text("name").desired_width(120.0));
                ui.add(TextEdit::singleline(&mut self.kernel.1).hint_text("devices, between commas").desired_width(160.0));
                let filled = !self.kernel.0.is_empty() && !self.kernel.1.is_empty();
                let enter = ui.input(|i| i.key_pressed(Key::Enter));
                if filled && (ui.button("Add").clicked() || enter) {
                    let (name, on) = std::mem::take(&mut self.kernel);
                    done.edit(Edit::AddKernel { name, devices: on.split(',').map(|d| d.trim().to_string()).collect() });
                    ui.close();
                }
            });
        });
        ui.add_space(2.0);
    }

    /// What is shown of the scene.
    fn frame(&self, rect: Rect, scene: &Scene, camera: &Camera) -> Frame {
        let [lo, hi] = scene.extent().unwrap_or([[0.0; 2]; 2]);
        let middle = Pos2::new((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
        let (at, zoom) = match camera {
            Camera::Fit => {
                let room = (rect.size() - Vec2::splat(36.0)).max(Vec2::splat(10.0));
                let size = Vec2::new(hi[0] - lo[0], hi[1] - lo[1]).max(Vec2::splat(1.0));
                (middle, (room / size).min_elem().clamp(*ZOOMS.start(), FITTED))
            }
            Camera::At { at, zoom } => (Pos2::from(*at), *zoom),
            Camera::On { item, zoom } => (item.as_ref().and_then(|i| scene.middle(i)).map_or(middle, Pos2::from), *zoom),
        };
        Frame { rect, at, zoom }
    }

    fn graph(&mut self, ui: &mut Ui, rect: Rect, scene: &Scene, selected: &[Item], camera: &Camera, done: &mut Done) {
        let frame = self.frame(rect, scene, camera);
        self.selected = selected.to_vec();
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
        self.background(ui, &back, &frame, scene, near, &boxes, done);

        for (i, line) in scene.lines.iter().enumerate() {
            let picked = selected.contains(&line.item);
            // Where a node is selected, its wires stand out.
            let of_picked = [line.ends.0, line.ends.1].iter().any(|n| selected.contains(&scene.nodes[*n].item));
            wire(ui, line, &paths[i], &frame, picked, near == Some(i) || of_picked);
        }
        self.badges(ui, scene, &paths, &boxes, &frame);
        for (node, r) in scene.nodes.iter().zip(&boxes) {
            self.node(ui, node, *r, &frame, selected.contains(&node.item), scene, done);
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
            ui.painter().rect(r, 0.0, Color32::from_white_alpha(12), Stroke::new(1.0, PICKED), StrokeKind::Inside);
        }
    }

    /// Panning, zooming, selecting on the background.
    #[allow(clippy::too_many_arguments)]
    fn background(&mut self, ui: &mut Ui, back: &egui::Response, frame: &Frame, scene: &Scene, near: Option<usize>, boxes: &[Rect], done: &mut Done) {
        let shift = ui.input(|i| i.modifiers.shift);
        if ui.rect_contains_pointer(frame.rect) {
            let (wheel, pinch, at) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta(), i.pointer.hover_pos()));
            let by = pinch * (wheel * 0.0025).exp();
            if by != 1.0
                && let Some(p) = at
            {
                let zoom = (frame.zoom * by).clamp(*ZOOMS.start(), *ZOOMS.end());
                // What is under the pointer stays there.
                let at = frame.world(p) - (p - frame.rect.center()) / zoom;
                done.0.push(Command::Look(Camera::At { at: at.into(), zoom }));
            }
        }
        if back.drag_started() && shift {
            self.from = ui.input(|i| i.pointer.press_origin());
        }
        if back.dragged() && self.from.is_none() && back.drag_delta() != Vec2::ZERO {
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
        if back.double_clicked() && near.is_none() {
            done.0.push(Command::Look(Camera::Fit));
        } else if back.clicked() {
            ui.memory_mut(|m| m.stop_text_input());
            match near {
                Some(i) => done.0.push(Command::Pick { items: vec![scene.lines[i].item.clone()], add: shift }),
                None if !shift => done.0.push(Command::Pick { items: vec![], add: false }),
                None => {}
            }
        }
    }

    /// The badges of the wires and the reasons beside them, each where it covers no box and no
    /// other badge.
    fn badges(&self, ui: &Ui, scene: &Scene, paths: &[Vec<Pos2>], boxes: &[Rect], frame: &Frame) {
        let painter = ui.painter();
        let readable = frame.zoom >= READABLE;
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
                rows.push((painter.layout(r.clone(), font, RED, 200.0 * frame.zoom.max(0.8)), RED));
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
                let colour = if line.reasons.is_empty() { type_colour(line.ty.as_deref()) } else { RED };
                painter.line_segment([p, r.clamp(p)], Stroke::new(1.0, colour));
            }
            taken.push(r);
            let edge = if line.reasons.is_empty() { EDGE } else { RED };
            painter.rect(r, 3.0 * frame.zoom, Color32::from_gray(26), Stroke::new(1.0, edge.gamma_multiply(0.7)), StrokeKind::Inside);
            let mut at = r.min + pad;
            for (g, colour) in rows {
                let next = at + Vec2::new(0.0, g.size().y);
                painter.galley(at, g, colour);
                at = next;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn node(&mut self, ui: &mut Ui, node: &Node, r: Rect, frame: &Frame, picked: bool, scene: &Scene, done: &mut Done) {
        if !r.expand(40.0).intersects(frame.rect) {
            return;
        }
        let z = frame.zoom;
        let readable = z >= READABLE;
        let id = ui.id().with(format!("{:?}", node.item));
        let whole = ui.interact(r, id, Sense::click_and_drag());
        let shift = ui.input(|i| i.modifiers.shift);
        if whole.clicked() || whole.drag_started() && !picked {
            done.0.push(Command::Pick { items: vec![node.item.clone()], add: shift && whole.clicked() });
        }
        if whole.dragged_by(PointerButton::Primary) && whole.drag_delta() != Vec2::ZERO {
            let by = whole.drag_delta() / z;
            // What is selected goes along. Seen from where it is now, so nothing jumps.
            let all = scene.nodes.iter().filter(|n| n.item == node.item || picked && self.moves_with(n, done));
            let moved: Vec<Command> = all.map(|n| Command::Move { item: n.item.clone(), to: [n.at[0] + by.x, n.at[1] + by.y] }).collect();
            done.0.extend(moved);
            done.0.push(Command::Look(Camera::At { at: frame.at.into(), zoom: z }));
        }
        if whole.double_clicked() {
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
        let (fill, header) = match node.item {
            _ if failed => (Color32::from_rgb(96, 24, 22), Color32::from_rgb(122, 30, 27)),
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
            _ if picked => Stroke::new(2.0, if node.faulty { RED } else { PICKED }),
            _ if node.faulty || failed || !node.known => Stroke::new(2.0, RED),
            _ if whole.hovered() => Stroke::new(1.0, Color32::from_gray(170)),
            _ => Stroke::new(1.0, EDGE),
        };
        painter.rect_stroke(r, corners, edge, StrokeKind::Middle);
        if picked {
            painter.rect_stroke(r.expand(2.5), corners, Stroke::new(1.5, PICKED.gamma_multiply(0.7)), StrokeKind::Outside);
        }
        if readable {
            self.inside(ui, node, r, frame, id, done);
        } else {
            collapsed(ui, node, r, frame);
        }
        for (ports, x, input) in [(&node.inputs, r.min.x, true), (&node.outputs, r.max.x, false)] {
            for p in ports {
                port(ui, p, Pos2::new(x, r.min.y + p.y * z), z, input, readable, r, id);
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
            if !ui.input(|i| i.key_pressed(Key::Escape)) && to != node.title && !to.is_empty() {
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
    fn inside(&mut self, ui: &mut Ui, node: &Node, r: Rect, frame: &Frame, id: Id, done: &mut Done) {
        let z = frame.zoom;
        let painter = ui.painter_at(r.expand(1.0));
        let at = |x: f32, y: f32| r.min + Vec2::new(x, y) * z;
        let mut x = PAD;
        if node.faulty || !node.known {
            painter.text(at(x, 12.5), Align2::LEFT_CENTER, "⚠", frame.font(TITLE), RED);
            x += 17.0;
        }
        painter.text(at(x, 12.5), Align2::LEFT_CENTER, &node.title, frame.font(TITLE), Color32::WHITE);
        let below = if node.known { WEAK } else { RED };
        painter.text(at(PAD, 27.0), Align2::LEFT_CENTER, &node.subtitle, frame.font(BODY), below);
        // The chips, from the right.
        let mut right = r.max.x - (PAD - 3.0) * z;
        let chips = node.kernel.iter().map(|k| (k, kernel_colour(k))).chain(node.chips.iter().map(|c| (c, WEAK)));
        for (text, colour) in chips.collect::<Vec<_>>().into_iter().rev() {
            let g = painter.layout_no_wrap(text.clone(), frame.font(CHIP), colour);
            let size = g.size() + Vec2::new(8.0, 2.0) * z;
            let chip = Rect::from_min_size(Pos2::new(right - size.x, r.min.y + 12.5 * z - size.y / 2.0), size);
            painter.rect(chip, 3.0 * z, Color32::from_black_alpha(110), Stroke::new(1.0, colour), StrokeKind::Inside);
            painter.galley(chip.min + Vec2::new(4.0, 1.0) * z, g, colour);
            right = chip.min.x - 4.0 * z;
        }
        if node.rebuilding {
            painter.text(Pos2::new(right, r.min.y + 12.5 * z), Align2::RIGHT_CENTER, "◔ rebuilding", frame.font(CHIP), super::GREEN);
        }
        let room = r.width() - 2.0 * PAD * z;
        for (said, colour) in node.failures.iter().map(|s| (s, Color32::WHITE)).chain(node.reasons.iter().map(|s| (s, RED))) {
            let g = painter.layout(said.text.clone(), frame.font(BODY), colour, room + 2.0);
            painter.galley(at(PAD, said.y), g, colour);
        }
        if matches!(node.item, Item::Node(_)) {
            for (ports, side, align) in [(&node.inputs, PAD, Align2::LEFT_CENTER), (&node.outputs, r.width() / z - PAD, Align2::RIGHT_CENTER)] {
                for p in ports {
                    let colour = match p.lack {
                        _ if !p.about.declared => RED,
                        Lack::Needed => RED,
                        Lack::OneOf => ORANGE,
                        Lack::Optional => knobs::DIM,
                        Lack::Nothing => TEXT,
                    };
                    painter.text(at(side, p.y), align, &p.about.name, frame.font(BODY), colour);
                }
            }
        }
        if let Some((y, what)) = &node.fold {
            let row = Rect::from_min_size(at(0.0, *y), Vec2::new(r.width(), ROW * z));
            let fold = ui.interact(row, id.with("fold"), Sense::click());
            let colour = if fold.hovered() { Color32::WHITE } else { knobs::DIM };
            painter.line_segment([row.left_top() + Vec2::new(PAD * z, 1.0), row.right_top() + Vec2::new(-PAD * z, 1.0)], Stroke::new(1.0, Color32::from_gray(58)));
            let mark = if node.folded { "⏵" } else { "⏷" };
            painter.text(at(PAD, y + ROW / 2.0 + 1.0), Align2::LEFT_CENTER, format!("{mark} {what}"), frame.font(CHIP), colour);
            if fold.clicked() {
                done.0.push(Command::Fold { item: node.item.clone(), on: !node.folded });
            }
        }
        for k in &node.knobs {
            let rect = Rect::from_min_size(at(PAD - crate::scene::MARK, k.y), Vec2::new(r.width() - (2.0 * PAD - crate::scene::MARK) * z, KNOB * z));
            let row = knobs::Row {
                mark: "",
                value: k.value,
                default: k.decl.as_ref().map(|d| d.default),
                name: &k.name,
                doc: k.decl.as_ref().map_or("", |d| d.doc),
                modes: k.decl.as_ref().map_or(&[], |d| d.modes),
                refused: &k.refused,
            };
            let (set, bad) = knobs::at(ui, rect, id.with(("knob", &k.name)), &row, z);
            if let (Some(set), Item::Node(id)) = (set, &node.item) {
                done.edit(Edit::SetKnob { id: id.clone(), knob: k.name.clone(), value: set.value() });
            }
            let mut y = k.y + KNOB;
            for reason in &k.refused {
                let g = painter.layout(reason.clone(), frame.font(BODY), RED, room - crate::scene::MARK * z + 2.0);
                let high = g.size().y / z + 3.0;
                painter.galley(at(PAD, y), g, RED);
                y += high;
            }
            if let Some(bad) = bad {
                let g = painter.layout(bad, frame.font(BODY), RED, room);
                let under = Rect::from_min_size(at(PAD, k.y + KNOB), g.size()).expand(2.0);
                painter.rect_filled(under, 2.0, Color32::BLACK);
                painter.galley(at(PAD, k.y + KNOB), g, RED);
            }
        }
        for (f, y) in &node.fields {
            let colour = if f.given { knobs::BRIGHT } else { knobs::DIM };
            painter.text(at(PAD, y + 7.5), Align2::LEFT_CENTER, &f.name, frame.font(BODY), colour);
            painter.text(at(r.width() / z - PAD, y + 7.5), Align2::RIGHT_CENTER, crate::scene::number(f.value), frame.font(BODY), colour);
        }
    }
}

/// A node too small for its inside: its id and component, as large as can be read.
fn collapsed(ui: &Ui, node: &Node, r: Rect, frame: &Frame) {
    let painter = ui.painter_at(r);
    let size = (TITLE * frame.zoom).max(10.0);
    let room = (r.width() - 9.0).max(1.0);
    // One row of it, cut where it ends.
    let row = |text: &str, size: f32, colour: Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.into(), FontId::proportional(size), colour);
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        painter.layout_job(job)
    };
    let colour = if node.faulty || !node.known { RED } else { Color32::WHITE };
    let title = if node.faulty || !node.known { format!("⚠ {}", node.title) } else { node.title.clone() };
    let g = row(&title, size, colour);
    let mut at = r.min + Vec2::new(5.0, 3.0);
    let high = g.size().y;
    painter.galley(at, g, colour);
    at.y += high;
    let texts = node.failures.iter().chain(&node.reasons).map(|s| (s.text.as_str(), RED));
    for (text, colour) in [(node.subtitle.as_str(), WEAK)].into_iter().chain(texts) {
        let wrapped = colour == RED && text != node.subtitle;
        let small = (size - 1.0).max(9.5);
        let g = if wrapped { painter.layout(text.into(), FontId::proportional(small), colour, room) } else { row(text, small, colour) };
        let high = g.size().y;
        if !wrapped && at.y + high > r.max.y + 1.0 {
            continue;
        }
        painter.galley(at, g, colour);
        at.y += high;
    }
}

/// A port's dot.
#[allow(clippy::too_many_arguments)]
fn port(ui: &mut Ui, p: &crate::scene::Port, at: Pos2, z: f32, input: bool, readable: bool, r: Rect, id: Id) {
    let size = (4.5 * z).max(2.0);
    let colour = type_colour(p.about.ty.as_deref());
    let ring = match p.lack {
        _ if !p.about.declared => Some(RED),
        Lack::Nothing => None,
        Lack::Needed => Some(RED),
        Lack::Optional => Some(Color32::from_gray(130)),
        Lack::OneOf => Some(ORANGE),
    };
    match ring {
        Some(c) => {
            ui.painter().circle(at, size, BACK, Stroke::new((1.8 * z).max(1.0), c));
        }
        None => {
            ui.painter().circle(at, size, colour, Stroke::new(1.0, BACK));
        }
    }
    if readable {
        let row = match input {
            true => Rect::from_min_max(at - Vec2::new(size, 7.0 * z), Pos2::new(r.center().x, at.y + 7.0 * z)),
            false => Rect::from_min_max(Pos2::new(r.center().x, at.y - 7.0 * z), at + Vec2::new(size, 7.0 * z)),
        };
        if !p.about.name.is_empty() {
            ui.interact(row, id.with((input, &p.about.name)), Sense::hover()).on_hover_ui(|ui| port_tip(ui, &p.about));
        }
    }
}

/// A wire in its type's colour and its timing's style.
fn wire(ui: &Ui, line: &Line, path: &[Pos2], frame: &Frame, picked: bool, bright: bool) {
    let painter = ui.painter();
    let wrong = !line.reasons.is_empty();
    let colour = if wrong { RED } else { type_colour(line.ty.as_deref()) };
    let z = frame.zoom.clamp(0.6, 1.6);
    let wide = if picked || bright { 3.0 } else { 2.0 } * z;
    if picked {
        painter.add(Shape::line(path.to_vec(), Stroke::new(wide + 4.0, PICKED.gamma_multiply(0.45))));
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
        painter.add(Shape::convex_polygon(vec![tip, back + side, back - side], colour, Stroke::NONE));
    }
}
