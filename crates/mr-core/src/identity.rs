//! What data an edge refers to, and where a node is given different data for inputs expected to be
//! of the same ([`NodeType::same`](field@crate::NodeType::same)).
//!
//! The identity of a value is a line of descent: the most recent place, going backwards, where its
//! data was split into copies, what that was split from in turn, back to the input nodes it
//! entered at. It is followed over the structure's edges from the inputs an output's data comes
//! from, stated once per node type ([`NodeType::data_of`]); when a value arrives (late, iterated,
//! asynchronous, over a gate) plays no part. An output passes identity on where a function writing
//! it reads one of those inputs and does not itself write state; else its node begins a new one,
//! the same for all its outputs that do ([`passes_on`]). So two walks over one storage give the
//! same data, a walk keeping a table and still asking its storage among them, and two storages of
//! one world two copies of it. An output of several inputs has the lines of them all. An input
//! node of a type of members has no identity, each member read has its own.
//!
//! Two inputs are of the same data where each line of either is a line of the other, or that line
//! gone on: what is made from a storage agrees with it and with what the storage was made from; a
//! second storage does not, nor a value something else is joined into. Where a node's inputs do
//! not agree is told ([`Apart`]), never refused: the node works on what it is given.
//!
//! Each is found by walks back over the structure, never by listing its paths, whose number may
//! double with every node.
use std::collections::{HashMap, HashSet};

use crate::structure::{BuiltStructure, EdgeSpec, End};
use crate::{Component, Library, NodeType, Read, Write};

crate::wire::wired! {
    /// Two inputs of a node expected to be of the same data and given what nothing guarantees to
    /// be.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Apart {
        /// The node.
        pub node: String,
        /// One input.
        pub one: Given,
        /// The other.
        pub other: Given,
        /// Where their lines part: the most recent places both descend from, none where they share
        /// none.
        pub parted: Vec<String>,
    }
}

crate::wire::wired! {
    /// What an input of [`Apart`] is given.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Given {
        /// The input.
        pub input: String,
        /// The nodes and input nodes at which its data's lines began last.
        pub of: Vec<String>,
        /// The features the other input's value supports and this one's does not, of those that
        /// concern what this input carries.
        pub lacks: Vec<&'static str>,
    }
}

impl std::fmt::Display for Apart {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let named = |names: &[String]| crate::features::named(names.iter().map(String::as_str));
        let (one, other) = (&self.one, &self.other);
        write!(f, "node `{}` expects its inputs `{}` and `{}` to be of the same data, and nothing guarantees it: ", self.node, one.input, other.input)?;
        write!(f, "`{}` is of {}, `{}` of {}", one.input, named(&one.of), other.input, named(&other.of))?;
        match &self.parted[..] {
            [] => write!(f, ", and their lines share nothing")?,
            parted => write!(f, "; their lines part at {}", named(parted))?,
        }
        for side in [one, other].into_iter().filter(|s| !s.lacks.is_empty()) {
            write!(f, "; `{}` lacks {}", side.input, crate::features::named(side.lacks.iter().copied()))?;
        }
        Ok(())
    }
}

/// Whether output `port` of `c`, its data that of the inputs `of`, passes their identity on: a
/// function writing it reads one of them and does not itself write state.
pub fn passes_on(c: &Component, port: usize, of: &[&str]) -> bool {
    let is_of = |input: usize| c.inputs.get(input).is_some_and(|p| of.iter().any(|o| enters(p.name, o)));
    let asks = |r: &Read| matches!(r, Read::Input { input, .. } if is_of(*input));
    let writes = |w: &Write| matches!(w, Write::Output { port: p, .. } if *p == port);
    c.functions.iter().any(|f| f.writes.iter().any(writes) && !f.writes_state() && f.reads.iter().any(asks))
}

/// Whether the port named `end` is `input` or a member of it, of a list or of a type of members.
fn enters(end: &str, input: &str) -> bool {
    end.strip_prefix(input).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// Every pair of inputs of a node of `structure` expected to be of the same data that is not, in the
/// order of the nodes. What the structure is refused for is passed over, no refusal told.
pub fn apart(structure: &BuiltStructure, lib: &Library) -> Vec<Apart> {
    let staged = crate::compile::stages(structure, lib, &[]);
    apart_in((structure, lib), &staged.traced, &staged.lib)
}

/// [`apart`] of the structure and library `given`, through the compiler's stages `traced`, made of
/// parts of `lib` ([`crate::compile::stages`]). None in a far machine's part of a program: what
/// enters it was told of with the whole.
pub(crate) fn apart_in(given: (&BuiltStructure, &Library), traced: &BuiltStructure, lib: &Library) -> Vec<Apart> {
    if traced.given.is_some() {
        return vec![];
    }
    let made = lib.made();
    let mut nodes = HashMap::new();
    for n in &traced.nodes {
        if let Some(c) = lib.component(&n.component) {
            let ty = made.type_at(&c).map(|t| &made.types[t].1);
            nodes.insert(n.id.as_str(), At { component: c, ty, into: vec![] });
        }
    }
    for e in &traced.edges {
        if let Some(at) = nodes.get_mut(e.to.node.as_str()) {
            at.into.push(e);
        }
    }
    let mut lines = Lines { nodes: &nodes, places: vec![], at: HashMap::new(), from: vec![] };
    let mut out = vec![];
    for n in &traced.nodes {
        let Some((at, ty)) = nodes.get(n.id.as_str()).and_then(|at| Some((at, at.ty?))) else { continue };
        for group in &ty.same {
            let given: Vec<_> = group.iter().map(|i| (*i, lines.of_inputs(at, &[i]))).filter(|g| !g.1.is_empty()).collect();
            for (k, (a, of_a)) in given.iter().enumerate() {
                for (b, of_b) in &given[k + 1..] {
                    if lines.go_on(of_a, of_b) && lines.go_on(of_b, of_a) {
                        continue;
                    }
                    let side = |input: &str, of: &[usize]| Given { input: input.into(), of: lines.named(of), lacks: vec![] };
                    out.push(Apart {
                        node: n.id.clone(),
                        one: side(a, of_a),
                        other: side(b, of_b),
                        parted: lines.named(&lines.parted(of_a, of_b)),
                    });
                }
            }
        }
    }
    if !out.is_empty() {
        crate::features::told_lacking(given, &mut out);
    }
    out
}

/// A node, its type and the edges into it.
struct At<'g> {
    component: Component,
    ty: Option<&'g NodeType>,
    into: Vec<&'g EdgeSpec>,
}

/// The places at which identities begin, as found: nodes and input nodes, by index.
struct Lines<'g> {
    nodes: &'g HashMap<&'g str, At<'g>>,
    places: Vec<&'g str>,
    at: HashMap<&'g str, usize>,
    /// Per place, those its data's lines began at last before it: none where it entered.
    from: Vec<Vec<usize>>,
}

impl<'g> Lines<'g> {
    /// The places at which the lines of what enters the inputs `inputs` of `at` began last, every
    /// place before them found too.
    fn of_inputs(&mut self, at: &'g At<'g>, inputs: &[&str]) -> Vec<usize> {
        let heads = self.heads(entering(at, inputs));
        // Each place found is asked once what it is of, which may find more.
        while let Some(&place) = self.places.get(self.from.len()) {
            let before = self.nodes.get(place).map_or(vec![], |at| {
                let begun = at.component.outputs.iter().enumerate().filter_map(|(p, o)| {
                    let of = at.data_of(o.name)?;
                    (!passes_on(&at.component, p, &of)).then_some(of)
                });
                begun.flat_map(|of| entering(at, &of)).collect()
            });
            let before = self.heads(before);
            self.from.push(before);
        }
        heads
    }

    /// The places at which the lines of what the outputs `ends` give began last: those outputs'
    /// nodes, or where a node passes identity on, those of what its data comes from.
    fn heads(&mut self, ends: Vec<&'g End>) -> Vec<usize> {
        let (mut todo, mut seen, mut heads) = (ends, HashSet::new(), vec![]);
        while let Some(end) = todo.pop() {
            if !seen.insert((&end.node, &end.port)) {
                continue;
            }
            let node = self.nodes.get(end.node.as_str());
            let passed = node.and_then(|at| {
                let port = at.component.outputs.iter().position(|o| o.name == end.port)?;
                let of = at.data_of(&end.port)?;
                passes_on(&at.component, port, &of).then(|| entering(at, &of))
            });
            match passed {
                Some(ends) => todo.extend(ends),
                None => {
                    let place = *self.at.entry(&end.node).or_insert_with(|| {
                        self.places.push(&end.node);
                        self.places.len() - 1
                    });
                    if !heads.contains(&place) {
                        heads.push(place);
                    }
                }
            }
        }
        heads.sort_unstable();
        heads
    }

    /// The places `heads` and every one before them.
    fn before(&self, heads: &[usize]) -> HashSet<usize> {
        let (mut seen, mut todo) = (HashSet::new(), heads.to_vec());
        while let Some(p) = todo.pop() {
            if seen.insert(p) {
                todo.extend(&self.from[p]);
            }
        }
        seen
    }

    /// Whether each line ending at `ends` is one of those ending at `others`, or goes on from one, or
    /// one of those from it.
    fn go_on(&self, ends: &[usize], others: &[usize]) -> bool {
        let before = self.before(others);
        // What is left goes on from the others only where no way back enters beside them.
        let (mut seen, mut todo): (HashSet<usize>, Vec<usize>) = (HashSet::new(), vec![]);
        todo.extend(ends.iter().filter(|e| !before.contains(e)));
        while let Some(p) = todo.pop() {
            if others.contains(&p) || !seen.insert(p) {
                continue;
            }
            if self.from[p].is_empty() {
                return false;
            }
            todo.extend(&self.from[p]);
        }
        true
    }

    /// The most recent places before both `a` and `b`: of the places before both, those no other of
    /// them descends from.
    fn parted(&self, a: &[usize], b: &[usize]) -> Vec<usize> {
        let (a, b) = (self.before(a), self.before(b));
        let mut both: Vec<usize> = a.intersection(&b).copied().collect();
        both.sort_unstable();
        // One of a circle (a value fed back a run later) descends from itself through the others.
        let later = |p: usize, q: usize| p != q && self.before(&[q]).contains(&p) && !self.before(&[p]).contains(&q);
        both.iter().copied().filter(|&p| !both.iter().any(|&q| later(p, q))).collect()
    }

    fn named(&self, places: &[usize]) -> Vec<String> {
        places.iter().map(|&p| self.places[p].to_string()).collect()
    }
}

impl At<'_> {
    /// The inputs the data of output `output` comes from; none where its type states none though it
    /// has several ([`NodeType::data_of`]): what it gives is its own.
    fn data_of(&self, output: &str) -> Option<Vec<&'static str>> {
        match (self.ty, &self.component.inputs[..]) {
            (Some(t), _) => t.data_of(output),
            // Of no type (a part of the system's, a split or a join), it is of the one it takes.
            (None, [one]) => Some(vec![one.name]),
            (None, _) => None,
        }
    }
}

/// The outputs whose values enter the inputs `inputs` of `at`.
fn entering<'g>(at: &At<'g>, inputs: &[&str]) -> Vec<&'g End> {
    at.into.iter().filter(|e| inputs.iter().any(|i| enters(&e.to.port, i))).map(|e| &e.from).collect()
}
