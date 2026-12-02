//! The window's UI: a toolbar, the view of the running graphs, the shown graph's text and
//! state, the log. It reads the editor and pushes commands; it changes nothing itself.
use std::{collections::HashMap, path::PathBuf, sync::Arc};

use egui::{Color32, Panel};

pub mod canvas;
mod inspector;
mod keys;
pub mod knobs;
mod log;
mod menu;
mod picker;
mod status;
mod text;
mod toolbar;
mod viewport;

use crate::{
    command::{Command, Pane, Which},
    editor::{Asking, Editor},
    session::State,
    values::Shown,
};

/// What the UI keeps of its own.
#[derive(Default)]
pub struct Ui {
    toolbar: toolbar::Toolbar,
    canvas: canvas::Canvas,
    inspector: inspector::Inspector,
    picker: picker::Picker,
    menu: menu::Menu,
    /// The text being edited, per open graph.
    texts: HashMap<u64, text::Text>,
    /// The tiles' pictures, by graph and output.
    pictures: HashMap<(u64, String), viewport::Picture>,
    shown: Shown,
    /// Whether a tile has the keyboard.
    flying: bool,
    fullscreen: bool,
}

pub const GREEN: Color32 = Color32::from_rgb(90, 190, 100);
pub const BLUE: Color32 = Color32::from_rgb(90, 150, 240);
pub const ORANGE: Color32 = Color32::from_rgb(240, 160, 60);
pub const RED: Color32 = Color32::from_rgb(235, 90, 80);

/// A state's colour.
pub fn colour(state: &State) -> Color32 {
    match state {
        State::Runs { .. } | State::Building => GREEN,
        State::Compiling { .. } => BLUE,
        State::NotAsShown(_) | State::NothingRuns(_) => ORANGE,
        State::Failed(_) => RED,
    }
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
pub fn shots(ctx: &egui::Context) -> Vec<(PathBuf, Arc<egui::ColorImage>)> {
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
        keys::shortcuts(editor, &ctx, self.flying);
        if !self.fullscreen {
            Panel::top("toolbar").show(ui, |ui| self.toolbar.draw(editor, ui));
            let shows = |p| editor.panes.contains(&p);
            let (graph, view, inspector, text, log) = (shows(Pane::Graph), shows(Pane::View), shows(Pane::Inspector), shows(Pane::Text), shows(Pane::Log));
            self.flying &= view;
            if log {
                Panel::bottom("log").resizable(true).default_size(130.0).show(ui, |ui| log::draw(editor, ui));
            }
            let width = ui.available_width();
            if text && (graph || view || inspector) {
                Panel::left("text").resizable(true).default_size(0.28 * width).show(ui, |ui| self.text(editor, ui));
            } else if text {
                egui::CentralPanel::default().show(ui, |ui| self.text(editor, ui));
            }
            // The view and the inspector under it are at the right of the canvas, if it is shown.
            if graph && (view || inspector) {
                Panel::right("right").resizable(true).frame(egui::Frame::NONE).default_size(0.4 * width).size_range(120.0..=0.85 * width).show(ui, |ui| self.right(editor, ui, view, inspector));
            } else if view || inspector {
                egui::CentralPanel::no_frame().show(ui, |ui| self.right(editor, ui, view, inspector));
            }
            if graph {
                let frame = egui::Frame::NONE.fill(ui.visuals().panel_fill);
                egui::CentralPanel::no_frame().frame(frame).show(ui, |ui| self.canvas.draw(editor, ui));
            }
        } else {
            egui::CentralPanel::no_frame().show(ui, |ui| self.view(editor, ui));
        }
        self.asked(editor, ui);
        if let Some(text) = editor.to_clipboard.take() {
            ctx.copy_text(text);
        }
        ask(editor, &ctx);
    }

    /// The picker or menu open.
    fn asked(&mut self, editor: &mut Editor, ui: &egui::Ui) {
        let under_toolbar = ui.ctx().content_rect().left_top() + egui::vec2(8.0, 30.0);
        let on_canvas = !self.fullscreen && editor.panes.contains(&Pane::Graph);
        let pos = self.canvas.asked(editor).filter(|_| on_canvas).unwrap_or(under_toolbar);
        self.picker.draw(editor, ui, pos);
        if let Some(item) = self.menu.draw(editor, ui, pos) {
            self.canvas.rename_item(item);
        }
    }

    /// The view, the inspector under it.
    fn right(&mut self, editor: &mut Editor, ui: &mut egui::Ui, view: bool, inspector: bool) {
        if inspector && view {
            let high = ui.available_height();
            Panel::bottom("inspector").resizable(true).default_size(0.42 * high).size_range(60.0..=0.85 * high).show(ui, |ui| self.inspector.draw(editor, ui));
        } else if inspector {
            egui::CentralPanel::default().show(ui, |ui| self.inspector.draw(editor, ui));
        }
        if view {
            egui::CentralPanel::no_frame().show(ui, |ui| self.view(editor, ui));
        }
    }

    /// The shown graph's state, the reasons it does not compile, its text.
    fn text(&mut self, editor: &mut Editor, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        let Some(open) = editor.shown() else {
            ui.label("No graph is open.");
            return;
        };
        let (id, name) = (open.id, open.name(&editor.graphs));
        status::draw(editor, id, &name, ui);
        self.texts.entry(id).or_default().draw(editor, id, ui);
    }
}

/// The question asked before unsaved edits are dropped.
fn ask(editor: &mut Editor, ctx: &egui::Context) {
    let Some(asking) = editor.asking else { return };
    let mut pushed = vec![];
    egui::Modal::new("asking".into()).show(ctx, |ui| {
        let unsaved = editor.graphs.iter().filter(|o| match asking {
            Asking::Close(id) => o.id == id,
            Asking::Quit => o.doc.dirty(),
        });
        let names: Vec<String> = unsaved.map(|o| o.name(&editor.graphs)).collect();
        ui.label(format!("Unsaved edits: {}", names.join(", ")));
        ui.horizontal(|ui| {
            let drop = match asking {
                Asking::Close(id) => Command::Discard(Which::Id(id)),
                Asking::Quit => Command::Leave,
            };
            if let Asking::Close(id) = asking
                && ui.button("Save and close").clicked()
            {
                pushed.extend([Command::Stay, Command::Select(Which::Id(id)), Command::Save, Command::Close(Which::Id(id))]);
            }
            if ui.button("Drop them").clicked() {
                pushed.push(drop);
            }
            if ui.button("Cancel").clicked() {
                pushed.push(Command::Stay);
            }
        });
    });
    pushed.into_iter().for_each(|c| editor.push(c));
}
