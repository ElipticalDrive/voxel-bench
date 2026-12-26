//! A value's row, the same wherever values are listed: a mark | the value | its name.
use crate::ui::tip::Tip;
use egui::{Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2};
use mr_core::{KnobDecl, Mode, Spacing};

use super::keys;
use crate::{
    boundary,
    explain::{Key, look},
    values::number,
};

/// The font size of a row's words.
pub(super) const BODY: f32 = 12.5;
/// A knob's row: its height, its mark's, its value's and its slider's widths (a slider's where the
/// knob declares a range).
pub const KNOB: f32 = 21.0;
pub(super) const MARK: f32 = 5.0;
pub const VALUE: f32 = 64.0;
const SLIDER: f32 = 56.0;
/// The width of a mark that says who sets a value.
const MARKED: f32 = 20.0;

pub(crate) const BRIGHT: Color32 = Color32::from_gray(235);
pub(crate) const DIM: Color32 = Color32::from_gray(140);

/// A value to list.
pub struct Row<'a> {
    /// Who sets it, where that differs, and in words; whether a click on it changes that.
    pub mark: &'a str,
    pub marked: &'a str,
    pub switch: bool,
    pub value: f64,
    /// Of several whose values differ, `value` the first's: that one taken sets it on them all.
    pub differ: bool,
    /// `None`: none is declared.
    pub default: Option<f64>,
    pub name: &'a str,
    pub doc: &'a str,
    pub modes: &'a [Mode],
    /// Its declaration, where it is a declared knob: a slider over its range where it declares
    /// one, walked as it says ([`KnobDecl::spacing`]), and the numbers it takes.
    pub decl: Option<&'a KnobDecl>,
    /// Why the value is refused.
    pub refused: &'a [String],
}

impl<'a> Row<'a> {
    /// A row of the boundary.
    pub fn of(row: &'a boundary::Row) -> Row<'a> {
        Row {
            mark: row.by.map_or("", |b| b.mark()),
            marked: row.by.map_or("", |b| b.doc()),
            switch: row.other.is_some(),
            ..Row::declared(&row.name, row.value, row.decl.as_ref(), &row.refused)
        }
    }

    /// The row of `name`, declared as `decl`: the one way a knob is listed, whoever declares it.
    pub fn declared(name: &'a str, value: f64, decl: Option<&'a KnobDecl>, refused: &'a [String]) -> Row<'a> {
        Row {
            mark: "",
            marked: "",
            switch: false,
            value,
            differ: false,
            default: decl.map(|d| d.default_value()),
            name,
            doc: decl.map_or("", |d| d.doc),
            modes: decl.map_or(&[], |d| d.modes),
            decl,
            refused,
        }
    }
}

/// What was done at a row.
#[derive(Default)]
pub struct Did {
    pub set: Option<Set>,
    /// The mark was clicked.
    pub mark: bool,
    /// Why what is typed is none.
    pub bad: Option<String>,
}

/// A value set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Set {
    To(f64),
    /// Taken out: its declared default again.
    Default,
}

impl Set {
    /// As an edit's value.
    pub fn value(self) -> Option<f64> {
        match self {
            Set::To(v) => Some(v),
            Set::Default => None,
        }
    }
}

/// What is being typed into a value.
#[derive(Clone)]
struct Typing {
    text: String,
    /// The value it was started from.
    of: f64,
    /// Why what was typed is none.
    bad: Option<String>,
    /// Not yet given the keyboard.
    fresh: bool,
}

/// Whether the modes are off and on.
fn tick(modes: &[Mode]) -> bool {
    modes.len() == 2 && ["off", "on"].iter().zip([0.0, 1.0]).all(|(n, v)| modes.iter().any(|m| m.name == *n && m.value == v))
}

/// The tip of a slider over the range of `decl`, with its step where it has one.
pub fn slider_tip(decl: &KnobDecl) -> String {
    let (low, high) = decl.range.unwrap_or_default();
    let step = if decl.step > 0.0 { format!(" in steps of {}", number(decl.step)) } else { String::new() };
    format!("drag over its range, {} to {}{step}; a value typed may lie outside it", number(low), number(high))
}

/// The value a slider over `decl`'s range sets at `place` (0 its left end, 1 its right): the
/// core's walk over the range ([`KnobDecl::at`]), a stepped knob's value on its steps as it is,
/// any other in steps of a power of ten, a hundredth of the range (spaced evenly) or of the value (spaced
/// in ratio) or finer; none without a range.
pub fn slid(decl: &KnobDecl, place: f64) -> Option<f64> {
    let ((low, high), v) = (decl.range?, decl.at(place)?);
    let span = match decl.spacing {
        Spacing::Linear => high - low,
        Spacing::Logarithmic => v,
    };
    let step = 10f64.powf((span / 100.0).log10().floor());
    let snapped = match () {
        _ if decl.step > 0.0 || !(step.is_finite() && step > 0.0) => v,
        _ if step < 1.0 => (v * (1.0 / step).round()).round() / (1.0 / step).round(),
        _ => (v / step).round() * step,
    };
    Some(snapped.clamp(low, high))
}

/// Where a slider over `decl`'s range draws `value`: its place in the range, a value outside it
/// at the end it is past.
pub fn slider_place(decl: &KnobDecl, value: f64) -> f64 {
    let place = decl.place(value).unwrap_or(0.0);
    if place.is_nan() { 0.0 } else { place.clamp(0.0, 1.0) }
}

/// A slider over the range of `decl` in `track` ([`slid`]): the value is set where a drag ends
/// or a click falls; while dragged it shows where. A value outside the range is drawn at the end
/// it is past, never changed by being drawn.
fn slider(ui: &mut Ui, painter: &egui::Painter, track: Rect, id: Id, value: f64, decl: &KnobDecl, scale: f32) -> Option<Set> {
    let r = ui.interact(track, id, Sense::click_and_drag());
    decl.range?;
    let at = |x: f32| slid(decl, ((x - track.min.x) / track.width()).clamp(0.0, 1.0) as f64).unwrap_or(value);
    let pointer = r.interact_pointer_pos().map(|p| at(p.x));
    let held = ui.data(|d| d.get_temp::<f64>(id));
    if let (true, Some(v)) = (r.dragged(), pointer) {
        ui.data_mut(|d| d.insert_temp(id, v));
    }
    let mut set = None;
    if r.drag_stopped() || r.clicked() {
        ui.data_mut(|d| d.remove::<f64>(id));
        set = pointer.or(held).filter(|v| *v != value).map(Set::To);
    }
    let lit = r.hovered() || r.dragged();
    let shown = if r.dragged() { pointer.or(held).unwrap_or(value) } else { value };
    let y = track.center().y;
    let ends = [Pos2::new(track.min.x + 3.0 * scale, y), Pos2::new(track.max.x - 3.0 * scale, y)];
    painter.line_segment(ends, Stroke::new(2.0 * scale, Color32::from_gray(if lit { 120 } else { 62 })));
    let t = slider_place(decl, shown) as f32;
    painter.circle_filled(ends[0].lerp(ends[1], t), 3.5 * scale, if lit { BRIGHT } else { DIM });
    r.tip(slider_tip(decl));
    set
}

/// The row in the flow of `ui`, the reasons under it.
pub fn row(ui: &mut Ui, id: Id, row: &Row) -> Option<Set> {
    let scale = super::text_scale(ui);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), KNOB * scale), Sense::hover());
    let did = at(ui, rect, id, row, scale);
    for r in row.refused.iter().chain(&did.bad) {
        ui.horizontal(|ui| {
            ui.add_space(MARK);
            ui.add(egui::Label::new(RichText::new(r).size(BODY * scale).color(look(Key::RowRefused).words)).wrap());
        });
    }
    did.set
}

/// The row in `rect`, `scale` times as large as elsewhere.
pub fn at(ui: &mut Ui, rect: Rect, id: Id, row: &Row, scale: f32) -> Did {
    let font = FontId::proportional(BODY * scale);
    let painter = ui.painter_at(rect);
    let changed = row.differ || row.default.is_none_or(|d| d != row.value);
    let colour = match () {
        _ if !row.refused.is_empty() => look(Key::RowRefused).words,
        _ if changed => look(Key::KnobChanged).words,
        _ => look(Key::KnobDefault).words,
    };
    let left = rect.min.x + if row.mark.is_empty() { MARK } else { MARKED } * scale;
    let mut mark = false;
    if !row.mark.is_empty() {
        let place = Rect::from_min_max(rect.min, Pos2::new(left, rect.max.y));
        let r = ui.interact(place, id.with("mark"), if row.switch { Sense::click() } else { Sense::hover() });
        let colour = if row.switch && r.hovered() { BRIGHT } else { Color32::from_gray(if row.switch { 190 } else { 95 }) };
        painter.text(place.center(), Align2::CENTER_CENTER, row.mark, font.clone(), colour);
        mark = row.switch && keys::SWITCH.clicked(&r);
        r.tip_ui(|ui| {
            ui.label(row.marked);
            if row.switch {
                ui.weak("a click changes who sets it");
            }
        });
    }
    if ui.rect_contains_pointer(rect) {
        let marked = !row.mark.is_empty() && ui.rect_contains_pointer(Rect::from_min_max(rect.min, Pos2::new(left, rect.max.y)));
        super::hint::row(ui, row.name, marked);
        super::explain::point(ui, Some(crate::explain::Pointed::Said(crate::explain::row(row))));
    }
    let field = Rect::from_min_max(Pos2::new(left, rect.min.y + 1.5 * scale), Pos2::new(left + VALUE * scale, rect.max.y - 1.5 * scale));
    let mut named = Rect::from_min_max(Pos2::new(field.max.x + 6.0 * scale, rect.min.y), rect.max);
    let mut slid = None;
    if let Some(decl) = row.decl.filter(|d| d.range.is_some()) {
        let track = Rect::from_min_max(named.min, Pos2::new(named.min.x + SLIDER * scale, named.max.y));
        named.min.x = track.max.x + 6.0 * scale;
        slid = slider(ui, &painter, track, id.with("slider"), row.value, decl, scale);
    }
    painter.text(named.left_center(), Align2::LEFT_CENTER, row.name, font.clone(), if changed { BRIGHT } else { DIM });
    let name = ui.interact(named, id.with("name"), Sense::click());
    let name = name.tip_ui(|ui| {
        ui.strong(row.name);
        if !row.doc.is_empty() {
            ui.label(row.doc);
        }
        match row.default {
            Some(d) => ui.weak(format!("default {}", row.modes.iter().find(|m| m.value == d).map_or(number(d), |m| m.name.into()))),
            None => ui.weak("not declared"),
        };
    });
    let mut set = slid;
    let mut bad = None;
    let typing = ui.data(|d| d.get_temp::<Typing>(id)).filter(|t| t.of == row.value);
    let mut value = None;
    if let Some(mut t) = typing {
        let red = t.bad.is_some() && !t.fresh;
        let edit = TextEdit::singleline(&mut t.text)
            .id(id.with("typed"))
            .font(font)
            .text_color(if red { look(Key::RowRefused).words } else { BRIGHT })
            .margin(Vec2::new(4.0, 1.0) * scale)
            .desired_width(field.width())
            .background_color(Color32::from_gray(12));
        let r = ui.put(field, edit);
        if t.fresh {
            t.fresh = false;
            r.request_focus();
            let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(t.text.chars().count()));
            let mut state = egui::text_edit::TextEditState::load(ui.ctx(), r.id).unwrap_or_default();
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), r.id);
        }
        if r.gained_focus() || r.changed() {
            t.bad = None;
        }
        let mut done = false;
        if r.lost_focus() {
            let cancelled = ui.input(|i| keys::CANCEL.pressed(i));
            match t.text.trim().parse::<f64>() {
                _ if cancelled => done = true,
                Ok(v) if !v.is_nan() => {
                    // The value shown says something only where it is taken for several.
                    let taken = row.differ && ui.input(|i| keys::TAKE.pressed(i));
                    set = (v != row.value || taken).then_some(Set::To(v));
                    done = true;
                }
                _ => t.bad = Some(format!("`{}` is not a number", t.text.trim())),
            }
        }
        bad.clone_from(&t.bad);
        ui.data_mut(|d| match done {
            true => d.remove::<Typing>(id),
            false => drop(d.insert_temp(id, t)),
        });
    } else {
        let r = ui.interact(field, id.with("value"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let edge = if r.hovered() { Color32::from_gray(120) } else { Color32::from_gray(62) };
        let round = CornerRadius::same((3.0 * scale) as u8);
        painter.rect(field, round, Color32::from_gray(20), Stroke::new(1.0, edge), StrokeKind::Inside);
        let inner = field.shrink2(Vec2::new(5.0, 0.0) * scale);
        let inside = painter.with_clip_rect(inner.intersect(ui.clip_rect()));
        // Text too wide for its field is drawn smaller.
        let room = inner.width() - if row.modes.is_empty() || tick(row.modes) { 0.0 } else { 9.0 * scale };
        let fitted = |text: &str| {
            let wide = painter.layout_no_wrap(text.into(), font.clone(), colour).size().x;
            FontId::proportional(font.size * (room / wide).clamp(0.6, 1.0))
        };
        let mode = row.modes.iter().find(|m| m.value == row.value);
        if tick(row.modes) {
            let on = row.value == 1.0;
            inside.text(inner.left_center(), Align2::LEFT_CENTER, if on { "☑ on" } else { "☐ off" }, font, colour);
            if keys::TYPE.clicked_at_all(&r) {
                set = Some(Set::To(1.0 - row.value));
            }
        } else {
            // A stepped knob shows the value its code reads, on its steps.
            let read = row.decl.map_or(row.value, |d| d.rounded(row.value));
            let text = mode.map_or_else(|| number(read), |m| m.name.to_string());
            inside.text(inner.left_center(), Align2::LEFT_CENTER, &text, fitted(&text), colour);
            if !row.modes.is_empty() {
                let at = inner.right_center();
                let d = 3.0 * scale;
                let down = vec![at + Vec2::new(-2.0 * d, -d * 0.6), at + Vec2::new(0.0, -d * 0.6), at + Vec2::new(-d, d * 0.7)];
                painter.add(egui::Shape::convex_polygon(down, DIM, Stroke::NONE));
                egui::Popup::menu(&r).show(|ui| {
                    for m in row.modes {
                        if ui.selectable_label(m.value == row.value, m.name).clicked() && (m.value != row.value || row.differ) {
                            set = Some(Set::To(m.value));
                        }
                    }
                });
            } else if keys::TYPE.clicked_at_all(&r) {
                let t = Typing { text: number(row.value), of: row.value, bad: None, fresh: true };
                ui.data_mut(|d| d.insert_temp(id, t));
            }
        }
        value = Some(r);
    }
    for r in value.iter().chain([&name]) {
        // Not the popup the value's list of modes is: its click would close it.
        egui::Popup::context_menu(r).id(r.id.with("menu")).show(|ui| {
            if ui.add_enabled(changed, egui::Button::new("back to default")).clicked() {
                set = Some(Set::Default);
                ui.close();
            }
        });
    }
    Did { set, mark, bad }
}
