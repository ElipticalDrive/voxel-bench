//! Types whose parts are members ([`crate::Parts::members`]): a value of several parts, each
//! held as a value of its own with its own stored form (its elements, its size, its fields, its
//! measure, its words and its binding), the variant of the type holding that part alone.
//!
//! The parts each port holds are traced as for any type ([`crate::parts`]). Then each port of
//! such a type stands as its members held ([`expand`]): the port stays in its place, unbound
//! and without a stored form, and one port per member held, named `PORT.PART`, follows the
//! declared ones; a function reading the port reads its members instead, and one writing it writes its
//! members too (the port itself, which nothing reads, is left without a value).
//! The graph alike ([`split`]): an edge of such a type is one edge per member its reader
//! holds (observed as `NAME.PART` where the edge is observed as `NAME`), a graph output one
//! output per member held (`NAME.PART`), an input node one input node
//! per member held (`NAME.PART`, of the member's type, given the fields `PART.FIELD` as `FIELD`
//! and the plain fields its type has). So a node reading a part is given only
//! that member, and a member no node reads is neither fed, stored nor bound. A node's code
//! finds its members by [`crate::Knobs::member_in`] and [`crate::Knobs::member_out`].
use std::cell::RefCell;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::Mutex;

use crate::graph::{End, Graph, INPUT_PORT, InputSpec};
use crate::parts::Held;
use crate::{Component, Library, Need, Port, Read, Write};

/// The name of the member `part` of `port`: `PORT.PART`, one string for each name.
///
/// Each thread keeps the names it was given: the checks ask for them from every core at once,
/// many times a check, and a lock all of them met on every call put them to sleep in turn
/// (hundreds of thousands of times a second). The shared set is asked only for a name new
/// to the thread, so every thread is given the same string.
pub fn name(port: &str, part: &str) -> &'static str {
    static NAMES: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    thread_local! {
        /// The names this thread was given, and the room a name is written in to look it up.
        static OWN: RefCell<(String, HashSet<&'static str>)> = RefCell::default();
    }
    OWN.with_borrow_mut(|(whole, own)| {
        whole.clear();
        let _ = write!(whole, "{port}.{part}");
        if let Some(&n) = own.get(whole.as_str()) {
            return n;
        }
        #[cfg(test)]
        SHARED.set(SHARED.get() + 1);
        let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
        let names = names.get_or_insert_with(HashSet::new);
        let n = names.get(whole.as_str()).copied().unwrap_or_else(|| {
            let n: &'static str = Box::leak(whole.clone().into_boxed_str());
            names.insert(n);
            n
        });
        own.insert(n);
        n
    })
}

#[cfg(test)]
thread_local! {
    /// How many times this thread asked the shared set of names.
    static SHARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The members `port` holds by `bits`, in the order of its parts: (part's index, its name).
fn held(port: &Port, bits: u32) -> Vec<(usize, &'static str)> {
    match &port.parts {
        Some(p) if p.members => p.parts.iter().enumerate().filter(|(k, _)| bits >> k & 1 == 1).map(|(k, t)| (k, t.name)).collect(),
        _ => vec![],
    }
}

/// `decl` (its ports holding the parts `held` says) with each port of a type of members
/// standing as its members held (see the module's doc).
pub(crate) fn expand(decl: &mut Component, held: &Held) {
    // The members pushed are expanded in turn: a member of a type of members stands as its
    // own members held, each member holding the parts held under its name.
    let mut i = 0;
    while i < decl.inputs.len() {
        let members = self::held(&decl.inputs[i], held.input(decl.inputs[i].name));
        if !decl.inputs[i].has_members() {
            i += 1;
            continue;
        }
        let mut at = vec![];
        for (k, _) in members {
            at.push(decl.inputs.len());
            let m = decl.inputs[i].member(k);
            decl.inputs.push(m.holding(held.input(m.name)));
        }
        // Holding no member (nothing bound to it), it stands as declared: needed as it states.
        if at.is_empty() {
            i += 1;
            continue;
        }
        // The members its node is handed (not those only bound, [`asked`]).
        let port = &decl.inputs[i];
        let part = |m: usize| member_part(&decl.inputs[m], port);
        let asked: Vec<usize> = at.iter().copied().filter(|&m| self::asked(&decl.outputs, port, part(m))).collect();
        let p = &mut decl.inputs[i];
        (p.need, p.stored) = (Need::Optional, None);
        for f in &mut decl.functions {
            // A domain over the port is over its one member asked (the items or the extent of
            // that member).
            if let [m] = asked[..] {
                match &mut f.domain {
                    crate::Domain::Items { input } | crate::Domain::Grid(crate::Extent { input, .. }) if *input == i => *input = m,
                    _ => {}
                }
            }
            let reads = std::mem::take(&mut f.reads);
            for r in reads {
                match r {
                    Read::Input { input, how } if input == i => f.reads.extend(asked.iter().map(|&input| Read::Input { input, how })),
                    r => f.reads.push(r),
                }
            }
        }
        i += 1;
    }
    let mut o = 0;
    while o < decl.outputs.len() {
        let members = self::held(&decl.outputs[o], held.output(decl.outputs[o].name));
        if !decl.outputs[o].has_members() {
            o += 1;
            continue;
        }
        let mut at = vec![];
        for (k, _) in members {
            at.push(decl.outputs.len());
            let m = decl.outputs[o].member(k);
            decl.outputs.push(m.holding(held.output(m.name)));
        }
        decl.outputs[o].stored = None;
        for f in &mut decl.functions {
            let writes = std::mem::take(&mut f.writes);
            for w in writes {
                match w {
                    Write::Output { port, how } if port == o => {
                        f.writes.push(w);
                        f.writes.extend(at.iter().map(|&port| Write::Output { port, how }));
                    }
                    w => f.writes.push(w),
                }
            }
        }
        o += 1;
    }
}

/// Per port of a type of members among `ports` (declared, or as [`expand`] left them), each
/// member held (`held` by the port's name): the port's index, the part's name, and the index of
/// the port its member is (none where not expanded).
pub(crate) fn indices(ports: &[Port], held: impl Fn(&str) -> u32) -> Vec<(usize, &'static str, usize)> {
    let mut out = vec![];
    for (i, p) in ports.iter().enumerate() {
        for (_, part) in self::held(p, held(p.name)) {
            if let Some(m) = ports.iter().position(|q| q.name == name(p.name, part)) {
                out.push((i, part, m));
            }
        }
    }
    out
}

/// Whether the node of input `port` (of a type of members) asks its member `part`: it reads
/// it, or an output of `outputs` carries the port (for its readers), or it names no part read.
/// A member held and not asked (brought by an observed edge) is bound, not handed to the node.
pub(crate) fn asked(outputs: &[Port], port: &Port, part: &str) -> bool {
    let heads = || port.reads.iter().map(|r| r.0.split('.').next().unwrap_or(r.0));
    port.reads.is_empty() || outputs.iter().any(|o| o.carries.contains(&port.name)) || heads().any(|h| h == part)
}

/// Per port of a type of members holding one member, to any depth (each member of a member
/// holding one again): the port and the member it stands as (`members` as
/// [`crate::Knobs::members_in`] lists them). A node reads such a port as that member.
pub fn standing(members: &[(usize, &'static str, usize)]) -> Vec<(usize, usize)> {
    let one = |p: usize| match members.iter().filter(|m| m.0 == p).collect::<Vec<_>>()[..] {
        [m] => Some(m.2),
        _ => None,
    };
    let mut out = vec![];
    for p in members.iter().map(|m| m.0).collect::<std::collections::BTreeSet<_>>() {
        let mut at = p;
        while let Some(m) = one(at) {
            at = m;
        }
        if at != p {
            out.push((p, at));
        }
    }
    out
}

/// `graph` (after [`crate::parts::apply`]) with each edge, graph output and input node of a
/// type of members standing as its members held (see the module's doc), and per edge of it the
/// edge of `graph` it is made from.
/// None where nothing is of a type of members (or was split a turn before).
pub(crate) fn split(graph: &Graph, lib: &Library) -> Option<(Graph, Vec<usize>)> {
    let input_port = |node: &str| {
        let ty = whole_type(graph, node)?;
        crate::input::stored_type(lib, ty).ok().filter(Port::has_members)
    };
    // The ports as the parts traced so far declare them: members of members among them.
    let port = |e: &End, out: bool| -> Option<Port> {
        if out && e.port == INPUT_PORT && let Some(p) = input_port(&e.node) {
            return Some(p);
        }
        let spec = graph.nodes.iter().find(|n| n.id == e.node)?;
        let c = crate::parts::component(lib, graph, spec)?;
        let ports = if out { c.outputs } else { c.inputs };
        ports.into_iter().find(|p| p.name == e.port).filter(Port::has_members)
    };
    let mut any = false;
    // The end of the member `part` of the output `e`: of a group, the output it was given.
    // The nodes given to groups read in this turn: read from it on in their stead.
    let mut handed: HashSet<String> = HashSet::new();
    let mut from = |e: &End, part: &str| match input_port(&e.node) {
        _ if let Some(given) = crate::groups::member(graph, &e.node, part) => {
            handed.insert(given.node.clone());
            given.clone()
        }
        Some(_) => End { node: name(&e.node, part).into(), port: INPUT_PORT.into() },
        None => End { node: e.node.clone(), port: name(&e.port, part).into() },
    };
    if graph.groups.is_empty()
        && !graph.inputs.iter().any(|i| input_port(&i.name).is_some())
        && !graph.nodes.iter().any(|n| lib.component(&n.component).is_some_and(|c| c.inputs.iter().chain(&c.outputs).any(Port::has_members)))
    {
        return None;
    }
    let mut g = Graph { edges: vec![], outputs: vec![], inputs: vec![], ..graph.clone() };
    let mut of = vec![];
    for (k, e) in graph.edges.iter().enumerate() {
        // One refused already stays as it is.
        match port(&e.to, false).filter(|_| !graph.refused.contains(&e.to)) {
            Some(p) => {
                any = true;
                for (_, part) in held(&p, graph.held(&e.to.node).input(&e.to.port)) {
                    let to = End { node: e.to.node.clone(), port: name(&e.to.port, part).into() };
                    let observe = e.observe.as_ref().map(|o| name(o, part).to_string());
                    g.edges.push(crate::graph::EdgeSpec { from: from(&e.from, part), to, observe, ..e.clone() });
                    of.push(k);
                }
            }
            None => {
                g.edges.push(e.clone());
                of.push(k);
            }
        }
    }
    for (n, e) in &graph.outputs {
        match port(e, true) {
            Some(p) => {
                any = true;
                // What is asked of it as `PART.SUB` is asked of its member `PART` as `SUB`.
                let asked = graph.asked.iter().find(|(a, _)| a == n).map(|(_, parts)| parts);
                for (_, part) in held(&p, graph.held(&e.node).output(&e.port)) {
                    g.outputs.push((name(n, part).into(), from(e, part)));
                    if let Some(parts) = asked {
                        let sub = parts.iter().filter_map(|a| a.strip_prefix(part)?.strip_prefix('.')).map(String::from).collect();
                        g.asked.push((name(n, part).into(), sub));
                    }
                }
            }
            None => g.outputs.push((n.clone(), e.clone())),
        }
    }
    for spec in &graph.inputs {
        match input_port(&spec.name) {
            Some(p) => {
                any = true;
                // Its knobs, those its parts state and those handed to it, go to the members
                // they act on.
                let knobs: Vec<_> = spec.knobs.iter().copied().chain(crate::input::knobs(&p, &spec.fields)).collect();
                for (k, part) in held(&p, graph.held(&spec.name).output(INPUT_PORT)) {
                    let m = p.member(k);
                    // A field `PART.FIELD` goes to the member `PART` as `FIELD`; a plain one to
                    // each member with a field of its name (or members of its own).
                    let own = m.stored.map_or(&[][..], |s| s.fields);
                    let fields = spec
                        .fields
                        .iter()
                        .filter_map(|(f, v)| match f.strip_prefix(part).and_then(|r| r.strip_prefix('.')) {
                            Some(sub) => Some((sub.to_string(), *v)),
                            None => (!f.contains('.') && (m.has_members() || own.iter().any(|x| x.name == f))).then(|| (f.clone(), *v)),
                        })
                        .collect();
                    let knobs = crate::input::of_member(&knobs, part);
                    let made = InputSpec { name: name(&spec.name, part).into(), ty: m.category_name(), fields, knobs, places: spec.places.clone() };
                    // Made a turn before already, where a group's readers read it too.
                    if !graph.inputs.iter().any(|i| i.name == made.name) {
                        g.inputs.push(made);
                    }
                }
                // A group's member read in this turn: read whole now, split in the next.
                if handed.contains(&spec.name) {
                    g.inputs.push(spec.clone());
                }
            }
            None => g.inputs.push(spec.clone()),
        }
    }
    any.then_some((g, of))
}

/// The name of the type of input node or group `node`.
fn whole_type<'g>(graph: &'g Graph, node: &str) -> Option<&'g str> {
    let input = graph.inputs.iter().find(|i| i.name == node).map(|i| i.ty.as_str());
    input.or_else(|| graph.groups.iter().find(|g| g.name == node).map(|g| g.ty.as_str()))
}

/// Each edge of `graph` from or to a value of a type of members whose other end is of another
/// type, refused as any edge of mismatched types (split, it would name an end that is gone): its
/// input, and why.
fn mismatched(graph: &Graph, lib: &Library) -> Vec<(End, crate::Invalid)> {
    let port = |e: &End, out: bool| -> Option<Port> {
        if out && e.port == INPUT_PORT && let Some(ty) = whole_type(graph, &e.node) {
            return crate::input::stored_type(lib, ty).ok();
        }
        // As declared: holding parts, a port is of the variant of its type holding them.
        let c = lib.component(&graph.nodes.iter().find(|n| n.id == e.node)?.component)?;
        (if out { c.outputs } else { c.inputs }).into_iter().find(|p| p.name == e.port)
    };
    let wrong = |e: &&crate::graph::EdgeSpec| {
        let (from, to) = (port(&e.from, true), port(&e.to, false));
        from.zip(to).filter(|(f, t)| f.ty != t.ty && (f.has_members() || t.has_members()))
            .map(|(f, t)| (e.to.clone(), crate::Invalid::new(graph.edge_said(e), format!(
                "mismatched types: {} carries {}, {} takes {}", graph.end_said(&e.from), f.category_name(), e.to, t.category_name()
            ))))
    };
    graph.edges.iter().filter(|e| !graph.refused.contains(&e.to)).filter_map(|e| wrong(&e)).collect()
}

/// `graph` with what each node's ports hold traced ([`crate::parts::apply`]) and each value of
/// a type of members standing as its members held ([`split`]), in turns: the members are
/// traced as values of their own, and a member that is a type of members is split in the
/// next turn, to any depth. Per edge of the graph given back, the edge of `graph` it is made
/// from. A group ([`crate::groups`]), checked first, is a value of its type whose members are the
/// outputs given it: split, its readers read those, and none is left.
pub fn traced(graph: &Graph, lib: &Library) -> Result<(Graph, Vec<usize>), Vec<crate::Invalid>> {
    crate::compile::unrefused(gathered(graph, lib))
}

/// `graph` as a program compiled of it has it before its inputs are expanded (through the
/// compiler's stages, [`crate::compile::stages`]): an input of a type of members standing as its
/// members held (`NAME.PART`); or what refuses it there, refusals of support aside.
pub fn as_compiled(graph: &Graph, lib: &Library) -> Result<AsCompiled, Vec<crate::Invalid>> {
    through(graph, lib, Through::Members)
}

/// A graph through a prefix of the compiler's stages ([`through`]) with the library its nodes
/// are made of there (the generic parts made for their types among them): one value, the
/// graph never read with another library, nor its stages run again (the nodes a split made
/// are in pieces already).
#[derive(Clone)]
pub struct AsCompiled {
    /// The graph as the stages leave it.
    pub graph: Graph,
    /// The library its nodes are made of there.
    pub library: Library,
}

impl AsCompiled {
    /// What input node `name` holds (its type and the parts of it its readers read) and the
    /// port of that element: a value set at it whole is of that.
    pub fn input_held(&self, name: &str) -> Result<(crate::InputElement, Port), String> {
        let spec = self.graph.inputs.iter().find(|i| i.name == name).ok_or(format!("no input node `{name}`"))?;
        let port = crate::input::stored_type(&self.library, &spec.ty)?;
        let held = self.graph.held(name).output(INPUT_PORT);
        Ok((crate::InputElement::given(&spec.ty, &port, held), port.holding(held)))
    }
}

/// A prefix of the compiler's stages ([`crate::compile::stages`]), by the stage it ends with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Through {
    /// Its generic parts made for the types bound to them, its features traced.
    Features,
    /// Every stage before its inputs are expanded: what each port holds and its members traced.
    Members,
}

/// `graph` through the compiler's stages up to `stage`, with the library its nodes are made of
/// there ([`AsCompiled`]); or what refuses it on the way, refusals of support aside.
pub fn through(graph: &Graph, lib: &Library, stage: Through) -> Result<AsCompiled, Vec<crate::Invalid>> {
    let (graph, lib, refused, lacking) = match stage {
        Through::Features => {
            let f = crate::compile::featured(graph, lib);
            (f.featured, f.lib, f.refused, f.lacking)
        }
        Through::Members => {
            let s = crate::compile::stages(graph, lib, &[]);
            (s.traced, s.lib, s.refused, s.lacking)
        }
    };
    if refused.len() == lacking { Ok(AsCompiled { graph, library: lib.into_owned() }) } else { Err(refused) }
}

/// [`traced`], and what is refused, the checks after it going on: an edge refused stays whole,
/// marked ([`Graph::refused`](field@Graph::refused)).
pub(crate) fn gathered(graph: &Graph, lib: &Library) -> ((Graph, Vec<usize>), Vec<crate::Invalid>) {
    let (graph, mut refused) = crate::groups::checked(graph, lib);
    let graph = &*graph;
    let (mut g, wrong) = crate::parts::gathered(graph, lib);
    refused.extend(wrong);
    for (input, wrong) in mismatched(&g, lib) {
        g.refused.push(input);
        refused.push(wrong);
    }
    let mut of: Vec<usize> = (0..graph.edges.len()).collect();
    while let Some((split, by)) = split(&g, lib) {
        of = by.iter().map(|&k| of[k]).collect();
        let before = std::mem::take(&mut g.held);
        let (turned, wrong) = crate::parts::gathered(&Graph { held: before.clone(), ..split }, lib);
        g = turned;
        // Said a turn before, of it or of the input node it is a member of: not said again.
        let member = |e: &crate::Invalid, r: &crate::Invalid| {
            graph.inputs.iter().any(|i| i.name == r.at) && e.at.strip_prefix(&r.at).is_some_and(|m| m.starts_with('.'))
        };
        let new: Vec<_> = wrong.into_iter().filter(|e| !refused.iter().any(|r| r == e || member(e, r))).collect();
        refused.extend(new);
        // What a turn before found held stays (the ports split then are bound no more).
        for (id, h) in before {
            let now = match g.held.iter_mut().find(|(n, _)| *n == id) {
                Some((_, now)) => now,
                None => {
                    g.held.push((id, Default::default()));
                    &mut g.held.last_mut().expect("pushed").1
                }
            };
            for (list, old) in [(&mut now.inputs, h.inputs), (&mut now.outputs, h.outputs)] {
                for (port, bits) in old {
                    match list.iter_mut().find(|(p, _)| *p == port) {
                        Some((_, b)) => *b |= bits,
                        None => list.push((port, bits)),
                    }
                }
                list.sort();
            }
        }
    }
    g.groups.clear();
    ((g, of), refused)
}

/// The part of `port` (of a type of members) that its member `member` is.
fn member_part<'a>(member: &'a Port, port: &Port) -> &'a str {
    member.name.strip_prefix(port.name).and_then(|r| r.strip_prefix('.')).unwrap_or(member.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_asked_again_and_again_on_threads_asks_the_shared_set_once_a_thread() {
        let on_a_thread = || {
            std::thread::spawn(|| {
                let first = name("asked_on_threads", "member");
                assert!((0..1000).all(|_| std::ptr::eq(name("asked_on_threads", "member"), first)));
                (first as *const str as *const u8 as usize, SHARED.get())
            })
        };
        let (a, b) = (on_a_thread(), on_a_thread());
        let (a, b) = (a.join().unwrap(), b.join().unwrap());
        assert_eq!(a.0, b.0, "every thread is given the same string");
        assert_eq!((a.1, b.1), (1, 1), "each thread asked the shared set once");
        assert_eq!(name("asked_on_threads", "member"), "asked_on_threads.member");
    }
}
