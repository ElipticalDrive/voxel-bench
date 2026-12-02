//! Nodes the system makes: the empty value of a type, a stored value that crossed or arrived.

use crate::{Component, DynNode, FnDecl, Io, Knobs, Library, Port, model::{Domain, Need, Out, Write}};
use super::nodes::Making;

/// A node made only by the system and never called natively: what native code needs of it,
/// the system gives without it.
struct NotCalled;

impl DynNode for NotCalled {
    fn call(&mut self, _: usize, _: &mut Io) {
        unreachable!("the system gives this node's value itself")
    }
}

/// Their [`crate::Component::new`]: the system makes its nodes' objects itself.
fn made_by_the_system(_: &Knobs) -> Box<dyn DynNode> {
    Box::new(NotCalled)
}

/// A stored value open functions read, given where they are made again over words that
/// crossed or arrived: the words given last, in its type's stored form (whole elements of it;
/// none: the value of no words).
struct Carried {
    port: crate::Port,
    words: Vec<u32>,
}

impl DynNode for Carried {
    fn call(&mut self, _: usize, io: &mut Io) {
        let stored = self.port.stored.expect("a carried value is stored");
        let whole = self.words.len() - self.words.len() % stored.words.max(1);
        io.outputs[0] = Some((stored.download)(&self.words[..whole], None));
    }

    fn takes_words(&self) -> bool {
        true
    }

    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.words.clone()]
    }

    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.words = words.into_iter().next().unwrap_or_default();
    }
}

/// The system's node with one output `out` and one function writing it, `function`.
fn system_component(doc: &'static str, out: Port, function: FnDecl, code: Vec<(&'static str, &'static str)>) -> Component {
    Component {
        doc,
        inputs: vec![],
        outputs: vec![Port { need: Need::Always, asynchronous: false, within: vec![], ..out }],
        knobs: vec![],
        functions: vec![function],
        new: made_by_the_system,
        code,
        meta: &[],
        known: crate::known::none,
        cases: Default::default(),
    }
}

/// The APIs calling native code.
fn native_apis(lib: &Library) -> Vec<&'static str> {
    lib.apis.iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect()
}

/// Makes the node giving a stored value that crossed or arrived ([`Carried`]) as node `id`, of
/// the type of `port`, run where node `beside` runs (the gate or arriving node, any native
/// API); returns it. Its one function, once a run, writes the value whole.
pub(super) fn carried_node(m: &mut Making, id: String, port: Port, beside: usize) -> usize {
    let give = FnDecl {
        name: "give",
        domain: Domain::Once,
        reads: vec![],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: false,
        apis: native_apis(m.lib),
    };
    let decl = system_component("Gives a stored value open functions read, as it crossed or arrived.", port.clone(), give, vec![]);
    m.add(id, decl, Knobs::default(), Box::new(Carried { port, words: vec![] }), m.exec[beside].clone())
}

/// Makes the node of the empty value of the type of `port` (which states one) for `slot`, run
/// where node `beside` runs, and records it ([`Making::empty`]); once per slot.
pub(super) fn empty_for(m: &mut Making, slot: usize, port: &Port, beside: usize) {
    let Some(value) = port.empty else { return };
    if m.empty.contains_key(&slot) {
        return;
    }
    let decl = empty_node(port, value, m.lib);
    let z = m.add(format!("the empty {}", port.ty_name), decl, Knobs::default(), Box::new(NotCalled), m.exec[beside].clone());
    m.empty.insert(slot, z);
}

/// The system's node of the empty value of the type of `port` (stated as `empty`): one open
/// function writing an output named `value`, its code the type's, for every native API and
/// every API the type states code for.
fn empty_node(port: &Port, empty: crate::Empty, lib: &Library) -> Component {
    let mut apis = native_apis(lib);
    for &(a, _) in empty.code {
        if !apis.contains(&a) {
            apis.push(a);
        }
    }
    // The optional functions its code defines; the others are its type's default.
    let offers = port
        .type_fns
        .iter()
        .map(|f| f.name)
        .filter(|name| empty.code.iter().any(|(_, c)| c.contains(&format!("$self.value.{name}("))))
        .collect();
    let function = FnDecl {
        name: "empty",
        domain: Domain::Open,
        reads: vec![],
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        pure: true,
        apis,
    };
    let out = Port { name: "value", offers, ..port.clone() };
    system_component("The empty value of a type of open functions.", out, function, empty.code.to_vec())
}
