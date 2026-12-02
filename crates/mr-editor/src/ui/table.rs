//! Rows of cells in columns: each column as wide as its widest cell where there is room, the
//! last wrapped; what is cut short is whole in its tooltip; a cell naming an item can be clicked.
use std::sync::Arc;

use egui::{Color32, CursorIcon, FontId, Galley, Rect, ScrollArea, Sense, Stroke, TextStyle, Ui, Vec2, text::{LayoutJob, TextWrapping}};

use super::{GREEN, RED, keys};
use crate::{
    doc::Item,
    report::{Cell, Column, Tone},
};

/// Between columns.
const GAP: f32 = 12.0;
/// The least a column is wide, and the last.
const LEAST: f32 = 36.0;
const LAST: f32 = 140.0;

fn colour(ui: &Ui, cell: &Cell) -> Color32 {
    match cell.tone {
        Tone::Plain if cell.item.is_some() => ui.visuals().strong_text_color(),
        Tone::Plain => ui.visuals().text_color(),
        Tone::Weak => ui.visuals().weak_text_color(),
        Tone::Good => GREEN,
        Tone::Bad => RED,
    }
}

/// `text` laid out: in a line of at most `width`, or wrapped at it.
fn laid(ui: &Ui, text: &str, font: &FontId, colour: Color32, width: f32, wraps: bool) -> Arc<Galley> {
    let mut job = LayoutJob::simple(text.to_string(), font.clone(), colour, width);
    if !wraps {
        job.wrap = TextWrapping { max_width: width, max_rows: 1, break_anywhere: true, ..TextWrapping::default() };
    }
    ui.fonts_mut(|f| f.layout_job(job))
}

/// How wide each column is of `all` in all: as wide as it `needs` to be; where there is not the
/// room the widest of those of no numbers are cut, the last, which wraps, to no less than it is
/// readable at.
fn fitted(columns: &[Column], needs: &[f32], all: f32) -> Vec<f32> {
    let last = needs.len() - 1;
    let free = |i: usize| i != last && !columns[i].1;
    let fixed: f32 = needs.iter().enumerate().filter(|(i, _)| !free(*i) && *i != last).map(|n| n.1).sum();
    let room = (all - GAP * last as f32 - fixed - needs[last].min(LAST)).max(0.0);
    let mut sorted: Vec<f32> = needs.iter().enumerate().filter(|(i, _)| free(*i)).map(|n| *n.1).collect();
    sorted.sort_by(f32::total_cmp);
    let (mut cap, mut left) = (f32::INFINITY, room);
    // The widest share what the others leave of the room.
    for (i, w) in sorted.iter().enumerate() {
        let share = left / (sorted.len() - i) as f32;
        if *w > share {
            cap = share.max(LEAST);
            break;
        }
        left -= w;
    }
    let mut out: Vec<f32> = needs.iter().enumerate().map(|(i, w)| if free(i) { w.min(cap) } else { *w }).collect();
    let used: f32 = out[..last].iter().sum();
    let rest = all - GAP * last as f32 - used;
    out[last] = if columns[last].1 { out[last] } else { rest.max(needs[last].min(LAST)) };
    out
}

/// Draws `rows` under their `columns`' titles; the item clicked, and its row.
pub fn draw(ui: &mut Ui, salt: &str, columns: &[Column], rows: &[Vec<Cell>]) -> Option<(Item, usize)> {
    if rows.is_empty() {
        return None;
    }
    let font = TextStyle::Body.resolve(ui.style());
    let natural = |text: &str| laid(ui, text, &font, Color32::WHITE, f32::INFINITY, false).size().x.ceil();
    let cells = |i: usize| rows.iter().filter_map(|r| r.get(i)).map(|c| natural(&c.text)).fold(0.0, f32::max);
    let bare: Vec<f32> = (0..columns.len()).map(cells).collect();
    let titled: Vec<f32> = bare.iter().zip(columns).map(|(w, c)| w.max(natural(c.0))).collect();
    let all = ui.available_width() - 4.0;
    // Where there is not the room for the titles they are cut, the cells' numbers never.
    let mut needs: Vec<f32> = bare.iter().map(|w| w.max(LEAST)).collect();
    let mut spare = (all - GAP * columns.len() as f32 - needs.iter().sum::<f32>()).max(0.0);
    for (w, titled) in needs.iter_mut().zip(&titled) {
        let more = (titled - *w).clamp(0.0, spare);
        *w += more;
        spare -= more;
    }
    let widths = fitted(columns, &needs, all);
    let wide = widths.iter().sum::<f32>() + GAP * columns.len() as f32 > all + GAP;
    if !wide {
        return lay(ui, salt, columns, rows, &widths);
    }
    ScrollArea::horizontal().id_salt(salt).show(ui, |ui| lay(ui, salt, columns, rows, &widths)).inner
}

/// The rows, their columns so wide.
fn lay(ui: &mut Ui, salt: &str, columns: &[Column], rows: &[Vec<Cell>], widths: &[f32]) -> Option<(Item, usize)> {
    let font = TextStyle::Body.resolve(ui.style());
    let last = widths.len() - 1;
    let total = widths.iter().sum::<f32>() + GAP * last as f32;
    let titles: Vec<Cell> = columns.iter().map(|c| Cell::weak(c.0)).collect();
    let mut clicked = None;
    for (n, row) in std::iter::once(&titles).chain(rows).enumerate() {
        let cells: Vec<Arc<Galley>> = row.iter().enumerate().map(|(i, c)| laid(ui, &c.text, &font, colour(ui, c), widths[i], n > 0 && i == last)).collect();
        let height = cells.iter().map(|g| g.size().y).fold(0.0, f32::max);
        let (_, rect) = ui.allocate_space(Vec2::new(total, height));
        if !ui.is_rect_visible(rect) {
            continue;
        }
        let mut x = rect.left();
        for (i, (cell, galley)) in row.iter().zip(cells).enumerate() {
            let place = Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(widths[i], height));
            let left = if columns[i].1 { place.right() - galley.size().x } else { x };
            let sense = if cell.item.is_some() { Sense::click() } else { Sense::hover() };
            let mut r = ui.interact(place, ui.id().with((salt, n, i)), sense);
            let cut = galley.elided;
            let at = egui::pos2(left, rect.top());
            let under = Rect::from_min_size(at, galley.size());
            ui.painter().galley(at, galley, Color32::WHITE);
            if let Some(item) = &cell.item
                && r.hovered()
            {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                ui.painter().hline(under.x_range(), under.bottom(), Stroke::new(1.0, colour(ui, cell)));
                if keys::GO_TO.clicked(&r) {
                    clicked = Some((item.clone(), n - 1));
                }
            }
            let tip: Vec<&str> = [(cut, cell.text.as_str()), (!cell.tip.is_empty(), cell.tip.as_str())].into_iter().filter(|t| t.0).map(|t| t.1).collect();
            if !tip.is_empty() {
                r = r.on_hover_text(tip.join("\n"));
            }
            let _ = r;
            x += widths[i] + GAP;
        }
    }
    clicked
}
