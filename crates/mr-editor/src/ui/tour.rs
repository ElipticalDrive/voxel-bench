//! The tour's window: the step shown in words, with "do it for me", back and leave.
use egui::{Align2, Context, Window};

use crate::{
    command::Command,
    editor::Editor,
    tour::{self, Touring},
};

/// Draws the tour played, if one is.
pub fn draw(editor: &mut Editor, ctx: &Context) {
    let Some(playing) = &editor.tour else { return };
    let (at, count) = (playing.at, playing.steps.len());
    let said = playing.step().map(|s| tour::words(&s.say, &editor.library));
    let mut pressed = None;
    Window::new("Tour: a first graph").anchor(Align2::LEFT_BOTTOM, [12.0, -12.0]).resizable(false).collapsible(false).show(ctx, |ui| {
        ui.set_max_width(360.0);
        match &said {
            Some(said) => {
                ui.weak(format!("step {} of {count}", at + 1));
                ui.label(said);
            }
            None => {
                ui.label("The tour is done: the program is yours to change.");
            }
        }
        ui.horizontal(|ui| {
            if said.is_some() && ui.button("do it for me").clicked() {
                pressed = Some(Touring::Do);
            }
            if at > 0 && ui.button("back").clicked() {
                pressed = Some(Touring::Back);
            }
            if ui.button("leave").clicked() {
                pressed = Some(Touring::Leave);
            }
        });
    });
    if let Some(t) = pressed {
        editor.push(Command::Tour(t));
    }
}
