//! The log: what happened, with its time, graph and kind.
use egui::ScrollArea;

use super::table;
use crate::{
    command::{Command, Which},
    doc::Item,
    editor::{Editor, Line},
    report::{Cell, Tone},
    said::Kind,
};

/// The item a line names, if its graph is open and has it.
fn named(editor: &Editor, l: &Line) -> Option<Item> {
    let open = editor.graphs.iter().find(|o| o.name(&editor.graphs) == l.graph)?;
    Cell::at(open.doc.graph(), &l.place).item.filter(|_| !l.place.is_empty())
}

fn row(editor: &Editor, l: &Line) -> Vec<Cell> {
    let tone = match l.kind {
        Kind::Reason | Kind::Refused | Kind::Failure | Kind::Command => Tone::Bad,
        _ => Tone::Plain,
    };
    vec![
        Cell::weak(format!("{:.2}", l.at)),
        Cell::new(&l.graph),
        Cell::weak(l.kind.name()),
        Cell { tone, item: named(editor, l), ..Cell::new(&l.text) },
    ]
}

pub fn draw(editor: &mut Editor, ui: &mut egui::Ui) {
    let mut pushed = vec![];
    ui.horizontal_wrapped(|ui| {
        if ui.button("copy").on_hover_text("the lines shown, to the clipboard").clicked() {
            pushed.push(Command::CopyLog);
        }
        ui.separator();
        for kind in Kind::ALL {
            let mut on = !editor.hidden.contains(kind);
            if ui.checkbox(&mut on, kind.name()).changed() {
                pushed.push(Command::LogKind(*kind, on));
            }
        }
    });
    ui.separator();
    ScrollArea::vertical().id_salt("log").auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
        let lines: Vec<&Line> = editor.lines().collect();
        let rows: Vec<Vec<Cell>> = lines.iter().map(|l| row(editor, l)).collect();
        const COLUMNS: &[(&str, bool)] = &[("seconds", true), ("graph", false), ("kind", false), ("what", false)];
        if let Some((item, n)) = table::draw(ui, "log", COLUMNS, &rows) {
            pushed.push(Command::PickIn(Which::Named(lines[n].graph.clone()), item));
        }
    });
    pushed.into_iter().for_each(|c| editor.push(c));
}
