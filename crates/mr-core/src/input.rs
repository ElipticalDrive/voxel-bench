//! Input nodes: the caller's way of talking to the renderer, in the graph's own representation
//! (see [`crate::graph`]). An input node is a system node of a stored type the library
//! carries: one function, once a frame, handing on the value its caller set last (in its
//! stored form, so it crosses to a worker process like everything else), else the value the
//! graph text gives. Setting it remakes no node and builds nothing: it is a value, not a knob.
use std::any::TypeId;

use crate::{
    Component, Domain, DynNode, FnDecl, Io, Library, Need, Out, Port, Role, Screen, Write,
    compile::Invalid,
    graph::{Graph, INPUT_PORT, NodeSpec},
};

/// The name a type has in graph text, among the library's stored types ([`stored_types`]):
/// its carried Rust type's name with spaces and module paths dropped (`Field<Hit>`,
/// `Arc<Vec<Change>>`), as much of each path kept as tells it from the others
/// (`Arc<Field<faces::Sample>>`).
pub fn type_name(lib: &Library, port: &Port) -> String {
    let types = stored_types(lib);
    types.into_iter().find(|(_, p)| p.ty == port.ty).map_or_else(|| shortened(port.ty_name, 1), |(n, _)| n)
}

/// `ty_name` without spaces, each path cut to its last `keep` segments.
fn shortened(ty_name: &str, keep: usize) -> String {
    let mut out = String::new();
    let mut path = String::new();
    let last = |p: &str| {
        let segments: Vec<&str> = p.split("::").collect();
        segments[segments.len().saturating_sub(keep)..].join("::")
    };
    for c in ty_name.chars() {
        if c.is_alphanumeric() || c == '_' || c == ':' {
            path.push(c);
        } else {
            out.push_str(&last(&path));
            path.clear();
            if c != ' ' {
                out.push(c);
            }
        }
    }
    out + &last(&path)
}

/// Every stored type the library's components carry, each once, by name ([`type_name`]), as
/// the port of an input node of that type.
pub fn stored_types(lib: &Library) -> Vec<(String, Port)> {
    let mut seen: Vec<TypeId> = vec![];
    let mut out: Vec<(String, Port)> = vec![];
    for (_, make) in &lib.components {
        let c = make();
        for p in c.inputs.iter().chain(&c.outputs) {
            if p.stored.is_some() && !seen.contains(&p.ty) {
                seen.push(p.ty);
                let port = Port { name: INPUT_PORT, need: Need::Always, asynchronous: false, within: vec![], ..p.clone() };
                out.push((String::new(), port));
            }
        }
    }
    // Each name as short as tells it from the others.
    let mut keep = vec![1; out.len()];
    loop {
        for (k, (name, p)) in out.iter_mut().enumerate() {
            *name = shortened(p.ty_name, keep[k]);
        }
        let clashing: Vec<usize> = (0..out.len()).filter(|&k| out.iter().filter(|(n, _)| *n == out[k].0).count() > 1).collect();
        if clashing.is_empty() || clashing.iter().all(|&k| keep[k] > out[k].1.ty_name.len()) {
            break;
        }
        for k in clashing {
            keep[k] += 1;
        }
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

/// The words of the empty value of `port`'s type for a frame of `screen`: its stored form read
/// from no words (a grid: zeros of the frame's size), as late edges and arrivals give it.
pub fn empty(port: &Port, screen: Screen) -> Vec<u32> {
    let stored = port.stored.expect("an input's type is stored");
    let none = vec![0; stored.grid.map_or(0, |g| g(screen) * stored.words)];
    (stored.upload)(&(stored.download)(&none, screen, None))
}

/// `words` (a value of `port`'s type, or its empty value when `None`) with each of `fields`
/// set in its first element ([`crate::Field`]); a grid is given only whole.
pub fn with_fields(port: &Port, words: Option<Vec<u32>>, fields: &[(String, f64)]) -> Result<Option<Vec<u32>>, String> {
    if fields.is_empty() {
        return Ok(words);
    }
    let stored = port.stored.expect("an input's type is stored");
    if stored.grid.is_some() {
        return Err(format!("`{}` is a grid: its value is given only whole", shortened(port.ty_name, 1)));
    }
    let mut words = words.unwrap_or_else(|| empty(port, Screen { w: 1, h: 1 }));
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

/// An input node as the compiler sees it.
#[derive(Clone)]
pub(crate) struct Input {
    pub(crate) node: String,
    ty: String,
    port: Port,
    /// Its value as the text gives it (`None`: the type's empty value).
    given: Option<Vec<u32>>,
}

/// Made only by the system, from an [`Input`].
fn made_by_the_system(_: &crate::Knobs) -> Box<dyn DynNode> {
    unreachable!("an input node is made by the system")
}

fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid { at: at.to_string(), reason: reason.to_string() }
}

/// `graph` with each input node someone reads standing as a node (first), and those nodes;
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
        let made = stored_type(lib, &spec.ty).and_then(|port| Ok((with_fields(&port, None, &spec.fields)?, port)));
        match made {
            Ok((given, port)) => {
                g.nodes.push(NodeSpec { id: spec.name.clone(), component: format!("input : {}", spec.ty), knobs: vec![], kernel: None, api: None, on: vec![] });
                inputs.push(Input { node: spec.name.clone(), ty: spec.ty.clone(), port, given });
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
            doc: "Hands on the value its caller set.",
            inputs: vec![],
            outputs: vec![self.port.clone()],
            knobs: vec![],
            functions: vec![FnDecl {
                name: "give",
                domain: Domain::Once,
                reads: vec![],
                writes: vec![Write::Output { port: 0, how: Out::One }],
                pure: false,
                apis: lib.apis.iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
            }],
            new: made_by_the_system,
            code: vec![],
            role: Role::Technique,
            known: crate::known::none,
        }
    }

    pub(crate) fn giver(&self) -> Box<dyn DynNode> {
        Box::new(Giver { ty: self.ty.clone(), port: self.port.clone(), value: self.given.clone() })
    }
}

/// An input node's object: the value set last, in its stored form.
pub(crate) struct Giver {
    /// Its type's name.
    pub(crate) ty: String,
    pub(crate) port: Port,
    /// `None`: the type's empty value.
    pub(crate) value: Option<Vec<u32>>,
}

impl Giver {
    /// Takes `words` as its value from the next frame, or says why they are not one.
    pub(crate) fn set(&mut self, words: Vec<u32>) -> Result<(), String> {
        let stored = self.port.stored.expect("an input's type is stored");
        if !words.len().is_multiple_of(stored.words) {
            return Err(format!("{} words are not whole elements of {} words", words.len(), stored.words));
        }
        self.value = Some(words);
        Ok(())
    }
}

impl DynNode for Giver {
    fn call(&mut self, _: usize, io: &mut Io) {
        let stored = self.port.stored.expect("an input's type is stored");
        let size = stored.grid.map(|g| g(io.screen) * stored.words);
        // A grid set for another size of frame does not fit this one: empty.
        let words = match &self.value {
            Some(w) if size.is_none_or(|s| w.len() == s) => w.clone(),
            _ => vec![0; size.unwrap_or(0)],
        };
        io.outputs[0] = Some((stored.download)(&words, io.screen, None));
    }
}
