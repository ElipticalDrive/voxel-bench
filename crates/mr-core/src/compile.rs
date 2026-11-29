//! The compiler without fusion, on the CPU: checks a graph against what its parts declare,
//! orders every node's functions from the facts they state, and runs them in the dynamic form
//! with every output stored.
//!
//! The order is the general rule: a function runs after the writers of what it reads (the
//! producers of its inputs; within a node, the functions writing the state it reads). A cycle
//! of such dependencies, which no timing breaks yet, makes the graph invalid.
use std::collections::HashMap;

use crate::{
    Component, DynNode, Io, Knobs, Library, Screen, Value,
    graph::{End, Graph},
    image::Image,
    model::{Domain, Read, Write},
};

/// Why a graph cannot run, attached to the node or edge at fault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invalid {
    pub at: String,
    pub reason: String,
}

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}: {}", self.at, self.reason)
    }
}

struct Node {
    id: String,
    decl: Component,
    dynamic: Box<dyn DynNode>,
    /// Per input, the slot of the output bound to it.
    bound: Vec<usize>,
    /// Per output, its slot.
    slots: Vec<usize>,
}

/// Shows a value as an image.
type Show = fn(&Value) -> Image;

/// A graph ready to run: nodes made, functions ordered, a slot for every output.
pub struct Program {
    nodes: Vec<Node>,
    /// (node, function) in the order they run each frame.
    schedule: Vec<(usize, usize)>,
    slots: Vec<Option<Value>>,
    /// The system's outputs: name, slot, how to show it.
    outputs: Vec<(String, usize, Show)>,
}

fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid {
        at: at.to_string(),
        reason: reason.to_string(),
    }
}

impl Program {
    /// Checks `graph` and prepares it to run. Every problem found is returned, each on the node
    /// or edge at fault.
    pub fn compile(graph: &Graph, lib: &Library) -> Result<Program, Vec<Invalid>> {
        let mut errors = vec![];
        let mut nodes: Vec<Node> = vec![];
        let mut slot_count = 0;
        for spec in &graph.nodes {
            if nodes.iter().any(|n| n.id == spec.id) {
                errors.push(invalid(&spec.id, "a second node with this id"));
                continue;
            }
            let Some(decl) = lib.component(&spec.component) else {
                errors.push(invalid(
                    &spec.id,
                    format!("no component `{}` in the library", spec.component),
                ));
                continue;
            };
            if let Err(e) = check_declaration(&decl) {
                errors.push(invalid(
                    &spec.id,
                    format!(
                        "component `{}` declares itself wrongly: {e}",
                        spec.component
                    ),
                ));
                continue;
            }
            let mut knobs = Knobs {
                values: decl.knobs.iter().map(|k| (k.name, k.default)).collect(),
            };
            for (name, value) in &spec.knobs {
                match knobs.values.iter_mut().find(|(n, _)| n == name) {
                    Some(k) => k.1 = *value,
                    None => errors.push(invalid(
                        &spec.id,
                        format!("`{}` has no knob `{name}`", spec.component),
                    )),
                }
            }
            let dynamic = (decl.new)(&knobs);
            let slots = (slot_count..slot_count + decl.outputs.len()).collect();
            slot_count += decl.outputs.len();
            let bound = vec![usize::MAX; decl.inputs.len()];
            nodes.push(Node {
                id: spec.id.clone(),
                decl,
                dynamic,
                bound,
                slots,
            });
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        for edge in &graph.edges {
            let at = format!("{} -> {}", edge.from, edge.to);
            let (from, to) = match (
                find(&nodes, &edge.from, true),
                find(&nodes, &edge.to, false),
            ) {
                (Ok(f), Ok(t)) => (f, t),
                (f, t) => {
                    errors.extend([f.err(), t.err()].into_iter().flatten());
                    continue;
                }
            };
            let (out, inp) = (
                &nodes[from.0].decl.outputs[from.1],
                &nodes[to.0].decl.inputs[to.1],
            );
            if out.ty != inp.ty {
                errors.push(invalid(
                    &at,
                    format!(
                        "mismatched types: {} carries {}, {} takes {}",
                        edge.from, out.ty_name, edge.to, inp.ty_name
                    ),
                ));
            } else if nodes[to.0].bound[to.1] != usize::MAX {
                errors.push(invalid(&at, format!("{} is already bound", edge.to)));
            } else {
                nodes[to.0].bound[to.1] = nodes[from.0].slots[from.1];
            }
        }
        for n in &nodes {
            for (i, &b) in n.bound.iter().enumerate() {
                if b == usize::MAX {
                    errors.push(invalid(
                        &n.id,
                        format!("input `{}` is not bound", n.decl.inputs[i].name),
                    ));
                }
            }
        }

        let mut outputs = vec![];
        for (name, e) in &graph.outputs {
            match find(&nodes, e, true) {
                Ok((n, p)) => {
                    let port = &nodes[n].decl.outputs[p];
                    match lib.observers.iter().find(|o| o.ty == port.ty) {
                        Some(o) => outputs.push((name.clone(), nodes[n].slots[p], o.image)),
                        None => errors.push(invalid(e, format!("mismatched types: output `{name}` is an image, and nothing shows {} as one", port.ty_name))),
                    }
                }
                Err(err) => errors.push(err),
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        let schedule = order(&nodes)?;
        Ok(Program {
            nodes,
            schedule,
            slots: (0..slot_count).map(|_| None).collect(),
            outputs,
        })
    }

    /// Makes one frame and returns the system's outputs.
    pub fn frame(&mut self, screen: Screen) -> Vec<(String, Image)> {
        // Last frame's values are gone before this frame starts: nothing reads them, and a node
        // updating its state in place then owns it alone.
        self.slots.iter_mut().for_each(|s| *s = None);
        for &(n, f) in &self.schedule {
            let node = &mut self.nodes[n];
            let mut io = Io {
                inputs: node.bound.iter().map(|&s| self.slots[s].as_ref()).collect(),
                outputs: (0..node.slots.len()).map(|_| None).collect(),
                screen,
            };
            node.dynamic.call(f, &mut io);
            for (p, v) in io.outputs.into_iter().enumerate() {
                if let Some(v) = v {
                    assert!(
                        node.decl.functions[f].writes_output(p),
                        "{} wrote output {p}, which `{}` does not declare",
                        node.id,
                        node.decl.functions[f].name
                    );
                    self.slots[node.slots[p]] = Some(v);
                }
            }
        }
        self.outputs
            .iter()
            .map(|(name, slot, show)| {
                (
                    name.clone(),
                    show(
                        self.slots[*slot]
                            .as_ref()
                            .expect("an output was not produced"),
                    ),
                )
            })
            .collect()
    }
}

/// The node and port index of `e`, among outputs or inputs.
fn find(nodes: &[Node], e: &End, outputs: bool) -> Result<(usize, usize), Invalid> {
    let n = nodes
        .iter()
        .position(|n| n.id == e.node)
        .ok_or(invalid(e, format!("no node `{}`", e.node)))?;
    let ports = if outputs {
        &nodes[n].decl.outputs
    } else {
        &nodes[n].decl.inputs
    };
    let p = ports.iter().position(|p| p.name == e.port).ok_or_else(|| {
        let names: Vec<_> = ports.iter().map(|p| p.name).collect();
        invalid(
            e,
            format!(
                "no {} `{}` (it has: {})",
                if outputs { "output" } else { "input" },
                e.port,
                names.join(", ")
            ),
        )
    })?;
    Ok((n, p))
}

/// What a component must say of itself for the system to drive it.
fn check_declaration(c: &Component) -> Result<(), String> {
    for (p, port) in c.outputs.iter().enumerate() {
        let writers = c.functions.iter().filter(|f| f.writes_output(p)).count();
        if writers != 1 {
            return Err(format!(
                "output `{}` is written by {writers} functions, not one",
                port.name
            ));
        }
    }
    for f in &c.functions {
        for r in &f.reads {
            if let Read::Input { input, .. } = r
                && *input >= c.inputs.len()
            {
                return Err(format!(
                    "`{}` reads input {input}, which does not exist",
                    f.name
                ));
            }
        }
        for w in &f.writes {
            if let Write::Output { port, .. } = w
                && *port >= c.outputs.len()
            {
                return Err(format!(
                    "`{}` writes output {port}, which does not exist",
                    f.name
                ));
            }
        }
        if let Domain::Items { input } = f.domain
            && !f.reads_input(input)
        {
            return Err(format!(
                "`{}` runs over the items of input {input} without reading it",
                f.name
            ));
        }
    }
    Ok(())
}

/// Orders every (node, function) after the writers of what it reads; graph order breaks ties.
fn order(nodes: &[Node]) -> Result<Vec<(usize, usize)>, Vec<Invalid>> {
    let mut ids = vec![];
    let mut index = HashMap::new();
    for (n, node) in nodes.iter().enumerate() {
        for f in 0..node.decl.functions.len() {
            index.insert((n, f), ids.len());
            ids.push((n, f));
        }
    }
    let writer_of_slot: HashMap<usize, (usize, usize)> = nodes
        .iter()
        .enumerate()
        .flat_map(|(n, node)| {
            node.slots.iter().enumerate().map(move |(p, &s)| {
                (
                    s,
                    (
                        n,
                        node.decl
                            .functions
                            .iter()
                            .position(|f| f.writes_output(p))
                            .unwrap(),
                    ),
                )
            })
        })
        .collect();
    let mut after: Vec<Vec<usize>> = vec![vec![]; ids.len()];
    for (n, node) in nodes.iter().enumerate() {
        for (f, decl) in node.decl.functions.iter().enumerate() {
            let me = index[&(n, f)];
            for (i, &slot) in node.bound.iter().enumerate() {
                if decl.reads_input(i) {
                    after[me].push(index[&writer_of_slot[&slot]]);
                }
            }
            if decl.reads_state() || decl.writes_state() {
                for (g, other) in node.decl.functions.iter().enumerate() {
                    // State writers run in declared order, and before the readers.
                    if g != f && other.writes_state() && (!decl.writes_state() || g < f) {
                        after[me].push(index[&(n, g)]);
                    }
                }
            }
        }
    }
    let mut waiting: Vec<usize> = after.iter().map(Vec::len).collect();
    let mut before: Vec<Vec<usize>> = vec![vec![]; ids.len()];
    for (me, deps) in after.iter().enumerate() {
        for &d in deps {
            before[d].push(me);
        }
    }
    let mut out = vec![];
    let mut ready: Vec<usize> = (0..ids.len()).filter(|&i| waiting[i] == 0).collect();
    while let Some(&i) = ready.iter().min() {
        ready.retain(|&r| r != i);
        out.push(ids[i]);
        for &b in &before[i] {
            waiting[b] -= 1;
            if waiting[b] == 0 {
                ready.push(b);
            }
        }
    }
    if out.len() < ids.len() {
        let stuck: Vec<String> = (0..ids.len())
            .filter(|&i| waiting[i] > 0)
            .map(|i| {
                format!(
                    "{}.{}",
                    nodes[ids[i].0].id, nodes[ids[i].0].decl.functions[ids[i].1].name
                )
            })
            .collect();
        return Err(vec![invalid(
            stuck.join(", "),
            "a cycle with no timing to break it",
        )]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    //! Validity from declarations alone, with stand-in components: a number source, a doubler,
    //! and a sink of another type.
    use super::*;
    use crate::{FnDecl, Out, Port, model::Access};

    struct Num(u32);
    impl DynNode for Num {
        fn call(&mut self, _: usize, io: &mut Io) {
            let v = io.inputs.first().map_or(1, |_| *io.input::<u32>(0) * 2);
            io.put(0, v + self.0);
        }
    }

    fn component(input: bool, out: Port) -> Component {
        Component {
            doc: "",
            inputs: if input {
                vec![Port::of::<u32>("in")]
            } else {
                vec![]
            },
            outputs: vec![out],
            knobs: vec![],
            functions: vec![FnDecl {
                name: "f",
                domain: crate::Domain::Once,
                reads: if input {
                    vec![Read::Input {
                        input: 0,
                        how: Access::AtOwn,
                    }]
                } else {
                    vec![]
                },
                writes: vec![Write::Output {
                    port: 0,
                    how: Out::One,
                }],
                pure: true,
                apis: vec!["scalar"],
            }],
            new: |_| Box::new(Num(0)),
        }
    }

    fn lib() -> Library {
        Library {
            components: vec![
                ("source", || component(false, Port::of::<u32>("out"))),
                ("double", || component(true, Port::of::<u32>("out"))),
                ("other", || component(false, Port::of::<f32>("out"))),
            ],
            observers: vec![],
        }
    }

    fn compile(text: &str) -> Result<Program, Vec<Invalid>> {
        Program::compile(&Graph::parse(text).unwrap(), &lib())
    }

    fn reasons(text: &str) -> Vec<String> {
        compile(text)
            .err()
            .expect("expected invalid")
            .into_iter()
            .map(|e| e.to_string())
            .collect()
    }

    #[test]
    fn a_chain_runs_in_dependency_order_whatever_the_file_order() {
        let p = compile("node b = double\nnode a = source\nedge a.out -> b.in\n").unwrap();
        assert_eq!(p.schedule, vec![(1, 0), (0, 0)]);
    }

    #[test]
    fn invalid_graphs_say_why_where() {
        let r = reasons("node a = other\nnode b = double\nedge a.out -> b.in\n");
        assert!(r[0].starts_with("a.out -> b.in: mismatched types"), "{r:?}");
        assert_eq!(reasons("node b = double\n"), ["b: input `in` is not bound"]);
        assert_eq!(
            reasons("node a = source k=1\n"),
            ["a: `source` has no knob `k`"]
        );
        assert_eq!(
            reasons("node a = nothing\n"),
            ["a: no component `nothing` in the library"]
        );
        let r =
            reasons("node a = double\nnode b = double\nedge a.out -> b.in\nedge b.out -> a.in\n");
        assert_eq!(r, ["a.f, b.f: a cycle with no timing to break it"]);
        let r = reasons("node a = source\noutput image = a.out\n");
        assert!(
            r[0].starts_with("a.out: mismatched types: output `image` is an image"),
            "{r:?}"
        );
    }
}
