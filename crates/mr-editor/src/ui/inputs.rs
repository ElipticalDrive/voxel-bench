//! Every input node of the shown program in one list: a heading per input (its name, type and
//! what feeds it), its lines under it as the inspector draws them, a filter on top. A change is
//! the same command the inspector and what stands beside its line give.
use egui::{RichText, ScrollArea, TextEdit, Ui};

use super::{type_colour, inspector, lines, settings::has};
use crate::{boundary, doc::Item, editor::Editor};

#[derive(Default)]
pub struct Inputs {
    /// The words a heading or a line must have, each anywhere.
    filter: String,
}

impl Inputs {
    pub fn draw(&mut self, editor: &mut Editor, ui: &mut Ui) {
        let hint = "filter: input, type, world or field";
        ui.add(TextEdit::singleline(&mut self.filter).hint_text(hint).desired_width(f32::INFINITY));
        let Some(open) = editor.shown() else {
            ui.label("No program is open.");
            return;
        };
        let mut commands = vec![];
        ScrollArea::vertical().id_salt(("inputs", open.id)).auto_shrink(false).show(ui, |ui| {
            let mut any = false;
            for i in &open.doc.graph().inputs {
                let why = inspector::reasons(&editor.library, open, &Item::Input(i.name.clone()));
                let (lines, rest) = inspector::input(editor, open, i, why);
                let feeds = boundary::summary(&lines);
                let heading = format!("{} {} {feeds}", i.name, i.ty);
                let whole = has(&heading, &self.filter);
                let kept: Vec<_> = lines.iter().filter(|l| whole || has(&format!("{heading} {}", lines::name(l)), &self.filter)).collect();
                if !whole && kept.is_empty() {
                    continue;
                }
                any = true;
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&i.name).strong());
                    ui.label(RichText::new(&i.ty).color(type_colour(Some(&i.ty))));
                    ui.weak(&feeds);
                });
                inspector::said(ui, &rest);
                commands.extend(lines::all(ui, ui.id().with(("inputs", open.id, &i.name)), kept));
            }
            if !any {
                match self.filter.trim().is_empty() {
                    true => ui.weak(format!("The program has no inputs: an input node is listed here once there is one ({}).", super::hint::reached(super::menu::ADD_INPUT))),
                    false => ui.weak("No input is as the filter says."),
                };
            }
        });
        commands.into_iter().for_each(|c| editor.push(c));
    }
}
