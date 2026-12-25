//! A program's Rust source, editable, highlighted ([`Text::source`]).
use crate::ui::tip::Tip;
use egui::{
    Align2, FontId, RichText, ScrollArea, TextEdit,
    text::{CCursor, CCursorRange},
};
use egui_extras::syntax_highlighting::{self, CodeTheme};

use super::{RED, keys};
use crate::{
    command::{Command, Which},
    doc::Typing,
    editor::{Editor, Running},
};

/// The source of one open program being edited.
#[derive(Default)]
pub struct Text {
    /// Its source as typed here, and the document's text it was last.
    code: String,
    code_from: String,
    /// The line the caret was in last, and the lines of what was selected last.
    caret: Option<u32>,
    lines: Vec<u32>,
    /// A line to put the caret in.
    go: Option<u32>,
}

impl Text {
    /// Of the open program `id`: its program's source.
    pub fn draw(&mut self, editor: &mut Editor, id: u64, ui: &mut egui::Ui) {
        let Some(open) = editor.graphs.iter().find(|o| o.id == id) else { return };
        if open.doc.code().is_none() {
            ui.label(RichText::new("it has no source").italics());
            return;
        }
        self.source(editor, id, ui)
    }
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
