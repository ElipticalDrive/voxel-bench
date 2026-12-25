//! The log: what happened, with its time, program and kind.
use crate::ui::tip::Tip;
use std::sync::Arc;

use egui::ScrollArea;

use super::table;
use crate::{
    command::{Command, Which},
    doc::Item,
    editor::{Editor, Line},
    report::{Cell, Tone},
    said::Kind,
};

/// What the log's rows are made of: the lines said, the kinds hidden, each program's (number,
/// version, name).
type LogKey = (u64, String, Vec<(u64, u64, String)>);

/// The item a line names, if its program is open and has it.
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
        if ui.button("copy").tip("the lines shown, to the clipboard").clicked() {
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
    // The rows are made again only when a line was said, kinds hidden or shown, or a program
    // changed (what a line names).
    let id = ui.id().with("log rows");
    let mut hidden: Vec<&str> = editor.hidden.iter().map(|k| k.name()).collect();
    hidden.sort();
    let graphs = editor.graphs.iter().map(|o| (o.id, o.doc.version(), o.name(&editor.graphs)));
    let key = (editor.said, hidden.join(" "), graphs.collect::<Vec<_>>());
    type Kept = Arc<(LogKey, Vec<String>, Vec<Vec<Cell>>)>;
    let kept = ui.data(|d| d.get_temp::<Kept>(id)).filter(|k| k.0 == key).unwrap_or_else(|| {
        let lines: Vec<&Line> = editor.lines().collect();
        let rows = lines.iter().map(|l| row(editor, l)).collect();
        Arc::new((key, lines.iter().map(|l| l.graph.clone()).collect(), rows))
    });
    ui.data_mut(|d| d.insert_temp(id, kept.clone()));
    ScrollArea::vertical().id_salt("log").auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
        const COLUMNS: &[(&str, bool)] = &[("seconds", true), ("program", false), ("kind", false), ("what", false)];
        if kept.2.is_empty() {
            let kinds = Kind::ALL.iter().filter(|k| !editor.hidden.contains(k)).map(|k| k.name()).collect::<Vec<_>>();
            ui.weak(format!("Nothing yet: what happens is listed here as it does, of the kinds ticked ({}).", kinds.join(", ")));
        }
        if let Some((item, n)) = table::draw(ui, "log", COLUMNS, &kept.2) {
            pushed.push(Command::PickIn(Which::Named(kept.1[n].clone()), item));
        }
    });
    pushed.into_iter().for_each(|c| editor.push(c));
}
