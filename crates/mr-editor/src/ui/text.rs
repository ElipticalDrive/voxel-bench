//! A program's Rust source, editable, highlighted ([`Text::source`]), and what it makes beside its
//! lines ([`Beside`]).
use crate::ui::tip::Tip;
use egui::{
    Align2, FontId, RichText, ScrollArea, TextEdit,
    text::{CCursor, CCursorRange},
};
use egui_extras::syntax_highlighting::{self, CodeTheme};

use super::{RED, beside::{self, Beside, Did}, hint, keys, menu};
use crate::{
    command::{Ask, Command, Of, Which},
    doc::Typing,
    editor::{Editor, Running},
    explain::{Key, look},
};

/// The share of the pane the code has, beside it what its lines make.
const CODE: f32 = 0.55;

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
    pub(super) beside: Beside,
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
    /// A program's source, as its document holds it: where its host runs it, Save writes it, and
    /// its file written is built and swapped in; typed in where it is shipped, it is the user's
    /// own copy from then on. Its build's diagnostics stand at
    /// their lines; the lines that made what is selected are marked, and the caret in a line
    /// that made nodes selects them: by the places the structure recorded alone.
    fn source(&mut self, editor: &mut Editor, id: u64, ui: &mut egui::Ui) {
        let Some(open) = editor.graphs.iter().find(|o| o.id == id) else { return };
        let Some(code) = open.doc.code() else { return };
        // Asked for in the frame before: the click asking takes the focus from the text in its own.
        let went = self.go.take();
        // Follows the document where its text changed but by what was typed here (which waits
        // while an own copy to take it is made).
        if code.text != self.code_from && !editor.copying(id) {
            self.code.clone_from(&code.text);
            self.code_from.clone_from(&code.text);
        }
        let (shipped, changed, said) = (code.shipped, code.changed.is_some(), code.said.clone().map(|s| (s, code.said_at)));
        let running = open.running();
        let failed = open.session.failure().map(|f| mr_core::Invalid::new(f.at.clone(), format!("failed: {}", f.reason)));
        let reasons: Vec<mr_core::Invalid> = open.session.reasons().iter().cloned().chain(failed).collect();
        let diagnosed = open.doc.diagnosed(&reasons);
        let timed = open.around.options.time_functions;
        let selected = open.doc.lines_of(&open.selected);
        let stem = open.doc.from.as_ref().and_then(|f| f.file_stem()).map_or("program".into(), |s| s.to_string_lossy().into_owned());
        let dirty = open.doc.dirty();
        let empty = diagnosed.is_empty() && reasons.is_empty() && crate::tour::empty(open.doc.graph());
        ui.horizontal_wrapped(|ui| {
            if ui.button(menu::ADD).tip("a node, an input or an output, written into the source; what was copied").clicked() {
                editor.push(Command::Ask(Ask::menu(Of::Add)));
                self.beside.asked_here(ui);
            }
            beside::cost_switch(ui, timed).into_iter().for_each(|c| editor.push(c));
            if shipped {
                ui.label(RichText::new("a shipped program's source: typing here makes your own copy").italics());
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
        if let Some((said, at)) = &said {
            let r = ui.add(egui::Label::new(RichText::new(said).color(super::ORANGE)).wrap().sense(egui::Sense::click()));
            if let Some(line) = at && r.tip("puts the caret there").clicked() {
                self.go = Some(*line);
            }
        }
        for (line, said) in &diagnosed {
            let r = ui.add(egui::Label::new(RichText::new(format!("line {line}: {said}")).color(RED)).wrap().sense(egui::Sense::click()));
            if r.tip("puts the caret there").clicked() {
                self.go = Some(*line);
            }
        }
        if empty {
            hint::begin(ui);
        }
        if let Some(open) = editor.graphs.iter().find(|o| o.id == id) {
            let did = self.beside.elsewhere(editor, open, ui);
            self.done(did, editor);
        }
        let field = ui.id().with(("source", id));
        if let Some(line) = went {
            let at: usize = self.code.split_inclusive('\n').take(line.saturating_sub(1) as usize).map(|l| l.chars().count()).sum();
            let mut state = TextEdit::load_state(ui.ctx(), field).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(at))));
            state.store(ui.ctx(), field);
            ui.memory_mut(|m| m.request_focus(field));
        }
        let scroll = selected != self.lines && !selected.is_empty();
        self.lines.clone_from(&selected);
        let theme = CodeTheme::from_memory(ui.ctx(), ui.style());
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _: f32| {
            let mut job = syntax_highlighting::highlight(ui.ctx(), ui.style(), &theme, text.as_str(), "rs");
            // A line is one row, scrolled to its end.
            job.wrap.max_width = f32::INFINITY;
            ui.fonts_mut(|f| f.layout_job(job))
        };
        // Its text's history is the document's: an edit made beside a line and typing undone in the order made.
        if ui.memory(|m| m.has_focus(field)) {
            if keys::REDO.taken(ui.ctx()) {
                editor.push(Command::Redo);
            } else if keys::UNDO.taken(ui.ctx()) {
                editor.push(Command::Undo);
            }
        }
        let mut caret = None;
        // The code, and beside it what its lines make.
        let all = ui.available_rect_before_wrap().intersect(ui.clip_rect());
        ui.allocate_rect(all, egui::Sense::hover());
        let (left, right) = match editor.graphs.iter().any(|o| o.id == id && !o.doc.stands().is_empty()) {
            true => all.split_left_right_at_fraction(CODE),
            false => (all, egui::Rect::NOTHING),
        };
        let mut tops = vec![];
        let mut from = all.top();
        let scrolled = ScrollArea::both().auto_shrink(false).id_salt(("source", id)).show(&mut ui.new_child(egui::UiBuilder::new().id_salt("code").max_rect(left)), |ui| {
            let rows = (ui.available_height() / ui.text_style_height(&egui::TextStyle::Monospace)) as usize;
            let under = ui.painter().add(egui::Shape::Noop);
            let out = TextEdit::multiline(&mut self.code).id(field).code_editor().desired_width(f32::INFINITY).desired_rows(rows.max(8)).layouter(&mut layouter).show(ui);
            if out.response.has_focus() {
                caret = out.cursor_range.map(|r| line_of(&self.code, r.primary.index.0));
            }
            // Behind each line, what it is: red where a diagnostic stands, its words after the
            // line; lit where it made what is selected.
            let painter = ui.painter().clone();
            let (font, mut right) = (FontId::monospace(ui.text_style_height(&egui::TextStyle::Monospace) * 0.85), out.response.rect.right());
            let mut behind = vec![];
            let mut line = 1;
            let mut begins = true;
            from = out.galley_pos.y;
            for row in &out.galley.rows {
                let rect = row.rect().translate(out.galley_pos.to_vec2());
                let wide = egui::Rect::from_x_y_ranges(out.response.rect.x_range(), rect.y_range());
                if std::mem::replace(&mut begins, row.ends_with_newline) {
                    tops.push(rect.top());
                }
                let said: Vec<&str> = diagnosed.iter().filter(|d| d.0 == line).map(|d| d.1.as_str()).collect();
                if !said.is_empty() {
                    behind.push(egui::Shape::rect_filled(wide, 0.0, look(Key::LineWrong).fill));
                }
                if went == Some(line) {
                    ui.scroll_to_rect(wide, Some(egui::Align::Center));
                }
                if selected.contains(&line) {
                    behind.push(egui::Shape::rect_filled(wide, 0.0, look(Key::LinePicked).fill));
                    if scroll {
                        ui.scroll_to_rect(wide, Some(egui::Align::Center));
                    }
                }
                let last = row.ends_with_newline || std::ptr::eq(row, out.galley.rows.last().expect("a row"));
                if last && !said.is_empty() {
                    let at = rect.right_top() + egui::vec2(24.0, 0.0);
                    right = right.max(painter.text(at, Align2::LEFT_TOP, said.join("  ·  "), font.clone(), look(Key::LineWrong).words).right() + 8.0);
                }
                line += u32::from(row.ends_with_newline);
            }
            painter.set(under, behind);
            ui.expand_to_include_x(right);
            // Room to scroll to the last of what stands beside.
            ui.expand_to_include_y(from + self.beside.bottom);
        });
        if let Some(open) = editor.graphs.iter().find(|o| o.id == id).filter(|_| right.is_positive()) {
            // Scrolled by the wheel over either, as one.
            let by = ui.input(|i| i.smooth_scroll_delta.y);
            if by != 0.0 && ui.rect_contains_pointer(right) {
                let mut state = scrolled.state;
                state.offset.y = (state.offset.y - by).max(0.0);
                state.store(ui.ctx(), scrolled.id);
                ui.ctx().request_repaint();
            }
            let mut column = ui.new_child(egui::UiBuilder::new().id_salt("beside").max_rect(right));
            column.set_clip_rect(right.intersect(ui.clip_rect()));
            let row = ui.text_style_height(&egui::TextStyle::Monospace);
            let top = |line: u32| tops.get(line as usize - 1).copied();
            let did = self.beside.column(editor, open, &mut column, &top, row, from);
            self.done(did, editor);
        }
        if self.code != self.code_from {
            editor.push(Command::Code(Which::Id(id), Typing::Text(self.code.clone())));
            self.code_from.clone_from(&self.code);
        }
        // The caret moved to a line that made nodes: they are selected (but where it is only now
        // being put, for one of them).
        if let Some(line) = caret.filter(|_| caret != self.caret && self.go.is_none()) {
            self.caret = caret;
            let made = editor.graphs.iter().find(|o| o.id == id).map_or(vec![], |o| o.doc.made_on(line));
            if !made.is_empty() {
                editor.push(Command::Pick { items: made, add: false });
            }
        }
    }

    /// Does what was done beside the lines. The caret put in a line selects nothing more there.
    fn done(&mut self, did: Did, editor: &mut Editor) {
        if did.go.is_some() {
            (self.go, self.caret) = (did.go, did.go);
        }
        did.commands.into_iter().for_each(|c| editor.push(c));
    }
}

/// The line (from 1) of the character `at` of `text`.
fn line_of(text: &str, at: usize) -> u32 {
    1 + text.chars().take(at).filter(|c| *c == '\n').count() as u32
}
