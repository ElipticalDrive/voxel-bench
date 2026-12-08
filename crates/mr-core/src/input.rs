//! Input nodes: the caller's way of talking to the renderer, in the graph's own representation
//! (see [`crate::graph`]). An input node is a system node of a stored type the library
//! carries: one function, once a frame, handing on the value its caller set last (in its
//! stored form, so it crosses to a worker process like everything else), else the value the
//! graph text gives. Setting it remakes no node and builds nothing: it is a value, not a knob.
use std::{any::TypeId, sync::Arc};

use crate::{
    Component, Domain, DynNode, FnDecl, Io, Library, Need, Out, Port, Read, Write,
    compile::Invalid,
    graph::{Graph, INPUT_PORT, NodeSpec},
};

/// The name a type has in graph text, among the library's stored types ([`stored_types`]):
/// its carried Rust type's name with spaces and module paths dropped (`Field<Hit>`,
/// `Arc<Vec<Change>>`), as much of each path kept as tells it from the others
/// (`Arc<Field<faces::Sample>>`). A type without a stored form is named likewise, its auto
/// traits dropped (`Arc<dyn Volume>`): never in a graph's text, which has no word for it.
pub fn type_name(lib: &Library, port: &Port) -> String {
    let stored = stored_types(lib);
    if let Some((name, _)) = stored.iter().find(|(_, p)| p.ty == port.ty) {
        return name.clone();
    }
    let mut open: Vec<(TypeId, &'static str)> = vec![];
    for c in lib.made().parts.iter().map(|p| &p.component) {
        for p in c.inputs.iter().chain(&c.outputs).filter(|p| p.stored.is_none()) {
            if !open.iter().any(|o| o.0 == p.ty) {
                open.push((p.ty, p.ty_name));
            }
        }
    }
    let taken: Vec<String> = stored.into_iter().map(|s| s.0).collect();
    let mut all: Vec<&'static str> = open.iter().map(|o| o.1).collect();
    let at = open.iter().position(|o| o.0 == port.ty).unwrap_or_else(|| {
        all.push(port.ty_name);
        all.len() - 1
    });
    unique(&all, &taken).swap_remove(at)
}

/// The auto traits a type of open functions names, which tell no two apart.
const AUTO: [&str; 5] = ["marker::Send", "marker::Sync", "marker::Unpin", "panic::unwind_safe::UnwindSafe", "panic::unwind_safe::RefUnwindSafe"];

/// `ty_name` without auto traits and spaces (but after `dyn`), each path cut to its last
/// `keep` segments.
fn shortened(ty_name: &str, keep: usize) -> String {
    let mut name = ty_name.to_string();
    for auto in AUTO {
        name = name.replace(&format!(" + core::{auto}"), "");
    }
    let mut out = String::new();
    let mut path = String::new();
    let last = |p: &str| {
        let segments: Vec<&str> = p.split("::").collect();
        segments[segments.len().saturating_sub(keep)..].join("::")
    };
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

/// Each of `all` as short as tells it from the others and from `taken`.
fn unique(all: &[&'static str], taken: &[String]) -> Vec<String> {
    let mut keep = vec![1; all.len()];
    loop {
        let names: Vec<String> = all.iter().zip(&keep).map(|(n, k)| shortened(n, *k)).collect();
        let clashes = |k: &usize| taken.contains(&names[*k]) || names.iter().filter(|n| **n == names[*k]).count() > 1;
        let clashing: Vec<usize> = (0..all.len()).filter(clashes).collect();
        if clashing.iter().all(|&k| keep[k] > all[k].len()) {
            return names;
        }
        for k in clashing {
            keep[k] += 1;
        }
    }
}

/// Every stored type the library's components carry, each once, by name ([`type_name`]), as
/// the port of an input node of that type: the same whichever component carries it first.
pub fn stored_types(lib: &Library) -> Vec<(String, Port)> {
    let mut seen: Vec<TypeId> = vec![];
    let mut out: Vec<(String, Port)> = vec![];
    for c in lib.made().parts.iter().map(|p| &p.component) {
        for p in c.inputs.iter().chain(&c.outputs) {
            if p.stored.is_some() && !seen.contains(&p.ty) {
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
                out.push((String::new(), port));
            }
        }
    }
    let names = unique(&out.iter().map(|o| o.1.ty_name).collect::<Vec<_>>(), &[]);
    for (o, name) in out.iter_mut().zip(names) {
        o.0 = name;
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The stored type named `name` in graph text, as the port of an input node of it.
pub fn stored_type(lib: &Library, name: &str) -> Result<Port, String> {
    let types = stored_types(lib);
    types.iter().find(|(n, _)| n == name).map(|(_, p)| p.clone()).ok_or_else(|| {
        let names: Vec<&str> = types.iter().map(|(n, _)| n.as_str()).collect();
        format!("no stored type `{name}` in the library (there are: {})", names.join(", "))
    })
}

/// The words of the empty value of `port`'s type: its stored form read from no words, as
/// arrivals give it.
pub fn empty(port: &Port) -> Vec<u32> {
    let stored = port.stored.expect("an input's type is stored");
    (stored.upload)(&(stored.download)(&[], None))
}

/// `words` (a value of `port`'s type, or its empty value when `None`) with each of `fields`
/// set in its first element ([`crate::Field`]); a type stating no fields is given only whole.
///
/// A field named as a part its input nodes state ([`crate::Parts::stated`]) is no field of the
/// value: it requests the part ([`crate::parts`]) and is passed over here.
pub fn with_fields(port: &Port, words: Option<Vec<u32>>, fields: &[(String, f64)]) -> Result<Option<Vec<u32>>, String> {
    let stated = port.parts.as_ref().map_or(&[][..], |p| p.stated);
    let fields: Vec<&(String, f64)> = fields.iter().filter(|(n, _)| !stated.contains(&n.as_str())).collect();
    if fields.is_empty() {
        return Ok(words);
    }
    let stored = port.stored.expect("an input's type is stored");
    if stored.fields.is_empty() {
        return Err(format!("`{}` states no fields: its value is given only whole", shortened(port.ty_name, 1)));
    }
    let mut words = words.unwrap_or_else(|| empty(port));
    if words.len() < stored.words {
        words.resize(stored.words, 0);
    }
    for (name, v) in fields {
        let f = stored.fields.iter().find(|f| f.name == name).ok_or_else(|| {
            let names: Vec<&str> = stored.fields.iter().map(|f| f.name).collect();
            format!("`{}` has no field `{name}` (it has: {})", shortened(port.ty_name, 1), names.join(", "))
        })?;
        words[f.word] = f.word_of(*v)?;
    }
    Ok(Some(words))
}

/// What a value set at an input node is made of: its type, by the name graph text gives it
/// ([`type_name`]), and the parts of it each element holds ([`crate::Parts`]).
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

/// What a program's caller set at one input node ([`crate::Program::inputs_set`]): the value set
/// whole last, if any, and the fields set since, each once with its latest value.
#[derive(Clone, Debug, PartialEq)]
pub struct InputSet {
    /// The input node's name.
    pub name: String,
    /// The value set whole, what it is made of and its stored words, last time it was.
    pub words: Option<(InputElement, Arc<[u32]>)>,
    /// The fields set since, by name.
    pub fields: Vec<(String, f64)>,
}

/// An input node as the compiler sees it.
#[derive(Clone)]
pub(crate) struct Input {
    pub(crate) node: String,
    element: InputElement,
    port: Port,
    /// Its value as the text gives it (`None`: the type's empty value).
    given: Option<Vec<u32>>,
}

impl Input {
    /// Its type's port, holding the parts its readers read ([`crate::parts`]).
    pub(crate) fn port(&self) -> &Port {
        &self.port
    }

    /// What its value is made of.
    pub(crate) fn element(&self) -> &InputElement {
        &self.element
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

/// `graph` (after [`crate::parts::apply`]) with each input node someone reads standing as a
/// node (first), and those nodes;
/// an input node nothing reads is dropped.
pub(crate) fn expand(graph: &Graph, lib: &Library) -> Result<(Graph, Vec<Input>), Vec<Invalid>> {
    if graph.inputs.is_empty() {
        return Ok((graph.clone(), vec![]));
    }
    let mut g = Graph { inputs: vec![], nodes: vec![], ..graph.clone() };
    let (mut inputs, mut errors) = (vec![], vec![]);
    for spec in &graph.inputs {
        if graph.inputs.iter().filter(|i| i.name == spec.name).count() > 1 {
            errors.push(invalid(&spec.name, "a second input node with this name"));
            continue;
        }
        let read = graph.edges.iter().any(|e| e.from.node == spec.name) || graph.outputs.iter().any(|(_, e)| e.node == spec.name);
        if !read {
            continue;
        }
        let made = stored_type(lib, &spec.ty).and_then(|port| {
            let held = graph.held(&spec.name).output(INPUT_PORT);
            let element = InputElement::given(&spec.ty, &port, held);
            let port = port.holding(held);
            Ok((with_fields(&port, None, &spec.fields)?, port, element))
        });
        match made {
            Ok((given, port, element)) => {
                g.nodes.push(NodeSpec { id: spec.name.clone(), component: format!("input : {}", spec.ty), knobs: vec![], kernel: None, api: None, on: vec![] });
                inputs.push(Input { node: spec.name.clone(), element, port, given });
            }
            Err(e) => errors.push(invalid(&spec.name, e)),
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    g.nodes.extend(graph.nodes.iter().cloned());
    Ok((g, inputs))
}

impl Input {
    /// Its declaration: its type out, one function once a frame writing it whole, with no code
    /// of its own, so run by any native API.
    pub(crate) fn component(&self, lib: &Library) -> Component {
        Component {
            outputs: vec![self.port.clone()],
            functions: vec![FnDecl {
                // Its value, set from outside, is its state.
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::One }],
                pure: true,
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
        Box::new(Giver { element: self.element.clone(), port: self.port.clone(), value: self.given.as_deref().map(Arc::from) })
    }
}

/// An input node's object: the value set last, in its stored form.
pub(crate) struct Giver {
    /// What its value is made of.
    pub(crate) element: InputElement,
    pub(crate) port: Port,
    /// `None`: the type's empty value.
    pub(crate) value: Option<Arc<[u32]>>,
}

impl Giver {
    /// Takes `words` as its value from the next frame, or says why they are not one; whether
    /// they differ from the value it held.
    pub(crate) fn set(&mut self, words: Arc<[u32]>) -> Result<bool, String> {
        let stored = self.port.stored.expect("an input's type is stored");
        if !words.len().is_multiple_of(stored.words) {
            return Err(format!("{} words are not whole elements of {} words", words.len(), stored.words));
        }
        let changed = self.value.as_ref().is_none_or(|v| *v != words);
        self.value = Some(words);
        Ok(changed)
    }
}

impl DynNode for Giver {
    fn call(&mut self, _: usize, io: &mut Io) {
        let stored = self.port.stored.expect("an input's type is stored");
        io.outputs[0] = Some((stored.download)(self.value.as_ref().map_or(&[], |v| v), None));
    }
}
