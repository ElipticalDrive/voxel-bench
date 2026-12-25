//! The hint line: along a pane's or picker's bottom edge, what the pointer is over and the gestures and keys
//! the Keys table has for exactly that, now (with what is held); and how to begin in an empty
//! program.
use egui::{Color32, FontId, Modifiers, Rect, Ui, Vec2};

use super::{
    keys::{self, At, On},
    menu,
};

/// What the pointer is over: what holds there now ([`keys::here`]), in words.
#[derive(Clone, Debug, PartialEq)]
pub struct Under {
    pub at: &'static [At],
    pub what: String,
}

impl Under {
    pub fn at(at: &'static [At], what: impl Into<String>) -> Under {
        Under { at, what: what.into() }
    }

    /// The line's words over it in `on`, `mods` held.
    pub fn words(&self, on: On, mods: Modifiers) -> String {
        let (said, more) = keys::here(on, self.at, mods);
        let more = (!more.is_empty()).then(|| format!("hold {} for more", more.join(", ")));
        let parts = std::iter::once(self.what.clone()).chain(said).chain(more);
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

/// How an entry of the add menu is reached, in words.
pub(crate) fn reached(entry: &str) -> String {
    format!("{} over the program's text: {entry}", menu::ADD)
}

/// How to begin where nothing is made yet.
pub(crate) fn begin(ui: &mut Ui) {
    let tour = crate::script::COMMANDS.iter().find(|c| c.0 == "tour").map_or("", |c| c.2);
    let lines = [
        "Nothing is made yet. To begin:".to_string(),
        format!("{}: {}, {}; or type its line", menu::ADD, menu::ADD_NODE, menu::ADD_INPUT),
        "📂 Open in the toolbar: a program".to_string(),
        format!("{}, tour: {tour}", keys::PALETTE.names()),
    ];
    ui.weak(lines.join("\n"));
}
