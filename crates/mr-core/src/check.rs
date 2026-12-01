//! Checks of components, each against the reference of its type, through the compiler like
//! any graph (so code of every API is checked where it runs). A component's type is the edge
//! types of its inputs and outputs, port names aside. The check builds one graph: chains of
//! providers (generators first, then references, then any other component, each where the
//! compiler puts it or at the component's placement) make the inputs, which the component and
//! the reference both read; each stored output of the two is compared
//! element by element, and each open output (or stored one whose type has a probe) is first
//! turned into stored values by a probe of its type, placed with the node it probes. The result is a degree of ideal-ness: the share
//! of elements equal over sampled seeds and frames and, for the others, their differences in
//! the type's own measure ([`crate::Element::MEASURE`]: kinds such as a wrong cell told apart
//! from rounding steps, how many of each and how far), never pass or fail, no tolerance. A reference is first
//! trusted through its known answers ([`crate::known`]); one with none, or one failing, is
//! untrusted, and nothing is scored against it. Every combination of the modes its knobs declare
//! is checked ([`crate::KnobDecl::modes`]), each input sampled inside the regions it accepts in
//! that mode ([`crate::Port::within`]) by providers stating they stay inside them; alike with
//! and without each feature its ports exist only with ([`crate::features`]: without it, mode
//! `without`, every output of the graph supporting it leaves it out). A node
//! whose type lets it be iterated (an output of emitted items of an input's type it runs over
//! as items) runs with that edge closed, it and its reference each to the end of their rounds,
//! and what the rounds leave is compared.
use std::any::TypeId;
use std::collections::HashMap;

use crate::{
    ApiType, Component, Difference, Domain, Element, Library, Measure, Mode, Need, Out, Region, Options, Program, Standing, Stored, Write,
    graph::{EdgeSpec, End, Graph, NodeSpec},
};

/// What a check samples: each seed is set on every node declaring a knob `seed`, and the
/// graph runs `frames` frames (every value, sizes among them, given by providers).
#[derive(Clone, Debug)]
pub struct Sampling {
    pub seeds: Vec<u32>,
    pub frames: usize,
}

impl Default for Sampling {
    fn default() -> Sampling {
        Sampling { seeds: vec![1, 2, 3], frames: 4 }
    }
}

/// The element of a contract's output ([`Standing::Contract`]): one value probed, 0 where it keeps
/// its edge type's contract, else the code of the breach, which the edge type's test states.
/// Its measure has one kind, a breach, whatever the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Breach(pub u32);

impl Breach {
    fn differ(a: &Breach, b: &Breach) -> Vec<Difference> {
        if a == b { vec![] } else { vec![Difference { kind: "breach", steps: None }] }
    }
}

impl Element for Breach {
    const WORDS: usize = 1;
    const TYPES: &'static [ApiType] = &[];
    /// An unsigned 32-bit integer, which every API holding words has.
    const SHARED: Option<&'static str> = Some("u32");
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(self.0);
    }
    #[inline]
    fn read(words: &[u32]) -> Breach {
        Breach(words[0])
    }
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(Breach::differ);
}

/// One component checked at one placement.
#[derive(Clone, Debug)]
pub struct Score {
    pub component: String,
    pub reference: String,
    /// The API and device it ran on.
    pub placement: String,
    /// The mode of each of its knobs declaring modes it ran in (knob, mode); every other knob
    /// at its default.
    pub modes: Vec<(&'static str, &'static str)>,
    /// The regions its inputs were sampled inside (input, region), as it states for those
    /// modes; any other input sampled anywhere.
    pub regions: Vec<(&'static str, &'static str)>,
    /// Its ideal-ness, or why it could not be checked there (no graph of it compiles, or a
    /// run failed).
    pub outcome: Result<Ideal, String>,
}

/// How near a component came to its reference.
#[derive(Clone, Debug, Default)]
pub struct Ideal {
    pub equal: usize,
    pub total: usize,
    /// Where the first difference was: output, seed, frame and element.
    pub first_difference: Option<String>,
    /// Per output: how its elements compared.
    pub outputs: Vec<Compared>,
    /// Only the open functions ran at the placement (the node could not be placed there
    /// whole); its other functions ran where the compiler put them.
    pub open_only: bool,
    /// What fed the inputs: the providing nodes' components, with the API where placed.
    pub fed: Vec<String>,
    /// The devices with names of their own it ran on ([`Program::device_names`]).
    pub devices: Vec<String>,
}

impl Ideal {
    /// The share of elements equal to the reference's, 1 when nothing was compared.
    pub fn fraction(&self) -> f64 {
        if self.total == 0 { 1.0 } else { self.equal as f64 / self.total as f64 }
    }
}

/// The kind of difference of an element one side has and the other has not.
pub const MISSING: &str = "missing";

/// How one output's elements compared with the reference's, over every seed and frame: how
/// many are equal, and the others' differences in the measure its type states. Elements whose
/// words differ but which the measure finds no difference in count as equal; a type stating no
/// measure is compared for equality only.
#[derive(Clone, Debug)]
pub struct Compared {
    pub output: String,
    measure: Option<Measure>,
    words: usize,
    pub equal: usize,
    pub total: usize,
    /// The differences found, per kind in the order first met.
    pub kinds: Vec<Kind>,
}

/// The differences of one kind: how many elements differ so, and for a kind counted in steps
/// how far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    pub name: &'static str,
    pub count: usize,
    /// For a kind counted in steps, how many differ by a number of steps with `k` significant
    /// bits, at index `k`: 0 steps, 1, 2 to 3, 4 to 7, and so on; empty for other kinds.
    pub steps: Vec<usize>,
    pub largest: Option<u64>,
}

impl Compared {
    /// An output of the stored type `stored`, nothing compared yet.
    pub fn new(output: &str, stored: &Stored) -> Compared {
        Compared { output: output.into(), measure: stored.measure, words: stored.words.max(1), equal: 0, total: 0, kinds: vec![] }
    }

    /// Whether its type states a measure.
    pub fn measured(&self) -> bool {
        self.measure.is_some()
    }

    /// The differences of kind `name` found, if any.
    pub fn kind(&self, name: &str) -> Option<&Kind> {
        self.kinds.iter().find(|k| k.name == name)
    }

    /// Compares one frame's elements, `ours` against `theirs`; gives the index of the first
    /// that differs, if any.
    pub fn add(&mut self, ours: &[u32], theirs: &[u32]) -> Option<usize> {
        let (a, b) = (ours.chunks(self.words), theirs.chunks(self.words));
        let (both, n) = (a.len().min(b.len()), a.len().max(b.len()));
        let mut first = None;
        let mut equal = 0;
        for (i, (x, y)) in a.zip(b).enumerate() {
            let differences = match self.measure {
                _ if x == y => vec![],
                Some(m) => m(x, y),
                None => vec![Difference { kind: "unequal", steps: None }],
            };
            if differences.is_empty() {
                equal += 1;
                continue;
            }
            first.get_or_insert(i);
            for d in differences {
                self.note(d);
            }
        }
        for i in both..n {
            first.get_or_insert(i);
            self.note(Difference { kind: MISSING, steps: None });
        }
        self.equal += equal;
        self.total += n;
        first
    }

    fn note(&mut self, d: Difference) {
        let k = match self.kinds.iter().position(|k| k.name == d.kind) {
            Some(k) => k,
            None => {
                self.kinds.push(Kind { name: d.kind, count: 0, steps: vec![], largest: None });
                self.kinds.len() - 1
            }
        };
        let kind = &mut self.kinds[k];
        kind.count += 1;
        if let Some(steps) = d.steps {
            let bits = (u64::BITS - steps.leading_zeros()) as usize;
            if kind.steps.len() <= bits {
                kind.steps.resize(bits + 1, 0);
            }
            kind.steps[bits] += 1;
            kind.largest = Some(kind.largest.map_or(steps, |l| l.max(steps)));
        }
    }
}

impl std::fmt::Display for Compared {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}: ", self.output)?;
        if !self.measured() {
            return write!(f, "equality only, {} of {} differ", self.total - self.equal, self.total);
        }
        if self.kinds.is_empty() {
            return write!(f, "all {} equal", self.total);
        }
        let kinds: Vec<String> = self
            .kinds
            .iter()
            .map(|k| {
                let Some(largest) = k.largest else { return format!("{} {}", k.name, k.count) };
                let by: Vec<String> = k
                    .steps
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| **n > 0)
                    .map(|(bits, n)| match bits {
                        0 | 1 => format!("{n} by {bits}"),
                        _ => format!("{n} by {}-{}", 1u64 << (bits - 1), (1u64 << bits) - 1),
                    })
                    .collect();
                format!("{} {} ({} steps; largest {largest})", k.name, k.count, by.join(", "))
            })
            .collect();
        write!(f, "{} of {} differ: {}", self.total - self.equal, self.total, kinds.join(", "))
    }
}

impl std::fmt::Display for Score {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} vs {} ({}", self.component, self.reference, self.placement)?;
        for (knob, mode) in &self.modes {
            write!(f, "; {knob} {mode}")?;
        }
        for (input, region) in &self.regions {
            write!(f, "; {input} {region}")?;
        }
        write!(f, "): ")?;
        match &self.outcome {
            Ok(i) => {
                if i.open_only {
                    write!(f, "open functions only, ")?;
                }
                write!(f, "{:.4} % ({} of {})", 100.0 * i.fraction(), i.equal, i.total)?;
                for c in i.outputs.iter().filter(|c| c.equal < c.total || !c.measured()) {
                    write!(f, "; {c}")?;
                }
                if let Some(d) = &i.first_difference {
                    write!(f, "; first difference {d}")?;
                }
                if i.fed.is_empty() {
                    write!(f, "; fed by nothing")
                } else {
                    write!(f, "; fed by {}", i.fed.join(", "))
                }
            }
            Err(e) => write!(f, "not checked: {e}"),
        }
    }
}

/// Ports' carried types, sorted.
fn sorted(ports: &[crate::Port]) -> Vec<TypeId> {
    let mut t: Vec<TypeId> = ports.iter().map(|p| p.ty).collect();
    t.sort();
    t
}

/// A component's type: its inputs' and outputs' carried types, each sorted.
fn kind(c: &Component) -> (Vec<TypeId>, Vec<TypeId>) {
    (sorted(&c.inputs), sorted(&c.outputs))
}

/// Whether reference `r` of `c` probes the contract of a source's outputs: `c` has no inputs
/// and `r` takes its outputs (see [`reference_of`]).
fn probes_contract(c: &Component, r: &Component) -> bool {
    c.inputs.is_empty() && kind(r) != kind(c)
}

/// The port of `to` that pairs with port `i` of `from`: the k-th of its type in both.
fn paired(from: &[crate::Port], i: usize, to: &[crate::Port]) -> usize {
    let ty = from[i].ty;
    let k = from[..i].iter().filter(|p| p.ty == ty).count();
    to.iter().enumerate().filter(|(_, p)| p.ty == ty).nth(k).expect("same type, same ports").0
}

/// The iterated edges `c`'s type lets it close on itself, as (output, input) pairs: an output one
/// of its functions writes as emitted items, bound back to an input of the same carried type
/// that one of its functions runs over as items (the k-th such output with the k-th such input
/// of its type). Declared facts alone decide it; a check runs the node with each closed, to the
/// end of the rounds: such an output is the node's own choice of each round's work and is not
/// compared, its other outputs are compared as the rounds leave them.
fn iterations(c: &Component) -> Vec<(usize, usize)> {
    let emitted = |o: usize| c.functions.iter().any(|f| f.writes.iter().any(|w| matches!(w, Write::Output { port, how: Out::Emit } if *port == o)));
    let over = |i: usize| c.functions.iter().any(|f| f.domain == Domain::Items { input: i });
    let mut used = vec![];
    let mut pairs = vec![];
    for o in (0..c.outputs.len()).filter(|&o| emitted(o)) {
        if let Some(i) = (0..c.inputs.len()).find(|&i| c.inputs[i].ty == c.outputs[o].ty && over(i) && !used.contains(&i)) {
            used.push(i);
            pairs.push((o, i));
        }
    }
    pairs
}

/// Every component of the library with its name.
pub(crate) fn components(lib: &Library) -> Vec<(&'static str, Component)> {
    lib.components.iter().map(|(n, f)| (*n, f())).collect()
}

/// The reference of `c`'s type, if the library has one. A source (no inputs) has nothing to be
/// compared with: its type's reference is a [`Standing::Contract`] taking its outputs as its
/// inputs; it is never compared with another's output.
pub fn reference_of(lib: &Library, c: &Component) -> Option<&'static str> {
    let parts = components(lib);
    let same = parts.iter().find(|(_, r)| matches!(r.standing, Standing::Reference | Standing::Contract) && kind(r) == kind(c));
    let contract = || parts.iter().find(|(_, r)| r.standing == Standing::Contract && c.inputs.is_empty() && sorted(&r.inputs) == sorted(&c.outputs));
    same.or_else(contract).map(|(n, _)| *n)
}

/// Checks every technique of the library whose type has a reference, at every placement its
/// code offers; and lists the techniques no reference covers.
pub fn check_all(lib: &Library, sampling: &Sampling) -> (Vec<Score>, Vec<&'static str>) {
    let mut scores = vec![];
    let mut uncovered = vec![];
    for (name, c) in components(lib) {
        if c.standing != Standing::Technique {
            continue;
        }
        if reference_of(lib, &c).is_some() {
            scores.extend(check(lib, name, sampling));
        } else {
            uncovered.push(name);
        }
    }
    (scores, uncovered)
}

/// A node with the knobs it gets: `seed` where declared.
pub(crate) fn node(id: &str, component: &str, c: &Component, kernel: Option<&str>, api: Option<&str>, seed: u32) -> NodeSpec {
    NodeSpec {
        id: id.into(),
        component: component.into(),
        knobs: c.knobs.iter().filter(|k| k.name == "seed").map(|k| (k.name.into(), seed as f64)).collect(),
        kernel: kernel.map(Into::into),
        api: api.map(Into::into),
        on: vec![],
    }
}

pub(crate) fn edge(from: (&str, &str), to: (&str, &str)) -> EdgeSpec {
    EdgeSpec {
        from: End { node: from.0.into(), port: from.1.into() },
        to: End { node: to.0.into(), port: to.1.into() },
        fuse: None,
        iterated: false,
        late: false,
        asynchronous: false,
        knobs: vec![],
        gates: vec![],
        observe: None,
    }
}

/// Where a check puts the component: a kernel (`None`: the default one) and an API.
#[derive(Clone)]
pub(crate) struct Place {
    pub(crate) kernel: Option<(String, String)>,
    pub(crate) api: &'static str,
    shown: String,
}

/// Every placement `c`'s code offers: each API it has code for, on each device that API
/// reaches.
pub(crate) fn placements(lib: &Library, c: &Component) -> Vec<Place> {
    let mut apis: Vec<&'static str> = vec![];
    for f in &c.functions {
        for a in &f.apis {
            if !apis.contains(a) {
                apis.push(a);
            }
        }
    }
    let mut out = vec![];
    for (name, decl) in &lib.apis {
        if !apis.contains(name) {
            continue;
        }
        for reach in (decl.reaches)() {
            let kernel = (!reach.host).then(|| (format!("k_{}", reach.device), reach.device.to_string()));
            out.push(Place { kernel, api: name, shown: format!("{name} on {}", reach.device) });
        }
    }
    out
}

/// At most this many ways of providing one type, and of feeding one provider's inputs.
const WAYS: usize = 64;

/// A fragment of graph providing a value: its nodes and edges, and the node and port giving it.
type Way = (Graph, String, &'static str);

/// Every way of providing `ty` inside each of `inside` to a node at `place`, at most `depth`
/// nodes deep, in the order to try: only providers whose output states it stays inside them
/// (with the knobs it is set so), and by provider (generators, then references, then any other component but probes), each
/// left to the compiler, then at `place`; a provider's inputs provided the same way (so a chain
/// can sit wholly at `place`, as when a consumer there calls its input's open functions, which
/// call theirs). Ways of different providers alternate, so a cap keeps every provider.
fn providers(lib: &Library, ty: TypeId, inside: &[Region], place: &Place, depth: usize, seed: u32) -> Vec<Way> {
    ways_of(&components(lib), ty, inside, place, depth, seed, &mut HashMap::new())
}

/// The knobs a provider's output `port` is set with to stay inside each of `inside`, or `None`
/// when it states no way to stay inside one of them.
pub(crate) fn staying(port: &crate::Port, inside: &[Region]) -> Option<Vec<(String, f64)>> {
    let mut knobs = vec![];
    for r in inside {
        let w = port.within.iter().find(|w| w.region == *r)?;
        knobs.extend(w.when.iter().map(|(k, v)| (k.to_string(), *v)));
    }
    Some(knobs)
}

/// [`providers`] over the library's `parts`, the ways found per type, regions and depth kept in
/// `known` (a provider's own inputs sampled anywhere).
#[allow(clippy::type_complexity)]
fn ways_of(parts: &[(&'static str, Component)], ty: TypeId, inside: &[Region], place: &Place, depth: usize, seed: u32, known: &mut HashMap<(TypeId, Vec<&'static str>, usize), Vec<Way>>) -> Vec<Way> {
    if depth == 0 {
        return vec![];
    }
    let key = (ty, inside.iter().map(|r| r.name).collect::<Vec<_>>(), depth);
    if let Some(ways) = known.get(&key) {
        return ways.clone();
    }
    let kernel = place.kernel.as_ref().map(|(k, _)| k.as_str());
    let mut per: Vec<Vec<Way>> = vec![];
    for standing in [Standing::Generator, Standing::Reference, Standing::Technique] {
        for (name, c) in parts {
            if c.standing != standing {
                continue;
            }
            let Some(p) = c.outputs.iter().position(|o| o.ty == ty) else { continue };
            let Some(stay) = staying(&c.outputs[p], inside) else { continue };
            for (k, api) in [(None, None), (kernel, Some(place.api))] {
                let mut base = Graph::default();
                base.nodes.push(node("p", name, c, k, api, seed));
                base.nodes[0].knobs.extend(stay.iter().cloned());
                let mut all = vec![base];
                let mut fed = true;
                for (i, input) in c.inputs.iter().enumerate() {
                    let ways = ways_of(parts, input.ty, &[], place, depth - 1, seed, known);
                    if ways.is_empty() {
                        if input.need == Need::Always {
                            fed = false;
                            break;
                        }
                        continue;
                    }
                    let mut next = vec![];
                    'all: for g in &all {
                        for (w, (way, id, port)) in ways.iter().enumerate() {
                            if next.len() == WAYS {
                                break 'all;
                            }
                            let mut g = g.clone();
                            let from = splice(&mut g, way, &format!("i{i}w{w}_"), id);
                            g.edges.push(edge((&from, port), ("p", input.name)));
                            next.push(g);
                        }
                    }
                    all = next;
                }
                if fed {
                    per.push(all.into_iter().map(|g| (g, "p".to_string(), c.outputs[p].name)).collect());
                }
            }
        }
    }
    // Alternate: the first way of each provider, then the second of each, and so on.
    let mut out = vec![];
    let mut rest: Vec<std::vec::IntoIter<Way>> = per.into_iter().map(Vec::into_iter).collect();
    while out.len() < WAYS && !rest.is_empty() {
        rest.retain_mut(|ways| match ways.next() {
            Some(w) if out.len() < WAYS => {
                out.push(w);
                true
            }
            _ => false,
        });
    }
    known.insert(key, out.clone());
    out
}

/// Copies `way`'s nodes and edges into `g`, their ids prefixed; gives the id of its node `id`.
fn splice(g: &mut Graph, way: &Graph, prefix: &str, id: &str) -> String {
    let renamed = |s: &str| format!("{prefix}{s}");
    for n in &way.nodes {
        let mut n = n.clone();
        n.id = renamed(&n.id);
        g.nodes.push(n);
    }
    for e in &way.edges {
        let mut e = e.clone();
        e.from.node = renamed(&e.from.node);
        e.to.node = renamed(&e.to.node);
        g.edges.push(e);
    }
    renamed(id)
}

/// The graphs comparing `name` (node `c`) with `reference` (node `r`) at `place` for one seed,
/// in the order to try; outputs named `PORT` and `PORT~reference`. With `whole` the node is
/// placed there; without, only the probes of its open outputs are (so its open functions run
/// there, compiled into the probes' code) and the node goes where the compiler puts it.
#[allow(clippy::too_many_arguments)]
fn graphs(lib: &Library, name: &str, c: &Component, reference: &str, r: &Component, place: &Place, seed: u32, whole: bool, modes: &[(&'static str, Mode)]) -> Result<Candidates, String> {
    if probes_contract(c, r) {
        return Ok(Candidates { sets: contract_graphs(name, c, reference, r, place, whole, modes).into_iter().map(|g| (g, vec![])).collect() });
    }
    let kernel = place.kernel.as_ref().map(|(k, _)| k.as_str());
    let mut base = Graph::default();
    if let Some((k, d)) = &place.kernel {
        base.kernels.push((k.clone(), vec![d.clone()]));
    }
    if whole {
        base.nodes.push(node("c", name, c, kernel, Some(place.api), seed));
    } else {
        base.nodes.push(node("c", name, c, None, None, seed));
    }
    base.nodes[0].knobs.extend(knob_modes(c, modes));
    base.nodes.push(node("r", reference, r, None, None, seed));
    // Each node's own iterated edges closed: run to the end of the rounds, what they leave is
    // compared; the outputs fed back are each round's work, the node's own choice, not compared.
    let (ci, ri) = (iterations(c), iterations(r));
    for (who, n, pairs) in [("c", c, &ci), ("r", r, &ri)] {
        for &(o, i) in pairs {
            let mut e = edge((who, n.outputs[o].name), (who, n.inputs[i].name));
            e.iterated = true;
            base.edges.push(e);
        }
    }
    // Outputs: through a probe of their type at each node where the library has one (open
    // ones must have one; a stored type's probe judges what its contract leaves free, such as
    // order), stored ones without a probe directly.
    for (o, port) in c.outputs.iter().enumerate() {
        let rk = paired(&c.outputs, o, &r.outputs);
        if ci.iter().any(|&(k, _)| k == o) || ri.iter().any(|&(k, _)| k == rk) {
            continue;
        }
        let ro = r.outputs[rk].name;
        // A probe of the type: one input of it; its other inputs fed by providers.
        let probe = components(lib).into_iter().find(|(_, p)| p.standing == Standing::Probe && p.inputs.iter().filter(|i| i.ty == port.ty).count() == 1);
        if port.stored.is_some() && probe.is_none() {
            base.outputs.push((port.name.into(), End { node: "c".into(), port: port.name.into() }));
            base.outputs.push((format!("{}~reference", port.name), End { node: "r".into(), port: ro.into() }));
            continue;
        }
        let (probe, pc) = probe.ok_or(format!("no probe of {}", port.ty_name))?;
        let probed = pc.inputs.iter().position(|i| i.ty == port.ty).expect("found by it");
        for (who, from, kernel, api) in [("c", port.name, kernel, Some(place.api)), ("r", ro, None, None)] {
            let id = format!("probe_{who}_{o}");
            base.nodes.push(node(&id, probe, &pc, kernel, api, seed));
            base.edges.push(edge((who, from), (&id, pc.inputs[probed].name)));
            for (i, input) in pc.inputs.iter().enumerate().filter(|&(i, _)| i != probed) {
                let Some((way, at, port)) = providers(lib, input.ty, &[], place, 3, seed).into_iter().next() else {
                    if input.need == Need::Always {
                        return Err(format!("nothing provides {} to the probe {probe}", input.ty_name));
                    }
                    continue;
                };
                let from = splice(&mut base, &way, &format!("q{o}{who}{i}_"), &at);
                base.edges.push(edge((&from, port), (&id, input.name)));
            }
            for out in &pc.outputs {
                let shown = if who == "c" { format!("{}.{}", port.name, out.name) } else { format!("{}.{}~reference", port.name, out.name) };
                base.outputs.push((shown, End { node: id.clone(), port: out.name.into() }));
            }
        }
    }
    // Inputs: each fed once, read by both; every way of feeding them tried in turn.
    let mut feeds = vec![];
    for (i, input) in c.inputs.iter().enumerate() {
        let ri = r.inputs[paired(&c.inputs, i, &r.inputs)].name;
        let inside = regions(c, modes, i);
        let ways = providers(lib, input.ty, &inside, place, 3, seed);
        if ways.is_empty() {
            if input.need == Need::Always {
                let names: Vec<&str> = inside.iter().map(|r| r.name).collect();
                return Err(format!("nothing provides {}{}", input.ty_name, if names.is_empty() { String::new() } else { format!(" inside {}", names.join(", ")) }));
            }
            continue;
        }
        feeds.push(Feed { input: i, c: input.name, r: ri, ways });
    }
    Ok(Candidates { sets: vec![(base, feeds)] })
}

/// One input's ways of being fed: input `input` of `c` (port `c`), port `r` of the reference.
struct Feed {
    input: usize,
    c: &'static str,
    r: &'static str,
    ways: Vec<Way>,
}

/// The graphs of a check in the order to try, made one at a time when asked (every combination
/// of ways of feeding several inputs is too many to hold): per base graph, each combination of
/// its feeds' ways, the last feed's way changing fastest.
struct Candidates {
    sets: Vec<(Graph, Vec<Feed>)>,
}

impl Candidates {
    fn len(&self) -> usize {
        self.sets.iter().map(|(_, feeds)| feeds.iter().map(|f| f.ways.len()).product::<usize>()).sum()
    }

    fn extend(&mut self, other: Candidates) {
        self.sets.extend(other.sets);
    }

    /// The `k`-th graph.
    fn graph(&self, mut k: usize) -> Graph {
        for (base, feeds) in &self.sets {
            let n: usize = feeds.iter().map(|f| f.ways.len()).product();
            if k >= n {
                k -= n;
                continue;
            }
            let mut picks = vec![0; feeds.len()];
            for (f, feed) in feeds.iter().enumerate().rev() {
                picks[f] = k % feed.ways.len();
                k /= feed.ways.len();
            }
            let mut g = base.clone();
            for (feed, &w) in feeds.iter().zip(&picks) {
                let (way, id, port) = &feed.ways[w];
                let from = splice(&mut g, way, &format!("i{}w{w}_", feed.input), id);
                g.edges.push(edge((&from, port), ("c", feed.c)));
                g.edges.push(edge((&from, port), ("r", feed.r)));
            }
            return g;
        }
        panic!("no graph {k}")
    }
}

/// The graphs probing the contract of source `name` (node `c`, with `modes`) by reference
/// `reference` (node `r`) reading its outputs, at `place`, in the order to try; outputs are
/// `r`'s. With `whole` the source is placed there, `r` with it (as a probe) or where the
/// compiler puts it; without, only `r` is placed there (so open functions run there).
fn contract_graphs(name: &str, c: &Component, reference: &str, r: &Component, place: &Place, whole: bool, modes: &[(&'static str, Mode)]) -> Vec<Graph> {
    let kernel = place.kernel.as_ref().map(|(k, _)| k.as_str());
    let at = (kernel, Some(place.api));
    let ways = if whole { vec![(at, at), (at, (None, None))] } else { vec![((None, None), at)] };
    ways.into_iter()
        .map(|((ck, ca), (rk, ra))| {
            let mut g = Graph::default();
            if let Some((k, d)) = &place.kernel {
                g.kernels.push((k.clone(), vec![d.clone()]));
            }
            g.nodes.push(node("c", name, c, ck, ca, 0));
            g.nodes[0].knobs.extend(knob_modes(c, modes));
            g.nodes.push(node("r", reference, r, rk, ra, 0));
            for (o, port) in c.outputs.iter().enumerate() {
                g.edges.push(edge(("c", port.name), ("r", r.inputs[paired(&c.outputs, o, &r.inputs)].name)));
            }
            for port in &r.outputs {
                g.outputs.push((port.name.into(), End { node: "r".into(), port: port.name.into() }));
            }
            g
        })
        .collect()
}

/// Checks component `name` against its type's reference at every placement its code offers,
/// once the reference's known answers passed (else one score saying why it is untrusted).
pub fn check(lib: &Library, name: &str, sampling: &Sampling) -> Vec<Score> {
    let c = lib.component(name).unwrap_or_else(|| panic!("no component `{name}`"));
    let Some(reference) = reference_of(lib, &c) else {
        return vec![Score { component: name.into(), reference: "-".into(), placement: "-".into(), modes: vec![], regions: vec![], outcome: Err("no reference of its type".into()) }];
    };
    let r = lib.component(reference).expect("listed");
    // Nothing is scored against a reference before its known answers passed in this run.
    if let Err(e) = crate::known::trust(&r) {
        return vec![Score { component: name.into(), reference: reference.into(), placement: "-".into(), modes: vec![], regions: vec![], outcome: Err(format!("its reference is untrusted: {e}")) }];
    }
    let mut scores = vec![];
    for modes in mode_sets(&c) {
        for place in placements(lib, &c) {
            scores.push(Score {
                component: name.into(),
                reference: reference.into(),
                placement: place.shown.clone(),
                modes: modes.iter().map(|(k, m)| (*k, m.name)).collect(),
                regions: c.inputs.iter().enumerate().flat_map(|(i, p)| regions(&c, &modes, i).into_iter().map(|r| (p.name, r.name))).collect(),
                outcome: check_at(lib, name, &c, reference, &r, &place, sampling, &modes),
            });
        }
    }
    scores
}

/// The regions input `i` of `c` accepts only values inside, made with `modes` (other knobs at
/// their defaults).
pub(crate) fn regions(c: &Component, modes: &[(&'static str, Mode)], i: usize) -> Vec<Region> {
    let set: Vec<(&str, f64)> = modes.iter().map(|(k, m)| (*k, m.value)).collect();
    let default = |k: &str| c.knobs.iter().find(|d| d.name == k).map_or(f64::NAN, |d| d.default);
    c.inputs[i].within.iter().filter(|w| w.holds(&set, default)).map(|w| w.region).collect()
}

/// Every combination of the modes `c`'s knobs declare, one mode per such knob (one empty
/// combination when none declares any); each with and without each feature a port of `c`
/// exists only with (without: the feature's name, mode `without`; with: not named).
fn mode_sets(c: &Component) -> Vec<Vec<(&'static str, Mode)>> {
    let mut sets = vec![vec![]];
    for k in c.knobs.iter().filter(|k| !k.modes.is_empty()) {
        sets = sets.into_iter().flat_map(|set: Vec<(&'static str, Mode)>| k.modes.iter().map(move |m| set.iter().copied().chain([(k.name, *m)]).collect())).collect();
    }
    let mut features: Vec<&'static str> = c.inputs.iter().chain(&c.outputs).filter_map(|p| p.only_with).map(|f| f.name).collect();
    features.sort();
    features.dedup();
    for f in features {
        const WITHOUT: Mode = Mode { value: 0.0, name: "without" };
        sets = sets.into_iter().flat_map(|set: Vec<(&'static str, Mode)>| [set.clone(), set.into_iter().chain([(f, WITHOUT)]).collect()]).collect();
    }
    sets
}

/// The knob settings among `modes` (the others are features left out).
fn knob_modes(c: &Component, modes: &[(&'static str, Mode)]) -> Vec<(String, f64)> {
    modes.iter().filter(|(k, _)| c.knobs.iter().any(|d| d.name == *k)).map(|(k, m)| (k.to_string(), m.value)).collect()
}

/// `g` with every feature among `modes` that is no knob of `c` left out at each output
/// supporting it.
fn left_out(lib: &Library, c: &Component, modes: &[(&'static str, Mode)], mut g: Graph) -> Graph {
    let off: Vec<&str> = modes.iter().filter(|(k, _)| !c.knobs.iter().any(|d| d.name == *k)).map(|(k, _)| *k).collect();
    if off.is_empty() {
        return g;
    }
    if let Ok((_, report)) = crate::features::apply(&g, lib) {
        for s in report {
            for f in s.supported.iter().filter(|f| off.contains(f)) {
                g.set_output_knob(&s.output, f, 0.0);
            }
        }
    }
    g
}

#[allow(clippy::too_many_arguments)]
fn check_at(lib: &Library, name: &str, c: &Component, reference: &str, r: &Component, place: &Place, sampling: &Sampling, modes: &[(&'static str, Mode)]) -> Result<Ideal, String> {
    let options = Options { fuse: false, ..Options::default() };
    let mut ideal = Ideal::default();
    // The way of feeding found for the first seed is kept for the others.
    let mut way = None;
    let open = c.outputs.iter().any(|o| o.stored.is_none());
    let contract = probes_contract(c, r);
    for &seed in &sampling.seeds {
        let mut candidates = graphs(lib, name, c, reference, r, place, seed, true, modes)?;
        let whole = candidates.len();
        if open {
            candidates.extend(graphs(lib, name, c, reference, r, place, seed, false, modes)?);
        }
        let mut refusals = vec![];
        let mut program = None;
        let ks = match way {
            Some(w) => w..w + 1,
            None => 0..candidates.len(),
        };
        for k in ks {
            let g = &left_out(lib, c, modes, candidates.graph(k));
            match Program::compile_with(g, lib, options) {
                Ok(p) => {
                    way = Some(k);
                    // Providers' ids start with their input's prefix, `i`.
                    ideal.fed = g
                        .nodes
                        .iter()
                        .filter(|n| n.id.starts_with('i'))
                        .map(|n| match &n.api {
                            Some(api) => format!("{} ({api})", n.component),
                            None => n.component.clone(),
                        })
                        .collect();
                    ideal.open_only = k >= whole;
                    ideal.devices = p.device_names();
                    program = Some(p);
                    break;
                }
                Err(e) => refusals.push(e.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ")),
            }
        }
        let Some(mut p) = program else {
            return Err(refusals.first().cloned().unwrap_or_else(|| "no graph to try".into()));
        };
        for frame in 0..sampling.frames {
            let outputs = p
                .frame_stored()
                .map_err(|f| format!("seed {seed}, frame {frame}: a run failed: {f}"))?;
            for (out, words, stored) in &outputs {
                // A contract is kept where an element is zero words.
                let kept;
                let theirs = if contract {
                    kept = vec![0; words.len()];
                    &kept
                } else {
                    let Some((_, theirs, _)) = outputs.iter().find(|(n, ..)| *n == format!("{out}~reference")) else { continue };
                    theirs
                };
                let at = match ideal.outputs.iter().position(|c| c.output == *out) {
                    Some(k) => k,
                    None => {
                        ideal.outputs.push(Compared::new(out, stored));
                        ideal.outputs.len() - 1
                    }
                };
                let c = &mut ideal.outputs[at];
                let (equal, total) = (c.equal, c.total);
                let first = c.add(words, theirs);
                if let Some(i) = first
                    && ideal.first_difference.is_none()
                {
                    let size = stored.words.max(1);
                    let element = |w: &Vec<u32>| w.chunks(size).nth(i).map_or("none".into(), |e| format!("{e:?}"));
                    ideal.first_difference = Some(format!("{out}, seed {seed}, frame {frame}, element {i}: {} vs {}", element(words), element(theirs)));
                }
                ideal.equal += c.equal - equal;
                ideal.total += c.total - total;
            }
        }
    }
    Ok(ideal)
}
