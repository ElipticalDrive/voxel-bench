//! A graph's canvas as boxes and wires: what is in each, how large, where. No UI: what draws
//! it gives how large text comes out.
use std::{collections::VecDeque, time::Duration};

use mr_core::{EdgeHow, EdgeShown, Failure, Graph, Invalid, KnobDecl, Need, NodeTime, Status, UnitSpec, graph::End};
use mr_parts::flown::Pose;

use crate::{
    boundary::{self, Around, Checked, Outside},
    describe::{self, Described, Place, PortAbout},
    doc::{EdgeId, Item, Layout, OUTCOME, Timing, fusion_word},
    layout::{self, Boxed, Laid, Side, Wire},
    routing::{Ends, Router, Way},
};

/// What leads the wires past the boxes.
type Route<'a> = &'a mut dyn FnMut(&[layout::Rect], &[Ends]) -> Vec<Way>;

/// The size `text` takes at a font size, wrapped at a width.
pub type Measure<'a> = dyn FnMut(&str, f32, f32) -> [f32; 2] + 'a;

/// The font sizes: a node's id, everything else, a chip.
pub(crate) const TITLE: f32 = 14.5;
pub(crate) const BODY: f32 = 12.5;
pub(crate) const CHIP: f32 = 11.0;

pub(crate) const PAD: f32 = 8.5;
pub const HEAD: f32 = 39.0;
pub(crate) const ROW: f32 = 17.5;
/// A knob's row: its height, its mark's and its value's widths.
pub const KNOB: f32 = 21.0;
pub(crate) const MARK: f32 = 5.0;
pub const VALUE: f32 = 64.0;
/// The width of a mark that says who sets a value.
pub(crate) const MARKED: f32 = 20.0;
const LEAST: f32 = 104.0;
/// What says a fault is this wide at least.
const FAULT: f32 = 215.0;
/// A type's name on an input or output node, and what says who sets what there, is this wide at
/// most.
const TYPE: f32 = 150.0;
const SUMMARY: f32 = 235.0;
/// What says that code of a node is being built: on its upper edge, taking no room in it.
pub(crate) const BUILDING: &str = glyph!(building);
/// On a box none of whose functions the last frame ran, and on one run in rounds.
pub(crate) const UNCHANGED: &str = glyph!(unchanged);
pub(crate) const ROUNDS: &str = glyph!(rounds);
/// On a node a reason names, and in the legend's sample of it.
pub(crate) const WARNING: &str = glyph!(warning);
/// Before the number of gates on an edge.
const GATES: &str = glyph!(gates);
/// Before the name an edge is observed under.
pub(crate) const OBSERVED: &str = glyph!(observed);
/// Before a node's knobs, shown / folded away.
pub(crate) const OPEN: &str = glyph!(open);
pub(crate) const CLOSED: &str = glyph!(closed);
/// The badge of an iterated wire.
const ITERATED: &str = glyph!(iterated);
/// Every glyph and text above, as the scan of the drawing's sources knows them.
pub const GLYPHS: &[&str] = &[BUILDING, UNCHANGED, ROUNDS, WARNING, GATES, OBSERVED, OPEN, CLOSED, ITERATED];
/// How much larger a header alone is.
const ALONE: f32 = 1.25;

/// How much of each node is drawn, and laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// All of it.
    Full,
    /// Its header and ports.
    Ports,
    /// Its header, the ports on its sides.
    Header,
}

impl Form {
    /// Where it can be read at a zoom.
    pub fn at(zoom: f32) -> Form {
        match zoom {
            z if z >= 0.66 => Form::Full,
            z if z >= 0.5 => Form::Ports,
            _ => Form::Header,
        }
    }

    /// How much larger its texts are than their font sizes.
    pub fn scale(self) -> f32 {
        if self == Form::Header { ALONE } else { 1.0 }
    }
}

/// `text` cut in its middle to be `room` wide at most at a font size.
fn cut(text: &str, size: f32, room: f32, measure: &mut Measure) -> String {
    if measure(text, size, f32::INFINITY)[0] <= room {
        return text.into();
    }
    let all: Vec<char> = text.chars().collect();
    let keep = |n: usize| -> String {
        let (head, tail) = (n.div_ceil(2), n / 2);
        all[..head].iter().chain(&['…']).chain(&all[all.len() - tail..]).collect()
    };
    (1..all.len()).rev().map(keep).find(|t| measure(t, size, f32::INFINITY)[0] <= room).unwrap_or_default()
}

/// What an input port lacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lack {
    Nothing,
    /// A connection it needs.
    Needed,
    /// One it may go without.
    Optional,
    /// One to it or another of its group.
    OneOf,
}

/// A port drawn, `y` below its box's top.
#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    pub about: PortAbout,
    pub y: f32,
    pub lack: Lack,
}

/// Text in a box: its top and height.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub text: String,
    pub y: f32,
    pub height: f32,
}

/// A knob's row in a box.
#[derive(Clone, Debug)]
pub struct Knob {
    pub name: String,
    pub value: f64,
    /// `None`: the component declares no such knob.
    pub decl: Option<KnobDecl>,
    /// Whether the graph gives it.
    pub given: bool,
    pub y: f32,
    /// The reasons naming it.
    pub refused: Vec<String>,
}

/// What a chip says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chip {
    Api,
    Devices,
    Reference,
}

/// A node, input node or output node drawn.
#[derive(Clone, Debug)]
pub struct Node {
    pub item: Item,
    /// Its id; its component, or its type; that as it is drawn.
    pub title: String,
    pub subtitle: String,
    pub under: String,
    /// What its component or type declares of itself.
    pub doc: String,
    /// Chips of its header: the unit, the API and devices, others.
    pub unit: Option<String>,
    pub chips: Vec<(Chip, String)>,
    /// Whether the library has its component.
    pub known: bool,
    /// Whether code of it is being built.
    pub building: bool,
    pub reasons: Vec<Said>,
    pub failures: Vec<Said>,
    /// Whether a reason names it or its knobs.
    pub faulty: bool,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
    /// Where its fold is clicked, if it has one; what it says there, and that whole.
    pub fold: Option<(f32, String, String)>,
    pub folded: bool,
    pub knobs: Vec<Knob>,
    /// What an input or output node says of the boundary, each with its top.
    pub lines: Vec<(boundary::Line, f32)>,
    /// Whether it is left out when compiled: an input nothing reads.
    pub dropped: bool,
    pub at: [f32; 2],
    pub size: [f32; 2],
}

/// An edge, or what an output node shows.
#[derive(Clone, Debug)]
pub struct Line {
    /// An edge, or the output node.
    pub item: Item,
    pub ty: Option<String>,
    pub timing: Timing,
    /// The boxes it joins.
    pub ends: (usize, usize),
    /// The user's mark, its gates and the name it is observed under.
    pub marks: Vec<String>,
    /// How it came out in the running program; none where it is not made.
    pub how: Option<EdgeShown>,
    pub reasons: Vec<String>,
    pub start: [f32; 2],
    pub end: [f32; 2],
    /// Its way from `start` to `end`, as `layout::route` leads it.
    pub way: Vec<[f32; 2]>,
}

/// How an edge came out, in a word; none where its style says it.
pub(crate) fn outcome(how: &EdgeHow) -> Option<&'static str> {
    match how {
        EdgeHow::Fused => Some(OUTCOME.fused),
        EdgeHow::Stored(_) => Some(OUTCOME.stored),
        EdgeHow::CompiledIn => Some(OUTCOME.compiled_in),
        EdgeHow::Called(_) => Some(OUTCOME.called),
        EdgeHow::Iterated | EdgeHow::Late | EdgeHow::Asynchronous { .. } => None,
    }
}

impl Line {
    /// The words of its badges: its timing, how it came out (each outcome once), its marks.
    pub(crate) fn badges(&self) -> Vec<String> {
        let timing = match self.timing {
            Timing::InFrame => None,
            Timing::Late => Some(Timing::Late.word()),
            Timing::Async => Some(Timing::Async.word()),
            Timing::Iterated => Some(ITERATED),
        };
        let mut how: Vec<_> = self.how.iter().filter_map(|h| outcome(&h.how)).collect();
        how.sort_unstable();
        how.dedup();
        timing.into_iter().chain(how).map(str::to_string).chain(self.marks.iter().cloned()).collect()
    }

    /// What the program says of it, without its ends, a line each; none where it is not made.
    pub fn said(&self) -> Vec<String> {
        let Some(how) = &self.how else { return vec![] };
        let said = how.to_string();
        let said = said.strip_prefix(&how.edge).map_or(said.as_str(), |s| s.trim_start_matches(": "));
        said.split("; ").map(str::to_string).collect()
    }
}

/// What the canvas shows of a node or a wire, in words: `first` what is wrong with it and how
/// its edges came out; `rest` the others (unit and chips, knobs, building, what the last frame
/// ran of it and what it cost; a wire's type and badges).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub first: Vec<String>,
    pub rest: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub nodes: Vec<Node>,
    pub lines: Vec<Line>,
    /// The units: name, devices, reasons naming them.
    pub units: Vec<(String, Vec<String>, Vec<String>)>,
    /// The device of the default unit, if this host has one.
    pub host: Option<String>,
    /// The reasons and failures that belong to nothing drawn.
    pub nowhere: Vec<String>,
}

/// Everything a scene is made of, owned: a scene made of the same is the same.
#[derive(Clone, PartialEq)]
struct Key {
    graph: Graph,
    layout: Layout,
    library: usize,
    reasons: Vec<Invalid>,
    failure: Option<Failure>,
    status: Option<Status>,
    building: Vec<String>,
    form: Form,
    around: Around,
    pose: Option<Pose>,
    size: Option<[u32; 2]>,
    held: bool,
    features: Vec<mr_core::features::Supported>,
    written: Vec<(String, String)>,
    checked: Option<Checked>,
    measured: u32,
}

impl Key {
    fn of(s: &Shown, measured: u32) -> Key {
        let o = &s.outside;
        Key {
            graph: s.graph.clone(),
            layout: s.layout.clone(),
            library: std::ptr::from_ref(s.library) as usize,
            reasons: s.reasons.to_vec(),
            failure: s.failure.cloned(),
            status: s.status.cloned(),
            building: s.building.to_vec(),
            form: s.form,
            around: o.around.clone(),
            pose: o.pose.copied(),
            size: o.size,
            held: o.held,
            features: o.features.to_vec(),
            written: o.written.to_vec(),
            checked: o.checked.cloned(),
            measured,
        }
    }

    /// Whether `s` is what this is of, compared without copying it.
    fn is(&self, s: &Shown, measured: u32) -> bool {
        let o = &s.outside;
        self.measured == measured
            && self.library == std::ptr::from_ref(s.library) as usize
            && self.form == s.form
            && (self.size, self.held, self.pose.as_ref()) == (o.size, o.held, o.pose)
            && self.graph == *s.graph
            && self.layout == *s.layout
            && self.reasons == s.reasons
            && self.failure.as_ref() == s.failure
            && self.status.as_ref() == s.status
            && self.building == s.building
            && self.around == *o.around
            && self.features == o.features
            && self.written == o.written
            && self.checked.as_ref() == o.checked
    }
}

/// The scene made last, made again only when what it is made of changed.
#[derive(Default)]
pub struct Kept {
    of: Option<Key>,
    scene: std::sync::Arc<Scene>,
    /// How many scenes it made.
    pub made: usize,
}

impl Kept {
    /// The scene of `shown`, as `make` makes it (the scene, and whether it is final: one whose
    /// wires are still being routed is made again next time). `measured`: what the measure
    /// depends on beside the text and its size (the pixels per point, say).
    pub fn scene(&mut self, shown: &Shown, measured: u32, make: impl FnOnce() -> (Scene, bool)) -> std::sync::Arc<Scene> {
        if self.of.as_ref().is_some_and(|k| k.is(shown, measured)) {
            return self.scene.clone();
        }
        let (scene, done) = make();
        self.made += 1;
        self.scene = std::sync::Arc::new(scene);
        self.of = done.then(|| Key::of(shown, measured));
        self.scene.clone()
    }
}

/// What a scene is of.
pub struct Shown<'a> {
    pub graph: &'a Graph,
    pub layout: &'a Layout,
    pub library: &'a Described,
    pub reasons: &'a [Invalid],
    pub failure: Option<&'a Failure>,
    /// What the running program reports.
    pub status: Option<&'a Status>,
    /// The functions being built.
    pub building: &'a [String],
    pub form: Form,
    pub outside: Outside<'a>,
}

impl Shown<'_> {
    /// The lines of the reasons at `item`, the port named first.
    fn at(&self, item: &Item) -> Vec<String> {
        let here = |at: &str| describe::places(self.graph, at).into_iter().find_map(|p| match p {
            Place::Item(i, port) if i == *item => Some(port),
            _ => None,
        });
        let said = |r: &Invalid| here(&r.at).map(|port| port.map_or(r.reason.clone(), |p| format!("{p}: {}", r.reason)));
        self.reasons.iter().filter_map(said).collect()
    }

    fn failed(&self, item: &Item) -> Vec<String> {
        let here = |f: &&Failure| describe::places(self.graph, &f.at).iter().any(|p| matches!(p, Place::Item(i, _) if i == item));
        self.failure.iter().filter(|f| here(f)).map(|f| format!("failed at {}: {}", f.at, f.reason)).collect()
    }

    /// The ports of one side, from `y` down.
    fn ports(&self, node: &str, list: &[PortAbout], inputs: bool, y: f32) -> Vec<Port> {
        let bound = |p: &PortAbout| describe::bound(self.graph, node, &p.name);
        let lack = |p: &PortAbout| match p.need {
            _ if !inputs || bound(p) => Lack::Nothing,
            Need::Always => Lack::Needed,
            Need::Optional => Lack::Optional,
            Need::OneOf(_) if list.iter().any(|q| q.need == p.need && bound(q)) => Lack::Optional,
            Need::OneOf(_) => Lack::OneOf,
        };
        list.iter().enumerate().map(|(i, p)| Port { about: p.clone(), y: y + ROW * (i as f32 + 0.5), lack: lack(p) }).collect()
    }
}

/// A node's chips beside its unit.
fn chips(n: &mr_core::graph::NodeSpec, reference: bool) -> Vec<(Chip, String)> {
    let on = (!n.on.is_empty()).then(|| (Chip::Devices, format!("on {}", n.on.join(","))));
    let api = n.api.clone().map(|a| (Chip::Api, a));
    api.into_iter().chain(on).chain(reference.then(|| (Chip::Reference, "reference".to_string()))).collect()
}

/// `texts` under each other from `y` down, and where they end.
fn said(texts: Vec<String>, size: f32, width: f32, mut y: f32, measure: &mut Measure) -> (Vec<Said>, f32) {
    let mut out = vec![];
    for text in texts {
        let height = measure(&text, size, width)[1] + 3.0;
        out.push(Said { text, y, height });
        y += height;
    }
    (out, y)
}

impl Scene {
    pub fn of(shown: &Shown, measure: &mut Measure) -> Scene {
        Scene::made(shown, measure, &mut |boxes, wires| layout::route(boxes, wires))
    }

    /// The same, its wires routed by `router` (again only when boxes or wires changed).
    pub(crate) fn routed(shown: &Shown, measure: &mut Measure, router: &mut Router) -> Scene {
        Scene::made(shown, measure, &mut |boxes, wires| router.ways(boxes, wires))
    }

    fn made(shown: &Shown, measure: &mut Measure, route: Route) -> Scene {
        let g = shown.graph;
        let mut nodes = vec![];
        for i in &g.inputs {
            let item = Item::Input(i.name.clone());
            let lines = boundary::input(g, shown.library, &shown.outside, i);
            let port = PortAbout { name: String::new(), ty: Some(i.ty.clone()), ty_doc: None, need: Need::Optional, asynchronous: false, stored: true, declared: true, notes: vec![] };
            nodes.push(boxed(shown, item, &i.name, &i.ty, Contents { outputs: vec![port], lines, dropped: !boundary::is_read(g, &i.name), ..Contents::default() }, measure));
        }
        for n in &g.nodes {
            let about = shown.library.node(g, n);
            let declared = about.component.as_ref().map_or(&[][..], |c| &c.knobs);
            let set = |name: &str| n.knobs.iter().rev().find(|k| k.0 == name).map(|k| k.1);
            let mut knobs: Vec<Knob> = declared
                .iter()
                .map(|k| Knob { name: k.name.into(), value: set(k.name).unwrap_or(k.default), decl: Some(k.clone()), given: set(k.name).is_some(), y: 0.0, refused: vec![] })
                .collect();
            for (name, value) in &n.knobs {
                if !knobs.iter().any(|k| k.name == *name) {
                    knobs.push(Knob { name: name.clone(), value: *value, decl: None, given: true, y: 0.0, refused: vec![] });
                }
            }
            let contents = Contents {
                doc: about.component.as_ref().map_or("the library has no such component", |c| c.doc).to_string(),
                unit: n.unit.clone(),
                chips: chips(n, about.component.as_ref().is_some_and(|c| c.reference)),
                known: about.component.is_some(),
                refused: shown.library.component(&n.component).and_then(|c| c.refused.clone()),
                inputs: about.inputs,
                outputs: about.outputs,
                knobs,
                ..Contents::default()
            };
            nodes.push(boxed(shown, Item::Node(n.id.clone()), &n.id, &n.component, contents, measure));
        }
        for (name, end) in &g.outputs {
            let ty = shown.library.carried(g, end, true);
            let port = PortAbout { name: String::new(), ty: ty.clone(), ty_doc: None, need: Need::Always, asynchronous: false, stored: true, declared: true, notes: vec![] };
            let contents = Contents { inputs: vec![port], lines: boundary::output(g, shown.library, &shown.outside, name), ..Contents::default() };
            nodes.push(boxed(shown, Item::Output(name.clone()), name, ty.as_deref().unwrap_or(""), contents, measure));
        }
        let host = shown.library.host().map(|d| d.name.to_string());
        let mut scene = Scene { nodes, host, ..Scene::default() };
        scene.wire(shown);
        scene.arrange(shown.layout, route);
        for UnitSpec { name, devices: on, .. } in &g.topology.units {
            let here = |at: &str| describe::places(g, at).contains(&Place::Unit(name.clone()));
            let reasons = shown.reasons.iter().filter(|r| here(&r.at)).map(|r| r.reason.clone()).collect();
            scene.units.push((name.clone(), on.clone(), reasons));
        }
        let drawn = |at: &str| describe::places(g, at).iter().any(|p| match p {
            Place::Unit(_) => true,
            Place::Item(i, _) => scene.nodes.iter().any(|n| n.item == *i) || scene.lines.iter().any(|l| l.item == *i),
        });
        let nowhere = shown.reasons.iter().filter(|r| !drawn(&r.at)).map(Invalid::to_string);
        scene.nowhere = nowhere.chain(shown.failure.iter().filter(|f| !drawn(&f.at)).map(|f| f.to_string())).collect();
        scene
    }

    /// The box `end` is at and how far below its top its port is.
    fn port(&self, end: &End, output: bool) -> Option<(usize, f32)> {
        let at = self.nodes.iter().position(|n| match &n.item {
            Item::Node(id) => *id == end.node,
            Item::Input(name) => output && *name == end.node,
            _ => false,
        })?;
        let n = &self.nodes[at];
        let ports = if output { &n.outputs } else { &n.inputs };
        let port = ports.iter().find(|p| matches!(n.item, Item::Input(_)) || p.about.name == end.port)?;
        Some((at, port.y))
    }

    /// Made without routing its wires: for what it says, not where.
    pub(crate) fn unrouted(shown: &Shown, measure: &mut Measure) -> Scene {
        Scene::made(shown, measure, &mut |_, wires| vec![vec![]; wires.len()])
    }

    /// What it shows of `item` ([`Facts`]); `ran` and `costs` as [`ran`] and [`Heat::costs`] give.
    pub fn facts(&self, item: &Item, ran: &[(String, usize)], costs: &[(String, Cost)]) -> Facts {
        let mut facts = Facts::default();
        if let Some(n) = self.nodes.iter().find(|n| n.item == *item).filter(|_| !matches!(item, Item::Edge(_))) {
            let refused = n.knobs.iter().flat_map(|k| k.refused.iter().cloned());
            facts.first = n.failures.iter().chain(&n.reasons).map(|s| s.text.clone()).chain(refused).collect();
            let id = match item {
                Item::Node(id) | Item::Input(id) | Item::Output(id) => id.as_str(),
                Item::Edge(_) => "",
            };
            let rest = &mut facts.rest;
            rest.extend(n.unit.iter().cloned().chain(n.chips.iter().map(|c| c.1.clone())));
            rest.extend(n.knobs.iter().map(|k| format!("{}={}", k.name, number(k.value))));
            rest.extend(n.building.then(|| BUILDING.to_string()));
            rest.extend(ran.iter().filter(|r| r.0 == id).filter_map(|r| match r.1 {
                0 => Some(UNCHANGED.to_string()),
                k if k > 1 => Some(format!("{ROUNDS} ×{k}")),
                _ => None,
            }));
            rest.extend(costs.iter().filter(|c| c.0 == id).map(|c| c.1.said()));
        }
        if let Some(l) = self.lines.iter().find(|l| l.item == *item && matches!(item, Item::Edge(_))) {
            facts.first.extend(l.reasons.iter().cloned());
            let said = l.said();
            facts.first.extend((!said.is_empty()).then(|| said.join("; ")));
            facts.rest.extend(l.ty.iter().cloned().chain(l.badges()));
        }
        facts
    }

    /// Where the port `end` is.
    pub fn place(&self, end: &End, output: bool) -> Option<[f32; 2]> {
        let (n, y) = self.port(end, output)?;
        let n = &self.nodes[n];
        Some([n.at[0] + if output { n.size[0] } else { 0.0 }, n.at[1] + y])
    }

    /// Joins the boxes by the graph's edges and what its output nodes show; what reads a group
    /// by a wire from what gives each of its members, all of the one edge.
    fn wire(&mut self, shown: &Shown) {
        let g = shown.graph;
        let mut wires = vec![];
        for e in &g.edges {
            let Some(to) = self.port(&e.to, false) else { continue };
            let item = Item::Edge(EdgeId::of(e));
            let name = EdgeId::of(e).to_string();
            let mut marks: Vec<String> = e.fuse.map(|f| fusion_word(f).to_string()).into_iter().collect();
            if !e.gates.is_empty() {
                marks.push(format!("{GATES} {}", e.gates.len()));
            }
            marks.extend(e.observe.iter().map(|n| format!("{OBSERVED} {n}")));
            let (reasons, timing) = (shown.at(&item), Timing::of(e));
            let how = shown.status.and_then(|s| s.edge_shown(&name).cloned());
            let ty = shown.library.edge_type(g, e);
            for from in g.sources(&e.from).iter().filter_map(|s| self.port(s, true)).collect::<Vec<_>>() {
                wires.push(Wire { from, to, ahead: timing == Timing::InFrame });
                let line = Line { item: item.clone(), ty: ty.clone(), timing, ends: (from.0, to.0), marks: marks.clone(), how: how.clone(), reasons: reasons.clone(), start: [0.0; 2], end: [0.0; 2], way: vec![] };
                self.lines.push(line);
            }
        }
        for (name, end) in &g.outputs {
            let item = Item::Output(name.clone());
            let Some(to) = self.nodes.iter().position(|n| n.item == item) else { continue };
            let ty = shown.library.carried(g, end, true);
            for from in g.sources(end).iter().filter_map(|s| self.port(s, true)).collect::<Vec<_>>() {
                wires.push(Wire { from, to: (to, self.nodes[to].inputs[0].y), ahead: true });
                self.lines.push(Line { item: item.clone(), ty: ty.clone(), timing: Timing::InFrame, ends: (from.0, to), marks: vec![], how: None, reasons: vec![], start: [0.0; 2], end: [0.0; 2], way: vec![] });
            }
        }
        let boxes: Vec<Boxed> = self.nodes.iter().map(|n| Boxed { side: n.side(), size: n.size }).collect();
        let Laid { at, .. } = layout::lay(&boxes, &wires);
        for (n, at) in self.nodes.iter_mut().zip(at) {
            n.at = at;
        }
        for (line, w) in self.lines.iter_mut().zip(wires) {
            let (a, b) = (&self.nodes[w.from.0], &self.nodes[w.to.0]);
            line.start = [a.at[0] + a.size[0], a.at[1] + w.from.1];
            line.end = [b.at[0], b.at[1] + w.to.1];
        }
    }

    /// Puts the boxes moved by hand where they were put, their wires' ends with them, and
    /// routes every wire past the boxes where they are: laid out or moved, one way.
    fn arrange(&mut self, layout: &Layout, route: Route) {
        let shift: Vec<Option<[f32; 2]>> = self
            .nodes
            .iter()
            .map(|n| layout.moved.iter().find(|m| m.0 == n.item).map(|m| [m.1[0] - n.at[0], m.1[1] - n.at[1]]))
            .collect();
        for (n, s) in self.nodes.iter_mut().zip(&shift) {
            s.iter().for_each(|s| n.at = [n.at[0] + s[0], n.at[1] + s[1]]);
        }
        for l in &mut self.lines {
            let (a, b) = l.ends;
            if shift[a].is_none() && shift[b].is_none() {
                continue;
            }
            let by = |p: [f32; 2], s: Option<[f32; 2]>| s.map_or(p, |s| [p[0] + s[0], p[1] + s[1]]);
            (l.start, l.end) = (by(l.start, shift[a]), by(l.end, shift[b]));
        }
        let boxes: Vec<layout::Rect> = self.nodes.iter().map(|n| [n.at, [n.at[0] + n.size[0], n.at[1] + n.size[1]]]).collect();
        let wires: Vec<[[f32; 2]; 2]> = self.lines.iter().map(|l| [l.start, l.end]).collect();
        for (l, way) in self.lines.iter_mut().zip(route(&boxes, &wires)) {
            l.way = way;
        }
    }

    /// The corners of everything.
    pub fn extent(&self) -> Option<[[f32; 2]; 2]> {
        let mut all = self.nodes.iter().map(|n| [n.at, [n.at[0] + n.size[0], n.at[1] + n.size[1]]]);
        let first = all.next()?;
        let mut out = all.fold(first, |a, b| [[a[0][0].min(b[0][0]), a[0][1].min(b[0][1])], [a[1][0].max(b[1][0]), a[1][1].max(b[1][1])]]);
        for p in self.lines.iter().flat_map(|l| &l.way) {
            out = [[out[0][0].min(p[0]), out[0][1].min(p[1])], [out[1][0].max(p[0]), out[1][1].max(p[1])]];
        }
        Some(out)
    }

    /// The middle of an item.
    pub fn middle(&self, item: &Item) -> Option<[f32; 2]> {
        let node = self.nodes.iter().find(|n| n.item == *item).map(|n| [n.at[0] + n.size[0] / 2.0, n.at[1] + n.size[1] / 2.0]);
        node.or_else(|| self.lines.iter().find(|l| l.item == *item).map(|l| [(l.start[0] + l.end[0]) / 2.0, (l.start[1] + l.end[1]) / 2.0]))
    }
}

impl Node {
    pub fn side(&self) -> Side {
        match self.item {
            Item::Input(_) => Side::Left,
            Item::Output(_) => Side::Right,
            _ => Side::Middle,
        }
    }
}

/// What is in a box.
struct Contents {
    doc: String,
    unit: Option<String>,
    chips: Vec<(Chip, String)>,
    known: bool,
    inputs: Vec<PortAbout>,
    outputs: Vec<PortAbout>,
    knobs: Vec<Knob>,
    lines: Vec<boundary::Line>,
    dropped: bool,
    /// Why the library refuses its component's description.
    refused: Option<String>,
}

impl Default for Contents {
    fn default() -> Contents {
        Contents { doc: String::new(), unit: None, chips: vec![], known: true, inputs: vec![], outputs: vec![], knobs: vec![], lines: vec![], dropped: false, refused: None }
    }
}

/// How a number is written.
pub fn number(v: f64) -> String {
    format!("{v}")
}

/// What is folded away in a box, counted.
fn folds(knobs: &[Knob], lines: &[boundary::Line]) -> Option<(usize, &'static str)> {
    use boundary::{Line, Sets};
    let count = |is: fn(&Sets) -> bool| lines.iter().filter(|l| matches!(l, Line::Row(r) if is(&r.sets))).count();
    let of = [
        (knobs.len(), "knobs"),
        (count(|s| matches!(s, Sets::Field { .. })), "fields"),
        (count(|s| matches!(s, Sets::Setting { .. })), "settings"),
        (lines.iter().filter(|l| !matches!(l, Line::Said(_))).count(), "rows"),
    ];
    of.into_iter().find(|o| o.0 > 0)
}

/// Over how many frames measured the heat map's times are averaged: a node's time from one
/// frame to the next jitters by more than the eye can read.
pub const WINDOW: usize = 8;

/// What a node cost of the frames, as the heat map shows it ([`Heat::costs`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cost {
    /// Its measured functions' wall time, averaged over the frames kept.
    pub took: Duration,
    /// That time's share of all the nodes' measured time, from 0 to 1.
    pub share: f32,
    /// How many of its functions ran where they are not measured (on a device) last frame: then
    /// what it cost is not known, and it is not shown as cheap.
    pub unmeasured: usize,
}

impl Cost {
    /// What its box says of it: its milliseconds and share, or that it is not measured.
    pub fn said(&self) -> String {
        let ms = format!("{:.2} ms", self.took.as_secs_f64() * 1e3);
        match self.unmeasured {
            0 => format!("{ms} · {:.0} %", self.share * 100.0),
            k if self.took.is_zero() => format!("not measured ({k} on a device)"),
            k => format!("{ms} + {k} not measured (on a device)"),
        }
    }
}

/// The time per node of the last [`WINDOW`] frames measured, fed the status once a frame.
#[derive(Clone, Debug, Default)]
pub struct Heat {
    /// The times last fed: a status seen again is not another frame.
    last: Vec<(String, Option<Duration>)>,
    /// Per frame kept, oldest first, each node's time ([`Status::node_times`]).
    frames: VecDeque<Vec<(String, NodeTime)>>,
}

impl Heat {
    /// Keeps the frame `status` says of, if it measured one not kept yet; with no times (the
    /// run measures none), forgets them all.
    pub fn feed(&mut self, status: Option<&Status>) {
        let times = status.map_or(&[][..], |s| &s.times[..]);
        if times.is_empty() {
            *self = Heat::default();
        } else if times != self.last {
            self.last = times.to_vec();
            self.frames.push_back(status.expect("times").node_times());
            if self.frames.len() > WINDOW {
                self.frames.pop_front();
            }
        }
    }

    /// Per node the frames kept have a time of (an input or output too: its functions run as
    /// well), what it cost, in the order of the newest frame.
    pub fn costs(&self) -> Vec<(String, Cost)> {
        let Some(newest) = self.frames.back() else { return vec![] };
        let mean = |id: &str| {
            let of: Vec<Duration> = self.frames.iter().filter_map(|f| f.iter().find(|n| n.0 == id)).map(|n| n.1.took).collect();
            of.iter().sum::<Duration>() / of.len().max(1) as u32
        };
        let unmeasured = |id: &str| newest.iter().find(|n| n.0 == id).map_or(0, |n| n.1.unmeasured);
        let mut ids: Vec<&str> = newest.iter().map(|n| n.0.as_str()).collect();
        for id in self.frames.iter().flatten().map(|n| n.0.as_str()) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let mut costs: Vec<(String, Cost)> = ids.iter().map(|id| (id.to_string(), Cost { took: mean(id), share: 0.0, unmeasured: unmeasured(id) })).collect();
        let all: Duration = costs.iter().map(|c| c.1.took).sum();
        for c in &mut costs {
            c.1.share = if all.is_zero() { 0.0 } else { c.1.took.as_secs_f32() / all.as_secs_f32() };
        }
        costs
    }
}

/// Per node, what the last frame ran of it and what it cost.
pub type Ran = (Vec<(String, usize)>, Vec<(String, Cost)>);

/// What the last frame ran of each node and what each cost ([`ran`], [`Heat::costs`]), `heat`
/// fed the status where its functions are timed: of the program `shown` is of.
pub fn run(shown: &Shown, heat: &mut Heat) -> Ran {
    let ran = shown.status.map_or(vec![], |s| ran(shown.graph, s));
    heat.feed(shown.status.filter(|_| shown.outside.around.options.time_functions));
    (ran, heat.costs())
}

/// Per node of `graph` the program places, what the last frame ran of it: the most times one
/// of its functions ran. 0: none ran, what they read being as before; more than 1: in rounds.
pub fn ran(graph: &Graph, status: &Status) -> Vec<(String, usize)> {
    let placed = graph.nodes.iter().filter(|n| status.placement.iter().any(|p| p.0 == n.id));
    let most = |id: &str| {
        let mut runs: Vec<(&str, usize)> = vec![];
        for f in status.ran.iter().filter_map(|r| r.rsplit_once('.').filter(|(n, _)| *n == id).map(|(_, f)| f)) {
            match runs.iter_mut().find(|r| r.0 == f) {
                Some(r) => r.1 += 1,
                None => runs.push((f, 1)),
            }
        }
        runs.iter().map(|r| r.1).max().unwrap_or(0)
    };
    placed.map(|n| (n.id.clone(), most(&n.id))).collect()
}

/// A box with `contents`, sized to them.
fn boxed(shown: &Shown, item: Item, title: &str, subtitle: &str, contents: Contents, measure: &mut Measure) -> Node {
    let Contents { doc, unit, chips, known, inputs, outputs, mut knobs, mut lines, dropped, refused } = contents;
    let here = |f: &String| describe::places(shown.graph, f).iter().any(|p| matches!(p, Place::Item(i, _) if *i == item));
    let building = matches!(item, Item::Node(_)) && shown.building.iter().any(here);
    let full = shown.form == Form::Full;
    // Headers alone are larger.
    let k = shown.form.scale();
    let foldable = folds(&knobs, &lines).filter(|_| full);
    let folded = shown.layout.is_folded(&item) && (foldable.is_some() || !full);
    let mut reasons = shown.at(&item);
    reasons.extend(refused);
    let failures = shown.failed(&item);
    let faulty = !reasons.is_empty();
    // A reason naming a knob belongs to its row.
    if full && !folded {
        for k in &mut knobs {
            let mine = format!("`{}`", k.name);
            let (of_it, others): (Vec<_>, Vec<_>) = reasons.into_iter().partition(|r| r.contains("knob") && r.contains(&mine));
            (k.refused, reasons) = (of_it, others);
        }
        reasons = boundary::place(&mut lines, reasons);
    }
    // An input's one output is on its header, an output's input too.
    let margin = !matches!(item, Item::Node(_));
    let under = if margin { cut(subtitle, BODY, TYPE, measure) } else { subtitle.to_string() };
    let fold = foldable.map(|(n, what)| {
        let counted = format!("{n} {}", if n == 1 { what.trim_end_matches('s') } else { what });
        let whole = if folded && margin { boundary::summary(&lines) } else { counted };
        (cut(&whole, CHIP, SUMMARY, measure), whole)
    });
    let mut wide = |text: &str, size: f32| measure(text, size * k, f32::INFINITY)[0] / k;
    let chip_room: f32 = if shown.form == Form::Header { 0.0 } else { unit.iter().chain(chips.iter().map(|c| &c.1)).map(|c| wide(c, CHIP) + 13.0).sum() };
    let mut width = wide(title, TITLE) + chip_room + if faulty || !known { 17.0 } else { 0.0 };
    width = width.max(wide(&under, BODY));
    if shown.form != Form::Header && !margin {
        for i in 0..inputs.len().max(outputs.len()) {
            let name = |list: &[PortAbout], wide: &mut dyn FnMut(&str, f32) -> f32| list.get(i).map_or(0.0, |p| wide(&p.name, BODY));
            let both = name(&inputs, &mut wide) + name(&outputs, &mut wide);
            let apart = if i < inputs.len() && i < outputs.len() { 18.0 } else { 0.0 };
            width = width.max(both + apart + 4.0);
        }
    }
    if let Some((text, _)) = &fold {
        width = width.max(wide(text, CHIP) + 18.0);
    }
    if full && !folded {
        for k in &knobs {
            width = width.max(MARK + VALUE + 7.0 + wide(&k.name, BODY));
        }
        for l in &lines {
            width = width.max(match l {
                boundary::Line::Row(r) => (if r.by.is_some() { MARKED } else { MARK }) + VALUE + 7.0 + wide(&r.name, BODY),
                boundary::Line::Said(t) => MARK + wide(t, BODY).min(FAULT),
                boundary::Line::Pick { text, .. } | boundary::Line::Act { text, .. } => MARK + wide(text, BODY).min(FAULT) + 18.0,
            });
        }
    }
    let faults = faulty || !failures.is_empty();
    let width = ((width + 2.0 * PAD).max(if faults { FAULT } else { LEAST }) * k).ceil();
    let room = width - 2.0 * PAD * k;
    let (failures, y) = said(failures, BODY * k, room, HEAD * k, measure);
    let (reasons, mut y) = said(reasons, BODY * k, room, y, measure);
    let ports_y = if margin { HEAD / 2.0 - ROW / 2.0 } else { y };
    let name = match &item {
        Item::Node(n) | Item::Input(n) | Item::Output(n) => n.clone(),
        Item::Edge(_) => String::new(),
    };
    let (mut inputs, mut outputs) = match &item {
        // What an output node shows is bound by itself.
        Item::Output(_) => (shown.ports(&name, &inputs, false, ports_y), vec![]),
        _ => (shown.ports(&name, &inputs, true, ports_y), shown.ports(&name, &outputs, false, ports_y)),
    };
    if shown.form != Form::Header && !margin {
        y += ROW * inputs.len().max(outputs.len()) as f32;
    }
    let fold = fold.map(|(text, whole)| {
        let at = y;
        y += ROW;
        (at, text, whole)
    });
    let mut rows = vec![];
    if !full || folded {
        knobs.clear();
    } else {
        for k in &mut knobs {
            k.y = y;
            y += KNOB;
            for r in &k.refused {
                y += measure(r, BODY, room - MARK)[1] + 3.0;
            }
        }
        for l in lines {
            let high = match &l {
                boundary::Line::Row(r) => KNOB + r.refused.iter().map(|r| measure(r, BODY, room - MARK)[1] + 3.0).sum::<f32>(),
                boundary::Line::Said(t) => measure(t, BODY, room - MARK)[1] + 3.0,
                _ => ROW + 1.0,
            };
            rows.push((l, y));
            y += high;
        }
    }
    let ends = y > HEAD * k;
    let size = [width, (y + if ends { 5.0 } else { -3.0 * k }).ceil()];
    // The ports share the sides of the header, as much of it as the box shows.
    if shown.form == Form::Header {
        let high = size[1].min(HEAD * k);
        for ports in [&mut inputs, &mut outputs] {
            let n = ports.len() as f32;
            ports.iter_mut().enumerate().for_each(|(i, p)| p.y = high * (i as f32 + 0.5) / n);
        }
    }
    Node {
        item,
        title: title.into(),
        subtitle: subtitle.into(),
        under,
        doc,
        unit,
        chips,
        known,
        building,
        reasons,
        failures,
        faulty,
        inputs,
        outputs,
        fold,
        folded,
        knobs,
        lines: rows,
        dropped,
        at: [0.0; 2],
        size,
    }
}
