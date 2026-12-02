//! The toolbar: files, undo, the open graphs, run and pause, the rates.
use std::path::{Path, PathBuf};

use egui::{Key, RichText, TextEdit};

use super::{RED, dot};
use crate::{
    command::{Command, Pane, Which},
    doc::Content,
    editor::Editor,
};

/// Set in egui's memory: Save as asks for a path.
pub const SAVE_AS: &str = "save as";

#[derive(Default)]
pub struct Toolbar {
    /// What is typed: a path to open, one to save as, the filter of the files, the rates.
    path: String,
    save_as: Option<String>,
    filter: String,
    cap: Rate,
    want: Rate,
}

/// A rate's field.
#[derive(Default)]
struct Rate {
    typed: String,
    of: Option<f64>,
    refused: bool,
}

impl Rate {
    /// Applies on Enter or when it loses focus; Escape takes the typing back.
    fn draw(&mut self, ui: &mut egui::Ui, name: &str, now: Option<f64>, doc: &str) -> Option<Option<f64>> {
        if now != self.of {
            self.of = now;
            self.typed = now.map_or(String::new(), |f| f.to_string());
            self.refused = false;
        }
        ui.label(name);
        let colour = self.refused.then_some(RED);
        let r = ui.add(TextEdit::singleline(&mut self.typed).desired_width(38.0).text_color_opt(colour).hint_text("none"));
        let r = r.on_hover_text(doc);
        if !r.lost_focus() {
            return None;
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.typed = now.map_or(String::new(), |f| f.to_string());
            self.refused = false;
            return None;
        }
        let typed = self.typed.trim();
        let to = match typed {
            "" => Some(None),
            t => t.parse().ok().filter(|f: &f64| f.is_finite() && *f > 0.0).map(Some),
        };
        self.refused = to.is_none();
        to.filter(|t| *t != now)
    }
}

/// The graph files of `graphs/`.
fn shipped() -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir("graphs")
        .map_or(vec![], |d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "graph")).collect());
    all.sort();
    all
}

impl Toolbar {
    /// The menu of files; `beside`: opened another time even if open.
    fn files(&mut self, editor: &mut Editor, ui: &mut egui::Ui, beside: bool) {
        ui.set_min_width(260.0);
        if ui.button("New").clicked() {
            editor.push(Command::New);
            ui.close();
        }
        let typed = ui.add(TextEdit::singleline(&mut self.path).hint_text("a path to open").desired_width(250.0));
        if typed.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.path.is_empty() {
            editor.push(Command::Open { path: std::mem::take(&mut self.path), beside });
            ui.close();
        }
        ui.add(TextEdit::singleline(&mut self.filter).hint_text("filter").desired_width(250.0));
        let words: Vec<String> = self.filter.split_whitespace().map(str::to_lowercase).collect();
        let fits = |p: &Path| words.iter().all(|w| p.to_string_lossy().to_lowercase().contains(w));
        let recent = editor.recent.clone();
        let shipped = shipped();
        egui::ScrollArea::vertical().max_height(560.0).show(ui, |ui| {
            for (title, list) in [("recent", &recent), ("graphs/", &shipped)] {
                if !list.is_empty() {
                    ui.weak(title);
                }
                for p in list.iter().filter(|p| fits(p)) {
                    let r = ui.button(p.to_string_lossy());
                    let clicked = r.clicked();
                    r.on_hover_ui(|ui| {
                        let said = std::fs::read_to_string(p).map_err(|e| e.to_string());
                        match said.and_then(|t| Content::parse(&t)) {
                            Ok(c) => ui.label(c.description()),
                            Err(e) => ui.label(RichText::new(e).color(RED)),
                        };
                    });
                    if clicked {
                        editor.push(Command::Open { path: p.to_string_lossy().into_owned(), beside });
                        ui.close();
                    }
                }
            }
        });
    }

    pub fn draw(&mut self, editor: &mut Editor, ui: &mut egui::Ui) {
        let asked = ui.data_mut(|d| d.remove_temp::<bool>(SAVE_AS.into()));
        let open = editor.shown();
        let path = open.and_then(|o| o.doc.path.clone());
        let (some, undo, redo) = (open.is_some(), open.is_some_and(|o| o.doc.can_undo()), open.is_some_and(|o| o.doc.can_redo()));
        if some && asked.is_some() {
            self.save_as = Some("graphs/".into());
        }
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("📂 Open", |ui| self.files(editor, ui, false));
            if ui.add_enabled(path.is_some(), egui::Button::new("💾 Save")).on_hover_text("Ctrl+S").clicked() {
                editor.push(Command::Save);
            }
            if ui.add_enabled(some, egui::Button::new("Save as")).clicked() {
                self.save_as = Some(path.as_ref().map_or("graphs/".into(), |p| p.to_string_lossy().into_owned()));
            }
            if ui.add_enabled(undo, egui::Button::new("⟲")).on_hover_text("undo (Ctrl+Z)").clicked() {
                editor.push(Command::Undo);
            }
            if ui.add_enabled(redo, egui::Button::new("⟳")).on_hover_text("redo (Ctrl+Shift+Z, Ctrl+Y)").clicked() {
                editor.push(Command::Redo);
            }
            ui.separator();
            self.tabs(editor, ui);
            ui.separator();
            let (mark, said) = if editor.paused { ("▶", "run") } else { ("⏸", "pause") };
            if ui.button(mark).on_hover_text(format!("{said} every renderer")).clicked() {
                editor.push(Command::Pause(!editor.paused));
            }
            if ui.add_enabled(some, egui::Button::new("↻")).on_hover_text("restart the shown graph's renderer (F5)").clicked() {
                editor.push(Command::Restart(Which::Shown));
            }
            if let Some(fps) = self.cap.draw(ui, "cap fps", editor.cap, "the frame cap, in frames per second; empty: none") {
                editor.push(Command::Cap(fps));
            }
            if let Some(fps) = self.want.draw(ui, "want fps", editor.want, "the rate wanted, the frames judged against it; empty: none (the cap, if any)") {
                editor.push(Command::Want(fps));
            }
            ui.separator();
            for (pane, name) in Pane::ALL {
                let on = editor.panes.contains(&pane);
                if ui.selectable_label(on, name).clicked() {
                    editor.push(Command::Show(pane, !on));
                }
            }
            if let Some(why) = &editor.refused {
                ui.label(RichText::new(why).color(RED));
            }
        });
        self.saving(editor, ui.ctx());
        ui.add_space(1.0);
    }

    /// The open graphs.
    fn tabs(&mut self, editor: &mut Editor, ui: &mut egui::Ui) {
        let shown = editor.shown().map(|o| o.id);
        let tabs: Vec<_> = editor
            .graphs
            .iter()
            .map(|o| (o.id, o.name(&editor.graphs), o.session.state(), o.doc.dirty(), o.doc.path.clone()))
            .collect();
        for (id, name, state, dirty, path) in tabs {
            dot(ui, &state).on_hover_text(state.to_string());
            let label = if dirty { format!("{name} *") } else { name };
            let tab = ui.selectable_label(Some(id) == shown, label);
            let tab = match &path {
                Some(p) => tab.on_hover_text(p.to_string_lossy()),
                None => tab,
            };
            if tab.clicked() {
                editor.push(Command::Select(Which::Id(id)));
            }
            if ui.small_button("✖").on_hover_text("close").clicked() {
                editor.push(Command::Close(Which::Id(id)));
            }
        }
        ui.menu_button("+", |ui| self.files(editor, ui, true)).response.on_hover_text("open another beside");
    }

    /// The question where to save.
    fn saving(&mut self, editor: &mut Editor, ctx: &egui::Context) {
        let Some(path) = &mut self.save_as else { return };
        let (mut save, mut cancel) = (false, false);
        egui::Modal::new("saving".into()).show(ctx, |ui| {
            ui.label("Save as");
            let r = ui.add(TextEdit::singleline(path).desired_width(420.0));
            save = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if Path::new(path).exists() {
                ui.label(RichText::new("replaces the file there").color(super::ORANGE));
            }
            ui.horizontal(|ui| {
                save |= ui.button("Save").clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if save {
            editor.push(Command::SaveAs(path.clone()));
        }
        if save || cancel {
            self.save_as = None;
        }
    }
}
