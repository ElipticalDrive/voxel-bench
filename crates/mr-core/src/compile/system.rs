//! Nodes the system makes: the empty value of a type, a stored value that crossed or arrived.

use std::collections::HashMap;

use crate::{DynNode, Io, Knobs, Library, model::{Domain, Need, Out, Write}};
use super::Node;

/// Makes the node of the empty value of the type of `port` (which states one) for `slot`, run
/// where node `beside` runs, and records it in `empty`; once per slot.
#[allow(clippy::too_many_arguments)]
pub(super) fn empty_for(
    nodes: &mut Vec<Node>,
    exec: &mut Vec<Vec<usize>>,
    dynamic: &mut Vec<Box<dyn DynNode>>,
    slot_count: &mut usize,
    empty: &mut HashMap<usize, usize>,
    slot: usize,
    port: &crate::Port,
    beside: usize,
    lib: &Library,
) {
    let Some(value) = port.empty else { return };
    if empty.contains_key(&slot) {
        return;
    }
    empty.insert(slot, nodes.len());
    nodes.push(Node {
        id: format!("the empty {}", port.ty_name),
        decl: empty_node(port, value, lib),
        knobs: Knobs::default(),
        bound: vec![],
        slots: vec![*slot_count],
    });
    *slot_count += 1;
    exec.push(exec[beside].clone());
    dynamic.push(Box::new(NotCalled));
}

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

/// Makes the node giving a stored value that crossed or arrived ([`Carried`]) as node `id`, of
/// the type of `port`, run where node `beside` runs (the gate or arriving node, any native
/// API); returns it. Its one function, once a run, writes the value whole.
#[allow(clippy::too_many_arguments)]
pub(super) fn carried_node(
    nodes: &mut Vec<Node>,
    exec: &mut Vec<Vec<usize>>,
    dynamic: &mut Vec<Box<dyn DynNode>>,
    slot_count: &mut usize,
    id: String,
    port: crate::Port,
    beside: usize,
    lib: &Library,
) -> usize {
    let decl = crate::Component {
        doc: "Gives a stored value open functions read, as it crossed or arrived.",
        inputs: vec![],
        outputs: vec![crate::Port { need: Need::Always, asynchronous: false, within: vec![], ..port.clone() }],
        knobs: vec![],
        functions: vec![crate::FnDecl {
            name: "give",
            domain: Domain::Once,
            reads: vec![],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: false,
            apis: lib.apis.iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
        }],
        new: made_by_the_system,
        code: vec![],
        meta: &[],
        known: crate::known::none,
        cases: Default::default(),
    };
    dynamic.push(Box::new(Carried { port, words: vec![] }));
    exec.push(exec[beside].clone());
    nodes.push(Node { id, decl, knobs: Knobs::default(), bound: vec![], slots: vec![*slot_count] });
    *slot_count += 1;
    nodes.len() - 1
}

/// The system's node of the empty value of the type of `port` (stated as `empty`): one open
/// function writing an output named `value`, its code the type's, for every native API and
/// every API the type states code for.
fn empty_node(port: &crate::Port, empty: crate::Empty, lib: &Library) -> crate::Component {
    let mut apis: Vec<&'static str> = lib.apis.iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect();
    for &(a, _) in empty.code {
        if !apis.contains(&a) {
            apis.push(a);
        }
    }
    crate::Component {
        doc: "The empty value of a type of open functions.",
        inputs: vec![],
        outputs: vec![crate::Port {
            name: "value",
            need: Need::Always,
            asynchronous: false,
            within: vec![],
            // The optional functions its code defines; the others are its type's default.
            offers: port
                .type_fns
                .iter()
                .map(|f| f.name)
                .filter(|name| empty.code.iter().any(|(_, c)| c.contains(&format!("$self.value.{name}("))))
                .collect(),
            ..port.clone()
        }],
        knobs: vec![],
        functions: vec![crate::FnDecl {
            name: "empty",
            domain: Domain::Open,
            reads: vec![],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis,
        }],
        new: made_by_the_system,
        code: empty.code.to_vec(),
        meta: &[],
        known: crate::known::none,
        cases: Default::default(),
    }
}
