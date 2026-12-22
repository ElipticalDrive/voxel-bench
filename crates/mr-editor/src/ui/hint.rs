//! The hint line: along a pane's or picker's bottom edge, what the pointer is over and the gestures and keys
//! the Keys table has for exactly that, now (with what is held, during a drag); and how to begin
//! in an empty graph.
use egui::{Align2, Color32, FontId, Modifiers, Rect, Stroke, StrokeKind, Ui, Vec2};

use super::{
    keys::{self, At, On},
    menu,
};

/// What the pointer is over: what holds there now ([`keys::here`]), in words, and what letting
/// go there does (`Ok`) or why it does nothing (`Err`).
#[derive(Clone, Debug, PartialEq)]
pub struct Under {
    pub at: &'static [At],
    pub what: String,
    pub drop: Option<Result<String, String>>,
    pub of: Option<crate::explain::Pointed>,
}

impl Under {
    pub fn at(at: &'static [At], what: impl Into<String>) -> Under {
        Under { at, what: what.into(), drop: None, of: None }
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

/// Where what is under the pointer within a pane or picker is kept until a hint line takes it.
fn marked_id() -> egui::Id {
    egui::Id::new("hint marked")
}

/// The pointer is over `under`, of the place `on`, within the pane or picker drawn: the hint line
/// along it says so.
pub fn mark(ui: &Ui, on: On, under: Under) {
    ui.data_mut(|d| d.insert_temp(marked_id(), Some((on, under))));
}

/// The pointer is over the value row `name`, at its mark or not.
pub fn row(ui: &Ui, name: &str, on_mark: bool) {
    let at: &'static [At] = match (on_mark, ui.ctx().egui_wants_keyboard_input()) {
        (true, false) => &[At::Row, At::Mark],
        (true, true) => &[At::Row, At::Mark, At::Typing],
        (false, false) => &[At::Row],
        (false, true) => &[At::Row, At::Typing],
    };
    mark(ui, On::Rows, Under::at(at, format!("the row of {name}")));
}

/// The hint line over `under` in `on`, along `rect`'s bottom edge; over what was marked in
/// `rect` this frame ([`mark`]), over that.
pub fn draw(ui: &Ui, rect: Rect, on: On, under: Option<&Under>) {
    let marked = ui.data_mut(|d| d.remove_temp::<Option<(On, Under)>>(marked_id()).flatten());
    let inside = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| rect.contains(p));
    let (on, under) = match marked.as_ref().filter(|_| inside) {
        Some((on, marked)) => (*on, marked),
        None => match under {
            Some(under) => (on, under),
            None => return,
        },
    };
    let text = under.words(on, ui.input(|i| i.modifiers));
    let painter = ui.painter_at(rect);
    let g = painter.layout(text, FontId::proportional(12.0), Color32::from_gray(200), rect.width() - 12.0);
    let strip = Rect::from_min_max(rect.left_bottom() - Vec2::new(0.0, g.size().y + 6.0), rect.right_bottom());
    painter.rect_filled(strip, 0.0, Color32::from_black_alpha(200));
    painter.galley(strip.min + Vec2::new(6.0, 3.0), g, Color32::from_gray(200));
}

/// What the Keys table has for `at` of `on`, nothing held, one per line: for a hover's text.
pub fn lines(on: On, at: &[At]) -> String {
    keys::here(on, at, Modifiers::NONE).0.join("\n")
}

/// How an entry of the canvas's background menu is reached, in words.
pub(crate) fn reached(entry: &str) -> String {
    format!("{} on the canvas's background: {entry}", keys::MENU.names())
}

/// How to begin, in the middle of an empty graph's `rect`.
pub(crate) fn begin(ui: &Ui, rect: Rect) {
    let lines = [
        "An empty graph. To begin:".to_string(),
        format!("{}: {}: {}, {}", keys::MENU.names(), keys::MENU.doc, menu::ADD_NODE, menu::ADD_INPUT),
        format!("{} in the library: {}", keys::ADD.names(), keys::ADD.doc),
        "📂 Open in the toolbar: a graph file".to_string(),
        format!("{}, tour: {}", keys::PALETTE.names(), crate::script::COMMANDS.iter().find(|c| c.0 == "tour").map_or("", |c| c.2)),
    ];
    let painter = ui.painter_at(rect);
    let g = painter.layout(lines.join("\n"), FontId::proportional(14.0), Color32::from_gray(170), rect.width() * 0.8);
    let at = Align2::CENTER_CENTER.anchor_size(rect.center(), g.size());
    painter.rect(at.expand(10.0), 6.0, Color32::from_black_alpha(120), Stroke::new(1.0, Color32::from_gray(70)), StrokeKind::Outside);
    painter.galley(at.min, g, Color32::from_gray(170));
}
