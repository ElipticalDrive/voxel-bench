//! The window's UI: a toolbar, the view of the running programs, the shown program's text and
//! state, the status, the library, the log. It reads the editor and pushes commands; it changes nothing itself.
use crate::ui::tip::Tip;
use std::{collections::HashMap, path::PathBuf, sync::Arc};

use egui::{Color32, Panel, RichText, TextEdit};

mod beside;
pub mod canvas;
mod chain;
mod dock;
mod inspector;
pub mod keys;
pub mod knobs;
mod library;
mod lines;
mod log;
pub(crate) mod menu;
pub mod panes;
mod picker;
mod preferences;
mod settings;
mod status;
mod table;
mod text;
mod tile;
mod toolbar;
mod viewport;
mod cost;
mod explain;
mod inputs;
mod hint;
mod tour;
pub(crate) mod tip;

use crate::{
    command::{Command, Which},
    docks::Place,
    editor::{Asking, Editor},
    said::{Kind, Said},
    session::State,
};
use panes::Pane;
pub use table::laid_count;

/// What the UI keeps of its own.
#[derive(Default)]
pub struct Ui {
    toolbar: toolbar::Toolbar,
    docks: dock::Docks,
    preferences: preferences::Preferences,
    canvas: canvas::Canvas,
    inspector: inspector::Inspector,
    settings: settings::Settings,
    chain: chain::Chain,
    picker: picker::Picker,
    library: library::Library,
    menu: menu::Menu,
    /// The text being edited, per open program.
    texts: HashMap<u64, text::Text>,
    /// The tiles' pictures, by program and output.
    pictures: HashMap<(u64, String), viewport::Picture>,
    /// The tile being saved.
    saving: Option<viewport::Saving>,
    /// Where the programs with no file are to be saved, asked before closing.
    files: HashMap<u64, String>,
    /// Whether a tile has the keyboard.
    flying: bool,
    /// The size this frame gives each program: that of the tile of the first of its values drawn,
    /// in the order it gives them.
    sizes: HashMap<u64, (usize, [u32; 2])>,
    fullscreen: bool,
    inputs: inputs::Inputs,
}

pub(crate) const GREEN: Color32 = Color32::from_rgb(90, 190, 100);
pub(crate) const BLUE: Color32 = Color32::from_rgb(90, 150, 240);
pub(crate) const ORANGE: Color32 = Color32::from_rgb(240, 160, 60);
pub(crate) const RED: Color32 = Color32::from_rgb(235, 90, 80);

/// A state's colour.
pub fn colour(state: &State) -> Color32 {
    match state {
        State::Runs { .. } | State::Building => GREEN,
        State::Compiling { .. } => BLUE,
        State::NotAsShown(_) | State::NothingRuns(_) => ORANGE,
        State::Failed(_) => RED,
    }
}

/// What a picture of a run says of it when it does not run as shown: a short label, its colour.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub label: String,
    pub colour: Color32,
}

/// The label of a paused run, with the keys that run it again.
pub fn paused() -> String {
    format!("⏸ paused ({} runs)", keys::of("run").join(", "))
}

/// How a run in `state` is marked, `paused` by the user, wherever its picture or its control is:
/// nothing while it runs as shown. A failure stays until compiled anew, paused or not.
pub fn mark(state: &State, paused: bool) -> Option<Mark> {
    let (label, colour) = match state {
        State::Failed(f) => (format!("failed at {}: {}", f.at, f.reason.lines().next().unwrap_or("")), RED),
        _ if paused => (self::paused(), BLUE),
        State::Runs { .. } => return None,
        State::Building => ("building…".into(), GREEN),
        State::Compiling { .. } | State::NotAsShown(_) | State::NothingRuns(_) => (state.to_string(), colour(state)),
    };
    Some(Mark { label, colour })
}

/// A state's dot: a disc, a quarter of one in a ring while building.
pub fn dot(ui: &mut egui::Ui, state: &State) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(12.0), egui::Sense::hover());
    let (at, colour) = (rect.center(), colour(state));
    if matches!(state, State::Building) {
        let around = |i: i32| at + 4.5 * egui::Vec2::angled((i as f32 / 8.0 - 1.0) * std::f32::consts::FRAC_PI_2);
        let quarter = std::iter::once(at).chain((0..=8).map(around)).collect();
        ui.painter().circle_stroke(at, 4.5, egui::Stroke::new(1.0, colour));
        ui.painter().add(egui::Shape::convex_polygon(quarter, colour, egui::Stroke::NONE));
    } else {
        ui.painter().circle_filled(at, 4.5, colour);
    }
    r
}

/// Asks for a picture of the window, to be saved at `path`.
pub fn shoot(ctx: &egui::Context, path: PathBuf) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(path)));
}

/// The pictures of the window that came, with where each is to be saved.
pub(crate) fn shots(ctx: &egui::Context) -> Vec<(PathBuf, Arc<egui::ColorImage>)> {
    ctx.input(|i| {
        let shot = |e: &egui::Event| match e {
            egui::Event::Screenshot { user_data, image, .. } => {
                let path = user_data.data.as_ref()?.downcast_ref::<PathBuf>()?;
                Some((path.clone(), image.clone()))
            }
            _ => None,
        };
        i.events.iter().filter_map(shot).collect()
    })
}

impl Ui {
    pub fn draw(&mut self, editor: &mut Editor, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if editor.view.fullscreen != self.fullscreen {
            self.fullscreen = editor.view.fullscreen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        }
        if ctx.input(|i| i.viewport().close_requested()) && !editor.leave {
            editor.push(Command::Quit);
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.texts.retain(|id, _| editor.graphs.iter().any(|o| o.id == *id));
        self.pictures.retain(|(id, _), _| editor.graphs.iter().any(|o| o.id == *id));
        self.preferences.apply(editor, &ctx);
        if editor.asked.is_none() {
            self.texts.values_mut().for_each(|t| t.beside.asked = None);
        }
        // What is drawn from here on says so itself.
        editor.view.drawn = Some(vec![]);
        let flying = std::mem::take(&mut self.flying);
        keys::shortcuts(editor, &ctx, flying);
        if !self.fullscreen {
            Panel::top("toolbar").show(ui, |ui| self.toolbar.draw(editor, ui));
            egui::CentralPanel::no_frame().show(ui, |ui| self.docks(editor, ui));
        } else {
            egui::CentralPanel::no_frame().show(ui, |ui| self.alone(editor, ui));
        }
        self.windows(editor, &ctx, flying);
        for (id, (_, size)) in self.sizes.drain() {
            if let Some(o) = editor.graphs.iter_mut().find(|o| o.id == id) {
                o.session.shown_at(size);
            }
        }
        tour::draw(editor, &ctx);
        let alone = editor.alone();
        if self.asks_in(&ctx, editor.docks.place(Pane::GRAPH) != Place::Window || alone == Some(Pane::GRAPH)) {
            let drawn = match alone {
                Some(p) => p == Pane::GRAPH,
                None => editor.docks.visible(Pane::GRAPH),
            };
            self.asked(editor, ui, drawn);
        }
        if let Some(text) = editor.to_clipboard.take() {
            ctx.copy_text(text);
        }
        if let Some((_, output, _)) = editor.view.to_save.take() {
            editor.note("", Said::new(Kind::File, "", format!("the picture of {output} is not saved: the view shows no tile of it")));
        }
        preferences::window(editor, &ctx);
        self.ask(editor, &ctx);
    }

    /// Whether the picker or menu open is drawn in the window of `ctx`: that whose source it was
    /// asked for beside, else as `otherwise` says.
    fn asks_in(&self, ctx: &egui::Context, otherwise: bool) -> bool {
        self.texts.values().find_map(|t| t.beside.asked).map_or(otherwise, |a| a.0 == ctx.viewport_id())
    }

    /// The picker or menu open; `canvas`: the canvas is drawn.
    fn asked(&mut self, editor: &mut Editor, ui: &egui::Ui, canvas: bool) {
        let under_toolbar = ui.ctx().content_rect().left_top() + egui::vec2(8.0, 30.0);
        // Asked for at a place of the canvas, it is not beside a source.
        let placed = editor.asked.as_ref().is_some_and(|a| a.1.at.is_some());
        let beside = self.texts.values_mut().find(|t| t.beside.asked.is_some() && !placed);
        let at = beside.as_ref().and_then(|t| t.beside.asked).map(|a| a.1);
        let pos = at.or(self.canvas.asked(editor).filter(|_| canvas)).unwrap_or(under_toolbar);
        self.picker.draw(editor, ui, pos);
        if let Some(item) = self.menu.draw(editor, ui, pos) {
            match beside {
                Some(t) => t.beside.rename(item),
                None => self.canvas.rename_item(item),
            }
        }
    }

    /// The graph pane: the switch between the shown program's canvas and its text, and beside it
    /// whether the text's notes say all the canvas shows; then the one chosen.
    fn graph(&mut self, editor: &mut Editor, ui: &mut egui::Ui) {
        let shown = editor.shown().map(|o| (o.id, o.as_text));
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.add_enabled_ui(shown.is_some(), |ui| {
                for (text, label, tip) in [(false, "✏ graph", "the canvas: boxes and wires"), (true, "📄 text", "the program's source, editable")] {
                    let on = shown.is_some_and(|s| s.1 == text);
                    if ui.selectable_label(on, label).tip(tip).clicked() && !on {
                        editor.push(Command::AsText(Which::Shown, text));
                    }
                }
            });
        });
        match shown {
            Some((_, true)) => {
                egui::Frame::new().inner_margin(egui::Margin::symmetric(6, 2)).show(ui, |ui| self.text(editor, ui));
            }
            _ => self.canvas.draw(editor, ui),
        }
    }

    /// The shown program's state, the reasons it does not compile, its text.
    fn text(&mut self, editor: &mut Editor, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        let Some(open) = editor.shown() else {
            ui.label("No program is open.");
            return;
        };
        let (id, name) = (open.id, open.name(&editor.graphs));
        status::state(editor, id, &name, ui);
        self.texts.entry(id).or_default().draw(editor, id, ui);
    }
    /// The question asked before unsaved edits are dropped.
    fn ask(&mut self, editor: &mut Editor, ctx: &egui::Context) {
        let Some(asking) = editor.asking else {
            self.files.clear();
            return;
        };
        let mut pushed = vec![];
        let modal = egui::Modal::new("asking".into()).show(ctx, |ui| {
            ui.strong("Unsaved edits");
            let unsaved = editor.graphs.iter().filter(|o| match asking {
                Asking::Close(id) => o.id == id,
                Asking::Quit => o.doc.dirty(),
            });
            let mut saves = vec![];
            for o in unsaved {
                ui.horizontal(|ui| {
                    ui.label(o.name(&editor.graphs));
                    saves.push(Command::Select(Which::Id(o.id)));
                    if let Some(p) = &o.doc.path {
                        ui.weak(p.to_string_lossy());
                        saves.push(Command::Save);
                        return;
                    }
                    let path = self.files.entry(o.id).or_insert_with(|| "new.rs".into());
                    ui.add(TextEdit::singleline(path).desired_width(300.0));
                    if std::path::Path::new(path).exists() {
                        ui.label(RichText::new("replaces the file there").color(ORANGE));
                    }
                    saves.push(Command::SaveAs(path.clone()));
                });
            }
            if let Some(why) = &editor.refused {
                ui.label(RichText::new(why).color(RED));
            }
            let (drop, again) = match asking {
                Asking::Close(id) => (Command::Discard(Which::Id(id)), Command::Close(Which::Id(id))),
                Asking::Quit => (Command::Leave, Command::Quit),
            };
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    // What could not be saved is asked of again.
                    pushed.append(&mut saves);
                    pushed.push(again);
                }
                if ui.button("Discard").clicked() {
                    pushed.push(drop);
                }
                if ui.button("Cancel").clicked() {
                    pushed.push(Command::Stay);
                }
            });
        });
        if pushed.is_empty() && modal.should_close() {
            pushed.push(Command::Stay);
        }
        pushed.into_iter().for_each(|c| editor.push(c));
    }
}

/// How much larger than its own size text is.
pub(crate) fn text_scale(ui: &egui::Ui) -> f32 {
    ui.style().text_styles[&egui::TextStyle::Body].size / egui::Style::default().text_styles[&egui::TextStyle::Body].size
}
