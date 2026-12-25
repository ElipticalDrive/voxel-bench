//! Parts in lockstep: where an asynchronous edge between two parts the scheduler runs makes no
//! difference to any value, its two parts are one, the edge an ordinary one inside it.
//!
//! Two parts are in lockstep where the reading one has work only when the writing one finished
//! a value, and each such value is one run of it: nothing else ever gives it anything new, what
//! it gives depends on that value alone, and nothing but it takes the writing part's values. Then
//! running the reader directly after the writer, in the writer's run, gives for each value the
//! writer makes the very value the two parts apart give for it, in the same order. What two parts
//! apart may give besides are values made of no value at all (the reader run before one was
//! there, on its input's empty value): whether and how often that happens is the schedule's, so
//! no value is owed to it, and in lockstep it does not happen.
//!
//! Which parts in lockstep are merged is a compile-time option ([`Merge`]): none; those on the
//! cores of one unit (the default: a placement the program states is kept, each unit a domain of
//! control of its own); or those on units of one machine too, which one compiled part holds, each
//! node still running on its unit's cores, only that the two parts run at once lost. Units of two
//! machines meet only through gates, which stay apart. A writing part that makes outputs stays
//! apart too: the caller takes them at its own pace.
//!
//! [`apart`] is the whole rule, read from the structure and from what its nodes state of themselves
//! before anything is compiled. The structure is split again with the edges it lets go made
//! ordinary ([`crate::asynchronous`]), so whatever holds within a part (order, placement, the rules
//! of fusion, observing) holds across them, by the same code, and a chain of any length is one
//! part.
use std::collections::HashSet;

use crate::{Component, Merge, asynchronous::{AsyncEdge, PartId}, structure::BuiltStructure};

/// A structure as split, for [`apart`].
pub(crate) struct Parts<'a> {
    pub(crate) structure: &'a BuiltStructure,
    /// Per node of the structure, its part.
    pub(crate) of: &'a [PartId],
    /// Every asynchronous edge between two parts.
    pub(crate) edges: &'a [AsyncEdge],
    /// What a node of the structure declares.
    pub(crate) component: &'a dyn Fn(usize) -> Option<Component>,
    pub(crate) is_gate: &'a dyn Fn(usize) -> bool,
    pub(crate) is_input: &'a dyn Fn(usize) -> bool,
    /// The cores the producer of that index runs on ([`crate::scheduler`]).
    pub(crate) home: &'a dyn Fn(usize) -> usize,
    /// The joining part joining what a node (by id) makes, if one does.
    pub(crate) joined: &'a dyn Fn(&str) -> Option<String>,
    /// Which parts in lockstep are merged.
    pub(crate) merge: Merge,
}

impl Parts<'_> {
    fn nodes(&self, part: PartId) -> impl Iterator<Item = usize> {
        self.of.iter().enumerate().filter(move |&(_, &p)| p == part).map(|(n, _)| n)
    }

    /// The parts of `e`'s source and of its reader.
    fn ends(&self, e: &AsyncEdge) -> (PartId, PartId) {
        (self.of[e.from], self.of[e.to])
    }

    /// Whether what `from` finishes reaches `to` through asynchronous edges.
    fn reaches(&self, from: PartId, to: PartId) -> bool {
        let (mut seen, mut next) = (HashSet::from([from]), vec![from]);
        while let Some(at) = next.pop() {
            next.extend(self.edges.iter().map(|e| self.ends(e)).filter(|ends| ends.0 == at).map(|ends| ends.1).filter(|&p| seen.insert(p)));
        }
        seen.contains(&to)
    }
}

/// Why the two parts asynchronous edge `e` joins stay apart: they are not provably in lockstep,
/// or merging them is not asked for; `None` where they run as one. It speaks of the two parts,
/// so says the same of every edge from the one to the other.
pub(crate) fn apart(parts: &Parts, e: &AsyncEdge) -> Option<String> {
    let why = unmerged(parts, e);
    match parts.merge {
        Merge::Off => Some(why.unwrap_or_else(|| "they are in lockstep, but the option `merge` is off".into())),
        _ => why,
    }
}

/// Why the two parts `e` joins are not to be merged at a setting of [`Merge`] merging some.
fn unmerged(parts: &Parts, e: &AsyncEdge) -> Option<String> {
    let structure = parts.structure;
    let id = |n: usize| &structure.nodes[n].id;
    let source = |e: &AsyncEdge| id(e.from);
    let (writer, reader) = parts.ends(e);
    let (Some(from), Some(to)) = (writer, reader) else {
        return Some("the caller asks for its part's values at its own pace".into());
    };
    // The program placed them apart: each runs under the control of its own unit.
    if parts.merge != Merge::Machine && (parts.home)(from) != (parts.home)(to) {
        return Some("its two parts run on the cores of two units".into());
    }
    let gate = |part| parts.nodes(part).any(parts.is_gate);
    if gate(reader) || parts.nodes(writer).all(parts.is_gate) {
        return Some("it passes a gate, whose waits cannot be known in advance".into());
    }
    if parts.nodes(writer).all(parts.is_input) {
        return Some(format!("the caller sets `{}` at its own pace", source(e)));
    }
    // Back to the writer: each would need the other's value first.
    if parts.reaches(reader, writer) {
        return Some("its two parts are on a cycle".into());
    }
    let between = || parts.edges.iter().filter(|d| parts.ends(d) == (writer, reader));
    if let Some(join) = between().find_map(|d| (parts.joined)(source(d))) {
        return Some(format!("it carries what the {join} joins, the one place that waits"));
    }
    // More than one lets the writer run ahead of its reader: asked for on the edge, used.
    if let Some(d) = between().find(|d| d.waiting != Some(1)) {
        let most = d.waiting.map_or("any number".into(), |n| n.to_string());
        return Some(format!("{most} of the values of `{}` may wait: it may run ahead of its reader", source(d)));
    }
    if let Some(d) = parts.edges.iter().find(|d| parts.of[d.to] == reader && parts.of[d.from] != writer) {
        return Some(format!("its reader's part also reads `{}`, made at another pace", source(d)));
    }
    if let Some(d) = parts.edges.iter().find(|d| parts.of[d.from] == writer && parts.of[d.to] != reader) {
        let by = id(d.to);
        return Some(format!("its writer's part is also read by `{by}`, at another pace"));
    }
    // What the writer's part makes for the caller, the caller takes at its own pace.
    let makes = |(_, e): &&(String, crate::structure::End)| parts.nodes(writer).any(|n| structure.nodes[n].id == e.node);
    if let Some((name, _)) = structure.outputs.iter().find(makes) {
        return Some(format!("its writer's part also makes the output `{name}`, which the caller takes at its own pace"));
    }
    // An input node is in every part reading it.
    let at = |node: &str| structure.nodes.iter().position(|m| m.id == node);
    let input_read = structure.edges.iter().filter(|e| !e.asynchronous).find_map(|e| {
        let (from, to) = (at(&e.from.node)?, at(&e.to.node)?);
        ((parts.is_input)(from) && parts.of[to] == reader).then_some(from)
    });
    if let Some(n) = input_read {
        return Some(format!("its reader's part reads `{}`, which the caller sets at its own pace", id(n)));
    }
    // A reader keeping something from run to run is another after a run on no value.
    let within = |n: &str| structure.nodes.iter().position(|m| m.id == n).is_some_and(|n| parts.of[n] == reader);
    let mut own = structure.edges.iter().filter(|e| within(&e.from.node) && within(&e.to.node));
    if let Some(e) = own.find(|e| e.late || e.asynchronous) {
        return Some(format!("its reader's part keeps the value of `{}` from run to run", e.from.node));
    }
    parts.nodes(reader).find_map(|n| {
        // A node of an unknown component is refused where its part is checked.
        let declared = (parts.component)(n)?;
        let f = declared.functions.iter().find(|f| !f.pure || f.writes_state())?;
        Some(format!("`{}.{}` states no purity: it may keep something from run to run", id(n), f.name))
    })
}
