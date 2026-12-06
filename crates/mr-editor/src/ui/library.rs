//! The library browsed: components by node type, edge types, APIs, worlds.
use egui::{CollapsingHeader, RichText, ScrollArea, Sense, TextEdit, Ui};

use super::{RED, canvas::type_colour, keys};
use crate::{
    catalogue::{self, APIS, COMPONENTS, TYPES},
    choose::{Entry, Group},
    command::Command,
    describe::PortAbout,
    editor::Editor,
    scene::number,
};

/// A component dragged.
pub struct Dragged(pub String);

#[derive(Default)]
pub struct Library {
    /// What is typed in the filter.
    typed: String,
}

fn head(ui: &mut Ui, title: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(title).strong());
}

fn wrapped(ui: &mut Ui, text: impl Into<RichText>) {
    ui.add(egui::Label::new(text.into()).wrap());
}

fn port(ui: &mut Ui, p: &PortAbout) {
    ui.horizontal_wrapped(|ui| {
        ui.label(&p.name);
        ui.label(RichText::new(p.ty.as_deref().unwrap_or("")).color(type_colour(p.ty.as_deref())));
        if !p.notes.is_empty() {
            ui.weak(p.notes.join("; "));
        }
    });
}

/// A group opened or folded by its header; `open`: where nothing is remembered.
fn section(editor: &Editor, ui: &mut Ui, key: String, title: impl Into<egui::WidgetText>, open: bool, pushed: &mut Vec<Command>, inside: impl FnOnce(&mut Ui, &mut Vec<Command>)) -> egui::Response {
    let key = format!("library/{key}");
    let open = editor.section(&key, open);
    let r = CollapsingHeader::new(title).id_salt(&key).open(Some(open)).show(ui, |ui| inside(ui, pushed));
    if r.header_response.clicked() {
        pushed.push(Command::Section(key, !open));
    }
    r.header_response
}

fn component(editor: &Editor, ui: &mut Ui, name: &str) {
    let Some(c) = editor.library.component(name) else { return };
    wrapped(ui, c.doc);
    for (field, value) in c.meta {
        ui.horizontal_wrapped(|ui| {
            ui.weak(*field);
            ui.label(*value);
        });
    }
    ui.horizontal_wrapped(|ui| {
        ui.weak("has code for");
        ui.label(if c.apis.is_empty() { "no API".into() } else { c.apis.join(", ") });
    });
    for (title, ports) in [("inputs", &c.inputs), ("outputs", &c.outputs)] {
        if !ports.is_empty() {
            head(ui, title);
            ports.iter().for_each(|p| port(ui, p));
        }
    }
    if !c.knobs.is_empty() {
        head(ui, "knobs");
    }
    for k in &c.knobs {
        ui.horizontal_wrapped(|ui| {
            ui.label(k.name);
            let mode = k.modes.iter().find(|m| m.value == k.default);
            ui.weak(format!("default {}", mode.map_or(number(k.default), |m| m.name.into())));
            if !k.modes.is_empty() {
                ui.weak(format!("modes: {}", k.modes.iter().map(|m| m.name).collect::<Vec<_>>().join(", ")));
            }
        });
        ui.indent(("knob", k.name), |ui| wrapped(ui, RichText::new(k.doc).weak()));
    }
    head(ui, "recorded scores");
    match editor.scores.of(name) {
        Err(why) => wrapped(ui, RichText::new(why).color(RED)),
        Ok(all) if all.is_empty() => {
            ui.weak("none");
        }
        Ok(all) => {
            for (key, outputs) in all {
                wrapped(ui, key);
                ui.indent(("score", key), |ui| outputs.iter().for_each(|o| wrapped(ui, RichText::new(o).weak())));
            }
        }
    }
}

fn edge_type(editor: &Editor, ui: &mut Ui, name: &str) {
    let Some(t) = editor.library.edge_types.iter().find(|t| t.name == name) else { return };
    wrapped(ui, t.said());
    if !t.functions.is_empty() {
        head(ui, "optional functions");
        t.functions.iter().for_each(|f| wrapped(ui, f));
    }
    if !t.parts.is_empty() {
        head(ui, "parts given on demand");
        t.parts.iter().for_each(|(p, doc)| wrapped(ui, format!("{p}: {doc}")));
    }
    for (title, ports) in [("given by", &t.given), ("taken by", &t.taken)] {
        if !ports.is_empty() {
            head(ui, title);
            wrapped(ui, ports.join(", "));
        }
    }
}

fn api(editor: &Editor, ui: &mut Ui, name: &str) {
    let Some(a) = editor.library.api_facts.iter().find(|a| a.name == name) else { return };
    a.facts.iter().for_each(|f| wrapped(ui, f));
    head(ui, "device slots reached here");
    if a.slots.is_empty() {
        ui.weak("none");
    }
    for (slot, host) in &a.slots {
        let named = editor.names.now().and_then(|n| n.iter().find(|n| n.0 == name && n.1 == *slot));
        let mut said = slot.to_string();
        if *host {
            said += " (the host)";
        }
        match named.map(|n| &n.2) {
            None => said += ": asked for its name…",
            Some(Ok(n)) if n.is_empty() => said += ": a device with no name of its own",
            Some(Ok(n)) => said += &format!(": {n}"),
            Some(Err(why)) => said += &format!(": does not open: {why}"),
        }
        wrapped(ui, said);
    }
}

fn world(editor: &Editor, ui: &mut Ui, name: &str) {
    let Some(w) = editor.library.worlds.iter().find(|w| w.name == name) else { return };
    wrapped(ui, w.doc);
    ui.horizontal_wrapped(|ui| {
        ui.weak("feeds");
        w.feeds.iter().for_each(|f| drop(ui.label(RichText::new(f).color(type_colour(Some(f))))));
    });
    if !w.settings.is_empty() {
        head(ui, "settings");
    }
    for (name, default, doc) in w.settings {
        ui.horizontal_wrapped(|ui| {
            ui.label(*name);
            ui.weak(format!("default {}", number(*default)));
        });
        ui.indent(("setting", name), |ui| wrapped(ui, RichText::new(*doc).weak()));
    }
}

/// An entry of `section`, opened by its name.
fn entry(editor: &Editor, ui: &mut Ui, of: &str, e: &Entry, pushed: &mut Vec<Command>) {
    let what = match of {
        COMPONENTS => "component",
        TYPES => "edge type",
        APIS => "API",
        _ => "world",
    };
    let marks = if e.marks.is_empty() { String::new() } else { format!("   {}", e.marks.join(", ")) };
    let mut title = RichText::new(format!("{}{marks}", e.text));
    if of == TYPES {
        title = title.color(type_colour(Some(&e.text)));
    }
    let r = section(editor, ui, format!("{what} {}", e.key), title, false, pushed, |ui, _| match of {
        COMPONENTS => component(editor, ui, &e.key),
        TYPES => edge_type(editor, ui, &e.key),
        APIS => api(editor, ui, &e.key),
        _ => world(editor, ui, &e.key),
    });
    if of == COMPONENTS {
        let r = r.interact(Sense::click_and_drag());
        if keys::ADD.started(&r) {
            r.dnd_set_drag_payload(Dragged(e.key.clone()));
        }
        if keys::ADD.dragged(&r) {
            egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), r.id, egui::PopupAnchor::Pointer).show(|ui| ui.label(format!("{}: onto the canvas", e.text)));
        }
        if r.hovered() {
            super::hint::mark(ui, keys::On::Lists, super::hint::Under::at(&[keys::At::Component], e.text.clone()));
        }
        r.on_hover_text(&e.doc);
    }
}

fn group(editor: &Editor, ui: &mut Ui, g: &Group, pushed: &mut Vec<Command>) {
    let title = RichText::new(format!("{} ({})", g.name, g.entries.len())).strong();
    let r = section(editor, ui, format!("type {}", g.name), title, true, pushed, |ui, pushed| {
        let Some(t) = editor.library.node_types.iter().find(|t| t.name == g.name) else {
            g.entries.iter().for_each(|e| entry(editor, ui, COMPONENTS, e, pushed));
            return;
        };
        wrapped(ui, RichText::new(t.doc).weak());
        let takes = if t.takes.is_empty() { "nothing".into() } else { t.takes.join(", ") };
        wrapped(ui, RichText::new(format!("takes {takes}; gives {}", t.gives.join(", "))).weak());
        for f in t.form {
            let listed = f.values.iter().map(|v| v.name).collect::<Vec<_>>().join(", ");
            let values = if f.subtype { "a subtype: the values its references state".into() } else { listed };
            wrapped(ui, RichText::new(format!("states `{}` ({values}): {}", f.name, f.doc)).weak());
        }
        g.entries.iter().for_each(|e| entry(editor, ui, COMPONENTS, e, pushed));
    });
    r.on_hover_text(&g.doc);
}

impl Library {
    pub fn draw(&mut self, editor: &mut Editor, ui: &mut Ui) {
        let mut pushed = vec![];
        let field = ui.id().with("filter");
        if !ui.memory(|m| m.has_focus(field)) {
            self.typed.clone_from(&editor.filter);
        }
        let r = ui.add(TextEdit::singleline(&mut self.typed).id(field).hint_text("filter: words, each anywhere").desired_width(f32::INFINITY));
        if r.changed() {
            pushed.push(Command::Filter(self.typed.clone()));
        }
        let mut apis = false;
        ScrollArea::vertical().id_salt("library").auto_shrink(false).show(ui, |ui| {
            for (name, groups) in catalogue::sections(&editor.library, &editor.filter) {
                let n: usize = groups.iter().map(|g| g.entries.len()).sum();
                let title = RichText::new(format!("{name} ({n})")).heading();
                section(editor, ui, name.into(), title, true, &mut pushed, |ui, pushed| {
                    if name == COMPONENTS {
                        groups.iter().for_each(|g| group(editor, ui, g, pushed));
                        return;
                    }
                    apis |= name == APIS;
                    groups.iter().flat_map(|g| &g.entries).for_each(|e| entry(editor, ui, name, e, pushed));
                });
            }
        });
        // Their devices are opened to be asked for their names once an API is looked at.
        let looked = |a: &str| editor.section(&format!("library/API {a}"), false);
        editor.wanted.names |= apis && editor.library.apis.iter().any(|a| looked(a));
        pushed.into_iter().for_each(|c| editor.push(c));
    }
}
