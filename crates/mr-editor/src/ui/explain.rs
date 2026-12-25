//! The Explain pane: what the pointer is over (as the hint line learns it), else what is selected
//! on the shown program's canvas, in sentences; with neither, the legend of every mark the canvas
//! draws, each drawn small beside its meaning.
use egui::{ScrollArea, Sense, Ui, Vec2};

use super::{canvas, hint::Under};
use crate::{
    editor::Editor,
    explain::{self, Explained, MARKS, Pointed},
};

impl Under {
    /// What the Explain pane says over it.
    pub fn of(mut self, pointed: Pointed) -> Under {
        self.of = Some(pointed);
        self
    }
}

/// Where what the pointer is over is kept for the pane, with the pass it was learnt in.
fn pointed_id() -> egui::Id {
    egui::Id::new("explain pointed")
}

/// The pointer is over `pointed` this pass (nothing said by `None`). A value's row is the finest
/// thing: what it is drawn on (a node) does not take its place in the same pass.
pub fn point(ui: &Ui, pointed: Option<Pointed>) {
    let Some(pointed) = pointed else { return };
    let pass = ui.ctx().cumulative_pass_nr();
    let row = ui.data(|d| d.get_temp::<(u64, Pointed)>(pointed_id())).is_some_and(|(at, p)| at == pass && matches!(p, Pointed::Said(_)));
    if row && !matches!(pointed, Pointed::Said(_)) {
        return;
    }
    ui.data_mut(|d| d.insert_temp(pointed_id(), (pass, pointed)));
}

pub fn pane(editor: &mut Editor, ui: &mut Ui) {
    let pass = ui.ctx().cumulative_pass_nr();
    // Learnt this pass or the one before (the pane may be drawn before what it explains); kept
    // while the pointer is over the pane itself, to be read.
    let reading = ui.rect_contains_pointer(ui.max_rect());
    let pointed = ui.data(|d| d.get_temp::<(u64, Pointed)>(pointed_id())).filter(|(at, _)| reading || at + 1 >= pass).map(|p| p.1);
    ScrollArea::vertical().id_salt("explain").auto_shrink(false).show(ui, |ui| match explain::at(editor, pointed.as_ref()) {
        Explained::Said(lines) => {
            for l in lines {
                ui.label(l);
            }
        }
        Explained::Legend => {
            ui.weak("Nothing is pointed at or selected: what the canvas's marks mean. Point at something or select it to have it explained.");
            for m in MARKS.iter() {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(64.0, 18.0), Sense::hover());
                    canvas::sample(ui, r, m);
                    ui.label(format!("{}: {}", m.mark, m.means));
                });
            }
        }
    });
}
