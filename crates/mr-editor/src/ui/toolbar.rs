//! The toolbar: files, undo, the open graphs, run and pause, the rates.
use std::path::Path;

use egui::{RichText, TextEdit};

use super::{RED, dot, keys};
use crate::{
    boundary::{self, Change},
    choose::Choice,
    command::{Ask, Command, Which},
    editor::Editor,
};

/// Set in egui's memory: Save as asks for a path.
pub const SAVE_AS: &str = "save as";

#[derive(Default)]
pub struct Toolbar {
    /// What is typed: a path to save as, the rates.
    save_as: Option<String>,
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
        let r = ui.add(TextEdit::singleline(&mut self.typed).desired_width(38.0 * super::text_scale(ui)).text_color_opt(colour).hint_text("none"));
        let r = r.on_hover_text(doc);
        if !r.lost_focus() {
            return None;
        }
        if ui.input(|i| keys::CANCEL.pressed(i)) {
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

/// A button of two arrows, one each way (the fonts have no such sign).
/// The worlds that feed an input of the shown graph, the button naming those chosen: it opens
/// their picker, where picking one makes it feed every input it can.
fn worlds(editor: &mut Editor, ui: &mut egui::Ui) {
    let Some(open) = editor.shown() else { return };
    let all = boundary::feeders(open.doc.graph(), &editor.library);
    let chosen = |w: &str| open.around.worlds.iter().any(|c| c.1 == w);
    let names: Vec<_> = all.iter().filter(|(w, _)| chosen(w.name)).map(|(w, _)| w.name).collect();
    let title = if names.is_empty() { "none chosen".into() } else { names.join(", ") };
    let tip = format!("the world: pick one to feed every input of the shown graph it can ({})", keyed("worlds"));
    if ui.add_enabled(!all.is_empty(), egui::Button::new(format!("🌍 {title}"))).on_hover_text(tip).clicked() {
        editor.push(Command::Ask(Ask::pick(Choice::Worlds, None)));
    }
}

fn swap(ui: &mut egui::Ui) -> egui::Response {
    let high = ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y;
    let r = ui.add(egui::Button::new("").min_size([1.4 * high, high].into()));
    let stroke = egui::Stroke::new(1.5, ui.style().interact(&r).fg_stroke.color);
    let (at, half, head) = (r.rect.center(), 0.36 * high, 0.14 * high);
    for way in [1.0, -1.0] {
        let y = at.y - way * 0.16 * high;
        let tip = egui::pos2(at.x + way * half, y);
        ui.painter().line_segment([egui::pos2(at.x - way * half, y), tip], stroke);
        for side in [1.0, -1.0] {
            ui.painter().line_segment([tip, tip + egui::vec2(-way * head, side * head)], stroke);
        }
    }
    r
}

/// Each input of the shown graph some world feeds, as a menu of those worlds: a click makes one
/// feed that input alone (its lighting from one world, its geometry from another).
fn sources(editor: &mut Editor, ui: &mut egui::Ui) {
    let Some(open) = editor.shown() else { return };
    let all = boundary::sources(open.doc.graph(), &editor.library);
    let chosen = |i: &str| open.around.worlds.iter().find(|c| c.0 == i).map(|c| c.1.as_str());
    let (mut picked, mut asked) = (None, false);
    let menu = ui.add_enabled_ui(!all.is_empty(), |ui| {
        ui.menu_button("📥 inputs", |ui| {
            if ui.button("🌍 a world for all…").on_hover_text("the worlds' picker: one feeds every input it can").clicked() {
                asked = true;
            }
            for (input, worlds) in &all {
                ui.menu_button(format!("{input} ← {}", chosen(input).unwrap_or("none")), |ui| {
                    for w in worlds {
                        let text = format!("{} {}", if chosen(input) == Some(w.name) { "✔" } else { "  " }, w.name);
                        if ui.button(text).on_hover_text(w.doc).clicked() {
                            picked = Some(Change::World { input: input.clone(), world: w.name.to_string() });
                        }
                    }
                });
            }
        })
    });
    menu.inner.response.on_hover_text("what feeds each input of the shown graph: one click feeds that input alone");
    if let Some(change) = picked {
        editor.push(Command::Around(Which::Shown, change));
    }
    if asked {
        editor.push(Command::Ask(Ask::pick(Choice::Worlds, None)));
    }
}

impl Toolbar {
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
            if ui.button("📂 Open").on_hover_text("a graph file, or an empty graph").clicked() {
                editor.push(Command::Ask(Ask::pick(Choice::File { beside: false }, None)));
            }
            if ui.button("📄 Copy").on_hover_text("open a graph as a copy: of no file, saving asks where and never writes the file read").clicked() {
                editor.push(Command::Ask(Ask::pick(Choice::Copy, None)));
            }
            if ui.add_enabled(path.is_some(), egui::Button::new("💾 Save")).on_hover_text(keyed("save")).clicked() {
                editor.push(Command::Save);
            }
            if ui.add_enabled(some, egui::Button::new("Save as")).clicked() {
                self.save_as = Some(path.as_ref().map_or("graphs/".into(), |p| p.to_string_lossy().into_owned()));
            }
            if ui.add_enabled(undo, egui::Button::new("⟲")).on_hover_text(format!("undo ({})", keyed("undo"))).clicked() {
                editor.push(Command::Undo);
            }
            if ui.add_enabled(redo, egui::Button::new("⟳")).on_hover_text(format!("redo ({})", keyed("redo"))).clicked() {
                editor.push(Command::Redo);
            }
            ui.separator();
            self.tabs(editor, ui);
            ui.separator();
            worlds(editor, ui);
            sources(editor, ui);
            if ui.button("⌨ commands").on_hover_text(format!("the palette: every command, found by words typed ({})", keyed("palette"))).clicked() {
                editor.push(crate::palette::open());
            }
            let (mark, said) = if editor.paused { ("▶", "run") } else { ("⏸", "pause") };
            if ui.button(mark).on_hover_text(format!("{said} every renderer ({})", keyed(said))).clicked() {
                editor.push(Command::Pause(!editor.paused));
            }
            if ui.add_enabled(some, egui::Button::new("↻")).on_hover_text(format!("restart the shown graph's renderer ({})", keys::RESTART.names())).clicked() {
                editor.push(Command::Restart(Which::Shown));
            }
            if let Some(fps) = self.cap.draw(ui, "cap fps", editor.cap, "the frame cap, in frames per second; empty: none") {
                editor.push(Command::Cap(fps));
            }
            if let Some(fps) = self.want.draw(ui, "want fps", editor.want, "the rate wanted, the frames judged against it; empty: none (the cap, if any)") {
                editor.push(Command::Want(fps));
            }
            ui.separator();
            if swap(ui).on_hover_text("the view in the centre and the graph where it was, or back").clicked() {
                editor.push(Command::Swap);
            }
            if ui.button("⚙").on_hover_text("preferences: the scales, the fly speed, the frame cap and rate").clicked() {
                editor.push(Command::Preferences(!editor.preferences));
            }
            if let Some(notice) = &editor.notice {
                ui.label(RichText::new(notice).color(super::ORANGE));
                if ui.small_button("✖").on_hover_text("read").clicked() {
                    editor.push(Command::Heard);
                }
            }
            if let Some(why) = &editor.refused {
                ui.label(RichText::new(why).color(RED));
            }
            for doing in editor.files.words() {
                ui.label(RichText::new(format!("{doing}…")).color(super::ORANGE));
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
            .map(|o| (o.id, o.name(&editor.graphs), o.session.state(), o.doc.dirty(), o.doc.path.clone(), o.doc.from.clone()))
            .collect();
        for (id, name, state, dirty, path, from) in tabs {
            dot(ui, &state).on_hover_text(state.to_string());
            let label = if dirty { format!("{name} *") } else { name };
            let tab = ui.selectable_label(Some(id) == shown, label);
            let tab = match (&path, &from) {
                (Some(p), _) => tab.on_hover_text(p.to_string_lossy()),
                (None, Some(f)) => tab.on_hover_text(format!("a copy of {}: no file, saving asks where", f.display())),
                (None, None) => tab,
            };
            if tab.clicked() {
                editor.push(Command::Select(Which::Id(id)));
            }
            if ui.small_button("✖").on_hover_text("close").clicked() {
                editor.push(Command::Close(Which::Id(id)));
            }
        }
        if ui.button("+").on_hover_text("open another beside").clicked() {
            editor.push(Command::Ask(Ask::pick(Choice::File { beside: true }, None)));
        }
    }

    /// The question where to save.
    fn saving(&mut self, editor: &mut Editor, ctx: &egui::Context) {
        let Some(path) = &mut self.save_as else { return };
        let (mut save, mut cancel) = (false, false);
        let modal = egui::Modal::new("saving".into()).show(ctx, |ui| {
            ui.label("Save as");
            let r = ui.add(TextEdit::singleline(path).desired_width(420.0));
            save = r.lost_focus() && ui.input(|i| keys::TAKE.pressed(i));
            if Path::new(path).exists() {
                ui.label(RichText::new("replaces the file there").color(super::ORANGE));
            }
            ui.horizontal(|ui| {
                save |= ui.button("Save").clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        cancel |= modal.should_close();
        if save {
            editor.push(Command::SaveAs(path.clone()));
        }
        if save || cancel {
            self.save_as = None;
        }
    }
}

/// The keys of the Keys table running the script's command `name`.
fn keyed(name: &str) -> String {
    keys::of(name).join(", ")
}
