//! The graph's text, editable; applied as one edit.
use egui::{Key, Modifiers, RichText, ScrollArea, TextEdit};

use super::RED;
use crate::{
    command::{Command, Which},
    doc::Edit,
    editor::Editor,
};

/// The text of one open graph being edited.
#[derive(Default)]
pub struct Text {
    edited: String,
    /// The graph's text it was started from.
    from: String,
}

impl Text {
    /// Of the open graph `id`.
    pub fn draw(&mut self, editor: &mut Editor, id: u64, ui: &mut egui::Ui) {
        let Some(open) = editor.graphs.iter().find(|o| o.id == id) else { return };
        let now = open.doc.text();
        // Follows the graph, unless it was edited here; an edit the graph took is no longer one.
        if now != self.from && (self.edited == self.from || self.edited == now || applied(&self.edited, &now)) {
            self.edited.clone_from(&now);
            self.from.clone_from(&now);
        }
        let changed = self.edited != self.from;
        let mut apply = false;
        let mut error = open.text_error.clone();
        ui.horizontal(|ui| {
            apply = ui.add_enabled(changed, egui::Button::new("Apply")).on_hover_text("as one edit (Ctrl+Enter)").clicked();
            if ui.add_enabled(changed, egui::Button::new("Revert")).clicked() {
                self.edited.clone_from(&now);
                self.from.clone_from(&now);
            }
            if changed {
                ui.label(RichText::new("not applied").italics());
            }
            if changed && now != self.from {
                ui.label(RichText::new("the graph changed meanwhile").color(super::ORANGE));
            }
        });
        // Said of the text as it was given.
        error = error.filter(|_| changed);
        if let Some(e) = &error {
            ui.label(RichText::new(e).color(RED));
        }
        let field = ui.id().with(("graph text", id));
        let focused = ui.memory(|m| m.has_focus(field));
        if focused && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter)) {
            apply = changed;
        }
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            let rows = (ui.available_height() / ui.text_style_height(&egui::TextStyle::Monospace)) as usize;
            let edit = TextEdit::multiline(&mut self.edited).id(field).code_editor().desired_width(f32::INFINITY).desired_rows(rows.max(8));
            ui.add(edit);
        });
        if apply {
            editor.push(Command::Edit(Which::Id(id), Edit::Replace(self.edited.clone())));
        }
    }
}

/// Whether the text `edited`, read, is the graph of the text `now`.
fn applied(edited: &str, now: &str) -> bool {
    crate::doc::Content::parse(edited).is_ok_and(|c| c.text() == now)
}
