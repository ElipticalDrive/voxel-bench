//! Input nodes: the caller's way of talking to the renderer, in the structure's own representation
//! (see [`crate::structure`]). An input node is a system node of a stored type the library
//! carries: one function, once a run, handing on the value its caller set last (in its
//! stored form, so it crosses to a worker process like everything else), else the value the
//! structure gives. Setting it remakes no node and builds nothing: it is a value, not a knob.
use std::{any::TypeId, sync::Arc};

use crate::{
    Component, Domain, DynNode, FnDecl, Io, Library, Need, Out, Port, Read, Write,
    compile::Invalid,
    structure::{BuiltStructure, INPUT_PORT, NodeSpec},
};

/// The auto traits a type of open functions names, which tell no two apart.
const AUTO: [&str; 5] = ["marker::Send", "marker::Sync", "marker::Unpin", "panic::unwind_safe::UnwindSafe", "panic::unwind_safe::RefUnwindSafe"];

/// `ty_name` without auto traits and spaces (but after `dyn`), each path cut to its last
/// segment: the name of a type no category is declared of.
pub(crate) fn shortened(ty_name: &str) -> String {
    let mut name = ty_name.to_string();
    for auto in AUTO {
        name = name.replace(&format!(" + core::{auto}"), "");
    }
    let mut out = String::new();
    let mut path = String::new();
    let last = |p: &str| p.rsplit("::").next().unwrap_or_default().to_string();
    for c in name.chars() {
        if c.is_alphanumeric() || c == '_' || c == ':' {
            path.push(c);
        } else {
            out.push_str(&last(&path));
            if c != ' ' || path == "dyn" {
                out.push(c);
            }
            path.clear();
        }
    }
    out + &last(&path)
}

/// Every stored type the library's components carry, each once, by the name the user sees
/// ([`Port::category_name`]), as the port of an input node of that type: the same whichever
/// component carries it first; and the raw stream, the system's own ([`crate::stream`]).
pub fn stored_types(lib: &Library) -> Vec<(String, Port)> {
    found(&lib.made()).to_vec()
}

/// The stored types of the declarations `made`, found once and kept with them: asking for one
/// goes over no component again.
fn found(made: &crate::meta::Made) -> &[(String, Port)] {
    made.stored.get_or_init(|| find(made))
}

/// [`stored_types`] of the declarations `made`.
fn find(made: &crate::meta::Made) -> Vec<(String, Port)> {
    let mut seen: Vec<TypeId> = vec![];
    let mut out: Vec<(String, Port)> = vec![];
    for c in made.parts.iter().map(|p| &p.component) {
        for p in c.inputs.iter().chain(&c.outputs) {
            let members = p.parts.as_ref().filter(|m| m.members).map_or(0, |m| m.parts.len());
            // Its members, and theirs, to any depth.
            let mut todo: Vec<Port> = (0..members).map(|k| p.member(k)).collect();
            while let Some(m) = todo.pop() {
                if let Some(parts) = m.parts.as_ref().filter(|q| q.members) {
                    todo.extend((0..parts.parts.len()).map(|k| m.member(k)));
                }
                if !seen.contains(&m.ty) {
                    seen.push(m.ty);
                    let m = Port {
                        name: INPUT_PORT,
                        need: Need::Always,
                        asynchronous: false,
                        carries: vec![],
                        reads: vec![],
                        gives: vec![],
                        ..m
                    };
                    out.push((m.category_name(), m));
                }
            }
            // A type exists only with the features every port of it does: one port's own are no type's.
            if let Some((_, first)) = out.iter_mut().find(|(_, o)| o.ty == p.ty) {
                first.only_with.retain(|f| p.only_with.contains(f));
            }
            if (p.stored.is_some() || members > 0) && !seen.contains(&p.ty) {
                seen.push(p.ty);
                // The type's own facts and the features it exists only with: what one port of it
                // states of its node (its regions, functions, parts read, given or carried) is no
                // input's.
                let port = Port {
                    name: INPUT_PORT,
                    need: Need::Always,
                    asynchronous: false,
                    within: vec![],
                    offers: vec![],
                    uses: vec![],
                    carries: vec![],
                    reads: vec![],
                    gives: vec![],
                    ..p.clone()
                };
                out.push((port.category_name(), port));
            }
        }
    }
    // The system's own, which no component need carry: what a node `read` takes.
    let stream = crate::stream::port(INPUT_PORT);
    if !seen.contains(&stream.ty) {
        out.push((stream.category_name(), stream));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The stored type named `name` in a structure, as the port of an input node of it.
pub fn stored_type(lib: &Library, name: &str) -> Result<Port, String> {
    let made = lib.made();
    let types = found(&made);
    types.iter().find(|(n, _)| n == name).map(|(_, p)| p.clone()).ok_or_else(|| {
        let names: Vec<&str> = types.iter().map(|(n, _)| n.as_str()).collect();
        format!("no stored type `{name}` in the library (there are: {})", names.join(", "))
    })
}

/// `words`, a value of `port`'s type holding the parts `given` holds, as the value `port` holds:
/// the parts it holds besides dropped where the value enters, as an edge holds only what its
/// readers read ([`crate::Stored::narrowed`]). Refused when `given` lacks a part `port`
/// holds, or a stored form names no fields to take them by.
pub fn narrowed(port: &Port, given: &InputElement, words: &[u32]) -> Result<Vec<u32>, String> {
    if port.parts.is_none() {
        return Err(format!("`{}` has no parts to drop", given.ty));
    }
    let (held, wide) = (port.held, holding(port, given));
    if wide.held & held != held {
        return Err(format!("{given} lacks parts the input holds"));
    }
    let (Some(from), Some(to)) = (wide.stored, port.stored) else { return Err(format!("{given} is not stored")) };
    if !words.len().is_multiple_of(from.words) {
        return Err(format!("{} words are not whole elements of {} words", words.len(), from.words));
    }
    from.narrowed(&to, words).ok_or(format!("{given} names no fields to take `{}`'s words by", port.category_name()))
}

/// `port` holding the parts `given` holds, and those its input node states.
fn holding(port: &Port, given: &InputElement) -> Port {
    match &port.parts {
        Some(parts) => port.holding(port.held & parts.stated_bits() | parts.bits(given.parts.iter().map(String::as_str))),
        None => port.clone(),
    }
}

/// The words of the empty value of `port`'s type: its stored form read from no words, as
/// arrivals give it.
pub fn empty(port: &Port) -> Vec<u32> {
    let stored = port.stored.expect("an input's type is stored");
    (stored.upload)(&(stored.download)(&[], None, stored.held))
}

/// Whether `name`, said as a field of an input node of `port`'s type, is no field of its value
/// ([`with_fields`]): a part it requests, a feature of the system a view requests, or a knob of
/// the node.
pub(crate) fn passed_over(port: &Port, name: &str) -> bool {
    let stated = port.parts.as_ref().map_or(&[][..], |p| p.stated);
    let of_system = !stated.is_empty() && crate::of_system::of_system(name).is_some();
    of_system || stated.contains(&name) || name.starts_with(crate::compile::SWITCHABLE) || declared(port).any(|k| k.knob.name == name)
}

/// `words` (a value of `port`'s type, or its empty value when `None`) with each of `fields`
/// set in its first element ([`crate::Field`]); a type stating no fields is given only whole.
///
/// A field named as a part its input nodes state ([`crate::Parts::stated`]) is no field of the
/// value: it requests the part ([`crate::parts`]) and is passed over here; so is a knob of the
/// input node ([`crate::InputKnob`]).
pub fn with_fields(port: &Port, words: Option<Vec<u32>>, fields: &[(String, f64)]) -> Result<Option<Vec<u32>>, String> {
    let fields: Vec<&(String, f64)> = fields.iter().filter(|(n, _)| !passed_over(port, n)).collect();
    if fields.is_empty() {
        return Ok(words);
    }
    let Some(stored) = port.stored else {
        return Err(format!("`{}` is given as its members, each whole or by its own fields", port.category_name()));
    };
    if stored.fields.is_empty() {
        return Err(format!("`{}` states no fields: its value is given only whole", port.category_name()));
    }
    let mut words = words.unwrap_or_else(|| empty(port));
    if words.len() < stored.words {
        words.resize(stored.words, 0);
    }
    for (name, v) in fields {
        let f = stored.fields.iter().find(|f| f.name == name).ok_or_else(|| {
            let names: Vec<&str> = stored.fields.iter().map(|f| f.name).collect();
            format!("`{}` has no field `{name}` (it has: {})", port.category_name(), names.join(", "))
        })?;
        words[f.word] = f.word_of(*v)?;
    }
    Ok(Some(words))
}

/// The knobs of an input node of `port`'s type ([`crate::InputKnob`]) given `fields`, each with
/// its value (the last saying, on its steps, [`crate::KnobDecl::rounded`]; else its default), in the
/// type's order.
pub fn knobs(port: &Port, fields: &[(String, f64)]) -> Vec<(crate::InputKnob, f64)> {
    let said = |k: &crate::InputKnob| {
        fields.iter().rev().find(|(n, _)| n == k.knob.name).map_or(k.knob.default_value(), |f| k.knob.rounded(f.1))
    };
    declared(port).map(|k| (*k, said(k))).collect()
}

/// The knobs an input node of `port`'s type holds: those its stored form states, then those
/// its parts state ([`crate::Parts::input_knobs`]).
pub fn declared(port: &Port) -> impl Iterator<Item = &'static crate::InputKnob> {
    let stored = port.stored.map_or(&[][..], |s| s.input_knobs);
    stored.iter().chain(port.parts.as_ref().map_or(&[][..], |p| p.input_knobs))
}

/// Every name a setting of an input node of `port`'s type is given by: the parts it requests,
/// the features of the system a view requests, its knobs and the fields of its value.
pub(crate) fn settable(port: &Port) -> Vec<&'static str> {
    let stated = port.parts.as_ref().map_or(&[][..], |p| p.stated);
    let of_system = crate::of_system::OF_SYSTEM.iter().filter(|_| !stated.is_empty()).map(|f| f.name);
    let fields = port.stored.map_or(&[][..], |s| s.fields).iter().map(|f| f.name);
    stated.iter().copied().chain(of_system).chain(declared(port).map(|k| k.knob.name)).chain(fields).collect()
}

/// `words` (whole elements of `port`'s type) as an input node of the `knobs` hands them on: when
/// any of them is off its default, each element made by every knob acting on the type's own
/// elements, each seeing the values of all ([`crate::InputKnob::apply`]).
pub fn prepared(port: &Port, knobs: &[(crate::InputKnob, f64)], mut words: Vec<u32>) -> Vec<u32> {
    let n = port.stored.expect("an input's type is stored").words;
    if knobs.iter().all(|(k, v)| *v == k.knob.default_value()) {
        return words;
    }
    let values: Vec<(&str, f64)> = knobs.iter().map(|(k, v)| (k.knob.name, *v)).collect();
    for (k, _) in knobs.iter().filter(|(k, _)| !k.recompiles && k.member.is_empty()) {
        words.chunks_mut(n).enumerate().for_each(|(at, e)| (k.apply)(e, at, &values));
    }
    words
}

/// The knobs of `knobs` acting on the member `part` or its members, each with its path from
/// that member ([`crate::InputKnob::member`]): what an input node of a type of members hands
/// to its member input node `part`.
pub fn of_member(knobs: &[(crate::InputKnob, f64)], part: &str) -> Vec<(crate::InputKnob, f64)> {
    let within = |m: &'static str| match m.strip_prefix(part) {
        Some("") => Some(""),
        Some(rest) => rest.strip_prefix('.'),
        None => None,
    };
    knobs.iter().filter_map(|(k, v)| Some((crate::InputKnob { member: within(k.member)?, ..*k }, *v))).collect()
}

/// What a value set at an input node is made of: its type, by the name a structure gives it
/// ([`Port::category_name`]), and the parts of it each element holds ([`crate::Parts`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputElement {
    /// The type's name.
    pub ty: String,
    /// The parts held, by name.
    pub parts: Vec<String>,
}

impl InputElement {
    /// Of the type named `ty`, holding `parts`.
    pub fn of(ty: &str, parts: &[&str]) -> InputElement {
        InputElement { ty: ty.into(), parts: parts.iter().map(|p| p.to_string()).collect() }
    }

    /// What a value given to an input node of the type named `ty` (its port `port`) holding
    /// the parts `held` holds: those parts but what the input node states (a request by its
    /// knobs, [`crate::Parts::stated`](field@crate::Parts::stated), no part of the value).
    pub fn given(ty: &str, port: &Port, held: u32) -> InputElement {
        let stated = port.parts.as_ref().map_or(0, crate::Parts::stated_bits);
        InputElement::of(ty, &crate::parts::names(port, held & !stated))
    }

    /// Whether `given` is of its type and holds every part it holds and more: a value of it is
    /// one of this with parts besides ([`narrowed`]).
    pub(crate) fn within(&self, given: &InputElement) -> bool {
        let more = given.parts.len() > self.parts.len();
        self.ty == given.ty && more && self.parts.iter().all(|p| given.parts.contains(p))
    }

    /// Why a value of `given` is none for input node `name`, which holds this.
    pub(crate) fn refuses(&self, name: &str, given: &InputElement) -> Option<String> {
        let within = |a: &InputElement, b: &InputElement| a.parts.iter().all(|p| b.parts.contains(p));
        let same = self.ty == given.ty && within(self, given) && within(given, self);
        (!same).then(|| format!("input node `{name}` holds {self}, given {given}"))
    }
}

impl std::fmt::Display for InputElement {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "`{}`", self.ty)?;
        match self.parts.is_empty() {
            true => Ok(()),
            false => write!(f, " with {}", self.parts.join(", ")),
        }
    }
}

/// The words set whole at an input node: one value, or of a type of changes those set one after
/// another that no run took yet, oldest first, taken as one ([`crate::Port::changes`]).
#[derive(Clone, Debug)]
pub(crate) struct SetWords {
    values: Vec<Arc<[u32]>>,
    /// Where there are several, their type's join.
    join: Option<crate::ChangesJoin>,
    /// The words of all, and what they were when last joined (0: not yet).
    words: usize,
    joined: usize,
}

impl SetWords {
    pub(crate) fn of(words: Arc<[u32]>) -> SetWords {
        SetWords { words: words.len(), values: vec![words], join: None, joined: 0 }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.words == 0
    }

    /// `later`, changes set after it, joins it by `join`: put beside it, and all joined into one
    /// once their words reach twice what they were when last joined (at least twice
    /// [`crate::PILE_FLOOR`]), as values pile up on an asynchronous edge.
    fn push(&mut self, join: crate::ChangesJoin, later: Arc<[u32]>) {
        if self.is_empty() {
            *self = SetWords::of(later);
        } else if !later.is_empty() {
            self.words += later.len();
            self.values.push(later);
            self.join = Some(join);
            if self.words >= 2 * self.joined.max(crate::PILE_FLOOR) {
                self.settle();
            }
        }
    }

    /// Its values as one.
    pub(crate) fn one(&self) -> Arc<[u32]> {
        match (&self.values[..], self.join) {
            (several @ [_, _, ..], Some(join)) => {
                crate::model::joined(join, &several.iter().map(|v| &v[..]).collect::<Vec<_>>())
            }
            (values, _) => values[0].clone(),
        }
    }

    /// Joins its values into one, where they are several.
    fn settle(&mut self) {
        if self.values.len() > 1 {
            let one = self.one();
            *self = SetWords { joined: one.len(), ..SetWords::of(one) };
        }
    }
}

/// What a program's caller set at one input node ([`crate::Program::inputs_set`]): the value set
/// whole last, if any, and the fields set since, each once with its latest value.
#[derive(Clone, Debug)]
pub(crate) struct InputSet {
    /// The input node's name.
    pub name: String,
    /// The value set whole, what it is made of and its stored words, last time it was; of a
    /// type of changes, those set since a run last took any.
    pub words: Option<(InputElement, SetWords)>,
    /// The fields set since, by name.
    pub fields: Vec<(String, f64)>,
}

/// `name` set whole joins `sets`, what was set there before gone; or, given `waits` (its port, of
/// a type of changes, where no run took what was set there before), after that, both taken.
pub(crate) fn set_whole(sets: &mut Vec<InputSet>, name: &str, element: &InputElement, words: Arc<[u32]>, waits: Option<&Port>) {
    let before = sets.iter().position(|i| i.name == name).map(|at| sets.remove(at));
    let waiting = waits.and_then(|port| Some((port, port.changes?, before?)));
    let waiting = waiting.filter(|(.., b)| b.words.as_ref().is_none_or(|(e, _)| e == element));
    let given = match waiting {
        Some((port, join, before)) => {
            let set = before.words.map(|(_, given)| given);
            let mut given = match before.fields.is_empty() {
                true => set.unwrap_or_else(|| SetWords::of(Arc::from([]))),
                // The fields set after it are of what was set before `words`.
                false => {
                    let set = set.map(|g| g.one().to_vec());
                    let made = with_fields(&holding(port, element), set, &before.fields).expect("checked where they were set");
                    SetWords::of(made.unwrap_or_default().into())
                }
            };
            given.push(join, words);
            given
        }
        None => SetWords::of(words),
    };
    sets.push(InputSet { name: name.into(), words: Some((element.clone(), given)), fields: vec![] });
}

/// Field `field` of `name` set joins `sets`, over what was set there before.
pub(crate) fn set_field(sets: &mut Vec<InputSet>, name: &str, field: &str, value: f64) {
    let at = sets.iter().position(|i| i.name == name);
    let mut set = at.map_or_else(|| InputSet { name: name.into(), words: None, fields: vec![] }, |i| sets.remove(i));
    set.fields.retain(|(f, _)| f != field);
    set.fields.push((field.into(), value));
    sets.push(set);
}

/// `words`, a value of `given` set at input node `name`, as the node's `port` holding `held`
/// takes it: without the parts besides those its readers read ([`narrowed`]); or why it is none.
pub(crate) fn taken(port: &Port, held: &InputElement, name: &str, given: &InputElement, words: &Arc<[u32]>) -> Result<Arc<[u32]>, String> {
    // Open functions entering from another machine: the state words they are made over.
    if port.stored.is_none() {
        return Ok(words.clone());
    }
    if held.within(given) {
        return Ok(narrowed(port, given, words)?.into());
    }
    if let Some(why) = held.refuses(name, given) {
        return Err(why);
    }
    whole(port, words)?;
    Ok(words.clone())
}

/// Refuses `words` that are not whole elements of `port`'s type.
fn whole(port: &Port, words: &[u32]) -> Result<(), String> {
    let stored = port.stored.expect("an input's type is stored");
    match words.len().is_multiple_of(stored.words) {
        true => Ok(()),
        false => Err(format!("{} words are not whole elements of {} words", words.len(), stored.words)),
    }
}

/// An input node as the compiler sees it.
#[derive(Clone)]
pub(crate) struct Input {
    pub(crate) node: String,
    element: InputElement,
    port: Port,
    /// Its value as the text gives it, as its knobs make it (`None`: the type's empty value).
    given: Option<Vec<u32>>,
    /// Its knobs with their values ([`knobs`]).
    knobs: Vec<(crate::InputKnob, f64)>,
    /// Of a far machine's part of a program ([`crate::far`]), where open functions enter by it:
    /// what they are made over. Its value is their state words, and the program makes those
    /// nodes again.
    opened: Option<crate::asynchronous::HandedClosure>,
}

/// The port of input node `name` of `structure` as open functions enter by it: its reader's, the
/// type's own facts alone.
fn opened_port(structure: &BuiltStructure, lib: &Library, name: &str) -> Result<Port, String> {
    let reader = structure.edges.iter().find(|e| e.from.node == name).and_then(|e| {
        let c = crate::parts::component(lib, structure, structure.nodes.iter().find(|n| n.id == e.to.node)?)?;
        c.inputs.into_iter().find(|p| p.name == e.to.port)
    });
    let p = reader.ok_or("open functions enter by it, and no input of a known component reads them")?;
    Ok(Port {
        name: INPUT_PORT,
        need: Need::Always,
        asynchronous: false,
        starts_as: None,
        within: vec![],
        offers: vec![],
        uses: vec![],
        only_with: vec![],
        carries: vec![],
        reads: vec![],
        gives: vec![],
        ..p
    })
}

impl Input {
    /// What the open functions entering by it are made over, where such do.
    pub(crate) fn opened(&self) -> Option<&crate::asynchronous::HandedClosure> {
        self.opened.as_ref()
    }

    /// Its type's port, holding the parts its readers read ([`crate::parts`]).
    pub(crate) fn port(&self) -> &Port {
        &self.port
    }

    /// What its value is made of.
    pub(crate) fn element(&self) -> &InputElement {
        &self.element
    }

    /// Its knobs' values, in their order.
    pub(crate) fn knob_values(&self) -> Vec<f64> {
        self.knobs.iter().map(|k| k.1).collect()
    }

    /// Its value as the text gives it (`None`: the type's empty value).
    pub(crate) fn given(&self) -> Option<&Vec<u32>> {
        self.given.as_ref()
    }
}

/// Made only by the system, from an [`Input`].
fn made_by_the_system(_: &crate::Knobs) -> Box<dyn DynNode> {
    unreachable!("an input node is made by the system")
}

fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid::new(at, reason)
}

/// Whether input node `spec` of `structure` is of a type it can stand as a node of: a stored type
/// of the library, or open functions entering a far machine's part of a program, told what they
/// are made over ([`crate::far`]).
pub(crate) fn typed(structure: &BuiltStructure, lib: &Library, spec: &crate::structure::InputSpec) -> bool {
    structure.opened.iter().any(|o| o.name == spec.name && o.over.is_some()) || stored_type(lib, &spec.ty).is_ok()
}

/// Whether an edge or an output of `structure` reads input node `name`.
pub(crate) fn is_read(structure: &BuiltStructure, name: &str) -> bool {
    structure.edges.iter().any(|e| e.from.node == name) || structure.outputs.iter().any(|(_, e)| e.node == name)
}

/// `structure` (after [`crate::parts::apply`]) with each input node someone reads standing as a
/// node (first), and those nodes;
/// an input node nothing reads is dropped. And what is refused, the checks after it going on: an
/// input node of no known type, or of a name two have, stands as none, what reads it marked
/// ([`BuiltStructure::refused`](field@BuiltStructure::refused)); one given a value it cannot hold
/// stands without it.
pub(crate) fn expand(structure: &BuiltStructure, lib: &Library) -> ((BuiltStructure, Vec<Input>), Vec<Invalid>) {
    if structure.inputs.is_empty() {
        return ((structure.clone(), vec![]), vec![]);
    }
    let mut g = BuiltStructure { inputs: vec![], nodes: vec![], ..structure.clone() };
    let (mut inputs, mut errors) = (vec![], vec![]);
    let mut none: Vec<&String> = vec![];
    for spec in &structure.inputs {
        if structure.inputs.iter().filter(|i| i.name == spec.name).count() > 1 {
            errors.push(invalid(&spec.name, "a second input node with this name"));
            none.push(&spec.name);
            continue;
        }
        if !is_read(structure, &spec.name) {
            continue;
        }
        let opened = structure.opened.iter().find(|o| o.name == spec.name).and_then(|o| o.over.clone());
        let port = match &opened {
            Some(_) => opened_port(structure, lib, &spec.name),
            None => stored_type(lib, &spec.ty),
        };
        let port = match port {
            Ok(port) => port,
            Err(e) => {
                errors.push(invalid(&spec.name, e));
                none.push(&spec.name);
                continue;
            }
        };
        let node = |g: &mut BuiltStructure| {
            g.nodes.push(NodeSpec { id: spec.name.clone(), component: format!("input : {}", spec.ty), knobs: vec![], unit: None, api: None, on: vec![], by: None, of: None, places: spec.places.clone() });
        };
        if opened.is_some() {
            node(&mut g);
            let element = InputElement::of(&spec.ty, &[]);
            inputs.push(Input { node: spec.name.clone(), element, port, given: None, knobs: vec![], opened });
            continue;
        }
        let held = structure.held(&spec.name).output(INPUT_PORT);
        let element = InputElement::given(&spec.ty, &port, held);
        let port = port.holding(held);
        let knobs: Vec<_> = spec.knobs.iter().copied().chain(knobs(&port, &spec.fields)).collect();
        let given = match with_fields(&port, None, &spec.fields) {
            Ok(given) if knobs.iter().all(|(k, v)| *v == k.knob.default_value()) => given,
            Ok(given) => Some(prepared(&port, &knobs, given.unwrap_or_else(|| empty(&port)))),
            Err(e) => {
                errors.push(invalid(&spec.name, e));
                None
            }
        };
        node(&mut g);
        inputs.push(Input { node: spec.name.clone(), element, port, given, knobs, opened: None });
    }
    g.refused.extend(structure.edges.iter().filter(|e| none.contains(&&e.from.node)).map(|e| e.to.clone()));
    g.outputs.retain(|(_, e)| !none.contains(&&e.node));
    g.nodes.extend(structure.nodes.iter().cloned());
    ((g, inputs), errors)
}

impl Input {
    /// Its declaration: its type out, one function once a run writing it whole, with no code
    /// of its own, so run by any native API.
    pub(crate) fn component(&self, lib: &Library) -> Component {
        if self.opened.is_some() {
            // The open functions are those of the nodes the program makes again; its own stands
            // for them and is never called.
            return Component {
                outputs: vec![self.port.clone().handed_on()],
                functions: vec![FnDecl {
                    writes: vec![Write::Output { port: 0, how: Out::Callable }],
                    apis: lib.apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
                    ..FnDecl::new("arrived", Domain::Open)
                }],
                ..Component::new("Hands on the open functions another machine gave.", crate::node_maker(made_by_the_system))
            };
        }
        Component {
            outputs: vec![self.port.clone().handed_on()],
            functions: vec![FnDecl {
                // Its value, set from outside, is its state.
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::One }],
                apis: lib.apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
                ..FnDecl::new("give", Domain::Once)
            }],
            ..Component::new(
                "Hands on the value its caller set.",
                crate::node_maker(made_by_the_system),
            )
        }
    }

    pub(crate) fn giver(&self) -> Box<dyn DynNode> {
        let value = self.given.as_deref().map(|w| SetWords::of(w.into()));
        Box::new(Giver { element: self.element.clone(), port: self.port.clone(), value, knobs: self.knobs.clone() })
    }
}

/// An input node's object: the value set last, in its stored form.
pub(crate) struct Giver {
    /// What its value is made of.
    pub(crate) element: InputElement,
    pub(crate) port: Port,
    /// `None`: the type's empty value.
    pub(crate) value: Option<SetWords>,
    /// Its knobs with their values ([`knobs`]): what it makes of every value it is given.
    pub(crate) knobs: Vec<(crate::InputKnob, f64)>,
}

impl Giver {
    /// Takes `words`, as its knobs make them, as its value from the next run, or says
    /// why they are not one; whether they differ from the value it held, compared only if
    /// `compared`. Of a type of changes they join those it holds, which no run took yet
    /// ([`crate::Program::changes_received`]), but where `whole`: they are all there is.
    pub(crate) fn set(&mut self, words: Arc<[u32]>, compared: bool, whole: bool) -> Result<bool, String> {
        // The state words of open functions: no elements of a stored form.
        if self.port.stored.is_none() {
            self.value = Some(SetWords::of(words));
            return Ok(true);
        }
        self::whole(&self.port, &words)?;
        let words: Arc<[u32]> = match self.knobs.iter().all(|(k, v)| *v == k.knob.default_value()) {
            true => words,
            false => prepared(&self.port, &self.knobs, words.to_vec()).into(),
        };
        if let (Some(join), Some(value), false) = (self.port.changes, &mut self.value, whole) {
            let changed = compared && !words.is_empty();
            value.push(join, words);
            return Ok(changed);
        }
        let changed = compared && self.value.as_ref().is_none_or(|v| v.one() != words);
        self.value = Some(SetWords::of(words));
        Ok(changed)
    }
}

impl DynNode for Giver {
    fn call(&mut self, _: usize, io: &mut Io) {
        let stored = self.port.stored.expect("an input's type is stored");
        self.value.iter_mut().for_each(SetWords::settle);
        let value = self.value.as_ref().map(SetWords::one);
        io.outputs[0] = Some((stored.download)(value.as_deref().unwrap_or(&[]), None, stored.held));
    }
}
