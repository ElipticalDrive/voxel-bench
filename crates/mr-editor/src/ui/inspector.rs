//! What is selected, in full: a node, an edge, or the graph itself.
use std::collections::HashMap;

use egui::{Id, RichText, ScrollArea, TextEdit, Ui};
use mr_core::{Graph, KnobDecl, graph::EdgeSpec};

use super::{RED, canvas::type_colour, keys, knobs, lines};
use crate::{
    boundary,
    command::{Command, Which},
    describe::{self, Place, PortAbout},
    doc::{EdgeId, Edit, Item, Timing},
    editor::{Editor, Open},
};

#[derive(Default)]
pub struct Inspector {
    /// The leading comments being typed, per open graph, and what they were started from.
    comments: HashMap<u64, (String, String)>,
}

/// The rows of `declared` knobs as `set` gives them, and those it sets that are not declared;
/// the one changed; those whose names `keep` says.
pub fn rows(ui: &mut Ui, id: Id, declared: &[KnobDecl], set: &[(String, f64)], reasons: &[String], keep: &dyn Fn(&str) -> bool) -> Option<(String, Option<f64>)> {
    let mut out = None;
    let value = |name: &str| set.iter().rev().find(|k| k.0 == name).map(|k| k.1);
    let undeclared = set.iter().filter(|k| !declared.iter().any(|d| d.name == k.0)).map(|k| (k.0.as_str(), None));
    for (name, decl) in declared.iter().map(|d| (d.name, Some(d))).chain(undeclared).filter(|(n, _)| keep(n)) {
        let mine = format!("`{name}`");
        let refused: Vec<String> = reasons.iter().filter(|r| r.contains("knob") && r.contains(&mine)).cloned().collect();
        let row = knobs::Row {
            mark: "",
            marked: "",
            switch: false,
            value: value(name).or(decl.map(|d| d.default)).unwrap_or(0.0),
            default: decl.map(|d| d.default),
            name,
            doc: decl.map_or("", |d| d.doc),
            modes: decl.map_or(&[], |d| d.modes),
            refused: &refused,
        };
        if let Some(to) = knobs::row(ui, id.with(name), &row) {
            out = Some((name.to_string(), to.value()));
        }
    }
    out
}

/// A line: what, and what it is.
fn line(ui: &mut Ui, what: &str, is: impl Into<RichText>) {
    ui.horizontal_wrapped(|ui| {
        ui.weak(what);
        ui.label(is.into());
    });
}

fn head(ui: &mut Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(title).strong());
}

/// The reasons that name `item`.
pub fn reasons(open: &Open, item: &Item) -> Vec<String> {
    let here = |at: &str| describe::places(open.doc.graph(), at).iter().any(|p| matches!(p, Place::Item(i, _) if i == item));
    let failure = open.session.failure().filter(|f| here(&f.at)).map(|f| f.to_string());
    let reasons = open.session.reasons().iter().filter(|r| here(&r.at)).map(|r| r.to_string());
    reasons.chain(failure).collect()
}

/// The lines of input node `i` of the shown graph, the reasons naming a row placed under it;
/// the other reasons of `why`. The inspector and the Inputs pane draw them alike.
pub fn input(editor: &Editor, open: &Open, i: &mr_core::graph::InputSpec, why: Vec<String>) -> (Vec<boundary::Line>, Vec<String>) {
    let mut lines = boundary::input(open.doc.graph(), &editor.library, &editor.outside(open), i);
    let rest = boundary::place(&mut lines, why);
    (lines, rest)
}

pub fn said(ui: &mut Ui, reasons: &[String]) {
    for r in reasons {
        ui.add(egui::Label::new(RichText::new(r).color(RED)).wrap());
    }
}

/// A port and what it is bound to.
fn port(ui: &mut Ui, p: &PortAbout, bound: &[String]) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&p.name).strong());
        ui.label(RichText::new(p.ty.as_deref().unwrap_or("type not known")).color(type_colour(p.ty.as_deref())));
    });
    ui.indent(("port", &p.name), |ui| {
        if bound.is_empty() {
            ui.weak("not bound");
        }
        bound.iter().for_each(|b| {
            ui.label(b);
        });
        p.notes.iter().for_each(|n| {
            ui.weak(n);
        });
    });
}

/// An edge from the side of one end, the timing said where it is not plain.
fn mark(e: &EdgeSpec) -> String {
    match Timing::of(e) {
        Timing::InFrame => String::new(),
        _ => format!("  ({})", e.timing()),
    }
}

impl Inspector {
    pub fn draw(&mut self, editor: &mut Editor, ui: &mut Ui) {
        let Some(open) = editor.shown() else {
            ui.label("No graph is open.");
            return;
        };
        let mut edits = vec![];
        let mut commands = vec![];
        let id = open.id;
        ScrollArea::vertical().id_salt(("inspector", id)).auto_shrink(false).show(ui, |ui| {
            match open.selected.as_slice() {
                [Item::Edge(e)] => self.edge(editor, open, e, ui, &mut edits),
                [item] => self.node(editor, open, item, ui, &mut edits, &mut commands),
                [] => self.graph(editor, open, ui, &mut edits, &mut commands),
                many => {
                    ui.strong(format!("{} selected", many.len()));
                    many.iter().for_each(|i| {
                        ui.label(match i {
                            Item::Edge(e) => e.to_string(),
                            Item::Node(n) | Item::Input(n) | Item::Output(n) => n.clone(),
                        });
                    });
                }
            }
        });
        edits.into_iter().for_each(|e| editor.push(Command::Edit(Which::Id(id), e)));
        commands.into_iter().for_each(|c| editor.push(c));
    }

    fn node(&self, editor: &Editor, open: &Open, item: &Item, ui: &mut Ui, edits: &mut Vec<Edit>, commands: &mut Vec<Command>) {
        let g = open.doc.graph();
        let why = reasons(open, item);
        let outgoing = |name: &str, port: Option<&str>| -> Vec<String> {
            let from = |e: &&EdgeSpec| e.from.node == name && port.is_none_or(|p| e.from.port == p);
            let edges = g.edges.iter().filter(from).map(|e| format!("➡ {}{}", e.to, mark(e)));
            let outputs = g.outputs.iter().filter(|(_, e)| e.node == name && port.is_none_or(|p| e.port == p));
            edges.chain(outputs.map(|(o, _)| format!("➡ output {o}"))).collect()
        };
        match item {
            Item::Input(name) => {
                let Some(i) = g.inputs.iter().find(|i| i.name == *name) else { return };
                ui.heading(RichText::new(name).strong());
                line(ui, "input of type", RichText::new(&i.ty).color(type_colour(Some(&i.ty))));
                let (lines, rest) = input(editor, open, i, why);
                said(ui, &rest);
                head(ui, "read by");
                outgoing(name, None).iter().for_each(|l| {
                    ui.label(l);
                });
                head(ui, "value");
                commands.extend(lines::all(ui, ui.id().with(("input", open.id, name)), &lines));
            }
            Item::Output(name) => {
                let Some((_, from)) = g.outputs.iter().find(|o| o.0 == *name) else { return };
                let ty = editor.library.carried(g, from, true);
                ui.heading(RichText::new(name).strong());
                line(ui, "output of", from.to_string());
                line(ui, "type", RichText::new(ty.as_deref().unwrap_or("not known")).color(type_colour(ty.as_deref())));
                let mut lines = boundary::output(g, &editor.library, &editor.outside(open), name);
                said(ui, &boundary::place(&mut lines, why));
                head(ui, "goes");
                commands.extend(lines::all(ui, ui.id().with(("output", open.id, name)), &lines));
            }
            Item::Node(id) => {
                let Some(n) = g.nodes.iter().find(|n| n.id == *id) else { return };
                let about = editor.library.node(g, n);
                ui.heading(RichText::new(id).strong());
                line(ui, "component", RichText::new(&n.component).strong());
                said(ui, &why);
                match &about.component {
                    Some(c) => {
                        ui.add(egui::Label::new(c.doc).wrap());
                        match c.node_type {
                            Some((ty, doc)) => {
                                line(ui, "node type", RichText::new(ty).strong());
                                ui.add(egui::Label::new(RichText::new(doc).weak()).wrap());
                            }
                            None => line(ui, "node type", "none declared"),
                        }
                        c.meta.iter().for_each(|(field, value)| line(ui, field, *value));
                    }
                    None => said(ui, &[format!("the library has no component `{}`", n.component)]),
                }
                head(ui, "placement");
                line(ui, "kernel", n.kernel.as_deref().unwrap_or("the default one"));
                if !n.on.is_empty() {
                    line(ui, "devices asked for", n.on.join(", "));
                }
                if let Some(api) = &n.api {
                    line(ui, "API asked for", api.as_str());
                }
                let placed = open.session.status().and_then(|s| s.placement.iter().find(|p| p.0 == *id));
                let compiles = open.session.reasons().is_empty();
                let none = if compiles { "nothing yet" } else { "nothing: the graph does not compile" };
                line(ui, "runs in", placed.filter(|_| compiles).map_or(none.into(), |p| p.1.join(", ")));
                if !about.inputs.is_empty() {
                    head(ui, "inputs");
                }
                for p in &about.inputs {
                    let edges = g.edges.iter().filter(|e| e.to.node == *id && e.to.port == p.name);
                    port(ui, p, &edges.map(|e| format!("⬅ {}{}", e.from, mark(e))).collect::<Vec<_>>());
                }
                head(ui, "outputs");
                for p in &about.outputs {
                    port(ui, p, &outgoing(id, Some(&p.name)));
                }
                let declared = about.component.as_ref().map_or(&[][..], |c| &c.knobs);
                if !declared.is_empty() || !n.knobs.is_empty() {
                    head(ui, "knobs");
                }
                if let Some((knob, value)) = rows(ui, ui.id().with(("node", open.id, id)), declared, &n.knobs, &why, &|_| true) {
                    edits.push(Edit::SetKnob { id: id.clone(), knob, value });
                }
            }
            Item::Edge(_) => {}
        }
    }

    fn edge(&self, editor: &Editor, open: &Open, id: &EdgeId, ui: &mut Ui, edits: &mut Vec<Edit>) {
        let g = open.doc.graph();
        let Some(e) = g.edges.iter().find(|e| EdgeId::of(e) == *id) else { return };
        let why = reasons(open, &Item::Edge(id.clone()));
        let ty = editor.library.edge_type(g, e);
        ui.heading(RichText::new(id.to_string()).strong());
        line(ui, "type", RichText::new(ty.as_deref().unwrap_or("not known")).color(type_colour(ty.as_deref())));
        line(ui, "timing", e.timing());
        line(ui, "fusion", match e.fuse {
            None => "as the rules decide",
            Some(true) => "marked `fuse`",
            Some(false) => "marked `apart`",
        });
        line(ui, "observed", e.observe.as_deref().unwrap_or("no"));
        said(ui, &why);
        let salt = ui.id().with(("edge", open.id, id.to_string()));
        if !e.declared_knobs().is_empty() || !e.knobs.is_empty() {
            head(ui, "knobs");
            if let Some((knob, value)) = rows(ui, salt, e.declared_knobs(), &e.knobs, &why, &|_| true) {
                edits.push(Edit::SetEdgeKnob { edge: id.clone(), knob, value });
            }
        }
        for (i, gate) in e.gates.iter().enumerate() {
            head(ui, &format!("gate {i}"));
            if let Some((knob, value)) = rows(ui, salt.with(i), mr_core::gate::KNOBS, &gate.knobs, &why, &|_| true) {
                edits.push(Edit::SetGateKnob { edge: id.clone(), gate: i, knob, value });
            }
        }
        head(ui, "how it came out");
        let compiles = open.session.reasons().is_empty();
        let status = open.session.status().filter(|_| compiles);
        let made: Vec<_> = status.map_or(vec![], |s| s.edges_of(&id.to_string()).collect());
        if made.is_empty() {
            ui.weak(if compiles { "nothing yet" } else { "the graph does not compile" });
        }
        for how in &made {
            // Made once per way: each by its own ends.
            if made.len() > 1 {
                ui.strong(&how.edge);
            }
            came_out(ui, how);
        }
    }

    /// The graph's own page.
    fn graph(&mut self, editor: &Editor, open: &Open, ui: &mut Ui, edits: &mut Vec<Edit>, commands: &mut Vec<Command>) {
        let g: &Graph = open.doc.graph();
        ui.heading(RichText::new(open.doc.name()).strong());
        let counts = [(g.nodes.len(), "node"), (g.edges.len(), "edge"), (g.inputs.len(), "input"), (g.outputs.len(), "output")];
        let counts = counts.map(|(n, what)| format!("{n} {what}{}", if n == 1 { "" } else { "s" }));
        ui.weak(counts.join(", "));
        head(ui, "description");
        let now = open.doc.content().description();
        let (typed, from) = self.comments.entry(open.id).or_insert_with(|| (now.clone(), now.clone()));
        if *from != now {
            (*typed, *from) = (now.clone(), now.clone());
        }
        let r = ui.add(TextEdit::multiline(typed).desired_width(f32::INFINITY).desired_rows(3).hint_text("the file's leading comment"));
        if r.lost_focus() {
            match ui.input(|i| keys::CANCEL.pressed(i)) {
                true => typed.clone_from(&now),
                false if *typed != now => edits.push(Edit::Describe(typed.clone())),
                false => {}
            }
        }
        let (run, check) = boundary::page(&editor.outside(open));
        for (title, lines) in [("run", run), ("checked", check)] {
            head(ui, title);
            commands.extend(lines::all(ui, ui.id().with(("page", open.id)), &lines));
        }
        let reasons = open.session.reasons();
        if !reasons.is_empty() {
            head(ui, "does not compile");
        }
        said(ui, &reasons.iter().map(|r| r.to_string()).collect::<Vec<_>>());
        if let Some(f) = open.session.failure() {
            head(ui, "failed");
            said(ui, &[f.to_string()]);
        }
    }
}

/// How an edge made came out.
fn came_out(ui: &mut Ui, how: &mr_core::EdgeShown) {
    // What the program says of it, without its ends again, its functions and parts apart.
    let bare = mr_core::EdgeShown { functions: vec![], parts: vec![], ..how.clone() }.to_string();
    for s in bare.strip_prefix(&how.edge).map_or(bare.as_str(), |s| s.trim_start_matches(": ")).split("; ") {
        ui.add(egui::Label::new(s).wrap());
    }
    if !how.parts.is_empty() {
        line(ui, "holds the parts", how.parts.join(", "));
    }
    if !how.functions.is_empty() {
        head(ui, "optional functions");
        how.functions.iter().for_each(|f| {
            ui.add(egui::Label::new(f.to_string()).wrap());
        });
    }
}
