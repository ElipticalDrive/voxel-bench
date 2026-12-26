//! Features read through a part nothing on the path gives.
//!
//! A part a type gives by itself ([`crate::Follows`]) reaches its reader whether or not a node
//! gives it, so the reader's code alone does not say that a feature reading it is done. It is done where
//! what writes the value gives the part, and where nothing could: the value lacks what the part is
//! made of. It could be given where a component of the library, taking a value of the type and
//! handing it on with the part, reads of it with the same feature parts the value's writer gives
//! itself. There the feature is lost.
use std::collections::HashSet;

use super::writers;
use crate::structure::{BuiltStructure, EdgeSpec};
use crate::{Component, Feature, Library, Parts, Port};

/// A feature a node reads through a part that nothing gives, where something could.
pub(super) struct Ungiven {
    /// The node reading the part.
    pub node: usize,
    pub feature: &'static str,
    /// The edge out of the node not giving the part.
    pub edge: EdgeSpec,
    /// Why it is lost there, as said.
    pub why: String,
}

/// Every feature a node of `structure` reads through a part nothing gives, where something could
/// (see the module's text): of each read, traced back through the outputs carrying it.
pub(super) fn ungiven(structure: &BuiltStructure, comps: &[Option<Component>], lib: &Library) -> Vec<Ungiven> {
    let mut out = vec![];
    for (n, c) in comps.iter().enumerate() {
        let Some(c) = c else { continue };
        for input in &c.inputs {
            for &(part, feature) in &input.reads {
                let Some(feature) = feature else { continue };
                let reads = |lacks: String| {
                    format!("where `{}` does it by the part `{part}` of its input `{}`: {lacks}", structure.nodes[n].id, input.name)
                };
                let lost = lacking(structure, comps, lib, (n, input), part, feature);
                let ungiven = |(edge, lacks)| Ungiven { node: n, feature: feature.name, edge, why: reads(lacks) };
                out.extend(lost.map(ungiven));
            }
        }
    }
    out
}

/// The first edge, going back from input `input` of node `n`, whose writer does not give `part`,
/// read with `feature`, where it could be given; and what is lacking, as said.
fn lacking(
    structure: &BuiltStructure,
    comps: &[Option<Component>],
    lib: &Library,
    (n, input): (usize, &Port),
    part: &'static str,
    feature: Feature,
) -> Option<(EdgeSpec, String)> {
    let mut todo = writers(structure, comps, n, input.name);
    let mut seen = HashSet::new();
    while let Some((edge, at)) = todo.pop() {
        if !seen.insert(at) {
            continue;
        }
        let (m, c) = (at.0, comps[at.0].as_ref()?);
        let (id, out) = (&structure.nodes[m].id, &c.outputs[at.1]);
        if out.gives.contains(&part) {
            continue;
        }
        if !out.carries.is_empty() {
            todo.extend(out.carries.iter().flat_map(|i| writers(structure, comps, m, i)));
        } else if out.given_bits(out.parts.as_ref().map_or(0, |p: &Parts| p.bits([part]))) != 0
            && let Some((giver, from)) = giver(lib, out, part, feature)
        {
            let from = super::named(from);
            let lacks = format!("`{id}` gives none, though it gives {from}, of which `{giver}` placed after it gives it");
            return Some((edge.clone(), lacks));
        }
    }
    None
}

/// The first component of the library that gives `part` of a value as `out` writes it, handed on
/// by it, and the parts it reads of that value with `feature` to do so, all given by `out` itself.
fn giver(lib: &Library, out: &Port, part: &str, feature: Feature) -> Option<(&'static str, Vec<&'static str>)> {
    lib.made().parts.iter().find_map(|p| {
        let c = &p.component;
        let giving = c.outputs.iter().filter(|o| o.ty == out.ty && o.gives.contains(&part));
        let taken = giving.flat_map(|o| &o.carries).filter_map(|name| c.inputs.iter().find(|i| i.name == *name && i.ty == out.ty));
        taken.into_iter().find_map(|input| {
            let read: Vec<&str> = input.reads.iter().filter(|(_, f)| *f == Some(feature)).map(|(r, _)| *r).collect();
            (!read.is_empty() && read.iter().all(|r| out.gives.contains(r))).then_some((p.name, read))
        })
    })
}
