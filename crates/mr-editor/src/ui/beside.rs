//! What a program is made of, beside the lines of its source that make it: each node, input,
//! output and unit at the line whose call makes it, several of one line one under the other, in a
//! row of its own (its component, its time and errors, what it reads, who reads it, its knobs);
//! the one selected in full, its knobs, placement and edges changed and observed there. Each
//! change is the command every other pane gives. What no line of the source makes is listed above
//! it with its place.
use std::collections::HashMap;

use egui::{CollapsingHeader, Color32, Id, Label, Pos2, Rect, Response, RichText, ScrollArea, Sense, Shape, Stroke, TextEdit, Ui, UiBuilder, ViewportId, Vec2};
use mr_core::structure::{EdgeSpec, End, NodeSpec};

use super::{type_colour, hint::{self, Under}, inspector, keys::{self, At, On}, knobs, lines};
use crate::{
    boundary::{self, Change},
    choose::Choice,
    command::{Ask, Command, Of, Which},
    describe::{self, NodeAbout, PortAbout},
    doc::{EdgeId, Edit, Item, Made},
    editor::{Editor, Open},
    cost::{self, Heat, NodeCost},
    explain::{self, BUILDING, INFORMATION, Key, OBSERVED, OPEN, Pointed, READERS, READS, ROUNDS, UNCHANGED, WARNING, look},
    gesture,
    ui::tip::Tip,
    values::number,
};

/// Between the code and what stands beside it, where a line leads from one to the other.
const GUTTER: f32 = 14.0;

/// What is kept of one program's column.
#[derive(Default)]
pub(super) struct Beside {
    heat: Heat,
    /// How tall each entry was drawn last, in a row or in full.
    tall: HashMap<(String, bool), f32>,
    /// An item being named anew, and whether its field was drawn already.
    renaming: Option<(Item, String, bool)>,
    /// Where the open picker or menu was asked for here, and in which window.
    pub asked: Option<(ViewportId, Pos2)>,
    /// How far below the source's top the last entry ended.
    pub bottom: f32,
}

/// What was done in it.
#[derive(Default)]
pub(super) struct Did {
    pub commands: Vec<Command>,
    /// The line to go to.
    pub go: Option<u32>,
}

/// The program drawn, and what its last frames say of each node.
struct Seen<'a> {
    editor: &'a Editor,
    open: &'a Open,
    ran: Vec<(String, usize)>,
    costs: Vec<(String, NodeCost)>,
    /// The size of the entries' words.
    size: f32,
}

/// The switch of the measuring of each node's time.
pub(super) fn cost_switch(ui: &mut Ui, timed: bool) -> Option<Command> {
    let about = format!("each node's share of the frame's measured time, with its milliseconds, averaged over the last {} frames; while on, the run measures the time of each function (the option time functions)", cost::WINDOW);
    ui.selectable_label(timed, "🔥 cost").tip(about).clicked().then(|| boundary::timed(!timed))
}

impl Seen<'_> {
    fn words(&self, text: impl Into<String>) -> RichText {
        RichText::new(text).size(self.size)
    }

    fn weak(&self, ui: &mut Ui, text: impl Into<String>) -> Response {
        ui.add(Label::new(self.words(text).color(knobs::DIM)).extend())
    }

    /// Words that do something at a click.
    fn link(&self, ui: &mut Ui, text: RichText, tip: &str) -> Response {
        let r = ui.add(Label::new(text).selectable(false).sense(Sense::click()).extend()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if r.hovered() {
            ui.painter().line_segment([r.rect.left_bottom(), r.rect.right_bottom()], Stroke::new(1.0, knobs::DIM));
        }
        r.tip(tip)
    }

    /// What is chosen, a click on it opening its picker; said alone where `by_hand` says why it
    /// is changed in the source.
    fn pick(&self, ui: &mut Ui, text: RichText, choice: Choice, by_hand: Option<&str>, did: &mut Did) {
        match by_hand {
            Some(why) => _ = ui.add(Label::new(text).extend()).tip(why),
            None if self.link(ui, text, "choose another").clicked() => did.commands.push(Command::Ask(Ask::pick(choice))),
            None => {}
        }
    }

    /// A click goes to the line that makes `item`, and selects it.
    fn goes(&self, ui: &mut Ui, text: RichText, item: Item, did: &mut Did) -> Response {
        let r = self.link(ui, text, "go to the line that makes it");
        if r.clicked() {
            did.go = self.open.doc.line_of(&Made::Item(item.clone()));
            did.commands.push(Command::Pick { items: vec![item], add: false });
        }
        r
    }

    /// The node or input node an end is at.
    fn at(&self, end: &End) -> Item {
        match self.open.doc.graph().inputs.iter().any(|i| i.name == end.node) {
            true => Item::Input(end.node.clone()),
            false => Item::Node(end.node.clone()),
        }
    }

    /// The reasons naming `made`.
    fn faults(&self, made: &Made) -> Vec<String> {
        let named = |at: &str, name: &str| describe::places(self.open.doc.graph(), at).contains(&describe::Place::Unit(name.into()));
        match made {
            Made::Item(item) => explain::reasons(&self.editor.library, self.open, item),
            Made::Unit(name) => self.open.session.reasons().iter().filter(|r| named(&r.at, name)).map(|r| r.to_string()).collect(),
        }
    }

    /// What the last frames say of `id`, each with its mark: what it cost, being built, how often
    /// it ran.
    fn ran(&self, id: &str) -> Vec<(Key, String)> {
        let g = self.open.doc.graph();
        let here = |f: &String| describe::places(g, f).iter().any(|p| matches!(p, describe::Place::Item(Item::Node(n), _) if n == id));
        let building = self.open.session.building().iter().any(here).then(|| (Key::Building, BUILDING.to_string()));
        let ran = self.ran.iter().find(|r| r.0 == id).and_then(|r| match r.1 {
            0 => Some((Key::Unchanged, UNCHANGED.to_string())),
            1 => None,
            k => Some((Key::Rounds, format!("{ROUNDS} ×{k}"))),
        });
        let cost = self.costs.iter().find(|c| c.0 == id).map(|c| (Key::Cost, c.1.said()));
        cost.into_iter().chain(building).chain(ran).collect()
    }

    /// The items `made` reads, and those reading it, each once; through a group, what its members
    /// are given.
    fn joined(&self, made: &Item) -> [Vec<Item>; 2] {
        let g = self.open.doc.graph();
        let (Item::Node(id) | Item::Input(id) | Item::Output(id)) = made else { return Default::default() };
        let output = matches!(made, Item::Output(_));
        let reads = g.edges.iter().filter(|e| !output && e.to.node == *id).flat_map(|e| g.sources(&e.from)).map(|from| self.at(&from));
        let shown = g.outputs.iter().filter(|o| output && o.0 == *id).flat_map(|o| g.sources(&o.1)).map(|from| self.at(&from));
        let readers = g.edges.iter().filter(|e| !output && g.sources(&e.from).iter().any(|from| from.node == *id)).map(|e| Item::Node(e.to.node.clone()));
        let outputs = g.outputs.iter().filter(|o| !output && g.sources(&o.1).iter().any(|from| from.node == *id)).map(|o| Item::Output(o.0.clone()));
        let once = |all: Vec<Item>| all.into_iter().fold(vec![], |mut out, i| {
            if !out.contains(&i) {
                out.push(i);
            }
            out
        });
        [once(reads.chain(shown).collect()), once(readers.chain(outputs).collect())]
    }

    /// An edge from the side of the end not at `others` (several where it reads a group): a click
    /// goes there; observed or not at a click; its menu.
    fn edge(&self, ui: &mut Ui, e: &EdgeSpec, others: &[End], did: &mut Did) {
        let (g, id) = (self.open.doc.graph(), EdgeId::of(e));
        let item = Item::Edge(id.clone());
        let faults = explain::reasons(&self.editor.library, self.open, &item);
        let colour = if faults.is_empty() { knobs::BRIGHT } else { look(Key::Wrong).words };
        for other in others {
            if self.goes(ui, self.words(format!("{other}{}", inspector::mark(e))).color(colour), self.at(other), did).hovered() {
                super::explain::point(ui, Some(Pointed::Item(item.clone())));
            }
        }
        match (&e.observe, gesture::handed_out(&self.editor.library, g, &e.from)) {
            (Some(name), _) => {
                if self.link(ui, self.words(format!("{OBSERVED} {name}")), "observed under this name; a click ends it").clicked() {
                    did.commands.push(Command::Around(Which::Id(self.open.id), Change::Observe { edge: id, name: None }));
                }
            }
            (None, Ok(())) => {
                if self.link(ui, self.words(OBSERVED), "observe the edge: what it carries is shown in the view").clicked() {
                    did.commands.push(Command::SeeEdge(id));
                }
            }
            (None, Err(no)) => _ = self.weak(ui, format!("not {OBSERVED}")).tip(no),
        }
        if self.link(ui, self.words("…"), "the edge: its timing, fusion, knobs, gates, the name it is observed under").clicked() {
            did.commands.push(Command::Ask(Ask::menu(Of::Item(item))));
        }
        faults.iter().for_each(|f| _ = ui.add(Label::new(self.words(f).color(look(Key::Wrong).words)).wrap()));
    }

    /// A port and what is bound to it.
    fn port(&self, ui: &mut Ui, id: &str, p: &PortAbout, input: bool, did: &mut Did) {
        let g = self.open.doc.graph();
        let here = |e: &End| e.node == id && e.port == p.name;
        ui.horizontal_wrapped(|ui| {
            self.weak(ui, if input { READS } else { READERS });
            let ty = p.ty.as_deref();
            let end = End { node: id.into(), port: p.name.clone() };
            let r = self.link(ui, self.words(&p.name).color(type_colour(ty)), ty.unwrap_or("type not known"));
            if r.hovered() {
                hint::mark(ui, On::Lines, Under::at(&[At::Port], end.to_string()));
                super::explain::point(ui, Some(Pointed::Port(end.clone(), input)));
            }
            if keys::PORT.clicked(&r) {
                did.commands.push(Command::Ask(Ask::menu(Of::Port { end, output: !input })));
            }
            let mut bound = false;
            let gives = |from: &End| g.sources(from).iter().any(here);
            for e in g.edges.iter().filter(|e| if input { here(&e.to) } else { gives(&e.from) }) {
                self.edge(ui, e, &if input { g.sources(&e.from) } else { vec![e.to.clone()] }, did);
                bound = true;
            }
            for (name, _) in g.outputs.iter().filter(|o| !input && gives(&o.1)) {
                self.goes(ui, self.words(format!("output {name}")), Item::Output(name.clone()), did);
                bound = true;
            }
            if !bound {
                self.weak(ui, "not bound");
            }
        });
    }

    /// Where a node runs: its unit, API and devices as asked for, each chosen here.
    fn placed(&self, ui: &mut Ui, n: &NodeSpec, full: bool, by_hand: Option<&str>, did: &mut Did) {
        let id = || n.id.clone();
        if full || n.unit.is_some() {
            let unit = format!("unit {} {OPEN}", n.unit.as_deref().unwrap_or("default"));
            self.pick(ui, self.words(unit), Choice::Unit { id: id() }, by_hand, did);
        }
        if full || n.api.is_some() {
            let api = format!("API {} {OPEN}", n.api.as_deref().unwrap_or("not stated"));
            self.pick(ui, self.words(api), Choice::Api { id: id() }, by_hand, did);
        }
        let several = n.unit.as_ref().and_then(|u| self.open.doc.graph().topology.unit(u)).is_some_and(|u| u.devices.len() > 1);
        if !n.on.is_empty() || full && several {
            let on = if n.on.is_empty() { "not stated".into() } else { n.on.join(",") };
            self.pick(ui, self.words(format!("on {on} {OPEN}")), Choice::Devices { id: id() }, by_hand, did);
        }
    }

    /// Each knob of a node and its value, in words: bright where it is not at its default.
    fn knobs(&self, ui: &mut Ui, n: &NodeSpec, about: &NodeAbout) {
        let declared = about.component.as_ref().map_or(&[][..], |c| &c.knobs);
        for d in declared {
            let value = n.knobs.iter().rev().find(|k| k.0 == d.name).map_or(d.default_value(), |k| k.1);
            let said = d.modes.iter().find(|m| m.value == value).map_or_else(|| number(value), |m| m.name.into());
            let colour = if value == d.default_value() { knobs::DIM } else { knobs::BRIGHT };
            ui.add(Label::new(self.words(format!("{} {said}", d.name)).color(colour)).extend()).tip(d.doc);
        }
    }
}

/// The one thing of what is selected that is drawn in full: the item selected alone or with
/// edges, else the node the edges selected all go to.
fn whole(selected: &[Item]) -> Option<Item> {
    let mut others = selected.iter().filter(|i| !matches!(i, Item::Edge(_)));
    if let Some(one) = others.next() {
        return others.next().is_none().then(|| one.clone());
    }
    let mut to = selected.iter().filter_map(|i| if let Item::Edge(e) = i { Some(&e.to.node) } else { None });
    let first = to.next()?;
    to.all(|n| n == first).then(|| Item::Node(first.clone()))
}

impl Beside {
    /// `item` is to be named anew where it stands.
    pub fn rename(&mut self, item: Item) {
        let (Item::Node(n) | Item::Input(n) | Item::Output(n)) = &item else { return };
        self.renaming = Some((item.clone(), n.clone(), false));
    }

    /// What no line of the source makes, as it is now: each with its place.
    pub fn elsewhere(&mut self, editor: &Editor, open: &Open, ui: &mut Ui) -> Did {
        let mut did = Did::default();
        let all: Vec<Made> = open.doc.stands().into_iter().filter(|m| open.doc.line_of(m).is_none()).collect();
        if all.is_empty() {
            return did;
        }
        let seen = self.seen(editor, open, ui);
        let whole = whole(&open.selected).map(Made::Item);
        let high = ui.available_height() * 0.35;
        CollapsingHeader::new(format!("{} made at no line shown here", all.len())).id_salt(("elsewhere", open.id)).default_open(true).show(ui, |ui| {
            ScrollArea::vertical().max_height(high).auto_shrink([false, true]).show(ui, |ui| {
                for made in &all {
                    self.entry(&seen, made, whole.as_ref() == Some(made), true, ui, &mut did);
                }
            });
        });
        self.ask_here(ui, &did);
        did
    }

    /// The column in `ui`, whose clip is what is seen of it: each entry beside its line, whose top
    /// `top` gives, `row` high, or under the one before it. `from`: the source's top.
    pub fn column(&mut self, editor: &Editor, open: &Open, ui: &mut Ui, top: &dyn Fn(u32) -> Option<f32>, row: f32, from: f32) -> Did {
        let mut did = Did::default();
        let seen = self.seen(editor, open, ui);
        let whole = whole(&open.selected).map(Made::Item);
        let mut all: Vec<(u32, Made)> = open.doc.stands().into_iter().filter_map(|m| Some((open.doc.line_of(&m)?, m))).collect();
        all.sort_by_key(|a| a.0);
        let (room, clip) = (ui.max_rect(), ui.clip_rect());
        let mut free = f32::NEG_INFINITY;
        ui.spacing_mut().interact_size.y = row;
        for (line, made) in &all {
            let Some(beside) = top(*line) else { continue };
            let at = beside.max(free);
            let full = whole.as_ref() == Some(made);
            let key = (format!("{made:?}"), full);
            let mut high = self.tall.get(&key).copied().unwrap_or(row);
            let place = Rect::from_min_size(Pos2::new(room.left() + GUTTER, at), Vec2::new(room.width() - GUTTER, high));
            if place.y_range().intersects(clip.y_range()) || full {
                // From its line to it.
                let way = [(0.0, beside), (GUTTER - 4.0, at)].map(|(x, y)| Pos2::new(room.left() + x, y + row / 2.0));
                let lit = if full { knobs::BRIGHT } else { Color32::from_gray(80) };
                ui.painter().line_segment(way, Stroke::new(1.0, lit));
                let under = ui.painter().add(Shape::Noop);
                let mut child = ui.new_child(UiBuilder::new().id_salt(&key.0).max_rect(Rect::from_min_size(place.min, Vec2::new(place.width(), f32::INFINITY))));
                self.entry(&seen, made, full, false, &mut child, &mut did);
                high = child.min_rect().height().max(row);
                if full {
                    let all = Rect::from_min_size(place.min, Vec2::new(place.width(), high)).expand2(Vec2::new(4.0, 0.0));
                    ui.painter().set(under, Shape::rect_filled(all, 3.0, look(Key::Picked).fill));
                }
                self.tall.insert(key, high);
            }
            free = at + high;
        }
        self.bottom = (free - from).max(0.0);
        self.ask_here(ui, &did);
        did
    }

    fn seen<'a>(&mut self, editor: &'a Editor, open: &'a Open, ui: &Ui) -> Seen<'a> {
        let (ran, costs) = cost::run(open, &mut self.heat);
        Seen { editor, open, ran, costs, size: egui::TextStyle::Monospace.resolve(ui.style()).size * 0.95 }
    }

    /// A picker or menu asked for opens where the pointer is.
    fn ask_here(&mut self, ui: &Ui, did: &Did) {
        if did.commands.iter().any(|c| matches!(c, Command::Ask(_))) {
            self.asked_here(ui);
        }
    }

    /// What is asked for now opens where the pointer is.
    pub fn asked_here(&mut self, ui: &Ui) {
        self.asked = ui.input(|i| i.pointer.interact_pos()).map(|p| (ui.ctx().viewport_id(), p));
    }

    /// One thing the source makes: a row, `full` with all of it under that; `placed`: its place
    /// said.
    fn entry(&mut self, seen: &Seen, made: &Made, full: bool, placed: bool, ui: &mut Ui, did: &mut Did) {
        let (g, doc) = (seen.open.doc.graph(), &seen.open.doc);
        let by_hand = doc.by_hand(made);
        let by_hand = by_hand.as_deref();
        let faults = seen.faults(made);
        ui.spacing_mut().item_spacing = Vec2::new(7.0, 0.0);
        let id = ui.id().with(("entry", format!("{made:?}")));
        let head = ui.horizontal(|ui| {
            if placed && let Some(place) = doc.place_of(made) {
                let file = std::path::Path::new(place.file).file_name().map_or(place.file.into(), |f| f.to_string_lossy());
                seen.weak(ui, format!("{file}:{}", place.line)).tip(place.to_string());
            }
            if !faults.is_empty() {
                ui.add(Label::new(seen.words(WARNING).color(look(Key::Fault).words))).tip(faults.join("\n"));
            }
            if let Made::Item(item) = made && let told = explain::information(seen.open, item) && !told.is_empty() {
                ui.add(Label::new(seen.words(INFORMATION).color(look(Key::Apart).words))).tip(told.join("\n"));
            }
            match made {
                Made::Item(item) => self.name(seen, item, ui, did),
                Made::Unit(name) => _ = seen.weak(ui, format!("unit {name}")),
            }
            let node = |id: &str| g.nodes.iter().find(|n| n.id == id);
            match made {
                Made::Item(Item::Node(n)) => {
                    let Some(n) = node(n) else { return };
                    let about = seen.editor.library.node(g, n);
                    let colour = if about.component.is_some() { knobs::BRIGHT } else { look(Key::Unknown).words };
                    seen.pick(ui, seen.words(format!("{} {OPEN}", n.component)).color(colour), Choice::Component { id: n.id.clone() }, by_hand, did);
                }
                Made::Item(Item::Input(name)) => {
                    let ty = g.inputs.iter().find(|i| i.name == *name).map(|i| i.ty.as_str());
                    let words = seen.words(format!("{} {OPEN}", ty.unwrap_or_default())).color(type_colour(ty));
                    seen.pick(ui, words, Choice::InputType { name: name.clone() }, by_hand, did);
                }
                Made::Item(Item::Output(name)) => {
                    let from = g.outputs.iter().find(|o| o.0 == *name).map(|o| o.1.to_string());
                    let words = seen.words(format!("shows {} {OPEN}", from.unwrap_or_default()));
                    seen.pick(ui, words, Choice::OutputFrom { name: name.clone() }, by_hand, did);
                }
                Made::Item(Item::Edge(_)) => {}
                Made::Unit(name) => {
                    let on = g.topology.unit(name).map_or(String::new(), |u| u.devices.join(","));
                    seen.pick(ui, seen.words(format!("= {on} {OPEN}")), Choice::UnitDevices { name: name.clone() }, by_hand, did);
                }
            }
            if let Some(why) = by_hand {
                ui.add(Label::new(seen.words("by hand").color(look(Key::ByHand).words)).extend()).tip(why);
            }
            if let Made::Item(Item::Node(id) | Item::Input(id) | Item::Output(id)) = made {
                seen.ran(id).into_iter().for_each(|(mark, w)| _ = ui.add(Label::new(seen.words(w).color(look(mark).words)).extend()));
            }
            if full {
                return;
            }
            let Made::Item(item) = made else { return };
            for (mark, joined) in [READS, READERS].iter().zip(seen.joined(item)) {
                if !joined.is_empty() {
                    seen.weak(ui, *mark);
                }
                for i in joined {
                    let (Item::Node(name) | Item::Input(name) | Item::Output(name)) = &i else { continue };
                    seen.goes(ui, seen.words(name), i.clone(), did);
                }
            }
            if let Item::Node(id) = item && let Some(n) = node(id) {
                seen.placed(ui, n, false, by_hand, did);
                seen.knobs(ui, n, &seen.editor.library.node(g, n));
            }
        });
        if let (true, Made::Item(item)) = (full, made) {
            ui.indent(id, |ui| self.full(seen, item, id, faults, by_hand, ui, did));
        }
        if let Made::Item(item) = made && ui.rect_contains_pointer(head.response.rect) {
            super::explain::point(ui, Some(Pointed::Item(item.clone())));
            if let Item::Node(name) | Item::Input(name) | Item::Output(name) = item {
                hint::mark(ui, On::Lines, Under::at(&[At::Name], name));
            }
        }
    }

    /// An item's name, a click selecting it, its menu at the other button; or the field it is
    /// named anew in.
    fn name(&mut self, seen: &Seen, item: &Item, ui: &mut Ui, did: &mut Did) {
        let (Item::Node(name) | Item::Input(name) | Item::Output(name)) = item else { return };
        if let Some((_, typed, drawn)) = self.renaming.as_mut().filter(|r| r.0 == *item) {
            let r = ui.add(TextEdit::singleline(typed).desired_width(120.0).margin(Vec2::ZERO));
            if !std::mem::replace(drawn, true) {
                r.request_focus();
            } else if !r.has_focus() {
                let to = typed.trim().to_string();
                let taken = !ui.input(|i| keys::CANCEL.pressed(i)) && to != *name && !to.is_empty();
                let edit = item.renamed(to).filter(|_| taken);
                did.commands.extend(edit.map(|e| Command::Edit(Which::Id(seen.open.id), e)));
                self.renaming = None;
            }
            return;
        }
        let r = seen.link(ui, seen.words(name).strong(), "all of it; the other button: what can be done with it");
        let pick = |add| Command::Pick { items: vec![item.clone()], add };
        if keys::PICK_ALSO.clicked(&r) {
            did.commands.push(pick(true));
        } else if keys::PICK.clicked(&r) {
            did.commands.push(pick(false));
        } else if keys::MENU.clicked_at_all(&r) {
            did.commands.extend([pick(false), Command::Ask(Ask::menu(Of::Item(item.clone())))]);
        }
    }

    /// All of an item under its row.
    #[allow(clippy::too_many_arguments)]
    fn full(&self, seen: &Seen, item: &Item, id: Id, faults: Vec<String>, by_hand: Option<&str>, ui: &mut Ui, did: &mut Did) {
        let (g, open) = (seen.open.doc.graph(), seen.open);
        match item {
            Item::Node(name) => {
                let Some(n) = g.nodes.iter().find(|n| n.id == *name) else { return };
                let about = seen.editor.library.node(g, n);
                inspector::said(ui, &faults);
                for told in explain::information(open, item) {
                    ui.add(Label::new(seen.words(told).color(look(Key::Apart).words)).wrap());
                }
                ui.horizontal_wrapped(|ui| {
                    seen.placed(ui, n, true, by_hand, did);
                    let runs = open.session.status().filter(|_| open.session.reasons().is_empty());
                    if let Some(on) = runs.and_then(|s| s.placement.iter().find(|p| p.0 == *name)) {
                        seen.weak(ui, format!("runs in {}", on.1.join(", ")));
                    }
                });
                about.inputs.iter().for_each(|p| seen.port(ui, name, p, true, did));
                about.outputs.iter().for_each(|p| seen.port(ui, name, p, false, did));
                let declared = about.component.as_ref().map_or(&[][..], |c| &c.knobs);
                if let Some((knob, value)) = inspector::rows(ui, id, declared, &n.knobs, &faults, &|_| true) {
                    did.commands.push(Command::Edit(Which::Id(open.id), Edit::SetKnob { id: name.clone(), knob, value }));
                }
            }
            Item::Input(name) => {
                let Some(i) = g.inputs.iter().find(|i| i.name == *name) else { return };
                let (rows, rest) = inspector::input(seen.editor, open, i, faults);
                inspector::said(ui, &rest);
                for e in g.edges.iter().filter(|e| g.sources(&e.from).iter().any(|from| from.node == *name)) {
                    ui.horizontal_wrapped(|ui| {
                        seen.weak(ui, READERS);
                        seen.edge(ui, e, std::slice::from_ref(&e.to), did);
                    });
                }
                did.commands.extend(lines::all(ui, id, &rows));
            }
            Item::Output(name) => {
                let mut rows = boundary::output(g, &seen.editor.library, &seen.editor.outside(open), name);
                inspector::said(ui, &boundary::place(&mut rows, faults));
                if let Some((_, from)) = g.outputs.iter().find(|o| o.0 == *name) {
                    ui.horizontal(|ui| {
                        seen.weak(ui, READS);
                        for from in g.sources(from) {
                            seen.goes(ui, seen.words(from.to_string()), seen.at(&from), did);
                        }
                    });
                }
                did.commands.extend(lines::all(ui, id, &rows));
            }
            Item::Edge(_) => {}
        }
    }
}
