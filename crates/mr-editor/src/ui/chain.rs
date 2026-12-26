//! The chain of post effects, as the editor holds it ([`crate::chain`]): its effects in order,
//! each with the unit it runs on, its knobs drawn by the rows every knob has
//! ([`super::inspector::rows`]), buttons
//! moving and removing it, the step closing it last, exchanged but never moved nor removed, and the components the chain may take after the shown program to add.
//! A change is a [`Command::Chain`], as a script's.
use egui::{ComboBox, RichText, ScrollArea, Ui};
use mr_core::Library;
use mr_parts::chain::places;

use super::{inspector::rows, tip::Tip};
use crate::{
    chain::{Change, carriers, closing, missing, offered, outputs},
    command::{Command, Which},
    doc::Edit,
    editor::Editor,
};

#[derive(Default)]
pub struct Chain {
    /// Made at the first draw.
    known: Option<Known>,
}

/// The library, the components a chain may hold among its effects, each with the type it refines,
/// and those that can close one.
type Known = (Library, Vec<(&'static str, String)>, Vec<&'static str>);

impl Chain {
    pub fn draw(&mut self, editor: &mut Editor, ui: &mut Ui) {
        let (lib, all, closers) = self.known.get_or_insert_with(|| {
            let lib = mr_parts::library();
            let all = carriers(&lib);
            let closers = closing(&lib);
            (lib, all, closers)
        });
        let mut changes = vec![];
        ui.weak("Run behind the programs, in this order: the editor's setting, no program's.");
        let fits = editor.shown().map_or(vec![], |o| offered(all, o.doc.graph(), lib));
        ui.horizontal(|ui| {
            ComboBox::from_id_salt("chain add").selected_text("add an effect").show_ui(ui, |ui| {
                if fits.is_empty() {
                    ui.weak("No component refines what the shown program gives.");
                }
                for (name, ty) in &fits {
                    if ui.selectable_label(false, *name).tip(format!("refines a `{ty}`")).clicked() {
                        changes.push(Change::Add(name.to_string()));
                    }
                }
            });
        });
        // The outputs of the shown program of the type the first effect refines: the one named is
        // refined, or else the only one.
        let first = editor.chain.effects.first().and_then(|e| all.iter().find(|(n, _)| *n == e.component));
        let given = editor.shown().map_or(vec![], |o| outputs(o.doc.graph(), lib));
        if let Some((_, ty)) = first {
            let named = editor.chain.refines.clone();
            ui.horizontal(|ui| {
                ui.label("refines");
                let text = named.clone().unwrap_or("the only output of its type".into());
                ComboBox::from_id_salt("chain refines").selected_text(text).show_ui(ui, |ui| {
                    if ui.selectable_label(named.is_none(), "the only output of its type").clicked() {
                        changes.push(Change::Refines(None));
                    }
                    for (name, _) in given.iter().filter(|(_, t)| t == ty) {
                        let on = named.as_ref() == Some(name);
                        if ui.selectable_label(on, name).tip(format!("a `{ty}`")).clicked() {
                            changes.push(Change::Refines(Some(name.clone())));
                        }
                    }
                });
            });
        }
        // What the chain lacks and an edge of the shown program carries: offered as an output,
        // added only as the user says.
        let lacking = editor.shown().map_or(vec![], |o| missing(&editor.chain, o.doc.graph(), lib));
        let mut added = None;
        for m in &lacking {
            ui.label(format!("`{}` needs a `{}`, which no output gives:", m.effect, m.ty));
            for from in &m.from {
                if ui.button(format!("add output {} ({from})", from.port)).clicked() {
                    added = Some(from.clone());
                }
            }
        }
        if let Some((from, o)) = added.zip(editor.shown()) {
            let g = o.doc.graph();
            let taken = |n: &str| g.nodes.iter().any(|m| m.id == n) || g.inputs.iter().any(|i| i.name == n) || g.outputs.iter().any(|o| o.0 == n);
            let name = (1..).map(|i| if i == 1 { from.port.clone() } else { format!("{}{i}", from.port) }).find(|n| !taken(n)).expect("unbounded");
            editor.push(Command::Edit(Which::Shown, Edit::AddOutput { name, from }));
        }
        let last = editor.chain.effects.len().saturating_sub(1);
        ScrollArea::vertical().id_salt("chain").auto_shrink(false).show(ui, |ui| {
            if editor.chain.effects.is_empty() {
                ui.weak("The chain holds no effect: the programs' outputs are shown as they are, brought to the view's size.");
            }
            let closes = editor.chain.last(lib);
            for (at, effect) in editor.chain.effects.iter().chain(&closes).enumerate() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if at == editor.chain.effects.len() {
                        ui.label(format!("{at}. to the view's size by"));
                        ComboBox::from_id_salt("chain closing").selected_text(&effect.component).show_ui(ui, |ui| {
                            for name in closers.iter() {
                                if ui.selectable_label(effect.component == *name, *name).clicked() {
                                    changes.push(Change::Closing(Some(name.to_string())));
                                }
                            }
                        });
                        return;
                    }
                    ui.label(RichText::new(format!("{at}. {}", effect.component)).strong());
                    if ui.add_enabled(at > 0, egui::Button::new("⏶")).tip("earlier").clicked() {
                        changes.push(Change::Move(at, at - 1));
                    }
                    if ui.add_enabled(at < last, egui::Button::new("⏷")).tip("later").clicked() {
                        changes.push(Change::Move(at, at + 1));
                    }
                    if ui.button("✖").tip("remove").clicked() {
                        changes.push(Change::Remove(at));
                    }
                });
                // Its place, among the units of the shown program it has code for.
                let component = lib.component(&effect.component);
                let units = editor.shown().zip(component).map_or(vec![], |(o, c)| places(o.doc.graph(), lib, &c));
                ui.horizontal(|ui| {
                    ui.label("runs on");
                    let where_written = "the unit of what it refines";
                    let text = effect.place.as_deref().unwrap_or(where_written);
                    ComboBox::from_id_salt(("chain place", at)).selected_text(text).show_ui(ui, |ui| {
                        let tip = "the unit of what writes the output refined, where it has code there, else the default unit";
                        if ui.selectable_label(effect.place.is_none(), where_written).tip(tip).clicked() {
                            changes.push(Change::Place(at, None));
                        }
                        for unit in units {
                            if ui.selectable_label(effect.place.as_deref() == Some(unit), unit).clicked() {
                                changes.push(Change::Place(at, Some(unit.into())));
                            }
                        }
                    });
                });
                let declared = editor.library.component(&effect.component).map_or(vec![], |c| c.knobs.clone());
                let id = ui.id().with(("chain", at, &effect.component));
                if let Some((knob, value)) = rows(ui, id, &declared, &effect.knobs, &[], &|_| true) {
                    changes.push(Change::Knob(at, knob, value));
                }
            }
        });
        changes.into_iter().for_each(|c| editor.push(Command::Chain(c)));
    }
}
