//! Features: what a graph's outputs support, traced from what its nodes declare, and the
//! features each output is built with.
//!
//! The library declares features ([`Feature`]); the core holds no list of them and names none.
//! A port states the feature it exists only with ([`Port::only_with`]): an input bound, an
//! output written, only where the feature is on for its node; a function writing only such
//! outputs exists only with it too. An output port states the inputs whose features it carries
//! ([`Port::carries`]), whatever they are.
//!
//! An output port supports a feature when it exists only with it, when a function writing it
//! reads an input that exists only with it, or when it carries an input whose bound value
//! supports it: as if the type of the value it gives held a flag per feature. An output node
//! supports what the port it shows supports; two outputs of one graph may support different
//! sets. Each feature an output node supports is a knob of it (`output NAME = A.out FEATURE=0`
//! leaves it out; default 1: the graph renders what it supports unless told otherwise); a knob
//! of a feature it does not support is refused, naming the nodes on the path, none of which
//! gives it.
//!
//! A node is made with a feature its component's ports name when an output with the feature
//! on traces back to it through ports supporting it; otherwise without it, and then its ports
//! existing only with it are not bound, not written, and the functions writing only those are
//! neither built nor called. Code of the functions that remain chooses at compile time
//! (text code: `$with FEATURE`, see [`crate::chosen`]; a node object: [`crate::Knobs::with`]),
//! never while running. A node two outputs ask for a feature both ways (one with it, one without)
//! is made once per way the outputs ask it, each output bound to its copy and each copy's
//! inputs to the copies of their sources the same outputs ask (followed as far as the features
//! are traced; a node asked one way only is shared); a copy is named by its node and the
//! features it is made with and without (`s with shine`). A node holding state (a function of
//! its component reads or writes its own state) is refused then, with the reason: two copies
//! of a state are not what the graph says, and the user splits the graph.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::graph::{End, Graph};
use crate::{Component, Feature, Invalid, Library, Need, Read, Write};

/// What one output node supports: the features, those left out (knob 0), and the features the
/// library's parts declare that nothing on its path gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Supported {
    pub output: String,
    pub supported: Vec<&'static str>,
    pub left_out: Vec<&'static str>,
    pub unsupported: Vec<&'static str>,
    /// The copies it reads of nodes made more than once (see [`apply`]), by their names.
    pub copies: Vec<String>,
}

/// Every feature some part of `lib` declares a port exists only with, by name.
pub fn declared(lib: &Library) -> BTreeMap<&'static str, Feature> {
    lib.components
        .iter()
        .flat_map(|(_, c)| {
            let c = c();
            c.inputs.iter().chain(&c.outputs).filter_map(|p| p.only_with).collect::<Vec<_>>()
        })
        .map(|f| (f.name, f))
        .collect()
}

fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid { at: at.to_string(), reason: reason.to_string() }
}

type PortAt = (usize, usize);

/// What one output asks of the nodes its features are traced to: per node, each feature on or
/// off; and the ports traced (for any feature).
#[derive(Default)]
struct Asked {
    nodes: BTreeMap<usize, BTreeMap<&'static str, bool>>,
    ports: HashSet<PortAt>,
}

/// The graph's component nodes, their components, and per (node, output) what it supports.
struct Traced {
    comps: Vec<Option<Component>>,
    supports: HashMap<PortAt, BTreeSet<&'static str>>,
    /// Per (node, output): the (node, output) values bound to the inputs it carries.
    carried: HashMap<PortAt, Vec<PortAt>>,
}

impl Traced {
    fn of(graph: &Graph, lib: &Library) -> Traced {
        let comps: Vec<Option<Component>> = graph.nodes.iter().map(|n| lib.component(&n.component)).collect();
        let port_at = |e: &End| -> Option<PortAt> {
            let n = graph.nodes.iter().position(|s| s.id == e.node)?;
            let p = comps[n].as_ref()?.outputs.iter().position(|o| o.name == e.port)?;
            Some((n, p))
        };
        let mut supports: HashMap<PortAt, BTreeSet<&'static str>> = HashMap::new();
        let mut carried: HashMap<PortAt, Vec<PortAt>> = HashMap::new();
        for (n, c) in comps.iter().enumerate() {
            let Some(c) = c else { continue };
            for (p, out) in c.outputs.iter().enumerate() {
                let mut own: BTreeSet<&'static str> = out.only_with.iter().map(|f| f.name).collect();
                for f in c.functions.iter().filter(|f| f.writes_output(p)) {
                    own.extend(
                        c.inputs.iter().enumerate().filter(|&(i, _)| f.reads_input(i)).filter_map(|(_, i)| i.only_with).map(|f| f.name),
                    );
                }
                supports.insert((n, p), own);
                let sources = out
                    .carries
                    .iter()
                    .flat_map(|input| {
                        graph.edges.iter().filter(move |e| e.to.node == graph.nodes[n].id && e.to.port == *input)
                    })
                    .filter_map(|e| port_at(&e.from))
                    .collect();
                carried.insert((n, p), sources);
            }
        }
        // What a port carries, to a fixed point (cycles included).
        loop {
            let mut changed = false;
            for (at, sources) in &carried {
                let add: BTreeSet<&'static str> = sources.iter().flat_map(|s| supports[s].iter().copied()).collect();
                let set = supports.get_mut(at).expect("every port");
                let before = set.len();
                set.extend(add);
                changed |= set.len() != before;
            }
            if !changed {
                break;
            }
        }
        Traced { comps, supports, carried }
    }

    /// Why `at` does not support `feature`: the ports on its path, none of which gives it.
    fn lacks(&self, graph: &Graph, at: PortAt, seen: &mut HashSet<PortAt>) -> String {
        let name = |(n, p): PortAt| format!("`{}.{}`", graph.nodes[n].id, self.comps[n].as_ref().expect("traced").outputs[p].name);
        if !seen.insert(at) {
            return format!("{} (again)", name(at));
        }
        let sources = &self.carried[&at];
        if sources.is_empty() {
            return format!("{}, which neither gives nor carries it", name(at));
        }
        let inner: Vec<String> = sources.iter().map(|&s| self.lacks(graph, s, seen)).collect();
        format!("{} carries {}", name(at), inner.join(" and "))
    }
}

/// `graph` as compiled: each node's features traced from its outputs' knobs
/// ([`Graph::without`](field@Graph::without)), a node asked both ways made once per way,
/// edges into inputs and out of outputs that exist only with a feature off for their node
/// dropped; with what each output supports.
pub fn apply(graph: &Graph, lib: &Library) -> Result<(Graph, Vec<Supported>), Vec<Invalid>> {
    let t = Traced::of(graph, lib);
    let mut errors = vec![];
    for (o, _) in &graph.output_knobs {
        if !graph.outputs.iter().any(|(name, _)| name == o) {
            errors.push(invalid(o, "knobs set on an output node the graph does not have"));
        }
    }
    let library = declared(lib);
    let node_of = |e: &End| graph.nodes.iter().position(|s| s.id == e.node);
    let port_of = |e: &End| -> Option<PortAt> {
        let n = node_of(e)?;
        Some((n, t.comps[n].as_ref()?.outputs.iter().position(|o| o.name == e.port)?))
    };
    // Per output: what it asks of each node its features are traced to.
    let mut asked: Vec<Asked> = vec![];
    let mut report = vec![];
    for (name, end) in &graph.outputs {
        let mut ask = Asked::default();
        let at = port_of(end);
        let supported: BTreeSet<&'static str> = at.map(|a| t.supports[&a].clone()).unwrap_or_default();
        let mut left_out = vec![];
        for (knob, value) in graph.output_knob_list(name) {
            let Some(&feature) = supported.iter().find(|f| *f == knob) else {
                let path = match at {
                    Some(a) => format!("no node on its path gives it ({})", t.lacks(graph, a, &mut HashSet::new())),
                    None => format!("`{end}` is no node's output that gives it"),
                };
                errors.push(invalid(name, format!("does not support `{knob}`: {path}")));
                continue;
            };
            match *value {
                0.0 => left_out.push(feature),
                1.0 => {}
                v => errors.push(invalid(name, format!("knob `{knob}` is a feature, 0 (left out) or 1, not {v}"))),
            }
        }
        if let Some(a) = at {
            for &feature in &supported {
                let on = !left_out.contains(&feature);
                if !on && t.comps[a.0].as_ref().and_then(|c| c.outputs[a.1].only_with).is_some_and(|f| f.name == feature) {
                    errors.push(invalid(name, format!("shows `{end}`, which exists only with `{feature}`: it cannot be left out")));
                }
                // Back through the ports supporting it.
                let mut todo = vec![a];
                let mut seen = HashSet::new();
                while let Some(p) = todo.pop() {
                    if !seen.insert(p) || !t.supports[&p].contains(feature) {
                        continue;
                    }
                    ask.nodes.entry(p.0).or_default().insert(feature, on);
                    ask.ports.insert(p);
                    todo.extend(t.carried[&p].iter().copied());
                }
            }
        }
        asked.push(ask);
        report.push(Supported {
            output: name.clone(),
            copies: vec![],
            supported: supported.iter().copied().collect(),
            left_out,
            unsupported: library.keys().copied().filter(|f| !supported.contains(f)).collect(),
        });
    }
    let copies = Copies::of(graph, &t, asked, &mut errors);
    let (copied, src, on) = copies.graph(graph, &t);
    for (o, r) in report.iter_mut().enumerate() {
        r.copies = copies.read_by(graph, o);
    }
    let off = |n: usize, f: Option<Feature>| f.is_some_and(|f| !on[n].contains(f.name));
    let comp = |n: usize| t.comps[src[n]].as_ref();
    let node_of = |e: &End| copied.nodes.iter().position(|s| s.id == e.node);
    let port_of = |e: &End| -> Option<PortAt> {
        let n = node_of(e)?;
        Some((n, comp(n)?.outputs.iter().position(|o| o.name == e.port)?))
    };
    let mut out = copied.clone();
    out.without = out
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(n, s)| {
            let c = comp(n)?;
            let mut w: Vec<&'static str> = c.inputs.iter().chain(&c.outputs).filter(|p| off(n, p.only_with)).filter_map(|p| p.only_with).map(|f| f.name).collect();
            w.sort();
            w.dedup();
            (!w.is_empty()).then(|| (s.id.clone(), w))
        })
        .collect();
    out.edges.retain(|e| {
        if let Some(n) = node_of(&e.to)
            && let Some(input) = comp(n).and_then(|c| c.inputs.iter().find(|i| i.name == e.to.port))
            && off(n, input.only_with)
        {
            return false;
        }
        if let Some((m, p)) = port_of(&e.from) {
            let port = &comp(m).expect("traced").outputs[p];
            if off(m, port.only_with) {
                let reader = node_of(&e.to).and_then(comp).and_then(|c| c.inputs.iter().find(|i| i.name == e.to.port));
                if reader.is_some_and(|i| i.need == Need::Always) {
                    let f = port.only_with.expect("off").name;
                    errors.push(invalid(
                        &e.to,
                        format!("reads `{}`, which exists only with `{f}`, and `{}` is made without it", e.from, e.from.node),
                    ));
                }
                return false;
            }
        }
        true
    });
    if errors.is_empty() { Ok((out, report)) } else { Err(errors) }
}

/// One way a node is asked to be made: the features asked of it, each on or off, and the
/// outputs (by index) asking it so.
type Way = (BTreeMap<&'static str, bool>, Vec<usize>);

/// The nodes made more than once: per node, the ways the outputs its features are traced to
/// ask it to be made, outputs asking alike (no feature one way and the other) sharing one.
struct Copies {
    asked: Vec<Asked>,
    /// Per node: its ways; none where no output's feature is traced to it, one where it is
    /// made once.
    ways: Vec<Vec<Way>>,
}

impl Copies {
    /// The ways each node is asked; a node asked more than one way that holds state (a function
    /// of its component reads or writes its own state) refused with the reason.
    fn of(graph: &Graph, t: &Traced, asked: Vec<Asked>, errors: &mut Vec<Invalid>) -> Copies {
        let mut ways: Vec<Vec<Way>> = vec![vec![]; graph.nodes.len()];
        for (o, a) in asked.iter().enumerate() {
            for (&n, want) in &a.nodes {
                let alike = |(set, _): &&mut Way| want.iter().all(|(f, v)| set.get(f).is_none_or(|x| x == v));
                match ways[n].iter_mut().find(alike) {
                    Some((set, outputs)) => {
                        set.extend(want);
                        outputs.push(o);
                    }
                    None => ways[n].push((want.clone(), vec![o])),
                }
            }
        }
        for (n, w) in ways.iter().enumerate() {
            let holds = t.comps[n].as_ref().is_some_and(|c| c.functions.iter().any(|f| f.writes_state() || f.reads_state()));
            if w.len() < 2 || !holds {
                continue;
            }
            let (&feature, _) = w[0].0.iter().find(|&(f, v)| w[1].0.get(f).is_some_and(|x| x != v)).expect("ways differ");
            let by = |on: bool| {
                let o = asked.iter().position(|a| a.nodes.get(&n).and_then(|s| s.get(feature)) == Some(&on)).expect("asked");
                &graph.outputs[o].0
            };
            errors.push(invalid(
                &graph.nodes[n].id,
                format!(
                    "holds state, and output `{}` asks it with `{feature}` while output `{}` asks it without: \
                     two copies of a state are not what the graph says; split the graph",
                    by(true),
                    by(false)
                ),
            ));
        }
        Copies { asked, ways }
    }

    fn count(&self, n: usize) -> usize {
        self.ways[n].len().max(1)
    }

    /// The way of node `n` output `o` asks, if it asks one.
    fn way_of(&self, n: usize, o: usize) -> Option<usize> {
        self.ways[n].iter().position(|(_, outputs)| outputs.contains(&o))
    }

    /// Copy `k` of node `n` by name: its node's name and the features it is made with and
    /// without (`s with shine`), the node's name alone where it is made once.
    fn name(&self, graph: &Graph, n: usize, k: usize) -> String {
        let id = &graph.nodes[n].id;
        if self.ways[n].len() < 2 {
            return id.clone();
        }
        let set = &self.ways[n][k].0;
        let list = |on: bool| set.iter().filter(|&(_, v)| *v == on).map(|(f, _)| *f).collect::<Vec<_>>().join(", ");
        let (with, without) = (list(true), list(false));
        let mut name = id.clone();
        if !with.is_empty() {
            name += &format!(" with {with}");
        }
        if !without.is_empty() {
            name += &format!(" without {without}");
        }
        name
    }

    /// The copies output `o` is bound to of nodes made more than once.
    fn read_by(&self, graph: &Graph, o: usize) -> Vec<String> {
        (0..graph.nodes.len())
            .filter(|&n| self.ways[n].len() > 1)
            .filter_map(|n| Some(self.name(graph, n, self.way_of(n, o)?)))
            .collect()
    }

    /// `graph` with every node made once per way (each output bound to the copy it asks; a
    /// copy's inputs bound to the copies of their sources the outputs it serves ask), with per
    /// node of it the node of `graph` it copies and the features it is made with.
    fn graph(&self, graph: &Graph, t: &Traced) -> (Graph, Vec<usize>, Vec<HashSet<&'static str>>) {
        let node_of = |e: &End| graph.nodes.iter().position(|s| s.id == e.node);
        let mut out = graph.clone();
        out.nodes.clear();
        out.edges.clear();
        let (mut src, mut on) = (vec![], vec![]);
        for (n, node) in graph.nodes.iter().enumerate() {
            for k in 0..self.count(n) {
                out.nodes.push(crate::graph::NodeSpec { id: self.name(graph, n, k), ..node.clone() });
                src.push(n);
                on.push(self.ways[n].get(k).map_or_else(HashSet::new, |(set, _)| set.iter().filter(|&(_, v)| *v).map(|(f, _)| *f).collect()));
            }
        }
        // Whether output `o`'s features are traced along edge `e` (into copy-free node `to`).
        let traced = |o: usize, e: &crate::graph::EdgeSpec, from: usize, to: usize| {
            let (Some(cf), Some(ct)) = (t.comps[from].as_ref(), t.comps[to].as_ref()) else { return false };
            let ports = &self.asked[o].ports;
            cf.outputs.iter().position(|p| p.name == e.from.port).is_some_and(|p| ports.contains(&(from, p)))
                && ct.outputs.iter().enumerate().any(|(p, port)| port.carries.contains(&e.to.port.as_str()) && ports.contains(&(to, p)))
        };
        for e in &graph.edges {
            let to = node_of(&e.to);
            let from = node_of(&e.from);
            for k in 0..to.map_or(1, |n| self.count(n)) {
                let mut edge = e.clone();
                if let Some(n) = to {
                    edge.to.node = self.name(graph, n, k);
                }
                if let Some(m) = from {
                    let serves: &[usize] = to.and_then(|n| self.ways[n].get(k)).map_or(&[], |(_, outputs)| outputs);
                    let way = serves
                        .iter()
                        .find(|&&o| to.is_some_and(|n| traced(o, e, m, n)))
                        .or_else(|| serves.iter().find(|&&o| self.way_of(m, o).is_some()))
                        .and_then(|&o| self.way_of(m, o))
                        .unwrap_or(0);
                    edge.from.node = self.name(graph, m, way);
                }
                out.edges.push(edge);
            }
        }
        for (o, (_, end)) in out.outputs.iter_mut().enumerate() {
            if let Some(n) = node_of(end) {
                end.node = self.name(graph, n, self.way_of(n, o).unwrap_or(0));
            }
        }
        (out, src, on)
    }
}

/// `decl` as a node made without the features `without` declares it: its inputs existing only
/// with one of them optional and read by nothing, its outputs existing only with one written by
/// nothing, and the functions writing only those left out; with each remaining function's
/// index among the component's own (by which its node object is called).
pub fn strip(mut decl: Component, without: &[&'static str]) -> (Component, Vec<usize>) {
    let gone = |f: &Option<Feature>| f.is_some_and(|f| without.contains(&f.name));
    let inputs: Vec<usize> = (0..decl.inputs.len()).filter(|&i| gone(&decl.inputs[i].only_with)).collect();
    let outputs: Vec<usize> = (0..decl.outputs.len()).filter(|&p| gone(&decl.outputs[p].only_with)).collect();
    for &i in &inputs {
        decl.inputs[i].need = Need::Optional;
    }
    let mut own = vec![];
    let functions = std::mem::take(&mut decl.functions);
    for (k, mut f) in functions.into_iter().enumerate() {
        let wrote = f.writes.iter().any(|w| matches!(w, Write::Output { .. }));
        f.reads.retain(|r| !matches!(r, Read::Input { input, .. } if inputs.contains(input)));
        f.writes.retain(|w| !matches!(w, Write::Output { port, .. } if outputs.contains(port)));
        if wrote && f.writes.is_empty() {
            continue;
        }
        own.push(k);
        decl.functions.push(f);
    }
    (decl, own)
}
