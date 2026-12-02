//! An open graph's state as a line, and the reasons it does not compile, whole.
use egui::{RichText, ScrollArea};

use super::{ORANGE, colour, dot};
use crate::{
    command::{Command, Which},
    editor::Editor,
    session::State,
};

/// Of graph `id`, named `name`.
pub fn draw(editor: &mut Editor, id: u64, name: &str, ui: &mut egui::Ui) {
    let Some(open) = editor.graphs.iter().find(|o| o.id == id) else { return };
    let state = open.session.state();
    let mut restart = false;
    ui.horizontal_wrapped(|ui| {
        dot(ui, &state);
        ui.strong(name);
        ui.label(RichText::new(state.to_string()).color(colour(&state)));
        if matches!(state, State::Failed(_)) {
            restart = ui.button("↻ restart").clicked();
        }
    });
    let reasons = open.session.reasons();
    if !reasons.is_empty() {
        ScrollArea::vertical().id_salt("reasons").max_height(ui.available_height() * 0.4).auto_shrink([false, true]).show(ui, |ui| {
            for r in reasons {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&r.at).color(ORANGE).strong());
                    ui.label(&r.reason);
                });
            }
        });
    }
    ui.separator();
    if restart {
        editor.push(Command::Restart(Which::Id(id)));
    }
}
