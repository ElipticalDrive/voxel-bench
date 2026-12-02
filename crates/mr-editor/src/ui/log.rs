//! The log: what happened, with its time and graph.
use egui::{RichText, ScrollArea, Sense};

use crate::editor::Editor;

pub fn draw(editor: &Editor, ui: &mut egui::Ui) {
    ui.allocate_response([ui.available_width(), 2.0].into(), Sense::hover());
    ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
        for l in &editor.log {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new(format!("{:8.2}", l.at)).monospace().weak());
                if !l.graph.is_empty() {
                    ui.label(RichText::new(&l.graph).strong());
                }
                ui.add(egui::Label::new(&l.text).wrap());
            });
        }
    });
}
