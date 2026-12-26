//! What the library declares, as the editor needs it: from declarations only.
use std::{
    any::TypeId,
    collections::{BTreeMap, HashMap, HashSet},
};

use mr_core::of_system::{OF_SYSTEM, SystemFeature};
use mr_core::{
    check,
    Component, Feature, BuiltStructure, KnobDecl, Library, Meaning, MetaField, Mode, Need, Number, Port, Stored, TypeFn, ApiDecl, ApiFacts, Cache, NodeType,
    compile::Output,
    structure::{CONVERSION_FORM, EdgeSpec, End, InputSpec, NodeSpec},
    input, meta,
};

use mr_parts::{Dimensions, Viewpoint};

use crate::{
    boundary::By,
    doc::{EdgeId, Item},
};

/// The declared default of knob `knob` of a node of `component`; `None`: it has none of that name.
pub(crate) fn knob_default(lib: &Library, component: &str, knob: &str) -> Option<f64> {
    lib.node_knobs(&lib.component(component)?).iter().find(|k| k.name == knob).map(|k| k.default_value())
}

/// A port, as its component declares it (or only as an edge names it).
#[derive(Clone, Debug, PartialEq)]
pub struct PortAbout {
    pub name: String,
    /// Its type's name; `None`: not declared, no edge at it tells.
    pub ty: Option<String>,
    /// What its type is, in its category's sentence (declared beside the type).
    pub ty_doc: Option<String>,
    pub need: Need,
    /// Whether it takes an asynchronous edge.
    pub asynchronous: bool,
    /// Of an input, the one it starts as ([`mr_core::Port::starts_as`](field@mr_core::Port::starts_as)).
    pub starts_as: Option<&'static str>,
    /// Of an input, whether it is a list ([`mr_core::Port::list`](field@mr_core::Port::list)),
    /// each edge into it entering a member of its own ([`Described::node`]).
    pub list: bool,
    /// Whether its type, or the one member it stands as, has a stored form (a value an output node can hand out).
    pub stored: bool,
    /// Whether its component declares it, or does without it ([`Described::unread`]).
    pub declared: bool,
    /// What else its declaration says, a line each.
    pub notes: Vec<String>,
}

impl PortAbout {
    /// Whether an edge into the port named `end` enters it: it is that one, or a member of it,
    /// a list.
    pub fn takes(&self, end: &str) -> bool {
        self.name == end || self.list && mr_core::lists::member(end).is_some_and(|m| m.0 == self.name)
    }

    /// The port an edge more into it at node `id` of `graph` enters: it, or of a list the member
    /// after those there.
    pub fn entered(&self, graph: &BuiltStructure, id: &str) -> String {
        if !self.list {
            return self.name.clone();
        }
        let there = graph.edges.iter().filter(|e| e.to.node == id).filter_map(|e| mr_core::lists::member(&e.to.port));
        format!("{}.{}", self.name, there.filter(|m| m.0 == self.name).map(|m| m.1 + 1).max().unwrap_or(0))
    }
}

/// A component.
#[derive(Clone)]
pub struct About {
    pub doc: &'static str,
    pub inputs: Vec<PortAbout>,
    pub outputs: Vec<PortAbout>,
    pub knobs: Vec<KnobDecl>,
    /// Its node type's name and doc, if one is declared for its ports.
    pub node_type: Option<(&'static str, &'static str)>,
    /// What it is within its node type: (field, value).
    pub meta: &'static [(&'static str, &'static str)],
    /// Whether it is a reference of its type.
    pub reference: bool,
    /// Whether it is stated unchecked: what it is within its node type says nothing to the checks.
    pub unchecked: bool,
    /// The corner cases of its type its checks leave untested, in words ([`check::untested`]).
    pub untested: Vec<String>,
    /// The APIs it has code in.
    pub apis: Vec<&'static str>,
    /// Why the library refuses its description, if it does ([`meta::refusal`]).
    pub refused: Option<String>,
}

/// A node type, as its part declares it.
#[derive(Clone)]
pub struct NodeTypeAbout {
    pub name: &'static str,
    pub doc: &'static str,
    /// The edge types its nodes take and give.
    pub takes: Vec<String>,
    pub gives: Vec<String>,
    /// The form of the metadata each states.
    pub form: &'static [MetaField],
}

/// An edge type seen on ports.
#[derive(Clone, Debug)]
pub struct EdgeTypeAbout {
    pub name: String,
    /// What it is, in its category's sentence (declared beside the type).
    pub doc: Option<String>,
    /// The words of an element's stored form; `None`: an open value.
    pub words: Option<usize>,
    pub fields: Vec<&'static str>,
    /// Its optional functions, and what there is of each where its provider has not its own.
    pub functions: Vec<String>,
    /// The parts given on demand: name and doc.
    pub parts: Vec<(&'static str, &'static str)>,
    /// The ports carrying it, `component.port`, those that give it apart from those that take it.
    pub given: Vec<String>,
    pub taken: Vec<String>,
}

impl EdgeTypeAbout {
    /// What it is, in a line.
    pub fn said(&self) -> String {
        let mut out = vec![match self.words {
            Some(1) => "stored, 1 word an element".to_string(),
            Some(n) => format!("stored, {n} words an element"),
            None => "open: functions, not stored".into(),
        }];
        if !self.fields.is_empty() {
            out.push(format!("fields {}", self.fields.join(", ")));
        }
        if !self.parts.is_empty() {
            out.push(format!("parts {}", self.parts.iter().map(|p| p.0).collect::<Vec<_>>().join(", ")));
        }
        out.join("; ")
    }
}

/// An API: what it states of itself, and the device slots it reaches here.
#[derive(Clone, Debug)]
pub struct ApiAbout {
    pub name: &'static str,
    pub facts: Vec<String>,
    pub slots: Vec<(&'static str, bool)>,
}

/// A device slot of this host.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub name: &'static str,
    /// Whether the default unit lives on it.
    pub host: bool,
    /// The APIs that reach it.
    pub apis: Vec<&'static str>,
}

/// A node of a structure: its component's declaration, and the ports its edges name that it has
/// not.
#[derive(Clone)]
pub struct NodeAbout {
    /// `None`: the library has no such component.
    pub component: Option<About>,
    pub inputs: Vec<PortAbout>,
    pub outputs: Vec<PortAbout>,
}

/// Something off (0) or on (1) as a knob is declared, `on` by default.
pub(crate) fn feature(name: &'static str, on: bool, doc: &'static str) -> KnobDecl {
    const OFF_ON: &[Mode] = &[Mode { value: 0.0, name: "off" }, Mode { value: 1.0, name: "on" }];
    KnobDecl { name, default: Some(f64::from(u8::from(on))), doc, modes: OFF_ON, ..KnobDecl::NONE }
}

/// A field of an input node's value, as the structure gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldAbout {
    pub name: String,
    pub value: f64,
    /// How it is declared: a knob of the input node's as its type does, a field with its value
    /// in the type's empty value as its default, a feature off and on; `None`: the type has no
    /// such field.
    pub decl: Option<KnobDecl>,
}

/// A world the program may feed input nodes with.
#[derive(Clone)]
pub struct WorldAbout {
    pub name: &'static str,
    pub doc: &'static str,
    /// Its settings.
    pub settings: &'static [KnobDecl],
    /// The types it feeds.
    types: Vec<TypeId>,
    /// Their names.
    pub feeds: Vec<String>,
    /// Its members' feeds, each made from its settings' values.
    made: Vec<(TypeId, mr_parts::NewFeed)>,
    /// Its picture, made at the first asking.
    picture: std::sync::Arc<std::sync::OnceLock<Option<Picture>>>,
}

/// A picture of a world: its first value, of the first type it feeds an edge type shows, as that
/// edge type's observer shows it.
pub type Picture = std::sync::Arc<mr_parts::image::Image>;

impl WorldAbout {
    /// Its picture at its settings' defaults, made at the first asking and kept; `None` when no
    /// type it feeds is shown.
    pub fn picture(&self) -> Option<Picture> {
        let make = || {
            let defaults: Vec<f64> = self.settings.iter().map(|s| s.default_value()).collect();
            let observers = mr_parts::observers();
            self.made.iter().find_map(|(ty, feed)| {
                let o = observers.iter().find(|o| o.ty == *ty)?;
                (o.seen)(&feed(&defaults)(), [0, 0]).map(|s| std::sync::Arc::new(s.image()))
            })
        };
        self.picture.get_or_init(make).clone()
    }
}

/// Where a reason or a failure belongs.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// A node or edge, and the port of it, if one is named.
    Item(Item, Option<String>),
    Unit(String),
}

/// The library described.
pub struct Described {
    components: HashMap<&'static str, About>,
    /// The components programs run by their hosts define, as they declare them: found by name,
    /// not listed among the library's.
    own: HashMap<&'static str, About>,
    /// The name each type a port carries is shown by.
    names: HashMap<TypeId, String>,
    /// The stored types, by name.
    types: Vec<(String, Port)>,
    pub apis: Vec<&'static str>,
    pub devices: Vec<Device>,
    pub worlds: Vec<WorldAbout>,
    pub node_types: Vec<NodeTypeAbout>,
    pub edge_types: Vec<EdgeTypeAbout>,
    pub api_facts: Vec<ApiAbout>,
    pub features: BTreeMap<&'static str, Feature>,
    viewpoints: Vec<Viewpoint>,
    dimensions: Vec<Dimensions>,
    /// The types an observer shows, by name.
    shown: HashSet<String>,
}

/// The device slots some API of `lib` reaches here, the default unit's the first that is a host.
fn devices(lib: &Library) -> Vec<Device> {
    let mut out: Vec<Device> = vec![];
    for (api, decl) in lib.apis() {
        for reach in (decl.reaches)() {
            let host = reach.host && !out.iter().any(|d| d.host);
            match out.iter_mut().find(|d| d.name == reach.device) {
                Some(d) => {
                    d.apis.push(api);
                    d.host |= host;
                }
                None => out.push(Device { name: reach.device, host, apis: vec![api] }),
            }
        }
    }
    out
}

/// What is said of an input an edge stands unread at.
pub const UNREAD: &str = "an input the component there does without: the edge stands unread, and a component having the input reads it";

/// A port of a component; `name`: its type's.
fn port(p: &Port, name: String) -> PortAbout {
    let mut notes = vec![];
    match p.need {
        Need::Always => {}
        Need::Optional => notes.push("may be left unconnected".into()),
        Need::OneOf(group) => notes.push(format!("one of the group `{group}` must be connected")),
    }
    if p.asynchronous {
        notes.push("takes an async edge".into());
    }
    if let Some(input) = p.starts_as {
        notes.push(format!("fed late or iterated, starts as this run's `{input}`"));
    }
    if p.list {
        notes.push(format!("a list: each edge enters a member of its own (`{0}.0`, `{0}.1`)", p.name));
    }
    if !p.only_with.is_empty() {
        notes.push(format!("exists only with {}", mr_core::features::named(p.only_with.iter().map(|f| f.name))));
    }
    if !p.offers.is_empty() {
        notes.push(format!("offers {}", p.offers.join(", ")));
    }
    if !p.uses.is_empty() {
        notes.push(format!("uses {}", p.uses.iter().map(|u| u.0).collect::<Vec<_>>().join(", ")));
    }
    if !p.carries.is_empty() {
        notes.push(format!("carries the features of {}", p.carries.join(", ")));
    }
    if !p.reads.is_empty() {
        notes.push(format!("reads the parts {}", p.reads.iter().map(|r| r.0).collect::<Vec<_>>().join(", ")));
    }
    let stored = p.stored_form().is_some();
    // A port of several members is as each of them is.
    if !stored && !p.has_members() {
        notes.push("an open value: functions, not stored".into());
    }
    PortAbout { name: p.name.into(), ty: Some(name), ty_doc: p.category.map(|k| k.sentence()), need: p.need, asynchronous: p.asynchronous, starts_as: p.starts_as, list: p.list, stored, declared: true, notes }
}

/// The types ports of `lib` carry, by name.
fn edge_types(lib: &Library, names: &HashMap<TypeId, String>) -> Vec<EdgeTypeAbout> {
    let mut out: BTreeMap<String, EdgeTypeAbout> = BTreeMap::new();
    for part in &lib.made().parts {
        let (component, c) = (part.name, part.component.clone());
        for (p, gives) in c.inputs.iter().map(|p| (p, false)).chain(c.outputs.iter().map(|p| (p, true))) {
            let name = names[&p.ty].clone();
            let t = out.entry(name.clone()).or_insert_with(|| EdgeTypeAbout {
                name,
                doc: p.category.map(|k| k.sentence()),
                words: p.stored.map(|s| s.words),
                fields: p.stored.map_or(vec![], |s| s.fields.iter().map(|f| f.name).collect()),
                functions: p.type_fns.iter().map(function).collect(),
                parts: p.parts.as_ref().map_or(vec![], |p| p.parts.iter().map(|p| (p.name, p.doc)).collect()),
                given: vec![],
                taken: vec![],
            });
            let ports = if gives { &mut t.given } else { &mut t.taken };
            ports.push(format!("{component}.{}", p.name));
        }
    }
    out.into_values().collect()
}

/// An optional function, and what there is of it without a provider's own.
fn function(f: &TypeFn) -> String {
    let apis = |list: &[(&str, &str)]| list.iter().map(|l| l.0).collect::<Vec<_>>().join(", ");
    let mut out = f.name.to_string();
    if !f.default.is_empty() {
        out += &format!("; default in {}", apis(f.default));
    }
    if !f.adapter.is_empty() {
        out += &format!("; adapter in {}", apis(f.adapter));
    }
    out
}

/// What an API states of itself.
fn api(name: &'static str, decl: &ApiDecl) -> ApiAbout {
    let ApiFacts { native, shader, allocates, fuses, ties, repeats, band } = decl.facts;
    let either = |is, yes: &str, no: &str| if is { yes.to_string() } else { no.to_string() };
    let mut facts = vec![
        either(native, "native: runs components' own Rust code on values of the process", "runs code as text, on words in buffers of its device"),
        either(allocates, "its code allocates while it runs", "its code does not allocate while it runs: items go into room given"),
        either(fuses, "fuses: computes a value read at its own index in place", "does not fuse"),
    ];
    if shader {
        facts.push("its text is a shader, checked for well-formedness without a device".into());
    }
    facts.extend(ties.iter().map(|t| format!("ties of {:?} scatters: {} {}", t.combine, t.case, t.mode)));
    if !repeats.is_empty() {
        facts.push(format!("runs functions scattering by {} several times per call", repeats.iter().map(|c| format!("{c:?}")).collect::<Vec<_>>().join(", ")));
    }
    facts.push(match band {
        1 => "runs each call of a function alone".into(),
        u32::MAX => "runs any number of a function's calls as one band, sharing room".into(),
        n => format!("runs up to {n} calls of a function as one band, sharing room"),
    });
    facts.push(match decl.cache {
        Cache::None(why) => format!("keeps no builds on disk: {why}"),
        Cache::Kept { .. } => "keeps builds on disk".into(),
    });
    ApiAbout { name, facts, slots: (decl.reaches)().iter().map(|r| (r.device, r.host)).collect() }
}

/// Whether `meta` fits `form` and carries no meaning to the checks under it.
fn unchecked(form: &'static [MetaField], meta: &[(&'static str, &'static str)]) -> bool {
    meta::fit(&NodeType { form, ..NodeType::default() }, meta) == Ok(None)
}

/// The component `c` of `lib`, named `name`, described; the types its ports carry named by
/// `names` (those not there added).
fn about(lib: &Library, names: &mut HashMap<TypeId, String>, name: &str, c: Component) -> About {
    let apis = lib.apis().iter().map(|a| a.0).filter(|a| lib.has_code(&c, a)).collect();
    let mut all = |ports: &[Port]| ports.iter().map(|p| port(p, names.entry(p.ty).or_insert_with(|| p.category_name()).clone())).collect();
    About {
        doc: c.doc,
        inputs: all(&c.inputs),
        outputs: all(&c.outputs),
        node_type: meta::type_of(lib, &c).map(|(n, t)| (n, t.doc)),
        meta: c.meta,
        reference: meta::meaning(lib, &c) == Some(Meaning::Reference),
        unchecked: meta::type_of(lib, &c).is_some_and(|(_, t)| unchecked(t.form, c.meta)),
        untested: check::untested(lib, name, &c),
        refused: meta::refusal(lib, name, &c),
        knobs: lib.node_knobs(&c),
        apis,
    }
}

impl Described {
    pub fn new(lib: &Library) -> Described {
        let types = input::stored_types(lib);
        let mut names: HashMap<TypeId, String> = types.iter().map(|(n, p)| (p.ty, n.clone())).collect();
        let made = lib.made();
        let components = made.parts.iter().map(|p| (p.name, about(lib, &mut names, p.name, p.component.clone()))).collect();
        let named = |ty: TypeId, else_: &str| names.get(&ty).cloned().unwrap_or_else(|| else_.into());
        let world = |(name, w): (_, mr_parts::World)| {
            let made: Vec<(TypeId, mr_parts::NewFeed)> = w.members().into_iter().map(|m| (m.1.ty, m.2)).collect();
            let types: Vec<TypeId> = made.iter().map(|f| f.0).collect();
            let feeds = types.iter().map(|t| named(*t, "a type no port carries")).collect();
            WorldAbout { name, doc: w.doc, settings: w.settings, feeds, types, made, picture: Default::default() }
        };
        let node_type = |(name, t): &(&'static str, NodeType)| {
            let takes = t.inputs.iter().map(|i| made.edge_named(&i.edge) + i.kind()).collect();
            let gives = t.outputs.iter().map(|o| made.edge_named(&o.edge) + o.kind()).collect();
            NodeTypeAbout { name, doc: t.doc, takes, gives, form: t.form }
        };
        let observers = mr_parts::observers();
        Described {
            components,
            own: HashMap::new(),
            node_types: made.types.iter().map(node_type).collect(),
            edge_types: edge_types(lib, &names),
            api_facts: lib.apis().iter().map(|(n, d)| api(n, d)).collect(),
            shown: types.iter().filter(|(_, p)| observers.iter().any(|o| o.ty == p.ty)).map(|t| t.0.clone()).collect(),
            types,
            apis: lib.apis().iter().map(|a| a.0).collect(),
            devices: devices(lib),
            worlds: mr_parts::worlds().into_iter().map(world).collect(),
            features: mr_core::features::declared(lib),
            viewpoints: mr_parts::viewpoints(),
            dimensions: mr_parts::dimensions(),
            names,
        }
    }

    /// Knows the components `declared` of `lib` (a program's own, [`mr_parts::host::library`])
    /// by name from now on.
    pub fn own(&mut self, lib: &Library, declared: &[mr_core::worker::Declared]) {
        for d in declared {
            if let Some(c) = lib.component(d.name) {
                let mut about = about(lib, &mut self.names, d.name, c);
                // Of a type the program defines too, which no library here holds: its own holds
                // the component to it, and its form is that of every such type.
                if let (None, Some(ty)) = (about.node_type, d.node_type) {
                    let (node_type, refused) = (Some((ty, "A node type the program defines.")), None);
                    about = About { node_type, refused, unchecked: unchecked(CONVERSION_FORM, d.meta), ..about };
                }
                self.own.insert(d.name, about);
            }
        }
    }

    /// Every component, by name.
    pub fn components(&self) -> Vec<(&'static str, &About)> {
        let mut all: Vec<_> = self.components.iter().map(|(n, a)| (*n, a)).collect();
        all.sort_by_key(|c| c.0);
        all
    }

    /// Every stored type an input node may be of: its name, its fields' names.
    pub fn stored_types(&self) -> Vec<(&str, Vec<&'static str>)> {
        let fields = |p: &Port| p.stored.map_or(vec![], |s| s.fields.iter().map(|f| f.name).collect());
        self.types.iter().map(|(n, p)| (n.as_str(), fields(p))).collect()
    }

    /// The features an input node of type `ty` requests by its knobs
    /// ([`mr_core::Parts::stated`](field@mr_core::Parts::stated)).
    pub fn stated(&self, ty: &str) -> &'static [&'static str] {
        self.types.iter().find(|t| t.0 == ty).and_then(|t| t.1.parts.as_ref()).map_or(&[], |p| p.stated)
    }

    /// The features of the system ([`mr_core::of_system`]) an input node of type `ty` requests by
    /// its knobs: all, of a type stating features.
    pub fn of_system(&self, ty: &str) -> &'static [SystemFeature] {
        if self.stated(ty).is_empty() { &[] } else { OF_SYSTEM }
    }

    /// The stored type named `ty`.
    fn stored_type(&self, ty: &str) -> Option<TypeId> {
        self.types.iter().find(|t| t.0 == ty).map(|t| t.1.ty)
    }

    /// The stored form of `output`'s values: of its type holding its parts.
    pub fn value(&self, output: &Output) -> Option<Stored> {
        self.types.iter().find(|t| t.0 == output.ty)?.1.holding_parts(&output.parts)?.stored
    }

    /// Whether an observer shows values of type `ty`.
    pub fn shows(&self, ty: &str) -> bool {
        self.shown.contains(ty)
    }

    /// The worlds feeding inputs of type `ty`: of a type of members, those feeding one of its
    /// members, to any depth ([`mr_core::members`]).
    pub fn feeding(&self, ty: &str) -> Vec<&WorldAbout> {
        let Some(port) = self.types.iter().find(|t| t.0 == ty).map(|t| &t.1) else { return vec![] };
        let mut types = vec![];
        let mut todo = vec![port.clone()];
        while let Some(p) = todo.pop() {
            types.push(p.ty);
            if let Some(parts) = p.parts.as_ref().filter(|q| q.members) {
                todo.extend((0..parts.parts.len()).map(|k| p.member(k)));
            }
        }
        self.worlds.iter().filter(|w| types.iter().any(|t| w.types.contains(t))).collect()
    }

    /// The viewpoint steering values of type `ty`.
    pub(crate) fn viewpoint(&self, ty: &str) -> Option<&Viewpoint> {
        let ty = self.stored_type(ty)?;
        self.viewpoints.iter().find(|v| v.ty == ty)
    }

    /// How values of type `ty` are given a width and height.
    pub fn dimensions(&self, ty: &str) -> Option<&Dimensions> {
        let ty = self.stored_type(ty)?;
        self.dimensions.iter().find(|d| d.ty == ty)
    }

    /// What drives field `field` of an input of type `ty` unless it is typed, if anything does.
    pub(crate) fn driver(&self, ty: &str, field: &str) -> Option<By> {
        if self.viewpoint(ty).is_some_and(|v| v.fields.contains(&field)) {
            return Some(By::Flown);
        }
        self.dimensions(ty).filter(|d| d.fields.contains(&field)).map(|_| By::View)
    }

    /// The device the default unit lives on.
    pub fn host(&self) -> Option<&Device> {
        self.devices.iter().find(|d| d.host)
    }

    /// The devices of a node's unit (those of them this host has).
    pub(crate) fn devices_of(&self, graph: &BuiltStructure, unit: Option<&str>) -> Vec<&Device> {
        match unit {
            None => self.host().into_iter().collect(),
            Some(k) => {
                let on = graph.topology.unit(k).map_or(&[][..], |u| &u.devices);
                on.iter().filter_map(|d| self.devices.iter().find(|e| e.name == d)).collect()
            }
        }
    }

    /// Whether what an output hands on has a stored form (`true` where that is not known).
    pub fn stored(&self, graph: &BuiltStructure, from: &End) -> bool {
        let Some(n) = graph.nodes.iter().find(|n| n.id == from.node) else { return true };
        let port = self.component(&n.component).and_then(|c| c.outputs.iter().find(|p| p.name == from.port));
        port.is_none_or(|p| p.stored)
    }

    pub fn component(&self, name: &str) -> Option<&About> {
        self.components.get(name).or_else(|| self.own.get(name))
    }

    /// The input `port` that component `name` does without: it has none, and another component of
    /// its node type has it ([`meta::does_without`], over the descriptions, a
    /// program's own components among them). An edge into it stays, unread while `name` is there.
    pub fn unread(&self, name: &str, port: &str) -> Option<&PortAbout> {
        let c = self.component(name)?;
        let ty = c.node_type?.0;
        if c.inputs.iter().any(|p| p.takes(port)) {
            return None;
        }
        let of_type = self.components.values().chain(self.own.values()).filter(|o| o.node_type.is_some_and(|t| t.0 == ty));
        of_type.flat_map(|o| &o.inputs).find(|p| p.takes(port))
    }

    /// Whether the edge `e` stands unread: into an input the component there does without.
    pub fn stands_unread(&self, graph: &BuiltStructure, e: &EdgeSpec) -> bool {
        graph.nodes.iter().find(|n| n.id == e.to.node).is_some_and(|n| self.unread(&n.component, &e.to.port).is_some())
    }

    /// The type an edge's end carries, as its node or input node declares it.
    pub fn carried(&self, graph: &BuiltStructure, end: &End, output: bool) -> Option<String> {
        if let Some(n) = graph.nodes.iter().find(|n| n.id == end.node) {
            let c = self.component(&n.component)?;
            let ports = if output { &c.outputs } else { &c.inputs };
            return ports.iter().find(|p| p.takes(&end.port))?.ty.clone();
        }
        // A group's whole; a member alone is the output it is given.
        if let Some(g) = graph.groups.iter().find(|g| output && g.name == end.node) {
            return match &graph.sources(end)[..] {
                [one] if one != end => self.carried(graph, one, output),
                _ => Some(g.ty.clone()),
            };
        }
        graph.inputs.iter().find(|i| output && i.name == end.node).map(|i| i.ty.clone())
    }

    /// The type an edge is of: its source's, else its target's.
    pub fn edge_type(&self, graph: &BuiltStructure, e: &EdgeSpec) -> Option<String> {
        self.carried(graph, &e.from, true).or_else(|| self.carried(graph, &e.to, false))
    }

    /// What there is to say of `node`, its ports as `graph` has them: a list stands as its members
    /// bound, in the order of their numbers, and the one an edge more enters.
    pub fn node(&self, graph: &BuiltStructure, node: &NodeSpec) -> NodeAbout {
        let component = self.component(&node.component).cloned();
        let (declared, mut outputs) = component.as_ref().map_or((vec![], vec![]), |c| (c.inputs.clone(), c.outputs.clone()));
        let mut inputs = vec![];
        for p in declared {
            if !p.list {
                inputs.push(p);
                continue;
            }
            let of = |e: &&EdgeSpec| e.to.node == node.id && e.to.port != p.name && p.takes(&e.to.port);
            let mut names: Vec<String> = graph.edges.iter().filter(of).map(|e| e.to.port.clone()).collect();
            names.sort_by_key(|n| mr_core::lists::member(n).map(|m| m.1));
            names.dedup();
            // With a member the list is connected: one more is as may be.
            let need = if names.is_empty() { p.need } else { Need::Optional };
            names.push(p.entered(graph, &node.id));
            inputs.extend(names.into_iter().map(|name| PortAbout { name, need, ..p.clone() }));
        }
        let named = |list: &mut Vec<PortAbout>, end: &End, ty: Option<String>| {
            if end.node == node.id && !list.iter().any(|p| p.name == end.port) {
                list.push(PortAbout { name: end.port.clone(), ty, ty_doc: None, need: Need::Optional, asynchronous: false, starts_as: None, list: false, stored: true, declared: false, notes: vec!["no such port is declared".into()] });
            }
        };
        for e in graph.edges.iter().filter(|e| e.to.node == node.id) {
            if let Some(p) = self.unread(&node.component, &e.to.port).filter(|_| !inputs.iter().any(|i| i.name == e.to.port)) {
                inputs.push(PortAbout { name: e.to.port.clone(), notes: vec![UNREAD.into()], ..p.clone() });
            }
        }
        for e in &graph.edges {
            named(&mut inputs, &e.to, self.carried(graph, &e.from, true));
            named(&mut outputs, &e.from, self.carried(graph, &e.to, false));
        }
        for (_, end) in &graph.outputs {
            named(&mut outputs, end, None);
        }
        NodeAbout { component, inputs, outputs }
    }

    /// The knob `name` of the component `of`, or of an input node of the type `of`.
    pub fn knob(&self, of: &str, name: &str) -> Option<KnobDecl> {
        let nodes = self.component(of).into_iter().flat_map(|a| a.knobs.iter().copied());
        let ports = self.types.iter().filter(|(n, _)| n == of).map(|(_, port)| port);
        let inputs = ports.flat_map(|port| input::declared(port).map(|k| k.knob));
        nodes.chain(inputs).find(|k| k.name == name)
    }

    /// The fields of input node `i` with their values as the structure gives them (the type's
    /// empty value where it does not); those the type has not are shown too.
    pub fn fields(&self, i: &InputSpec) -> Vec<FieldAbout> {
        let given = |name: &str| i.fields.iter().rev().find(|(n, _)| n == name).map(|f| f.1);
        let mut out = vec![];
        let about = |k: KnobDecl| FieldAbout { name: k.name.into(), value: given(k.name).unwrap_or(k.default_value()), decl: Some(k) };
        if let Some((_, port)) = self.types.iter().find(|(n, _)| *n == i.ty) {
            let fields = port.stored.map_or(&[][..], |s| s.fields);
            let words = if fields.is_empty() { vec![] } else { input::empty(port) };
            for f in fields {
                let word = words.get(f.word).copied().unwrap_or(0);
                let empty = match f.number {
                    Number::F32 => f32::from_bits(word) as f64,
                    Number::U32 => word as f64,
                    Number::I32 => word as i32 as f64,
                };
                out.push(about(KnobDecl { name: f.name, default: Some(empty), ..KnobDecl::NONE }));
            }
            // The features it requests by its knobs: 0 (not requested) where unsaid.
            for &name in port.parts.as_ref().map_or(&[][..], |p| p.stated) {
                out.push(about(feature(name, false, "")));
            }
            // The features of the system a view requests: as the system has them where unsaid.
            for f in self.of_system(&i.ty) {
                out.push(about(feature(f.name, f.default, f.doc)));
            }
            // The input node's knobs, no part of its value: their defaults where unsaid.
            out.extend(input::declared(port).map(|k| about(k.knob)));
        }
        for (name, value) in &i.fields {
            if !out.iter().any(|f| f.name == *name) {
                out.push(FieldAbout { name: name.clone(), value: *value, decl: None });
            }
        }
        out
    }
}

/// Where the place `at`, as the compiler or a failed program writes it, is in `graph`: an edge
/// (`a.out -> b.in`), a node or a port or function of one (`a`, `a.x`), several of them
/// between commas, an input or output node, a unit or a device of units. Empty: nowhere.
pub fn places(graph: &BuiltStructure, at: &str) -> Vec<Place> {
    if let Some((from, to)) = at.split_once(" -> ") {
        let edge = graph.edges.iter().find(|e| e.from.to_string() == from && e.to.to_string() == to);
        return match edge {
            Some(e) => vec![Place::Item(Item::Edge(EdgeId::of(e)), None)],
            None => [from, to].iter().flat_map(|end| places(graph, end)).collect(),
        };
    }
    let mut out: Vec<Place> = vec![];
    for part in at.split(", ") {
        let (name, port) = part.split_once('.').map_or((part, None), |(n, p)| (n, Some(p.to_string())));
        if graph.nodes.iter().any(|n| n.id == name) {
            out.push(Place::Item(Item::Node(name.into()), port.clone()));
        }
        if graph.inputs.iter().any(|i| i.name == name) {
            out.push(Place::Item(Item::Input(name.into()), None));
        }
        if graph.outputs.iter().any(|(o, _)| o == part) {
            out.push(Place::Item(Item::Output(part.into()), None));
        }
        out.extend(graph.topology.units.iter().filter(|u| u.name == part || u.devices.iter().any(|d| d == part)).map(|u| Place::Unit(u.name.clone())));
    }
    out.dedup();
    out
}


/// The hash's start: one that spreads the hues of types met together.
const SEED: u64 = 73_848;

/// A colour of `name`, the same wherever it is shown: its hue from a hash of the name, of one
/// lightness and saturation, the hues of errors and warnings left out.
pub fn colour(name: &str) -> [u8; 3] {
    let hash = name.bytes().fold(SEED, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
    let hash = (hash ^ hash >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let hue = (50.0 + (hash >> 32) as f64 / 2f64.powi(32) * 300.0).to_radians();
    // OKLCH, which keeps the lightness seen alike over the hues.
    let (l, a, b) = (0.76, 0.125 * hue.cos(), 0.125 * hue.sin());
    let cube = |x: f64| x * x * x;
    let (l, m, s) = (
        cube(l + 0.396_337_777_4 * a + 0.215_803_757_3 * b),
        cube(l - 0.105_561_345_8 * a - 0.063_854_172_8 * b),
        cube(l - 0.089_484_177_5 * a - 1.291_485_548 * b),
    );
    let rgb = [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_700_9 * s,
    ];
    rgb.map(|c: f64| {
        let c = c.clamp(0.0, 1.0);
        let c = if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        (c * 255.0).round() as u8
    })
}
