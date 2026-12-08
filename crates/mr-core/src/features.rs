//! Features: what a graph's outputs support, traced from what its nodes declare, and the
//! features each output is built with.
//!
//! The library declares features ([`Feature`]); the core holds no list of them and names none.
//! A port states the features it exists only with ([`Port::only_with`]): an input bound, an
//! output written, only where all of them are on for its node; a function writing only such
//! outputs exists only with them too. An output port states the inputs whose features it carries
//! ([`Port::carries`]), whatever they are.
//!
//! An output port supports a feature when it exists only with it, when a function writing it
//! reads an input that exists only with it (an optional one only where it is bound: left
//! unconnected, the graph does not use the feature), or when it carries an input whose bound value
//! supports it: as if the type of the value it gives held a flag per feature. An output node
//! supports what the port it shows supports; two outputs of one graph may support different
//! sets. Each feature an output node supports is a knob of it (`output NAME = A.out FEATURE=0`
//! leaves it out; default 1: the graph renders what it supports unless told otherwise); a knob
//! of a feature it does not support is refused, naming the nodes on the path, none of which
//! gives it.
//!
//! A node is made with a feature its component's ports name when an output with the feature
//! on traces back to it through ports supporting it; otherwise without it, and then its ports
//! existing only with it (alone or with others) are not bound, not written, and the functions
//! writing only those are neither built nor called. Code of the functions that remain chooses
//! at compile time (text code: `$with FEATURE`, see [`crate::chosen`]; a node object:
//! [`crate::Knobs::with`]), never while running. A node is made once per way it is asked (see [`Copies`]): each output
//! asks the port it shows with every feature it supports on or off; a port passes the demand
//! on to the inputs it carries and asks every feature off of those it reads without carrying,
//! so nothing is handed a value made with a feature its reader's output does not support. Each
//! output is bound to its copy and each copy's inputs to the copies of their sources it asks; a
//! node asked one way is shared; a copy is named by its node and the features asked of it
//! (`s with shine`), and an observed edge into such copies is observed once per edge made, named
//! likewise (`seen with shine`). A node holding state (a function of its component reads or writes its own
//! state) is refused when asked more than one way, with the reason: two copies of a state are
//! not what the graph says, and the user splits the graph.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::graph::{End, Graph};
use crate::{Component, Feature, Invalid, Library, Need, Port, Read, Write};

/// What one output node supports: the features, those left out (knob 0), and the features the
/// library's parts declare that nothing on its path gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Supported {
    /// The output node's name.
    pub output: String,
    /// The features its path gives, with their knob on.
    pub supported: Vec<&'static str>,
    /// The features its path gives that the graph turns off (knob 0).
    pub left_out: Vec<&'static str>,
    /// The features the library declares that nothing on its path gives.
    pub unsupported: Vec<&'static str>,
    /// The copies it reads of nodes made more than once (see [`apply`]), by their names.
    pub copies: Vec<String>,
}

/// Every feature some part of `lib` declares a port exists only with, by name.
pub fn declared(lib: &Library) -> BTreeMap<&'static str, Feature> {
    lib.made()
        .parts
        .iter()
        .flat_map(|p| p.component.inputs.iter().chain(&p.component.outputs).flat_map(|p| p.only_with.clone()).collect::<Vec<_>>())
        .map(|f| (f.name, f))
        .collect()
}

/// Features by name, as said: `a`, `b` and `c`.
pub fn named<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    let names: Vec<String> = names.into_iter().map(|f| format!("`{f}`")).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid::new(at, reason)
}

type PortAt = (usize, usize);

/// Per feature a port supports: on or off.
type Want = BTreeMap<&'static str, bool>;

/// What is asked of a port's value: each feature it supports on or off. With the outputs
/// (by index) the demand comes from.
type Demands = BTreeMap<(PortAt, Want), BTreeSet<usize>>;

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
        let bound = |n: usize, input: &str| graph.edges.iter().any(|e| e.to.node == graph.nodes[n].id && e.to.port == input);
        let mut supports: HashMap<PortAt, BTreeSet<&'static str>> = HashMap::new();
        let mut carried: HashMap<PortAt, Vec<PortAt>> = HashMap::new();
        for (n, c) in comps.iter().enumerate() {
            let Some(c) = c else { continue };
            for (p, out) in c.outputs.iter().enumerate() {
                let mut own: BTreeSet<&'static str> = out.only_with.iter().map(|f| f.name).collect();
                for f in c.functions.iter().filter(|f| f.writes_output(p)) {
                    own.extend(
                        c.inputs
                            .iter()
                            .enumerate()
                            .filter(|&(i, input)| f.reads_input(i) && (input.need != Need::Optional || bound(n, input.name)))
                            .flat_map(|(_, i)| &i.only_with)
                            .map(|f| f.name),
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
    apply_with_origins(graph, lib).map(|(g, s, _)| (g, s))
}

/// What [`apply_with_origins`] gives: the graph, what each output supports, per edge the edge
/// (index) of the graph given it is made from.
pub type Applied = (Graph, Vec<Supported>, Vec<usize>);

/// [`apply`], with per edge the edge of `graph` (its index) it is made from: one per copy of its
/// reader.
pub fn apply_with_origins(graph: &Graph, lib: &Library) -> Result<Applied, Vec<Invalid>> {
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
    // What each output asks of the port it shows.
    let mut asked: Demands = BTreeMap::new();
    let mut report = vec![];
    for (o, (name, end)) in graph.outputs.iter().enumerate() {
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
                if !on && t.comps[a.0].as_ref().is_some_and(|c| c.outputs[a.1].only_with.iter().any(|f| f.name == feature)) {
                    errors.push(invalid(name, format!("shows `{end}`, which exists only with `{feature}`: it cannot be left out")));
                }
            }
            let want = supported.iter().map(|&f| (f, !left_out.contains(&f))).collect();
            asked.entry((a, want)).or_default().insert(o);
        }
        report.push(Supported {
            output: name.clone(),
            copies: vec![],
            supported: supported.iter().copied().collect(),
            left_out,
            unsupported: library.keys().copied().filter(|f| !supported.contains(f)).collect(),
        });
    }
    let shows: Vec<Option<(PortAt, Want)>> = (0..graph.outputs.len())
        .map(|o| asked.iter().find(|(_, outputs)| outputs.contains(&o)).map(|(k, _)| k.clone()))
        .collect();
    let copies = Copies::of(graph, &t, asked, &mut errors);
    let (copied, src, mut on, made_from) = copies.graph(graph, &t, |o| shows[o].clone());
    for (o, r) in report.iter_mut().enumerate() {
        r.copies = copies.read_by(graph, o);
    }
    let comp = |n: usize| t.comps[src[n]].as_ref();
    // A feature one of a node's inputs states the parts of (its value requested at an input
    // node, `crate::parts::stated`) is on where that input holds it, off where not, whatever
    // the outputs ask: the view requests it.
    let (stated, _) = crate::parts::stated(&copied, lib);
    for (n, spec) in copied.nodes.iter().enumerate() {
        let Some(c) = comp(n) else { continue };
        let held = stated.get(&spec.id).cloned().unwrap_or_default();
        for p in &c.inputs {
            let Some(parts) = &p.parts else { continue };
            for &name in parts.stated {
                if c.inputs.iter().chain(&c.outputs).flat_map(|q| &q.only_with).any(|f| f.name == name) {
                    match held.input(p.name) & parts.bits([name]) != 0 {
                        true => on[n].insert(name),
                        false => on[n].remove(name),
                    };
                }
            }
        }
    }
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
            let named = c.inputs.iter().chain(&c.outputs).flat_map(|p| &p.only_with).map(|f| f.name);
            let mut w: Vec<&'static str> = named.filter(|f| !on[n].contains(f)).collect();
            w.sort();
            w.dedup();
            (!w.is_empty()).then(|| (s.id.clone(), w))
        })
        .collect();
    let mut origins = vec![];
    let mut from = made_from.into_iter();
    out.edges.retain(|e| {
        let origin = from.next().expect("one per edge");
        if let Some(n) = node_of(&e.to)
            && let Some(input) = comp(n).and_then(|c| c.inputs.iter().find(|i| i.name == e.to.port))
            && !input.exists(|f| on[n].contains(f))
        {
            return false;
        }
        if let Some((m, p)) = port_of(&e.from) {
            let port = &comp(m).expect("traced").outputs[p];
            if !port.exists(|f| on[m].contains(f)) {
                let reader = node_of(&e.to).and_then(comp).and_then(|c| c.inputs.iter().find(|i| i.name == e.to.port));
                if reader.is_some_and(|i| i.need == Need::Always) {
                    let only = named(port.only_with.iter().map(|f| f.name));
                    let off = named(port.only_with.iter().map(|f| f.name).filter(|f| !on[m].contains(f)));
                    errors.push(invalid(
                        &e.to,
                        format!("reads `{}`, which exists only with {only}, and `{}` is made without {off}", e.from, e.from.node),
                    ));
                }
                return false;
            }
        }
        origins.push(origin);
        true
    });
    // An observed edge made more than once is observed once per edge made, each under the name
    // and what tells its reader's copy apart from its node.
    for (k, e) in out.edges.iter_mut().enumerate() {
        if let (Some(name), Some(n)) = (&mut e.observe, copied.nodes.iter().position(|s| s.id == e.to.node))
            && origins.iter().filter(|&&o| o == origins[k]).count() > 1
        {
            name.push_str(&copied.nodes[n].id[graph.nodes[src[n]].id.len()..]);
        }
    }
    if errors.is_empty() { Ok((out, report, origins)) } else { Err(errors) }
}

/// What one demand on a node asks of it: its own features (those its ports exist only with)
/// on or off, and per edge into it (by index) what it asks of the edge's source.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Request {
    own: Want,
    edges: BTreeMap<usize, Want>,
}

impl Request {
    /// A feature this and `other` both ask, one with it and one without (`true`: this with it).
    fn differs(&self, other: &Request) -> Option<(&'static str, bool)> {
        let clash = |a: &Want, b: &Want| a.iter().find_map(|(f, v)| b.get(f).is_some_and(|x| x != v).then_some((*f, *v)));
        clash(&self.own, &other.own)
            .or_else(|| self.edges.iter().find_map(|(e, w)| other.edges.get(e).and_then(|x| clash(w, x))))
    }

    fn join(&mut self, other: &Request) {
        self.own.extend(&other.own);
        for (e, w) in &other.edges {
            self.edges.entry(*e).or_default().extend(w);
        }
    }
}

/// One way a node is made: what it is asked, the demands on it it serves, the outputs they
/// come from.
struct Way {
    request: Request,
    demands: Vec<(usize, Want)>,
    outputs: BTreeSet<usize>,
}

/// The nodes made more than once. Each output asks the port it shows with every feature it
/// supports on or off; a demand on a port asks its node's own features it supports as the
/// demand says, and asks the source of each input a function writing the port reads: as the
/// demand says where the port carries the input, every feature off where it does not (nothing
/// is handed a value made with a feature its reader's output does not support); an input
/// existing only with a feature asked off is not read. A node is made once per way: demands
/// asking nothing one way and the other share one (taken in a fixed order of ports and
/// features, never of outputs).
struct Copies {
    /// Per node: its ways; none where nothing is asked of it.
    ways: Vec<Vec<Way>>,
}

impl Copies {
    /// The demands traced from the outputs' and the ways of each node; a node asked more than
    /// one way that holds state (a function of its component reads or writes its own state)
    /// refused with the reason.
    fn of(graph: &Graph, t: &Traced, mut demands: Demands, errors: &mut Vec<Invalid>) -> Copies {
        let port_at = |e: &End| -> Option<PortAt> {
            let n = graph.nodes.iter().position(|s| s.id == e.node)?;
            Some((n, t.comps[n].as_ref()?.outputs.iter().position(|o| o.name == e.port)?))
        };
        // What a demand asks of its node, and of each source (edge, port, what).
        let request = |(n, p): PortAt, want: &Want| -> (Request, Vec<(PortAt, Want)>) {
            let c = t.comps[n].as_ref().expect("traced");
            let own_of = |f: &'static str| c.inputs.iter().chain(&c.outputs).any(|q| q.only_with.iter().any(|o| o.name == f));
            let mut r = Request { own: want.iter().filter(|(f, _)| own_of(f)).map(|(f, v)| (*f, *v)).collect(), edges: BTreeMap::new() };
            let mut sources = vec![];
            for (k, e) in graph.edges.iter().enumerate().filter(|(_, e)| e.to.node == graph.nodes[n].id) {
                let Some(i) = c.inputs.iter().position(|q| q.name == e.to.port) else { continue };
                let carried = c.outputs[p].carries.contains(&e.to.port.as_str());
                let read = carried || c.functions.iter().any(|f| f.writes_output(p) && f.reads_input(i));
                if !read || !c.inputs[i].exists(|f| want.get(f) == Some(&true)) {
                    continue;
                }
                let Some(from) = port_at(&e.from) else { continue };
                let asks: Want = t.supports[&from].iter().map(|&f| (f, carried && want.get(f) == Some(&true))).collect();
                r.edges.insert(k, asks.clone());
                sources.push((from, asks));
            }
            (r, sources)
        };
        // To a fixed point (cycles included).
        loop {
            let mut changed = false;
            for ((at, want), outputs) in demands.clone() {
                for source in request(at, &want).1 {
                    let e = demands.entry(source).or_default();
                    let before = e.len();
                    e.extend(&outputs);
                    changed |= e.len() != before;
                }
            }
            if !changed {
                break;
            }
        }
        let mut ways: Vec<Vec<Way>> = (0..graph.nodes.len()).map(|_| vec![]).collect();
        for ((at, want), outputs) in &demands {
            let r = request(*at, want).0;
            let ways = &mut ways[at.0];
            match ways.iter_mut().find(|w| w.request.differs(&r).is_none()) {
                Some(w) => {
                    w.request.join(&r);
                    w.demands.push((at.1, want.clone()));
                    w.outputs.extend(outputs);
                }
                None => ways.push(Way { request: r, demands: vec![(at.1, want.clone())], outputs: outputs.clone() }),
            }
        }
        for (n, w) in ways.iter().enumerate() {
            let holds = t.comps[n].as_ref().is_some_and(|c| c.functions.iter().any(|f| f.writes_state() || f.reads_state()));
            if w.len() < 2 || !holds {
                continue;
            }
            let (feature, first_on) = w[0].request.differs(&w[1].request).expect("ways differ");
            let (with, without) = if first_on { (&w[0], &w[1]) } else { (&w[1], &w[0]) };
            let by = |way: &Way| &graph.outputs[*way.outputs.first().expect("asked")].0;
            errors.push(invalid(
                &graph.nodes[n].id,
                format!(
                    "holds state, and output `{}` asks it with `{feature}` while output `{}` asks it without: \
                     two copies of a state are not what the graph says; split the graph",
                    by(with),
                    by(without)
                ),
            ));
        }
        Copies { ways }
    }

    fn count(&self, n: usize) -> usize {
        self.ways[n].len().max(1)
    }

    /// The way of node `n` serving the demand on its port `p` asking `want`.
    fn way_asked(&self, n: usize, p: usize, want: &Want) -> Option<usize> {
        self.ways[n].iter().position(|w| w.demands.iter().any(|(q, x)| *q == p && x == want))
    }

    /// Copy `k` of node `n` by name: its node's name and the features asked of it or of its
    /// sources, with and without (`s with shine`), numbered where two would read alike; the
    /// node's name alone where it is made once.
    fn name(&self, graph: &Graph, n: usize, k: usize) -> String {
        let id = &graph.nodes[n].id;
        if self.ways[n].len() < 2 {
            return id.clone();
        }
        let plain = |k: usize| {
            let r = &self.ways[n][k].request;
            let all: Vec<(&'static str, bool)> = r.own.iter().chain(r.edges.values().flatten()).map(|(f, v)| (*f, *v)).collect();
            let with: BTreeSet<&str> = all.iter().filter(|(_, v)| *v).map(|(f, _)| *f).collect();
            let without: BTreeSet<&str> = all.iter().filter(|(f, v)| !v && !with.contains(f)).map(|(f, _)| *f).collect();
            let mut name = id.clone();
            if !with.is_empty() {
                name += &format!(" with {}", with.into_iter().collect::<Vec<_>>().join(", "));
            }
            if !without.is_empty() {
                name += &format!(" without {}", without.into_iter().collect::<Vec<_>>().join(", "));
            }
            name
        };
        let name = plain(k);
        match (0..k).filter(|&j| plain(j) == name).count() {
            0 => name,
            same => format!("{name} ({})", same + 1),
        }
    }

    /// The copies output `o` reads of nodes made more than once.
    fn read_by(&self, graph: &Graph, o: usize) -> Vec<String> {
        (0..graph.nodes.len())
            .filter(|&n| self.ways[n].len() > 1)
            .flat_map(|n| (0..self.ways[n].len()).filter(move |&k| self.ways[n][k].outputs.contains(&o)).map(move |k| (n, k)))
            .map(|(n, k)| self.name(graph, n, k))
            .collect()
    }

    /// `graph` with every node made once per way: each output bound to the copy serving its
    /// demand, each copy's inputs to the copies serving what it asks of their sources; with per
    /// node of it the node of `graph` it copies and the features it is made with, and per edge
    /// the edge of `graph` it is made from.
    fn graph(&self, graph: &Graph, t: &Traced, demands_of: impl Fn(usize) -> Option<(PortAt, Want)>) -> (Graph, Vec<usize>, Vec<HashSet<&'static str>>, Vec<usize>) {
        let node_of = |e: &End| graph.nodes.iter().position(|s| s.id == e.node);
        let port_at = |e: &End| -> Option<PortAt> {
            let n = node_of(e)?;
            Some((n, t.comps[n].as_ref()?.outputs.iter().position(|o| o.name == e.port)?))
        };
        let mut out = graph.clone();
        out.nodes.clear();
        out.edges.clear();
        let (mut src, mut on, mut made_from) = (vec![], vec![], vec![]);
        for (n, node) in graph.nodes.iter().enumerate() {
            for k in 0..self.count(n) {
                out.nodes.push(crate::graph::NodeSpec { id: self.name(graph, n, k), ..node.clone() });
                src.push(n);
                on.push(self.ways[n].get(k).map_or_else(HashSet::new, |w| w.request.own.iter().filter(|&(_, v)| *v).map(|(f, _)| *f).collect()));
            }
        }
        for (i, e) in graph.edges.iter().enumerate() {
            let to = node_of(&e.to);
            for k in 0..to.map_or(1, |n| self.count(n)) {
                let mut edge = e.clone();
                if let Some(n) = to {
                    edge.to.node = self.name(graph, n, k);
                }
                if let Some((m, q)) = port_at(&e.from) {
                    // A source no demand of this copy reads gives nothing it shows: its copy
                    // asked with every feature off, else its first.
                    let off: Want = t.supports[&(m, q)].iter().map(|&f| (f, false)).collect();
                    let asks = to.and_then(|n| self.ways[n].get(k)).and_then(|w| w.request.edges.get(&i)).unwrap_or(&off);
                    let way = self.way_asked(m, q, asks).or_else(|| self.way_asked(m, q, &off)).unwrap_or(0);
                    edge.from.node = self.name(graph, m, way);
                }
                out.edges.push(edge);
                made_from.push(i);
            }
        }
        for (o, (_, end)) in out.outputs.iter_mut().enumerate() {
            if let Some(((n, p), want)) = demands_of(o) {
                end.node = self.name(graph, n, self.way_asked(n, p, &want).unwrap_or(0));
            }
        }
        (out, src, on, made_from)
    }
}

/// `decl` as a node made without the features `without` declares it: its inputs existing only
/// with one of them (alone or with others) optional and read by nothing, its outputs so written by
/// nothing, and the functions writing only those left out; with each remaining function's
/// index among the component's own (by which its node object is called).
pub fn strip(mut decl: Component, without: &[&'static str]) -> (Component, Vec<usize>) {
    let gone = |p: &Port| !p.exists(|f| !without.contains(&f));
    let inputs: Vec<usize> = (0..decl.inputs.len()).filter(|&i| gone(&decl.inputs[i])).collect();
    let outputs: Vec<usize> = (0..decl.outputs.len()).filter(|&p| gone(&decl.outputs[p])).collect();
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
