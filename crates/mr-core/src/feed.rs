//! Feeding a graph from outside. A generator ([`Meaning::Generator`]) makes values for the input
//! nodes of a graph; it is no node of the graph it feeds. A [`Fed`] is a graph whose sources are
//! input nodes, with the generators feeding them, generators reading only generators: what is
//! shown and counted is the graph; what is compiled and run is the two joined
//! ([`Fed::joined`]), so a generator may run where the graph does, on any device.

use std::collections::HashSet;

use crate::graph::{EdgeSpec, End, Graph, INPUT_PORT, InputSpec, NodeSpec};
use crate::{Library, Meaning};

/// A graph and the generators feeding its input nodes.
#[derive(Clone, Debug, PartialEq)]
pub struct Fed {
    /// The graph: what feeds it from outside comes in by input nodes.
    pub graph: Graph,
    /// The generators, each node at its place among the joined graph's nodes.
    pub generators: Vec<(usize, NodeSpec)>,
    /// The edges between generators, each at its place among the joined graph's edges.
    pub between: Vec<(usize, EdgeSpec)>,
    /// Per input node the graph holds for a generator, the generator's output feeding it.
    pub feeds: Vec<(String, End)>,
}

impl Fed {
    /// `graph` with each node of a generator reading only generators taken out into the feed:
    /// each of its outputs the rest reads becomes an input node `NODE_PORT` of the output's type.
    /// A generator reading anything else stays a node (no graph should hold one).
    pub fn of(lib: &Library, graph: Graph) -> Fed {
        let made = lib.made();
        let generator = |n: &NodeSpec| made.part(&n.component).is_some_and(|p| p.meaning == Some(Meaning::Generator));
        let mut lifted: HashSet<String> = graph.nodes.iter().filter(|n| generator(n)).map(|n| n.id.clone()).collect();
        loop {
            let reads_other = |id: &String| graph.edges.iter().any(|e| e.to.node == *id && !lifted.contains(&e.from.node));
            let keep: HashSet<String> = lifted.iter().filter(|id| !reads_other(id)).cloned().collect();
            if keep.len() == lifted.len() {
                break;
            }
            lifted = keep;
        }
        let mut fed = Fed { graph: Graph { nodes: vec![], edges: vec![], ..graph.clone() }, generators: vec![], between: vec![], feeds: vec![] };
        for (i, n) in graph.nodes.into_iter().enumerate() {
            if lifted.contains(&n.id) { fed.generators.push((i, n)) } else { fed.graph.nodes.push(n) }
        }
        let input = |fed: &mut Fed, from: &End| -> End {
            let name = format!("{}_{}", from.node, from.port);
            if !fed.feeds.iter().any(|(n, _)| *n == name) {
                let component = &fed.generators.iter().find(|(_, n)| n.id == from.node).expect("lifted").1.component;
                let ty = made.part(component).and_then(|p| p.component.outputs.iter().find(|o| o.name == from.port)).map_or("", |o| o.ty_name);
                fed.graph.inputs.push(InputSpec { name: name.clone(), ty: ty.into(), fields: vec![] });
                fed.feeds.push((name.clone(), from.clone()));
            }
            End { node: name, port: INPUT_PORT.into() }
        };
        for (i, mut e) in graph.edges.into_iter().enumerate() {
            match (lifted.contains(&e.from.node), lifted.contains(&e.to.node)) {
                (true, true) => fed.between.push((i, e)),
                (true, false) => {
                    e.from = input(&mut fed, &e.from);
                    fed.graph.edges.push(e);
                }
                _ => fed.graph.edges.push(e),
            }
        }
        for k in 0..fed.graph.outputs.len() {
            if lifted.contains(&fed.graph.outputs[k].1.node) {
                let from = fed.graph.outputs[k].1.clone();
                fed.graph.outputs[k].1 = input(&mut fed, &from);
            }
        }
        fed
    }

    /// The graph and its generators as one, as compiled and run: each input node fed so gone,
    /// what read it reading the generator's output.
    pub fn joined(&self) -> Graph {
        let mut g = self.graph.clone();
        let fed = |end: &End| self.feeds.iter().find(|(n, _)| *n == end.node).map(|(_, from)| from.clone());
        g.inputs.retain(|i| fed(&End { node: i.name.clone(), port: INPUT_PORT.into() }).is_none());
        for e in &mut g.edges {
            if let Some(from) = fed(&e.from) {
                e.from = from;
            }
        }
        for (_, end) in &mut g.outputs {
            if let Some(from) = fed(end) {
                *end = from;
            }
        }
        for (i, n) in &self.generators {
            g.nodes.insert(*i, n.clone());
        }
        for (i, e) in &self.between {
            g.edges.insert(*i, e.clone());
        }
        g
    }
}
