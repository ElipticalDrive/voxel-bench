//! The graph's text, editable; applied as one edit. Beside a node's or an edge's line, greyed,
//! notes of what the canvas shows of it ([`Scene::facts`]): painted in the scrolled room, which
//! is as wide as the widest note's end, no part of the text, so never saved or copied with it and
//! never moving the caret or a line. Of a program, its Rust source in place of graph text
//! ([`Text::source`]).
use crate::ui::tip::Tip;
use egui::{
    Align2, FontId, RichText, ScrollArea, TextEdit,
    text::{CCursor, CCursorRange},
};
use egui_extras::syntax_highlighting::{self, CodeTheme};
use mr_core::Graph;

use super::{RED, keys};
use crate::{
    command::{Command, Which},
    describe::{Place, places},
    doc::{Edit, Item, Typing},
    editor::{Editor, Running},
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
    /// Of a program, its source as typed here, and the document's text it was last.
    code: String,
    code_from: String,
    /// The line the caret was in last, and the lines of what was selected last.
    caret: Option<u32>,
    lines: Vec<u32>,
    /// A line to put the caret in.
    go: Option<u32>,
}

impl Text {
    /// Of the open graph `id`.
    pub fn draw(&mut self, editor: &mut Editor, id: u64, ui: &mut egui::Ui) {
        let Some(open) = editor.graphs.iter().find(|o| o.id == id) else { return };
        // A shipped program's copy edited on the canvas is graph text, shown as such.
        if open.doc.code().is_some_and(|c| !c.shipped || !open.doc.dirty()) {
            return self.source(editor, id, ui);
        }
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
fn item_of(graph: &Graph, line: &str) -> Option<Item> {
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

impl Text {
    /// A program's source, as its document holds it: editable where its host runs it (Save
    /// writes it, and its file written is built and swapped in), read only where it is shipped
    /// (written to a file of the user's, that is opened). Its build's diagnostics stand at
    /// their lines; the lines that made what is selected are marked, and the caret in a line
    /// that made nodes selects them on the canvas: by the places the structure recorded alone.
    fn source(&mut self, editor: &mut Editor, id: u64, ui: &mut egui::Ui) {
        let Some(open) = editor.graphs.iter().find(|o| o.id == id) else { return };
        let Some(code) = open.doc.code() else { return };
        // Follows the document where its text changed but by what was typed here.
        if code.text != self.code_from {
            self.code.clone_from(&code.text);
            self.code_from.clone_from(&code.text);
        }
        let (shipped, changed, said) = (code.shipped, code.changed.is_some(), code.said.clone());
        let running = open.running();
        let diagnosed = open.doc.diagnosed(open.session.reasons());
        let selected = open.doc.lines_of(&open.selected);
        let stem = open.doc.from.as_ref().and_then(|f| f.file_stem()).map_or("program".into(), |s| s.to_string_lossy().into_owned());
        let dirty = open.doc.dirty();
        ui.horizontal_wrapped(|ui| {
            if shipped {
                ui.label(RichText::new("a shipped program's source: read only").italics());
                let tip = "writes this source to a file you name and opens that, yours to edit";
                if ui.button("open as my own copy").tip(tip).clicked() {
                    ui.data_mut(|d| d.insert_temp(super::toolbar::SAVE_AS.into(), format!("{stem}.rs")));
                }
                return;
            }
            let tip = format!("writes the file ({}): written, it is built and swapped in", keys::of("save").join(", "));
            if ui.add_enabled(dirty && !changed, egui::Button::new("💾 Save")).tip(tip).clicked() {
                editor.push(Command::Save);
            }
            if let Some(r) = running {
                let colour = match r {
                    Running::AsShown | Running::Live => super::GREEN,
                    Running::Broken(_) | Running::Unbuilt(_) => RED,
                    _ => super::ORANGE,
                };
                ui.label(RichText::new(r.to_string()).color(colour));
            }
        });
        if changed {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("its file changed on disk under the text typed: neither is written over until you choose").color(super::ORANGE));
                if ui.button("take the file's").tip("the text typed is dropped").clicked() {
                    editor.push(Command::Code(Which::Id(id), Typing::File));
                }
                if ui.button("keep mine").tip("saving then writes it over the file's").clicked() {
                    editor.push(Command::Code(Which::Id(id), Typing::Mine));
                }
            });
        }
        if let Some(said) = &said {
            ui.label(RichText::new(said).color(super::ORANGE));
        }
        for (line, said) in &diagnosed {
            let r = ui.add(egui::Label::new(RichText::new(format!("line {line}: {said}")).color(RED)).wrap().sense(egui::Sense::click()));
            if r.tip("puts the caret there").clicked() {
                self.go = Some(*line);
            }
        }
        let field = ui.id().with(("source", id));
        if let Some(line) = self.go.take() {
            let at: usize = self.code.split_inclusive('\n').take(line.saturating_sub(1) as usize).map(|l| l.chars().count()).sum();
            let mut state = TextEdit::load_state(ui.ctx(), field).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(at))));
            state.store(ui.ctx(), field);
            ui.memory_mut(|m| m.request_focus(field));
        }
        let scroll = selected != self.lines && !selected.is_empty();
        self.lines.clone_from(&selected);
        let theme = CodeTheme::from_memory(ui.ctx(), ui.style());
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, width: f32| {
            let mut job = syntax_highlighting::highlight(ui.ctx(), ui.style(), &theme, text.as_str(), "rs");
            job.wrap.max_width = width;
            ui.fonts_mut(|f| f.layout_job(job))
        };
        // Its text's history is the document's: a canvas edit and typing undone in the order made.
        if !shipped && ui.memory(|m| m.has_focus(field)) {
            if keys::REDO.taken(ui.ctx()) {
                editor.push(Command::Redo);
            } else if keys::UNDO.taken(ui.ctx()) {
                editor.push(Command::Undo);
            }
        }
        let mut caret = None;
        ScrollArea::both().auto_shrink(false).id_salt(("source", id)).show(ui, |ui| {
            let rows = (ui.available_height() / ui.text_style_height(&egui::TextStyle::Monospace)) as usize;
            let under = ui.painter().add(egui::Shape::Noop);
            let mut shown = self.code.as_str();
            let out = match shipped {
                true => TextEdit::multiline(&mut shown),
                false => TextEdit::multiline(&mut self.code),
            };
            let out = out.id(field).code_editor().desired_width(f32::INFINITY).desired_rows(rows.max(8)).layouter(&mut layouter).show(ui);
            if out.response.has_focus() {
                caret = out.cursor_range.map(|r| line_of(&self.code, r.primary.index.0));
            }
            // Behind each line, what it is: red where a diagnostic stands, its words after the
            // line; lit where it made what is selected.
            let painter = ui.painter().clone();
            let (font, mut right) = (FontId::monospace(ui.text_style_height(&egui::TextStyle::Monospace) * 0.85), out.response.rect.right());
            let mut behind = vec![];
            let mut line = 1;
            for row in &out.galley.rows {
                let rect = row.rect().translate(out.galley_pos.to_vec2());
                let wide = egui::Rect::from_x_y_ranges(out.response.rect.x_range(), rect.y_range());
                let said: Vec<&str> = diagnosed.iter().filter(|d| d.0 == line).map(|d| d.1.as_str()).collect();
                if !said.is_empty() {
                    behind.push(egui::Shape::rect_filled(wide, 0.0, RED.gamma_multiply(0.18)));
                }
                if selected.contains(&line) {
                    behind.push(egui::Shape::rect_filled(wide, 0.0, super::ORANGE.gamma_multiply(0.16)));
                    if scroll {
                        ui.scroll_to_rect(wide, Some(egui::Align::Center));
                    }
                }
                let last = row.ends_with_newline || std::ptr::eq(row, out.galley.rows.last().expect("a row"));
                if last && !said.is_empty() {
                    let at = rect.right_top() + egui::vec2(24.0, 0.0);
                    right = right.max(painter.text(at, Align2::LEFT_TOP, said.join("  ·  "), font.clone(), RED).right() + 8.0);
                }
                line += u32::from(row.ends_with_newline);
            }
            painter.set(under, behind);
            ui.expand_to_include_x(right);
        });
        if self.code != self.code_from && !shipped {
            editor.push(Command::Code(Which::Id(id), Typing::Text(self.code.clone())));
            self.code_from.clone_from(&self.code);
        }
        // The caret moved to a line that made nodes: they are selected.
        if let Some(line) = caret.filter(|_| caret != self.caret) {
            self.caret = caret;
            let made = editor.graphs.iter().find(|o| o.id == id).map_or(vec![], |o| o.doc.made_on(line));
            if !made.is_empty() {
                editor.push(Command::Pick { items: made, add: false });
            }
        }
    }
}

/// The line (from 1) of the character `at` of `text`.
fn line_of(text: &str, at: usize) -> u32 {
    1 + text.chars().take(at).filter(|c| *c == '\n').count() as u32
}
