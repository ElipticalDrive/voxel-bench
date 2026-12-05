//! The Explain pane: what is selected on the shown graph's canvas, in sentences; with nothing
//! selected, the legend of every mark the canvas draws, each drawn small beside its meaning.
use egui::{ScrollArea, Sense, Ui, Vec2};

use super::canvas;
use crate::{
    editor::Editor,
    explain::{self, Explained, MARKS},
};

pub fn pane(editor: &mut Editor, ui: &mut Ui) {
    ScrollArea::vertical().id_salt("explain").auto_shrink(false).show(ui, |ui| match explain::of(editor) {
        Explained::Said(lines) => {
            for l in lines {
                ui.label(l);
            }
        }
        Explained::Legend => {
            ui.weak("Nothing is selected: what the canvas's marks mean. Select something to have it explained.");
            for m in MARKS {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(64.0, 18.0), Sense::hover());
                    canvas::sample(ui, r, m.sample);
                    ui.label(format!("{}: {}", m.mark, m.means));
                });
            }
        }
    });
}
