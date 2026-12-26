//! What lies over a tile's picture: the legend of a field's colours, the element under the
//! pointer, the menu of how the value is shown; and a value as a table.
use crate::ui::tip::Tip;
use egui::{Align2, Color32, FontId, Galley, Id, Painter, Pos2, Rect, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, UiBuilder, Vec2};
use mr_core::{Stored, compile::Output};
use mr_parts::sink::Sink;
use std::sync::Arc;

use super::knobs::{self, BRIGHT, DIM};
use crate::{
    boundary::Change,
    command::{Command, Which},
    doc::EdgeId,
    docks::{Group, Place},
    editor::Open,
    values::{self, BELOW, Column, Legend, Look, NOT_FINITE, OVER},
};

/// What takes a value in a pane of its own back among the tiles of the View.
pub(super) const BACK_IN: &str = "↩ Back into the View";

const BACK: Color32 = Color32::from_black_alpha(200);
const PAD: f32 = 7.0;
/// From the tile's edge.
const GAP: f32 = 8.0;
/// How wide the ramp is, and how high.
const BAR: Vec2 = Vec2::new(220.0, 12.0);
/// A row of a table whose widths are looked at.
const SAMPLED: usize = 256;

fn colour([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn swatch(painter: &Painter, at: Rect, c: [u8; 3]) {
    painter.rect(at, 1.0, colour(c), Stroke::new(1.0, Color32::from_gray(130)), StrokeKind::Inside);
}

/// Round numbers between 0 and `max`, some four of them.
fn ticks(max: f64) -> Vec<f64> {
    let rough = max / 4.0;
    let ten = 10f64.powf(rough.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].map(|s| s * ten).into_iter().find(|s| *s >= rough).unwrap_or(rough);
    // Divided, not multiplied, where the step is a share of 1: 0.3 is not 3 * 0.1.
    let round = |k: i32| if step < 1.0 { k as f64 / (1.0 / step).round() } else { k as f64 * step };
    (1..10).map(round).take_while(|t| *t < max).collect()
}

/// The legend of `column` in the tile's lower right corner, `value` marked on it; where it is.
pub fn legend(painter: &Painter, tile: Rect, column: &Column, legend: &Legend, value: Option<f64>, scale: f32) -> Rect {
    let font = FontId::proportional(12.0 * scale);
    let small = FontId::proportional(11.0 * scale);
    let pad = PAD * scale;
    let line = 16.0 * scale;
    let text = |words: String, font: &FontId, c: Color32| painter.layout_no_wrap(words, font.clone(), c);
    let corner = |size: Vec2| {
        let back = Rect::from_min_size(tile.right_bottom() - size - Vec2::splat(GAP), size);
        painter.rect_filled(back, 4.0, BACK);
        back
    };
    match legend {
        Legend::Ramp { max, auto, over, below, not_finite } => {
            let bar = Vec2::new((BAR.x * scale).min(tile.width() - 2.0 * (GAP + pad)).max(40.0), BAR.y * scale);
            let beside: Vec<_> = [(*over, OVER, "above"), (*below, BELOW, "below 0"), (*not_finite, NOT_FINITE, "not finite")].into_iter().filter(|b| b.0).collect();
            let rows = if beside.is_empty() { 0.0 } else { line };
            let back = corner(Vec2::new(bar.x + 2.0 * pad, 2.0 * pad + 2.0 * line + bar.y + 8.0 + rows));
            let top = back.min + Vec2::splat(pad);
            painter.galley(top, text(column.name.clone(), &font, BRIGHT), BRIGHT);
            if *auto {
                let said = text("max: 99th percentile".into(), &small, DIM);
                let x = back.max.x - pad - said.size().x;
                if x > top.x + 40.0 * scale {
                    painter.galley(Pos2::new(x, top.y + 1.0), said, DIM);
                }
            }
            let bar = Rect::from_min_size(top + Vec2::new(0.0, line + 6.0), bar);
            let mut mesh = egui::Mesh::default();
            const STEPS: u32 = 96;
            for k in 0..=STEPS {
                let t = k as f32 / STEPS as f32;
                let x = bar.min.x + bar.width() * t;
                let c = colour(values::ramp(t));
                mesh.colored_vertex(Pos2::new(x, bar.min.y), c);
                mesh.colored_vertex(Pos2::new(x, bar.max.y), c);
                if k > 0 {
                    let v = 2 * k;
                    mesh.add_triangle(v - 2, v - 1, v);
                    mesh.add_triangle(v - 1, v, v + 1);
                }
            }
            painter.add(Shape::mesh(mesh));
            let place = |v: f64| bar.min.x + bar.width() * (v / max).clamp(0.0, 1.0) as f32;
            // The ends are said whole; a number between them where it has room.
            let y = bar.max.y + 4.0;
            let low = text("0".into(), &small, BRIGHT);
            let high = text(column.said(*max), &small, BRIGHT);
            let mut from = bar.min.x + low.size().x + 6.0;
            let to = bar.max.x - high.size().x - 6.0;
            for t in ticks(*max) {
                let said = text(format!("{t}"), &small, DIM);
                let left = place(t) - said.size().x / 2.0;
                if left >= from && left + said.size().x <= to {
                    from = left + said.size().x + 6.0;
                    painter.line_segment([Pos2::new(place(t), bar.max.y), Pos2::new(place(t), bar.max.y + 3.0)], Stroke::new(1.0, DIM));
                    painter.galley(Pos2::new(left, y), said, DIM);
                }
            }
            painter.galley(Pos2::new(bar.min.x, y), low, BRIGHT);
            painter.galley(Pos2::new(bar.max.x - high.size().x, y), high, BRIGHT);
            let mut x = bar.min.x;
            let mut seats = vec![];
            for (_, c, name) in beside {
                let seat = Rect::from_min_size(Pos2::new(x, y + line + 1.0), Vec2::splat(10.0 * scale));
                swatch(painter, seat, c);
                let said = text(name.into(), &small, DIM);
                painter.galley(Pos2::new(seat.max.x + 4.0, seat.center().y - said.size().y / 2.0), said.clone(), DIM);
                x = seat.max.x + 4.0 + said.size().x + 10.0;
                seats.push((c, seat));
            }
            if let Some(v) = value {
                let c = legend.colour(v);
                let aside = seats.iter().find(|s| s.0 == c && (v > *max || v < 0.0 || !v.is_finite()));
                let tip = aside.map_or(Pos2::new(place(v), bar.min.y + 1.0), |s| s.1.center_top());
                let d = 5.0 * scale;
                painter.add(Shape::convex_polygon(vec![tip, tip + Vec2::new(-d, -1.4 * d), tip + Vec2::new(d, -1.4 * d)], Color32::WHITE, Stroke::new(1.0, Color32::BLACK)));
            }
            back
        }
        Legend::Categories(all) => {
            let said: Vec<Arc<Galley>> = all.iter().map(|c| text(column.said(c.0), &font, if value == Some(c.0) { Color32::WHITE } else { Color32::from_gray(190) })).collect();
            let title = text(column.name.clone(), &font, BRIGHT);
            let beside = 18.0 * scale;
            let wide = said.iter().map(|s| s.size().x + beside).fold(title.size().x, f32::max);
            let back = corner(Vec2::new(wide + 2.0 * pad, 2.0 * pad + line * (all.len() + 1) as f32));
            let top = back.min + Vec2::splat(pad);
            painter.galley(top, title, BRIGHT);
            for (k, (c, said)) in all.iter().zip(said).enumerate() {
                let y = top.y + line * (k + 1) as f32;
                let seat = Rect::from_min_size(Pos2::new(top.x, y + 2.0 * scale), Vec2::splat(11.0 * scale));
                swatch(painter, seat, c.1);
                if value == Some(c.0) {
                    painter.rect_stroke(seat.expand(2.0), 2.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Outside);
                }
                painter.galley(Pos2::new(top.x + beside, y), said, Color32::WHITE);
            }
            back
        }
    }
}

/// The element at pixel `at`, each field of it, in the tile's lower left corner (above `legend`
/// where they would meet); `shown`: the field its picture shows.
pub fn element(painter: &Painter, tile: Rect, at: [u32; 2], fields: &[(Column, f64)], shown: Option<&str>, legend: Option<Rect>, scale: f32) {
    let font = FontId::monospace(12.0 * scale);
    let (pad, line) = (PAD * scale, 15.0 * scale);
    let text = |words: String, c: Color32| painter.layout_no_wrap(words, font.clone(), c);
    let of = |c: &Column| if shown == Some(&c.name) { Color32::WHITE } else { Color32::from_gray(200) };
    let rows: Vec<_> = fields.iter().map(|(c, v)| (text(c.name.clone(), if shown == Some(&c.name) { BRIGHT } else { DIM }), text(c.said(*v), of(c)))).collect();
    let head = text(format!("{}, {}", at[0], at[1]), DIM);
    let names = rows.iter().map(|r| r.0.size().x).fold(0.0, f32::max) + 10.0 * scale;
    let wide = rows.iter().map(|r| names + r.1.size().x).fold(head.size().x, f32::max);
    let size = Vec2::new(wide, line * (rows.len() + 1) as f32) + Vec2::splat(2.0 * pad);
    let mut min = Pos2::new(tile.min.x + GAP, tile.max.y - GAP - size.y);
    if let Some(l) = legend
        && min.x + size.x + GAP > l.min.x
    {
        min.y = l.min.y - GAP / 2.0 - size.y;
    }
    let back = Rect::from_min_size(min, size);
    painter.rect_filled(back, 4.0, BACK);
    let top = back.min + Vec2::splat(pad);
    painter.galley(top, head, DIM);
    for (k, (name, value)) in rows.into_iter().enumerate() {
        let y = top.y + line * (k + 1) as f32;
        painter.galley(Pos2::new(top.x, y), name, DIM);
        painter.galley(Pos2::new(top.x + names, y), value, BRIGHT);
    }
}

/// The elements of `output` as rows, drawn where in view.
pub fn table(ui: &mut egui::Ui, rect: Rect, id: Id, output: &Output, stored: &Stored) {
    let scale = super::text_scale(ui);
    let font = FontId::monospace(12.0 * scale);
    let high = 15.0 * scale;
    let columns = values::columns(stored);
    let count = values::count(output, stored);
    let grid = values::grid(output, stored);
    let said = |c: &Column, i: usize| values::element(output, stored, i).map_or(String::new(), |e| c.said(c.of(e)));
    let place = |i: usize| match grid {
        Some([w, _]) => format!("{},{}", i % w as usize, i / w as usize),
        None => i.to_string(),
    };
    // Wide enough for what the first rows hold.
    let one = ui.painter().layout_no_wrap("0".into(), font.clone(), DIM).size().x;
    let widths: Vec<f32> = std::iter::once(place(count.saturating_sub(1)).len().max(3))
        .chain(columns.iter().map(|c| (0..count.min(SAMPLED)).map(|i| said(c, i).len()).fold(c.name.len().max(6), usize::max)))
        .map(|n| one * (n as f32 + 2.0))
        .collect();
    let all: f32 = widths.iter().sum();
    let mut ui = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect.shrink2(Vec2::new(PAD, 2.0))));
    ui.set_clip_rect(rect.intersect(ui.clip_rect()));
    ui.style_mut().spacing.item_spacing.y = 0.0;
    let holds = match (count, grid) {
        (_, Some([w, h])) => format!("{count} elements, {w} x {h}"),
        (1, _) => "1 element".into(),
        _ => format!("{count} elements"),
    };
    ui.label(RichText::new(holds).font(font.clone()).color(BRIGHT));
    let cells = |ui: &mut egui::Ui, texts: &mut dyn Iterator<Item = String>, c: Color32| {
        let (row, _) = ui.allocate_exact_size(Vec2::new(all, high), Sense::hover());
        let mut x = row.min.x;
        for (k, (t, w)) in texts.zip(&widths).enumerate() {
            let c = if k == 0 { DIM } else { c };
            ui.painter().text(Pos2::new(x + w - one, row.center().y), Align2::RIGHT_CENTER, t, font.clone(), c);
            x += w;
        }
        row
    };
    ScrollArea::horizontal().id_salt("across").auto_shrink(false).show(&mut ui, |ui| {
        let head = cells(ui, &mut std::iter::once(String::new()).chain(columns.iter().map(|c| c.name.clone())), super::BLUE);
        ui.painter().line_segment([head.left_bottom(), head.right_bottom()], Stroke::new(1.0, Color32::from_gray(70)));
        ScrollArea::vertical().id_salt("rows").auto_shrink(false).show_rows(ui, high, count, |ui, rows| {
            for i in rows {
                cells(ui, &mut std::iter::once(place(i)).chain(columns.iter().map(|c| said(c, i))), BRIGHT);
            }
        });
    });
}

/// A first file name nothing is saved under yet.
fn unsaved(graph: &str, output: &str) -> String {
    let free = |p: &String| !std::path::Path::new(p).exists();
    (1..).map(|n| format!("runs/{graph}-{output}-{n}.png")).find(free).expect("numbers do not end")
}

/// A value as its tile shows it.
pub(crate) struct Shows<'a> {
    pub output: &'a Output,
    pub stored: &'a Stored,
    /// An observer shows its type.
    pub image: bool,
    pub look: &'a Look,
    pub field: Option<(&'a Column, &'a Legend)>,
}

/// The tile's menu, in its upper right corner: how its value is shown, the largest value of the
/// ramp, saving it, taking it out of the View into a pane of its own, sending it nowhere.
pub fn menu(ui: &mut egui::Ui, tile: Rect, open: &Open, shows: &Shows) -> (Vec<Command>, f32) {
    let Shows { output, stored, image, look, field: legend } = *shows;
    let mut did = vec![];
    let which = || Which::Id(open.id);
    let name = || output.name.clone();
    let around = |c: Change| Command::Around(which(), c);
    let words = match look {
        Look::Field(f) => f.clone(),
        l => l.to_string(),
    };
    let scale = super::text_scale(ui);
    let at = Rect::from_min_max(Pos2::new(tile.max.x - 160.0 * scale, tile.min.y + 4.0), Pos2::new(tile.max.x - 4.0, tile.min.y + 26.0 * scale));
    let mut over = ui.new_child(UiBuilder::new().id_salt(("menu", open.id, &output.name)).max_rect(at).layout(egui::Layout::right_to_left(egui::Align::Min)));
    let visuals = &mut over.style_mut().visuals.widgets;
    visuals.inactive.weak_bg_fill = Color32::from_black_alpha(170);
    let button = egui::containers::menu::MenuButton::new(RichText::new(format!("{words} ⏷")).size(12.0 * scale));
    let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let (r, _) = button.config(config).ui(&mut over, |ui| {
        let mut choices: Vec<(String, Look)> = vec![];
        if image {
            choices.push(("image".into(), Look::Image));
        }
        if values::grid(output, stored).is_some() {
            choices.extend(values::columns(stored).into_iter().map(|c| (c.name.clone(), Look::Field(c.name))));
        }
        choices.push(("table".into(), Look::Table));
        for (text, choice) in choices {
            if ui.selectable_label(*look == choice, text).clicked() {
                did.push(around(Change::Look { output: name(), look: Some(choice) }));
                ui.close();
            }
        }
        if let Look::Field(field) = look {
            ui.separator();
            let typed = open.around.max(&output.name, field);
            let now = match legend {
                Some((c, Legend::Ramp { max, .. })) => c.said(*max).parse().ok(),
                _ => None,
            };
            let auto = typed.is_none();
            if let Some(value) = typed.or(now) {
                let row = knobs::Row {
                    mark: "",
                    marked: "",
                    switch: false,
                    value,
                    differ: false,
                    default: if auto { Some(value) } else { None },
                    name: if auto { "max (99th percentile)" } else { "max" },
                    doc: "the largest value of the ramp, above which it is white",
                    modes: &[],
                    decl: None,
                    refused: &[],
                };
                if let Some(set) = knobs::row(ui, Id::new(("max", open.id, &output.name, field)), &row) {
                    did.push(around(Change::Max { output: name(), field: field.clone(), max: set.value() }));
                }
            } else if ui.button("a ramp instead of categories").clicked() {
                let largest = match legend {
                    Some((_, Legend::Categories(all))) => all.last().map_or(1.0, |c| c.0),
                    _ => 1.0,
                };
                let max = Some(if largest > 0.0 { largest } else { 1.0 });
                did.push(around(Change::Max { output: name(), field: field.clone(), max }));
            }
            if !auto && ui.button("max from each frame").clicked() {
                did.push(around(Change::Max { output: name(), field: field.clone(), max: None }));
            }
        }
        ui.separator();
        if ui.button("save picture").tip("the tile as it is shown, and beside it the value's words, in runs/").clicked() {
            did.push(Command::SavePicture(which(), name(), unsaved(&open.doc.name(), &output.name)));
            ui.close();
        }
        let mut gone = |ui: &mut egui::Ui, text: &str, command: Command| {
            if ui.button(text).clicked() {
                did.push(command);
                ui.close();
            }
        };
        match open.around.apart(&output.name) {
            // Beside the View where that starts; from there its tab goes anywhere.
            None => gone(ui, "take out into a pane of its own", around(Change::Pane { output: name(), place: Some(Place::Group(Group::RightLower)) })),
            Some(_) => gone(ui, BACK_IN, around(Change::Pane { output: name(), place: None })),
        }
        let away = || around(Change::Also { output: name(), to: Sink::Window, on: false });
        let edge = open.session.observed().iter().find(|o| o.0 == output.name).map(|o| &o.1);
        match edge.and_then(|of| open.doc.graph().edges.iter().find(|e| EdgeId::of(e).to_string() == *of)) {
            None => gone(ui, "remove the tile", away()),
            Some(e) => {
                gone(ui, "remove the tile and stop observing", around(Change::Observe { edge: EdgeId::of(e), name: None }));
                gone(ui, "remove the tile, the edge still observed", away());
            }
        }
    });
    (did, r.rect.width())
}
