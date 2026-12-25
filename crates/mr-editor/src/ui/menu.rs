//! The menus: of what can be added to a program, of an item, of a port.
use crate::ui::tip::Tip;
use egui::{Id, Popup, PopupCloseBehavior, Pos2, RichText, TextEdit, Ui};
use mr_core::{BuiltStructure, structure::{EdgeSpec, End}};

use super::{ORANGE, inspector, keys};
use crate::{
    choose::Choice,
    command::{Ask, Asked, Command, Of, Which},
    describe::Described,
    doc::{EdgeId, Edit, FUSIONS, Item, Timing, row_label},
    editor::Editor,
    gesture::{self, Loose},
};

const WIDTH: f32 = 330.0;

/// What the open menu keeps.
#[derive(Default)]
pub(crate) struct Menu {
    of: u64,
    /// The name an edge is to be observed under, being typed.
    observe: String,
}

/// What a menu gives.
#[derive(Default)]
pub struct Given {
    pub commands: Vec<Command>,
    /// An item to be named anew where it stands.
    pub rename: Option<Item>,
    close: bool,
}

impl Given {
    fn edit(&mut self, e: Edit) {
        self.commands.push(Command::Edit(Which::Shown, e));
    }

    /// An entry that does `commands` and closes the menu.
    fn entry(&mut self, ui: &mut Ui, text: &str, commands: impl IntoIterator<Item = Command>) {
        if ui.button(text).clicked() {
            self.commands.extend(commands);
            self.close = true;
        }
    }

    /// An entry that opens a picker where the menu is.
    fn pick(&mut self, ui: &mut Ui, text: &str, choice: Choice) {
        if ui.button(format!("{text} ⏵")).clicked() {
            self.commands.push(Command::Ask(Ask::pick(choice)));
        }
    }
}

impl Menu {
    /// Draws the open menu, if one is, at `pos`.
    pub fn draw(&mut self, editor: &mut Editor, ui: &Ui, pos: Pos2) -> Option<Item> {
        let (count, Ask { asked: Asked::Menu(of), .. }) = editor.asked.clone()? else { return None };
        let open = editor.shown()?;
        if self.of != count {
            let name = match &of {
                Of::Item(Item::Edge(id)) => open.doc.graph().edges.iter().find(|e| EdgeId::of(e) == *id).and_then(|e| e.observe.clone()),
                _ => None,
            };
            *self = Menu { of: count, observe: name.unwrap_or_default() };
        }
        let graph = open.doc.graph();
        let mut given = Given::default();
        let mut stays = true;
        Popup::new(ui.id().with(("menu", count)), ui.ctx().clone(), pos, ui.layer_id())
            .open_bool(&mut stays)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.style_mut().visuals.button_frame = false;
                ui.set_max_width(WIDTH);
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| match &of {
                    Of::Add => add(ui, &mut given),
                    Of::Item(Item::Edge(id)) => {
                        if let Some(e) = graph.edges.iter().find(|e| EdgeId::of(e) == *id) {
                            self.edge(ui, &editor.library, graph, e, &mut given);
                        }
                    }
                    Of::Item(item) => node(ui, graph, item, &mut given),
                    Of::Port { end, output } => port(ui, &editor.library, graph, end, *output, &mut given),
                });
            });
        // What opened a picker is closed by it.
        let another = given.commands.iter().any(|c| matches!(c, Command::Ask(_)));
        let gone = matches!(&of, Of::Item(i) if !i.is_in(graph));
        if !stays && !another {
            // The click beside it may have asked for another.
            editor.queue.precede(Command::Dismiss);
        } else if (given.close || gone) && !another {
            given.commands.push(Command::Dismiss);
        }
        given.commands.into_iter().for_each(|c| editor.push(c));
        given.rename
    }

    fn edge(&mut self, ui: &mut Ui, library: &Described, graph: &BuiltStructure, e: &EdgeSpec, given: &mut Given) {
        let id = EdgeId::of(e);
        ui.strong(id.to_string());
        // Each entry is a row of the script's table: its word and line as the label, its value set.
        let mut one_of = |ui: &mut Ui, what: &str, all: Vec<(String, bool, Edit)>| {
            ui.weak(what);
            for (name, now, edit) in all {
                if ui.selectable_label(now, name).clicked() && !now {
                    given.edit(edit);
                }
            }
        };
        let timing = Timing::ALL.iter().map(|&(t, word, line)| {
            // An edge has one mark: a timing takes the place of `fuse` or `apart`, and back.
            let set = Edit::SetTiming { edge: id.clone(), timing: t };
            let edit = match t != Timing::InFrame && e.fuse.is_some() {
                true => Edit::Several(vec![Edit::SetFusion { edge: id.clone(), fuse: None }, set]),
                false => set,
            };
            (row_label(word, line), Timing::of(e) == t, edit)
        });
        one_of(ui, "timing", timing.collect());
        let fusion = FUSIONS.iter().map(|&(f, word, line)| {
            let set = Edit::SetFusion { edge: id.clone(), fuse: f };
            let edit = match f.is_some() && Timing::of(e) != Timing::InFrame {
                true => Edit::Several(vec![Edit::SetTiming { edge: id.clone(), timing: Timing::InFrame }, set]),
                false => set,
            };
            (row_label(word, line), e.fuse == f, edit)
        });
        one_of(ui, "fusion", fusion.collect());
        let salt = Id::new(("edge menu", id.to_string()));
        if !e.declared_knobs().is_empty() || !e.knobs.is_empty() {
            ui.separator();
            if let Some((knob, value)) = inspector::rows(ui, salt, e.declared_knobs(), &e.knobs, &[], &|_| true) {
                given.edit(Edit::SetEdgeKnob { edge: id.clone(), knob, value });
            }
        }
        ui.separator();
        for (i, gate) in e.gates.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.weak(format!("gate {i}"));
                if ui.small_button("✖").tip("remove the gate").clicked() {
                    given.edit(Edit::RemoveGate { edge: id.clone(), gate: i });
                }
            });
            if let Some((knob, value)) = inspector::rows(ui, salt.with(i), mr_core::gate::KNOBS, &gate.knobs, &[], &|_| true) {
                given.edit(Edit::SetGateKnob { edge: id.clone(), gate: i, knob, value });
            }
        }
        if ui.button("add a gate").clicked() {
            given.edit(Edit::AddGate { edge: id.clone() });
        }
        ui.horizontal(|ui| {
            ui.weak("observe as");
            let r = ui.add(TextEdit::singleline(&mut self.observe).hint_text("not observed").desired_width(120.0));
            let to = self.observe.trim().to_string();
            if r.lost_focus() && !ui.input(|i| keys::CANCEL.pressed(i)) && e.observe.as_deref().unwrap_or("") != to {
                let observe = crate::boundary::Change::Observe { edge: id.clone(), name: (!to.is_empty()).then_some(to) };
                given.commands.push(Command::Around(Which::Shown, observe));
            }
        });
        shown(ui, library, graph, &e.from, Command::SeeEdge(id.clone()), given);
        for target in [true, false] {
            for (port, to) in gesture::elsewhere(library, graph, &id, target) {
                let node = if target { &id.to.node } else { &id.from.node };
                let says = if target { "to" } else { "from" };
                given.entry(ui, &format!("{says} {node}.{port} instead"), [Command::Rewire { edge: id.clone(), to }]);
            }
        }
        ui.separator();
        given.entry(ui, "remove", [Command::Edit(Which::Shown, Edit::Unbind(id.clone()))]);
    }
}

/// `show in the view`, which an open value cannot be.
fn shown(ui: &mut Ui, library: &Described, graph: &BuiltStructure, from: &End, see: Command, given: &mut Given) {
    match gesture::handed_out(library, graph, from) {
        Ok(()) => given.entry(ui, "show in the view", [see]),
        Err(no) => {
            ui.weak("show in the view");
            ui.label(RichText::new(no).small().color(ORANGE));
        }
    }
}

/// The button that opens the menu of what can be added.
pub(crate) const ADD: &str = "+ add";

/// It and that menu's entries, by the key a tour names them with (`{menu KEY}`).
pub(crate) const ENTRIES: [(&str, &str); 4] = [("add", ADD), ("node", ADD_NODE), ("input", ADD_INPUT), ("output", ADD_OUTPUT)];

pub(crate) const ADD_NODE: &str = "add a node";
pub(crate) const ADD_INPUT: &str = "add an input node";
const ADD_OUTPUT: &str = "add an output node";

fn add(ui: &mut Ui, given: &mut Given) {
    given.pick(ui, ADD_NODE, Choice::Node { bound: None });
    given.pick(ui, ADD_INPUT, Choice::Input);
    given.pick(ui, ADD_OUTPUT, Choice::Output);
    ui.separator();
    given.entry(ui, "paste", [Command::Paste { text: None }]);
}

fn node(ui: &mut Ui, graph: &BuiltStructure, item: &Item, given: &mut Given) {
    match item {
        Item::Node(id) => {
            let Some(n) = graph.nodes.iter().find(|n| n.id == *id) else { return };
            let id = || id.clone();
            given.pick(ui, &format!("component: {}", n.component), Choice::Component { id: id() });
            given.pick(ui, &format!("unit: {}", n.unit.as_deref().unwrap_or("the default one")), Choice::Unit { id: id() });
            given.pick(ui, &format!("API: {}", n.api.as_deref().unwrap_or("not stated")), Choice::Api { id: id() });
            let unit = n.unit.as_ref().and_then(|k| graph.topology.unit(k));
            // Where there is no choice, what is stated stays to be taken out.
            if unit.is_some_and(|u| u.devices.len() > 1) || !n.on.is_empty() {
                let on = if n.on.is_empty() { "not stated".into() } else { n.on.join(",") };
                given.pick(ui, &format!("devices: {on}"), Choice::Devices { id: id() });
            }
        }
        Item::Input(name) => given.pick(ui, "type", Choice::InputType { name: name.clone() }),
        Item::Output(name) => given.pick(ui, "shows", Choice::OutputFrom { name: name.clone() }),
        Item::Edge(_) => return,
    }
    ui.separator();
    if ui.button("rename").clicked() {
        given.rename = Some(item.clone());
        given.close = true;
    }
    if !matches!(item, Item::Output(_)) {
        given.entry(ui, "copy", [Command::Copy]);
        given.entry(ui, "duplicate", [Command::Duplicate]);
    }
    ui.separator();
    given.entry(ui, "remove", [Command::Edit(Which::Shown, item.removed())]);
}

fn port(ui: &mut Ui, library: &Described, graph: &BuiltStructure, end: &End, output: bool, given: &mut Given) {
    ui.strong(end.to_string());
    if output {
        let add = Edit::AddOutput { name: gesture::new_output(graph, end), from: end.clone() };
        given.entry(ui, "output", [Command::Edit(Which::Shown, add)]);
        shown(ui, library, graph, end, Command::SeePort(end.clone()), given);
    }
    let (new, bound) = match output {
        true => ("a new node taking it", Loose::From(end.clone())),
        false => ("a new node giving it", Loose::Into(end.clone())),
    };
    given.pick(ui, new, Choice::Node { bound: Some(bound) });
    let here: Vec<EdgeId> = graph.edges.iter().filter(|e| if output { e.from == *end } else { e.to == *end }).map(EdgeId::of).collect();
    if here.is_empty() {
        ui.weak("not bound");
    }
    for id in here {
        let other = if output { &id.to } else { &id.from };
        for (port, to) in gesture::elsewhere(library, graph, &id, !output) {
            given.entry(ui, &format!("{other}: at {port} instead"), [Command::Rewire { edge: id.clone(), to }]);
        }
        given.entry(ui, &format!("unbind {other}"), [Command::Edit(Which::Shown, Edit::Unbind(id.clone()))]);
    }
}
