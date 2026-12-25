//! The docks drawn: tabs dragged between them and the centre, dock sizes dragged, a collapsed
//! dock as a strip that shows it while the pointer is there, panes in windows of their own,
//! what the fullscreen shows.
use crate::ui::tip::Tip;
use egui::{Align, Align2, Area, Color32, Context, CursorIcon, DragAndDrop, FontId, Id, LayerId, Layout, Order, Popup, Pos2, Rect, Response, Sense, Stroke, StrokeKind, UiBuilder, Vec2, ViewportClass, ViewportCommand};

use super::{Ui, keys, panes::Pane};
use crate::{
    boundary::Change,
    command::{Command, Which},
    docks::{Group, Place, Side},
    editor::Editor,
};

/// Width of a collapsed or empty dock.
const STRIP: f32 = 12.0;
/// Between docks; dragged, it sizes them.
const GAP: f32 = 5.0;
/// A tab bar's height, beside the text's.
const BAR: f32 = 10.0;
/// How long the pointer rests on a strip before its dock is shown.
const PEEK_DELAY: f64 = 0.3;
/// The least a dock and the centre are drawn.
const LEAST: f32 = 90.0;
const DROP: Color32 = Color32::from_rgb(120, 170, 255);

/// What the docks keep of their own.
#[derive(Default)]
pub struct Docks {
    /// The collapsed dock shown while the pointer is on it.
    peek: Option<Side>,
    /// The strip the pointer rests on, and since when.
    resting: Option<(Side, f64)>,
    /// Where a tab dragged can be dropped, the topmost last.
    drops: Vec<(Rect, Place)>,
    /// Where a tab dragged goes among a group's: before the tab it is over the left half of,
    /// after the one it is over the right half of.
    tabs: Vec<(Rect, Group, usize, f32)>,
}

/// What is drawn of a pane's place.
#[derive(Clone, Copy, PartialEq)]
enum At {
    Centre,
    Group(Group),
    /// Of a dock shown while the pointer is on it.
    Peek(Group),
}

fn pane_viewport(p: Pane) -> egui::ViewportId {
    egui::ViewportId::from_hash_of(("pane", p))
}

/// A group in words.
/// What the hint over a collapsed dock (its strip, the dock peeked) says: the dock and the panes
/// it holds; the gestures are those the Keys table has for a strip.
pub fn collapsed(editor: &Editor, side: Side) -> super::hint::Under {
    let names: Vec<String> = side.groups().iter().flat_map(|g| &editor.docks.tabs(*g).panes).map(|p| editor.label(*p)).collect();
    let name = Side::ALL.iter().find(|s| s.0 == side).map_or("", |s| s.1);
    super::hint::Under::at(&[keys::At::Strip], format!("the {name} dock, collapsed: {}", names.join(", ")))
}

fn said(g: Group) -> &'static str {
    match g {
        Group::Left => "the left dock",
        Group::Right => "the right dock, upper",
        Group::RightLower => "the right dock, lower",
        Group::Bottom => "the bottom dock",
    }
}

/// The right-click menu of a pane's tab: everywhere else it can go, a value taken out of the View
/// back into it.
fn menu(editor: &mut Editor, r: &Response, p: Pane) {
    // Opened by what egui opens a context menu by.
    r.context_menu(|ui| {
        let now = editor.docks.place(p);
        for to in Place::ALL.into_iter().filter(|to| *to != now) {
            let text = match to {
                Place::Centre => "⛶ Show in the centre".to_string(),
                Place::Window => "↗ Open in a window of its own".into(),
                Place::Group(g) => format!("Move to {}", said(g)),
            };
            if ui.button(text).clicked() {
                editor.push(Command::Dock(p, to));
                ui.close();
            }
        }
        if let Some((open, output)) = editor.taken(p) {
            let back = Command::Around(Which::Id(open.id), Change::Pane { output: output.into(), place: None });
            if ui.button(super::tile::BACK_IN).clicked() {
                editor.push(back);
                ui.close();
            }
        }
    });
}

impl Ui {
    /// The centre and the docks around it.
    pub fn docks(&mut self, editor: &mut Editor, ui: &mut egui::Ui) {
        let all = ui.available_rect_before_wrap();
        ui.allocate_rect(all, Sense::hover());
        ui.painter().rect_filled(all, 0.0, ui.visuals().extreme_bg_color);
        let dragging = DragAndDrop::has_payload_of_type::<Pane>(ui.ctx());
        self.docks.drops.clear();
        self.docks.tabs.clear();
        let mut rest = all;
        let mut strips = vec![];
        // The bottom dock spans the width.
        for side in [Side::Bottom, Side::Left, Side::Right] {
            let d = &editor.docks;
            if d.is_empty(side) && !dragging {
                continue;
            }
            let (across, along) = match side {
                Side::Bottom => (all.height(), rest.height()),
                _ => (all.width(), rest.width()),
            };
            let size = (d.size(side) * across).min(along - LEAST).max(LEAST);
            let thin = d.is_empty(side) || d.collapsed(side);
            let rect = cut(&mut rest, side, if thin { STRIP } else { size });
            if thin {
                strips.push((side, rect, size));
            } else {
                let gap = cut(&mut rest, side, GAP);
                self.dock(editor, ui, side, rect, false);
                self.gap(editor, ui, side, gap, all);
            }
        }
        self.centre(editor, ui, rest);
        for (side, rect, size) in strips {
            self.strip(editor, ui, side, rect);
            if self.docks.peek == Some(side) {
                self.peek(editor, ui.ctx(), side, rect, size);
            }
        }
        if dragging {
            self.drop(editor, ui.ctx(), all);
        }
    }

    /// The gap beside a dock, dragged to size it.
    fn gap(&mut self, editor: &mut Editor, ui: &egui::Ui, side: Side, gap: Rect, all: Rect) {
        let (r, to) = sizer(ui, gap, Id::new(("dock size", side)), side != Side::Bottom);
        let r = r.tip(super::hint::lines(keys::On::Panes, &[keys::At::Gap]));
        if keys::SIZE_DOCK.dragged(&r)
            && let Some(to) = to
        {
            let share = match side {
                Side::Left => (to.min.x - all.min.x) / all.width(),
                Side::Right => (all.max.x - to.max.x) / all.width(),
                Side::Bottom => (all.max.y - to.max.y) / all.height(),
            };
            editor.push(Command::DockSize(side, share));
        }
    }

    /// A dock's groups of tabs.
    fn dock(&mut self, editor: &mut Editor, ui: &mut egui::Ui, side: Side, rect: Rect, peek: bool) {
        let at = |g| if peek { At::Peek(g) } else { At::Group(g) };
        let full: Vec<Group> = side.groups().iter().copied().filter(|g| !editor.docks.tabs(*g).panes.is_empty()).collect();
        let cut_at = rect.min.y + rect.height() * editor.docks.split();
        let (mut upper, mut lower) = rect.split_top_bottom_at_y(cut_at.clamp(rect.min.y, rect.max.y));
        match full.as_slice() {
            [a, b] => {
                (upper.max.y, lower.min.y) = (upper.max.y - GAP / 2.0, lower.min.y + GAP / 2.0);
                let gap = Rect::from_min_max(upper.left_bottom(), lower.right_top());
                self.group(editor, ui, at(*a), upper);
                self.group(editor, ui, at(*b), lower);
                let (r, to) = sizer(ui, gap, Id::new(("dock split", peek)), false);
                let r = r.tip(super::hint::lines(keys::On::Panes, &[keys::At::Gap]));
                if keys::SIZE_DOCK.dragged(&r)
                    && let Some(to) = to
                {
                    editor.push(Command::Split((to.center().y - rect.min.y) / rect.height().max(1.0)));
                }
            }
            [a] => {
                self.group(editor, ui, at(*a), rect);
                // Of a dock that can be split, the other group's part takes a tab too.
                if let [_, _] = side.groups() {
                    self.docks.drops.pop();
                    let halves = [upper, lower];
                    self.docks.drops.extend(side.groups().iter().zip(halves).map(|(g, r)| (r, Place::Group(*g))));
                }
            }
            _ => {}
        }
    }

    /// The centre: one pane, or room for one.
    fn centre(&mut self, editor: &mut Editor, ui: &mut egui::Ui, rect: Rect) {
        if editor.docks.centre.is_some() {
            self.group(editor, ui, At::Centre, rect);
            return;
        }
        self.docks.drops.push((rect, Place::Centre));
        ui.painter().rect_filled(rect, 0.0, ui.visuals().panel_fill);
        let hint = "Drag a pane's tab here";
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, hint, FontId::proportional(16.0), ui.visuals().weak_text_color());
    }

    /// A tab bar and the pane in front.
    fn group(&mut self, editor: &mut Editor, ui: &mut egui::Ui, at: At, rect: Rect) {
        ui.painter().rect_filled(rect, 0.0, ui.visuals().panel_fill);
        let (panes, front) = match at {
            At::Centre => (editor.docks.centre.into_iter().collect(), 0),
            At::Group(g) | At::Peek(g) => {
                let t = editor.docks.tabs(g);
                (t.panes.clone(), t.front)
            }
        };
        let Some(&shown) = panes.get(front) else { return };
        let high = ui.text_style_height(&egui::TextStyle::Button) + BAR;
        let top = Rect::from_min_max(rect.min + Vec2::new(4.0, 2.0), Pos2::new(rect.max.x - 4.0, rect.min.y + 2.0 + high));
        let salt = match at {
            At::Centre => "centre",
            At::Group(g) | At::Peek(g) => g.name(),
        };
        let builder = UiBuilder::new().id_salt(("bar", salt)).max_rect(top).layout(Layout::right_to_left(Align::Center));
        let mut bar = ui.new_child(builder);
        bar.set_clip_rect(rect.intersect(ui.clip_rect()));
        self.buttons(editor, &mut bar, at, shown);
        let mut tabs = vec![];
        bar.with_layout(Layout::left_to_right(Align::Center), |ui| {
            egui::ScrollArea::horizontal().id_salt("tabs").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                for (i, p) in panes.iter().enumerate() {
                    let r = tab(editor, ui, *p, i == front).intersect(ui.clip_rect());
                    tabs.push(r);
                }
            });
        });
        let body = Rect::from_min_max(Pos2::new(rect.min.x, top.max.y + 1.0), rect.max);
        ui.painter().hline(rect.x_range(), body.min.y - 0.5, Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color));
        let place = match at {
            // Over the centre a pane gets a window of its own, not on the bar its tab is on.
            At::Centre => Place::Window,
            At::Group(g) | At::Peek(g) => Place::Group(g),
        };
        if at == At::Centre {
            self.docks.drops.push((body, place));
        } else {
            self.docks.drops.push((rect, place));
        }
        if let At::Group(g) | At::Peek(g) = at {
            for (i, r) in tabs.into_iter().enumerate() {
                let (left, right) = r.split_left_right_at_fraction(0.5);
                self.docks.tabs.extend([(left, g, i, r.min.x), (right, g, i + 1, r.max.x)]);
            }
        }
        let under = match at {
            At::Peek(g) => Some(collapsed(editor, g.side())),
            _ => None,
        };
        self.pane(editor, ui, shown, body, under.as_ref());
    }

    /// What a group offers at its right.
    fn buttons(&mut self, editor: &mut Editor, ui: &mut egui::Ui, at: At, shown: Pane) {
        match at {
            At::Centre => {}
            At::Peek(g) => {
                if ui.small_button("📌").tip("keep this dock open").clicked() {
                    editor.push(Command::Collapse(g.side(), false));
                    self.docks.peek = None;
                }
            }
            At::Group(g) => {
                let arrow = match g.side() {
                    Side::Left => "◀",
                    Side::Right => "▶",
                    Side::Bottom => "⏷",
                };
                // Once for a dock.
                let first = g.side().groups().iter().find(|g| !editor.docks.tabs(**g).panes.is_empty()) == Some(&g);
                if first && ui.small_button(arrow).tip("collapse this dock to a strip (resting on the strip shows it)").clicked() {
                    editor.push(Command::Collapse(g.side(), true));
                }
            }
        }
        if ui.small_button("↗").tip(format!("{} in a window of its own", editor.title(shown))).clicked() {
            editor.push(Command::Dock(shown, Place::Window));
        }
    }

    /// A pane in `rect`.
    /// `under`: what the hint line along it says where nothing in it is marked (a peeked dock).
    fn pane(&mut self, editor: &mut Editor, ui: &mut egui::Ui, p: Pane, rect: Rect, under: Option<&super::hint::Under>) {
        let about = p.about();
        let inner = if about.bare { rect } else { rect.shrink2(Vec2::new(6.0, 4.0)) };
        // Of one id wherever it is: what it keeps (scrolled, focused) goes along.
        let mut child = ui.new_child(UiBuilder::new().id(Id::new(("pane", p))).max_rect(inner).layout(Layout::top_down(Align::Min)));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        (about.draw)(self, editor, &mut child, p);
        // What is marked under the pointer (its own place of the Keys table): the hint line along
        // the pane; else `under`, of the panes' place.
        if editor.hints {
            super::hint::draw(&child, rect, keys::On::Panes, under);
        }
        // Pressed in, where nothing lies over it, it is the active pane.
        let pressed = ui.input(|i| i.pointer.any_pressed().then_some(i.pointer.press_origin()).flatten());
        if pressed.is_some_and(|at| rect.contains(at) && ui.ctx().layer_id_at(at) == Some(ui.layer_id())) {
            editor.view.active = Some(p);
        }
    }

    /// A collapsed dock, or an empty one while a tab is dragged.
    fn strip(&mut self, editor: &mut Editor, ui: &mut egui::Ui, side: Side, rect: Rect) {
        let empty = editor.docks.is_empty(side);
        let r = ui.interact(rect, Id::new(("strip", side)), Sense::click());
        let visuals = if r.hovered() { ui.visuals().widgets.hovered } else { ui.visuals().widgets.inactive };
        ui.painter().rect_filled(rect, 0.0, if r.hovered() { visuals.bg_fill } else { ui.visuals().panel_fill });
        if !empty {
            let mark = match side {
                Side::Left => "▶",
                Side::Right => "◀",
                Side::Bottom => "⏶",
            };
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, mark, FontId::proportional(9.0), visuals.fg_stroke.color);
        }
        self.docks.drops.push((rect, Place::Group(editor.docks.main(side))));
        let dragging = DragAndDrop::has_any_payload(ui.ctx());
        if empty || dragging || !r.hovered() {
            self.docks.resting.take_if(|(s, _)| *s == side);
            return;
        }
        if keys::OPEN_DOCK.clicked_at_all(&r) {
            editor.push(Command::Collapse(side, false));
            (self.docks.peek, self.docks.resting) = (None, None);
            return;
        }
        let now = ui.input(|i| i.time);
        match self.docks.resting {
            Some((s, since)) if s == side => {
                if now - since >= PEEK_DELAY {
                    self.docks.peek = Some(side);
                }
            }
            _ => self.docks.resting = Some((side, now)),
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(PEEK_DELAY / 3.0));
        r.tip(collapsed(editor, side).words(keys::On::Panes, egui::Modifiers::NONE));
    }

    /// A collapsed dock shown over the rest until the pointer leaves it.
    fn peek(&mut self, editor: &mut Editor, ctx: &Context, side: Side, strip: Rect, size: f32) {
        if !editor.docks.collapsed(side) {
            self.docks.peek = None;
            return;
        }
        let area = match side {
            Side::Left => Rect::from_min_size(strip.min, Vec2::new(size, strip.height())),
            Side::Right => Rect::from_min_max(Pos2::new(strip.max.x - size, strip.min.y), strip.max),
            Side::Bottom => Rect::from_min_max(Pos2::new(strip.min.x, strip.max.y - size), strip.max),
        };
        Area::new(Id::new(("peek", side))).order(Order::Foreground).fixed_pos(area.min).constrain(false).show(ctx, |ui| {
            ui.set_min_size(area.size());
            ui.set_max_size(area.size());
            // Nothing under it gets what is done on it.
            ui.interact(area, Id::new(("peek back", side)), Sense::click_and_drag());
            self.dock(editor, ui, side, area, true);
            ui.painter().rect_stroke(area, 0.0, ui.visuals().window_stroke, StrokeKind::Inside);
        });
        let hold = DragAndDrop::has_any_payload(ctx) || Popup::is_any_open(ctx) || editor.asked.is_some() || ctx.input(|i| i.pointer.any_down());
        let inside = ctx.pointer_latest_pos().is_some_and(|p| area.union(strip).expand(4.0).contains(p));
        if !inside && !hold {
            self.docks.peek = None;
        }
    }

    /// The tab dragged: where it would go, and there when it is let go.
    fn drop(&mut self, editor: &mut Editor, ctx: &Context, all: Rect) {
        let Some(p) = DragAndDrop::payload::<Pane>(ctx).map(|p| *p) else { return };
        let Some(at) = ctx.pointer_latest_pos() else { return };
        let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("tab dragged")));
        // Over a tab bar: a place among its tabs, marked by a bar where it goes.
        if let Some(&(r, g, i, x)) = self.docks.tabs.iter().find(|t| t.0.contains(at)) {
            painter.vline(x, r.y_range(), Stroke::new(3.0, DROP));
            if ctx.input(|i| i.pointer.any_released()) {
                DragAndDrop::clear_payload(ctx);
                editor.push(Command::Tab(p, g, i));
            }
            return;
        }
        let to = self.docks.drops.iter().rev().find(|d| d.0.contains(at)).copied();
        // Out of the window is a window of its own too.
        let to = to.or_else(|| (!ctx.content_rect().contains(at)).then_some((all, Place::Window)));
        if let Some((rect, place)) = to.filter(|t| t.1 != editor.docks.place(p)) {
            painter.rect_stroke(rect.shrink(1.0), 2.0, Stroke::new(2.0, DROP), StrokeKind::Inside);
            let text = match place {
                Place::Centre => format!("{}: in the centre", editor.label(p)),
                Place::Window => format!("{}: a window of its own", editor.label(p)),
                Place::Group(g) => format!("{}: {}", editor.label(p), said(g)),
            };
            let g = painter.layout_no_wrap(text, FontId::proportional(13.0), Color32::WHITE);
            let back = Rect::from_min_size(at + Vec2::new(14.0, 10.0), g.size() + Vec2::new(10.0, 6.0));
            let back = back.translate(Vec2::new((all.max.x - back.max.x).min(0.0), (all.max.y - back.max.y).min(0.0)));
            painter.rect_filled(back, 3.0, Color32::from_black_alpha(220));
            painter.galley(back.min + Vec2::new(5.0, 3.0), g, Color32::WHITE);
        }
        if ctx.input(|i| i.pointer.any_released()) {
            DragAndDrop::clear_payload(ctx);
            if let Some((_, place)) = to {
                editor.push(Command::Dock(p, place));
            }
        }
    }

    /// The panes in windows of their own; closing one docks its pane.
    pub fn windows(&mut self, editor: &mut Editor, ctx: &Context, flying: bool) {
        // The pane shown fullscreen is shown there alone.
        let alone = editor.alone();
        for t in editor.docks.windows.clone().into_iter().filter(|t| alone != Some(t.pane)) {
            let id = pane_viewport(t.pane);
            let about = t.pane.about();
            let builder = crate::icon::viewport(&format!("MultiRenderer: {}", editor.title(t.pane))).with_inner_size(about.window);
            if editor.to_focus == Some(t.pane) {
                ctx.send_viewport_cmd_to(id, ViewportCommand::Focus);
            }
            ctx.show_viewport_immediate(id, builder, |ui, class| {
                let mut back = false;
                if class == ViewportClass::Immediate {
                    keys::shortcuts(editor, ui.ctx(), flying);
                    back = ui.input(|i| i.viewport().close_requested());
                } else {
                    ui.set_min_size(about.window.map(|s| s * 0.5).into());
                }
                let all = ui.available_rect_before_wrap();
                let all = if class == ViewportClass::Immediate { ui.max_rect().union(all) } else { all };
                ui.allocate_rect(all, Sense::hover());
                ui.painter().rect_filled(all, 0.0, ui.visuals().panel_fill);
                let high = ui.text_style_height(&egui::TextStyle::Button) + BAR;
                let (top, body) = all.split_top_bottom_at_y(all.min.y + high);
                let mut bar = ui.new_child(UiBuilder::new().id_salt("bar").max_rect(top.shrink2(Vec2::new(6.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
                let r = bar.add(egui::Label::new(egui::RichText::new(editor.label(t.pane)).strong()).sense(Sense::click()));
                menu(editor, &r, t.pane);
                back |= bar.small_button("↙").tip(format!("back into {}", said(t.back))).clicked();
                if back {
                    editor.push(Command::Dock(t.pane, Place::Group(t.back)));
                }
                self.pane(editor, ui, t.pane, body, None);
                if self.asks_in(ui.ctx(), t.pane == Pane::GRAPH) {
                    self.asked(editor, ui, t.pane == Pane::GRAPH);
                }
            });
        }
        editor.to_focus = None;
    }

    /// The active pane alone, else the centre's.
    pub(crate) fn alone(&mut self, editor: &mut Editor, ui: &mut egui::Ui) {
        let all = ui.available_rect_before_wrap();
        ui.allocate_rect(all, Sense::hover());
        ui.painter().rect_filled(all, 0.0, ui.visuals().panel_fill);
        if let Some(p) = editor.alone() {
            self.pane(editor, ui, p, all, None);
        }
    }
}

/// Takes `size` off `rest` at `side`.
fn cut(rest: &mut Rect, side: Side, size: f32) -> Rect {
    let at = match side {
        Side::Left => rest.min.x + size,
        Side::Right => rest.max.x - size,
        Side::Bottom => rest.max.y - size,
    };
    let (taken, left) = match side {
        Side::Left => rest.split_left_right_at_x(at),
        Side::Right => {
            let (a, b) = rest.split_left_right_at_x(at);
            (b, a)
        }
        Side::Bottom => {
            let (a, b) = rest.split_top_bottom_at_y(at);
            (b, a)
        }
    };
    *rest = left;
    taken
}

/// What is dragged to size what is beside it, and where it is dragged to: held where it was
/// taken.
fn sizer(ui: &egui::Ui, rect: Rect, id: Id, sideways: bool) -> (Response, Option<Rect>) {
    let r = ui.interact(rect, id, Sense::drag()).on_hover_cursor(if sideways { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical });
    if r.hovered() || r.dragged() {
        ui.painter().rect_filled(rect, 0.0, ui.visuals().widgets.hovered.bg_fill);
    }
    let held = id.with("held");
    let at = r.interact_pointer_pos();
    if let Some(at) = at.filter(|_| r.drag_started()) {
        ui.data_mut(|d| d.insert_temp(held, rect.center() - at));
    }
    let to = at.zip(ui.data(|d| d.get_temp::<Vec2>(held))).map(|(at, held)| Rect::from_center_size(at + held, rect.size()));
    (r, to)
}

/// A pane's tab.
/// A pane's tab; where it is.
fn tab(editor: &mut Editor, ui: &mut egui::Ui, p: Pane, front: bool) -> Rect {
    let r = ui.add(egui::Button::selectable(front, editor.label(p)).sense(Sense::click_and_drag()));
    if r.clicked() && !front {
        editor.push(Command::Front(p));
    }
    if keys::MOVE_PANE.started(&r) {
        DragAndDrop::set_payload(ui.ctx(), p);
    }
    menu(editor, &r, p);
    let rect = r.rect;
    if !DragAndDrop::has_any_payload(ui.ctx()) {
        let (said, _) = keys::here(keys::On::Panes, &[keys::At::Tab], egui::Modifiers::NONE);
        r.tip(format!("{}\n\n{}", p.about().doc, said.join("\n")));
    }
    rect
}
