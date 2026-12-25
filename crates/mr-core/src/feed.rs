//! Feeding a structure from outside. A generator ([`crate::Meaning::Generator`]) makes values for
//! the input nodes of a structure; it is no node of the structure it feeds. A [`Generated`] is a
//! structure whose sources are input nodes, with the generators feeding them, generators reading
//! only generators: what is shown and counted is the structure; what is compiled and run is the two
//! joined ([`Generated::joined`]), so a generator may run where the structure does, on any device.

use crate::structure::{EdgeSpec, End, BuiltStructure, GroupSpec, INPUT_PORT, InputSpec, NodeSpec};
use crate::Library;

/// A structure and the generators feeding its input nodes.
#[derive(Clone, Debug, PartialEq)]
pub struct Generated {
    /// The structure: what feeds it from outside comes in by input nodes.
    pub structure: BuiltStructure,
    /// The generators, each node at its place among the joined structure's nodes.
    pub generators: Vec<(usize, NodeSpec)>,
    /// The edges between generators, each at its place among the joined structure's edges.
    pub between: Vec<(usize, EdgeSpec)>,
    /// Per input node the structure holds for a generator, the generator's output feeding it.
    pub feeds: Vec<(String, End)>,
}

impl Generated {
    /// `structure`, nothing feeding it from outside yet.
    pub fn new(structure: BuiltStructure) -> Generated {
        Generated { structure, generators: vec![], between: vec![], feeds: vec![] }
    }

    /// Whether node `id` is a generator feeding the structure.
    fn is_generator(&self, id: &str) -> bool {
        self.generators.iter().any(|(_, n)| n.id == id)
    }

    /// Adds node `n`: into the feed where it is a `generator`, else into the structure; either way
    /// last among the joined structure's nodes.
    pub fn node(&mut self, n: NodeSpec, generator: bool) {
        if generator {
            self.generators.push((self.structure.nodes.len() + self.generators.len(), n));
        } else {
            self.structure.nodes.push(n);
        }
    }

    /// Adds edge `e`, last among the joined structure's edges: between generators in the feed; from
    /// a generator to a node of the structure from the input node the generator's output feeds
    /// ([`Generated::input`]). A generator reads only generators: an edge from the structure to one
    /// is a fault of the caller.
    pub fn edge(&mut self, lib: &Library, mut e: EdgeSpec) {
        match (self.is_generator(&e.from.node), self.is_generator(&e.to.node)) {
            (true, true) => self.between.push((self.structure.edges.len() + self.between.len(), e)),
            (true, false) => {
                e.from = self.input(lib, &e.from);
                self.structure.edges.push(e);
            }
            (false, true) => panic!("generator `{}` reads `{}`: a generator reads only generators", e.to.node, e.from.node),
            (false, false) => self.structure.edges.push(e),
        }
    }

    /// Adds group `g`, a member that is a generator's output by the input node it feeds.
    pub fn group(&mut self, lib: &Library, mut g: GroupSpec) {
        for (_, from) in &mut g.members {
            if self.is_generator(&from.node) {
                *from = self.input(lib, from);
            }
        }
        self.structure.groups.push(g);
    }

    /// Adds structure output `name` showing `end`, a generator's output by the input node it feeds.
    pub fn output(&mut self, lib: &Library, name: String, end: End) {
        let end = if self.is_generator(&end.node) { self.input(lib, &end) } else { end };
        self.structure.outputs.push((name, end));
    }

    /// The end of the input node `NODE_PORT` generator output `from` feeds, of the output's type;
    /// added where not yet.
    fn input(&mut self, lib: &Library, from: &End) -> End {
        let name = format!("{}_{}", from.node, from.port);
        if !self.feeds.iter().any(|(n, _)| *n == name) {
            let component = &self.generators.iter().find(|(_, n)| n.id == from.node).expect("a generator").1.component;
            let made = lib.made();
            let ty = made.part(component).and_then(|p| p.component.outputs.iter().find(|o| o.name == from.port)).map_or(String::new(), |o| o.category_name());
            self.structure.inputs.push(InputSpec { name: name.clone(), ty, fields: vec![], knobs: vec![], places: Default::default() });
            self.feeds.push((name.clone(), from.clone()));
        }
        End { node: name, port: INPUT_PORT.into() }
    }

    /// Copies `way`'s nodes and edges (as joined) into this, their ids prefixed with `prefix`,
    /// each generator staying one; gives the id of its node `id`.
    pub(crate) fn splice(&mut self, lib: &Library, way: &Generated, prefix: &str, id: &str) -> String {
        let renamed = |s: &str| format!("{prefix}{s}");
        let joined = way.joined();
        for n in &joined.nodes {
            let generator = way.is_generator(&n.id);
            self.node(NodeSpec { id: renamed(&n.id), ..n.clone() }, generator);
        }
        for g in &joined.groups {
            let mut g = g.clone();
            g.name = renamed(&g.name);
            g.members.iter_mut().for_each(|(_, from)| from.node = renamed(&from.node));
            self.group(lib, g);
        }
        for e in &joined.edges {
            let mut e = e.clone();
            e.from.node = renamed(&e.from.node);
            e.to.node = renamed(&e.to.node);
            self.edge(lib, e);
        }
        renamed(id)
    }

    /// The structure and its generators as one, as compiled and run: each input node fed so gone,
    /// what read it reading the generator's output.
    pub fn joined(&self) -> BuiltStructure {
        let mut g = self.structure.clone();
        let fed = |end: &End| self.feeds.iter().find(|(n, _)| *n == end.node).map(|(_, from)| from.clone());
        for i in &g.inputs {
            if let Some(from) = fed(&End { node: i.name.clone(), port: INPUT_PORT.into() }).filter(|_| !i.fields.is_empty()) {
                g.stated.push((from, i.fields.clone()));
            }
        }
        g.inputs.retain(|i| fed(&End { node: i.name.clone(), port: INPUT_PORT.into() }).is_none());
        for e in &mut g.edges {
            if let Some(from) = fed(&e.from) {
                e.from = from;
            }
        }
        for (_, end) in g.outputs.iter_mut().chain(g.groups.iter_mut().flat_map(|g| &mut g.members)) {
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
