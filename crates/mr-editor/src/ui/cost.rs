//! The Cost pane: what the shown program's last measured frame cost, row by row.
use crate::ui::tip::Tip;
use std::time::Duration;

use egui::ScrollArea;

use super::table;
use crate::{
    command::{Command, Which},
    cost,
    editor::Editor,
};

pub fn pane(editor: &mut Editor, ui: &mut egui::Ui) {
    let Some(open) = editor.shown() else {
        ui.label("No program is shown.");
        return;
    };
    let Some(c) = open.session.cost() else {
        ui.label("Measuring the shown program's frames: the first comes with its next frame.");
        ui.ctx().request_repaint_after(Duration::from_millis(250));
        return;
    };
    let fps = open.session.speed().map_or("–".into(), |(fps, _)| format!("{fps:.1}"));
    let share = 100.0 * cost::measured_share(c);
    ui.label(format!("frame {:.2} ms   {fps} fps   {share:.1} % measured", 1e3 * c.whole.as_secs_f64()))
        .tip("the driver's turn giving the last measured frame; fps over the last second");
    let rows = cost::cells(c, open.doc.graph());
    let mut picked = None;
    ScrollArea::vertical().id_salt("cost").auto_shrink(false).show(ui, |ui| {
        picked = table::draw(ui, "cost", cost::COLUMNS, &rows);
    });
    if let Some((item, _)) = picked {
        editor.push(Command::PickIn(Which::Shown, item));
    }
    ui.ctx().request_repaint_after(Duration::from_millis(250));
}
