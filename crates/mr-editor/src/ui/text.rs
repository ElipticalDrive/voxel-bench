//! The graph's text, editable; applied as one edit. Beside a node's or an edge's line, greyed,
//! notes of what the canvas shows of it ([`Scene::facts`]): painted in the scrolled room, which
//! is as wide as the widest note's end, no part of the text, so never saved or copied with it and
//! never moving the caret or a line.
use crate::ui::tip::Tip;
use egui::{Align2, FontId, RichText, ScrollArea, TextEdit};
use mr_core::Graph;

use super::{RED, keys};
use crate::{
    command::{Command, Which},
    describe::{Place, places},
    doc::{Edit, Item},
    editor::Editor,
    scene::{self, Form, Heat, Kept, Scene},
};

/// The text of one open graph being edited.
#[derive(Default)]
pub struct Text {
    edited: String,
    /// The graph's text it was started from.
    from: String,
    /// The scene the notes are read from, and the times of its nodes.
    kept: Kept,
    heat: Heat,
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
            apply = ui.add_enabled(changed, egui::Button::new("Apply")).tip(format!("as one edit ({})", keys::APPLY.names())).clicked();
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
        if focused && keys::APPLY.taken(ui.ctx()) {
            apply = changed;
        }
        let notes = self.notes(editor, id);
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            let rows = (ui.available_height() / ui.text_style_height(&egui::TextStyle::Monospace)) as usize;
            let edit = TextEdit::multiline(&mut self.edited).id(field).code_editor().desired_width(f32::INFINITY).desired_rows(rows.max(8));
            let out = edit.show(ui);
            // Each line's note after its last row, in the scrolled room: the content is widened
            // to the widest note's right end, so a note is reached by scrolling sideways; the
            // text is laid out to the pane's width as before, whatever the notes' width.
            let painter = ui.painter().clone();
            let mut right = out.response.rect.right();
            let (font, grey) = (FontId::monospace(ui.text_style_height(&egui::TextStyle::Monospace) * 0.85), ui.visuals().weak_text_color());
            let mut line = 0;
            for row in &out.galley.rows {
                let last = row.ends_with_newline || std::ptr::eq(row, out.galley.rows.last().expect("a row"));
                if let Some(note) = notes.get(line).filter(|n| last && !n.is_empty()) {
                    let at = out.galley_pos + row.rect().right_top().to_vec2() + egui::vec2(24.0, 0.0);
                    right = right.max(painter.text(at, Align2::LEFT_TOP, note, font.clone(), grey).right() + 8.0);
                }
                line += usize::from(row.ends_with_newline);
            }
            ui.expand_to_include_x(right);
        });
        if apply {
            editor.push(Command::Edit(Which::Id(id), Edit::Replace(self.edited.clone())));
        }
    }
}

impl Text {
    /// Per line of the text edited, its note: what the canvas shows of the node or edge it
    /// gives, if the shown graph has that ([`Scene::facts`]); all of it where the toggle says so.
    fn notes(&mut self, editor: &Editor, id: u64) -> Vec<String> {
        let Some(open) = editor.graphs.iter().find(|o| o.id == id) else { return vec![] };
        let shown = editor.shown_of(open, Form::Full);
        let scene = self.kept.scene(&shown, 0, || (Scene::unrouted(&shown, &mut |_, _, _| [1.0, 1.0]), true));
        let (ran, costs) = scene::run(&shown, &mut self.heat);
        let note = |line: &str| {
            let Some(item) = item_of(shown.graph, line) else { return String::new() };
            let facts = scene.facts(&item, &ran, &costs);
            let rest = facts.rest.into_iter().filter(|_| editor.notes_all);
            facts.first.into_iter().chain(rest).collect::<Vec<_>>().join("  ·  ")
        };
        self.edited.split('\n').map(note).collect()
    }
}

/// The node, input, output or edge of `graph` a line of its text form gives, by its leading
/// words (`node ID`, `input NAME`, `output NAME`, `edge FROM -> TO`).
pub fn item_of(graph: &Graph, line: &str) -> Option<Item> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let item = match words.as_slice() {
        ["edge", from, "->", to, ..] => {
            let edge = places(graph, &format!("{from} -> {to}")).into_iter().find_map(|p| match p {
                Place::Item(i @ Item::Edge(_), _) => Some(i),
                _ => None,
            });
            return edge;
        }
        ["node", id, ..] => Item::Node(id.to_string()),
        ["input", name, ..] => Item::Input(name.to_string()),
        ["output", name, ..] => Item::Output(name.to_string()),
        _ => return None,
    };
    item.is_in(graph).then_some(item)
}

/// Whether the text `edited`, read, is the graph of the text `now`.
fn applied(edited: &str, now: &str) -> bool {
    crate::doc::Content::parse(edited).is_ok_and(|c| c.text() == now)
}
