//! The hint line: along a pane's bottom edge, what the pointer is over and the gestures and keys
//! the Keys table has for exactly that, now (with what is held, during a drag); and how to begin
//! in an empty graph.
use egui::{Align2, Color32, FontId, Modifiers, Rect, Stroke, StrokeKind, Ui, Vec2};

use super::{
    keys::{self, At, On},
    menu,
};

/// What the pointer is over: where in its pane (`None`: while a wire is dragged), in words, and
/// what letting go there does (`Ok`) or why it does nothing (`Err`).
#[derive(Clone, Debug, PartialEq)]
pub struct Under {
    pub at: Option<At>,
    pub what: String,
    pub drop: Option<Result<String, String>>,
}

impl Under {
    pub fn at(at: At, what: impl Into<String>) -> Under {
        Under { at: Some(at), what: what.into(), drop: None }
    }

    /// The line's words over it in `on`, `mods` held.
    pub fn words(&self, on: On, mods: Modifiers) -> String {
        let (said, more) = keys::here(on, self.at, mods);
        let drop = self.drop.as_ref().map(|d| match d {
            Ok(does) => format!("let go: {does}"),
            Err(why) => format!("does not fit: {why}"),
        });
        let more = (!more.is_empty()).then(|| format!("hold {} for more", more.join(", ")));
        let parts = std::iter::once(self.what.clone()).chain(drop).chain(said).chain(more);
        parts.collect::<Vec<_>>().join("  ·  ")
    }
}

/// The hint line over `under` in `on`, along `rect`'s bottom edge.
pub fn draw(ui: &Ui, rect: Rect, on: On, under: Option<&Under>) {
    let Some(under) = under else { return };
    let text = under.words(on, ui.input(|i| i.modifiers));
    let painter = ui.painter_at(rect);
    let g = painter.layout(text, FontId::proportional(12.0), Color32::from_gray(200), rect.width() - 12.0);
    let strip = Rect::from_min_max(rect.left_bottom() - Vec2::new(0.0, g.size().y + 6.0), rect.right_bottom());
    painter.rect_filled(strip, 0.0, Color32::from_black_alpha(200));
    painter.galley(strip.min + Vec2::new(6.0, 3.0), g, Color32::from_gray(200));
}

/// How an entry of the canvas's background menu is reached, in words.
pub fn reached(entry: &str) -> String {
    format!("{} on the canvas's background: {entry}", keys::MENU.names())
}

/// How to begin, in the middle of an empty graph's `rect`.
pub fn begin(ui: &Ui, rect: Rect) {
    let lines = [
        "An empty graph. To begin:".to_string(),
        format!("{}: {}: {}, {}", keys::MENU.names(), keys::MENU.doc, menu::ADD_NODE, menu::ADD_INPUT),
        format!("{} in the library: {}", keys::ADD.names(), keys::ADD.doc),
        "📂 Open in the toolbar: a graph file".to_string(),
    ];
    let painter = ui.painter_at(rect);
    let g = painter.layout(lines.join("\n"), FontId::proportional(14.0), Color32::from_gray(170), rect.width() * 0.8);
    let at = Align2::CENTER_CENTER.anchor_size(rect.center(), g.size());
    painter.rect(at.expand(10.0), 6.0, Color32::from_black_alpha(120), Stroke::new(1.0, Color32::from_gray(70)), StrokeKind::Outside);
    painter.galley(at.min, g, Color32::from_gray(170));
}
