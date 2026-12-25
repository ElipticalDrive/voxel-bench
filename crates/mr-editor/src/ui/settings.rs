//! Every knob of the shown program in one list: a heading per node (its name and component),
//! per edge and per gate that has knobs, the rows under it as the inspector draws them, a filter
//! on top. A change is the same edit the inspector and what stands beside its line make.
use egui::{RichText, ScrollArea, TextEdit, Ui};
use mr_core::KnobDecl;

use super::inspector::{reasons, rows};
use crate::{
    command::{Command, Which},
    doc::{EdgeId, Edit, Item},
    editor::Editor,
};

#[derive(Default)]
pub(crate) struct Settings {
    /// The words a heading or a knob's name must have, each anywhere.
    filter: String,
}

/// Whether `text` has every one of `words`, letter case aside.
pub fn has(text: &str, words: &str) -> bool {
    let text = text.to_lowercase();
    words.to_lowercase().split_whitespace().all(|w| text.contains(w))
}

/// A group of knobs to list: its heading's words, what was set and what is declared.
struct Knobs<'a> {
    title: String,
    what: String,
    item: Item,
    declared: Vec<KnobDecl>,
    set: &'a [(String, f64)],
    edit: Box<dyn Fn(String, Option<f64>) -> Edit + 'a>,
}

impl Settings {
    pub fn draw(&mut self, editor: &mut Editor, ui: &mut Ui) {
        ui.add(TextEdit::singleline(&mut self.filter).hint_text("filter: node, component or knob").desired_width(f32::INFINITY));
        let Some(open) = editor.shown() else {
            ui.label("No program is open.");
            return;
        };
        let g = open.doc.graph();
        let mut groups: Vec<Knobs> = vec![];
        for n in &g.nodes {
            let about = editor.library.node(g, n);
            let declared = about.component.map_or(vec![], |c| c.knobs);
            let id = n.id.clone();
            let edit = move |knob, value| Edit::SetKnob { id: id.clone(), knob, value };
            groups.push(Knobs { title: n.id.clone(), what: n.component.clone(), item: Item::Node(n.id.clone()), declared, set: &n.knobs, edit: Box::new(edit) });
        }
        for e in &g.edges {
            let edge = EdgeId::of(e);
            let title = edge.to_string();
            let item = Item::Edge(edge.clone());
            let by = edge.clone();
            let edit = move |knob, value| Edit::SetEdgeKnob { edge: by.clone(), knob, value };
            groups.push(Knobs { title: title.clone(), what: "edge".into(), item: item.clone(), declared: e.declared_knobs().to_vec(), set: &e.knobs, edit: Box::new(edit) });
            for (i, gate) in e.gates.iter().enumerate() {
                let edge = edge.clone();
                let edit = move |knob, value| Edit::SetGateKnob { edge: edge.clone(), gate: i, knob, value };
                let what = format!("gate {i}");
                groups.push(Knobs { title: title.clone(), what, item: item.clone(), declared: mr_core::gate::KNOBS.to_vec(), set: &gate.knobs, edit: Box::new(edit) });
            }
        }
        let mut edits = vec![];
        let shown = open.id;
        ScrollArea::vertical().id_salt(("settings", shown)).auto_shrink(false).show(ui, |ui| {
            let mut any = false;
            for k in &groups {
                let heading = format!("{} {}", k.title, k.what);
                let whole = has(&heading, &self.filter);
                let keep = |name: &str| whole || has(&format!("{heading} {name}"), &self.filter);
                let names = k.declared.iter().map(|d| d.name).chain(k.set.iter().map(|s| s.0.as_str()));
                if !names.into_iter().any(keep) {
                    continue;
                }
                any = true;
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&k.title).strong());
                    ui.weak(&k.what);
                });
                let why = reasons(&editor.library, open, &k.item);
                let id = ui.id().with(("settings", shown, &heading));
                if let Some((knob, value)) = rows(ui, id, &k.declared, k.set, &why, &keep) {
                    edits.push((k.edit)(knob, value));
                }
            }
            if !any {
                match self.filter.trim().is_empty() {
                    true => ui.weak(format!("The program has no knobs: a node's are listed here once it has any ({}).", super::hint::reached(super::menu::ADD_NODE))),
                    false => ui.weak("No knob is as the filter says."),
                };
            }
        });
        drop(groups);
        edits.into_iter().for_each(|e| editor.push(Command::Edit(Which::Id(shown), e)));
    }
}
