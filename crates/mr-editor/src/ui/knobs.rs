//! A value's row, the same wherever values are listed: a mark | the value | its name.
use egui::{Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2};
use mr_core::Mode;

use super::{RED, keys};
use crate::scene::{BODY, KNOB, MARK, VALUE, number};

pub const BRIGHT: Color32 = Color32::from_gray(235);
pub const DIM: Color32 = Color32::from_gray(140);

/// A value to list.
pub struct Row<'a> {
    /// Who sets it, where that differs.
    pub mark: &'a str,
    pub value: f64,
    /// `None`: none is declared.
    pub default: Option<f64>,
    pub name: &'a str,
    pub doc: &'a str,
    pub modes: &'a [Mode],
    /// Why the value is refused.
    pub refused: &'a [String],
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

/// The row in the flow of `ui`, the reasons under it.
pub fn row(ui: &mut Ui, id: Id, row: &Row) -> Option<Set> {
    let scale = super::text_scale(ui);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), KNOB * scale), Sense::hover());
    let (set, bad) = at(ui, rect, id, row, scale);
    for r in row.refused.iter().chain(&bad) {
        ui.horizontal(|ui| {
            ui.add_space(MARK);
            ui.add(egui::Label::new(RichText::new(r).size(BODY * scale).color(RED)).wrap());
        });
    }
    set
}

/// The row in `rect`, `scale` times as large as elsewhere: the value set, and why what is
/// typed is none.
pub fn at(ui: &mut Ui, rect: Rect, id: Id, row: &Row, scale: f32) -> (Option<Set>, Option<String>) {
    let font = FontId::proportional(BODY * scale);
    let painter = ui.painter_at(rect);
    let changed = row.default.is_none_or(|d| d != row.value);
    let colour = match () {
        _ if !row.refused.is_empty() => RED,
        _ if changed => BRIGHT,
        _ => DIM,
    };
    painter.text(rect.left_center(), Align2::LEFT_CENTER, row.mark, font.clone(), DIM);
    let left = rect.min.x + if row.mark.is_empty() { MARK } else { 4.0 * MARK } * scale;
    let field = Rect::from_min_max(Pos2::new(left, rect.min.y + 1.5 * scale), Pos2::new(left + VALUE * scale, rect.max.y - 1.5 * scale));
    let named = Rect::from_min_max(Pos2::new(field.max.x + 6.0 * scale, rect.min.y), rect.max);
    painter.text(named.left_center(), Align2::LEFT_CENTER, row.name, font.clone(), if changed { BRIGHT } else { DIM });
    let name = ui.interact(named, id.with("name"), Sense::click());
    let name = name.on_hover_ui(|ui| {
        ui.strong(row.name);
        if !row.doc.is_empty() {
            ui.label(row.doc);
        }
        match row.default {
            Some(d) => ui.weak(format!("default {}", number(d))),
            None => ui.weak("not declared"),
        };
    });
    let mut set = None;
    let mut bad = None;
    let typing = ui.data(|d| d.get_temp::<Typing>(id)).filter(|t| t.of == row.value);
    let mut value = None;
    if let Some(mut t) = typing {
        let red = t.bad.is_some() && !t.fresh;
        let edit = TextEdit::singleline(&mut t.text)
            .id(id.with("typed"))
            .font(font)
            .text_color(if red { RED } else { BRIGHT })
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
                    set = (v != row.value).then_some(Set::To(v));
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
        let mode = row.modes.iter().find(|m| m.value == row.value);
        if tick(row.modes) {
            let on = row.value == 1.0;
            inside.text(inner.left_center(), Align2::LEFT_CENTER, if on { "☑ on" } else { "☐ off" }, font, colour);
            if keys::TYPE.clicked_at_all(&r) {
                set = Some(Set::To(1.0 - row.value));
            }
        } else {
            let text = mode.map_or_else(|| number(row.value), |m| m.name.to_string());
            inside.text(inner.left_center(), Align2::LEFT_CENTER, text, font, colour);
            if !row.modes.is_empty() {
                let at = inner.right_center();
                let d = 3.0 * scale;
                let down = vec![at + Vec2::new(-2.0 * d, -d * 0.6), at + Vec2::new(0.0, -d * 0.6), at + Vec2::new(-d, d * 0.7)];
                painter.add(egui::Shape::convex_polygon(down, DIM, Stroke::NONE));
                egui::Popup::menu(&r).show(|ui| {
                    for m in row.modes {
                        if ui.selectable_label(m.value == row.value, m.name).clicked() && m.value != row.value {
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
        r.context_menu(|ui| {
            if ui.add_enabled(changed, egui::Button::new("back to default")).clicked() {
                set = Some(Set::Default);
                ui.close();
            }
        });
    }
    (set, bad)
}
