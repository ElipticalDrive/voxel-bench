//! A component in the place of another of its node type: the shipped structures holding a type, the
//! smallest first, and such a structure with any component of the type at that node, anywhere its
//! code runs. What is asked of every component once goes through here, so that a component adds
//! its own structure and a structure none.
use mr_core::check::Place;
use mr_core::meta::{Made, Part};
use mr_core::{Component, BuiltStructure, Meaning, UnitSpec};

/// `g` with component `name` (`c`) at node `at` instead of what stands there, knobs set to `knobs`
/// (those it declares of the node's own when `None`). Its ports have the names of its type's, so
/// every edge stays as it is; one into an optional input it lacks the compiler leaves out.
pub fn swapped(g: &BuiltStructure, at: usize, (name, c): (&str, &Component), knobs: Option<Vec<(String, f64)>>) -> BuiltStructure {
    let mut g = g.clone();
    let node = &mut g.nodes[at];
    node.component = name.to_string();
    node.knobs = knobs.unwrap_or_else(|| node.knobs.iter().filter(|(k, _)| c.knobs.iter().any(|d| d.name == k)).cloned().collect());
    g
}

/// `g` with node `at` placed at `place`: in a unit of `g` on its device (one added where `g`
/// has none), in the default unit where it is the host's.
pub fn placed(g: &BuiltStructure, at: usize, place: &Place) -> BuiltStructure {
    let mut g = g.clone();
    let unit = place.unit.as_ref().map(|(name, device)| match g.topology.units.iter().find(|u| u.devices == std::slice::from_ref(device)) {
        Some(u) => u.name.clone(),
        None => {
            g.topology.units.push(UnitSpec::on(name, &[device]));
            name.clone()
        }
    });
    let node = &mut g.nodes[at];
    (node.unit, node.api, node.on) = (unit, Some(place.api.to_string()), vec![]);
    g
}

/// A structure (by name) and the node of it where components are swapped in.
pub type Holder<'a> = (&'a str, &'a BuiltStructure, usize);

/// Per node type `structures` hold, in the order met, its first node in each structure holding it,
/// the structure of the fewest nodes first (of equal ones the first in `structures`' order): that
/// one is the type's context.
pub fn holders<'a>(made: &Made, structures: &'a [(String, BuiltStructure)]) -> Vec<(&'static str, Vec<Holder<'a>>)> {
    let mut of: Vec<(&'static str, Vec<Holder<'a>>)> = vec![];
    for (file, g) in structures {
        for at in 0..g.nodes.len() {
            let Some(ty) = made.part(&g.nodes[at].component).and_then(|p| made.type_name(p)) else { continue };
            match of.iter_mut().find(|(t, _)| *t == ty) {
                Some((_, held)) if held.last().is_some_and(|h| h.0 == file) => {}
                Some((_, held)) => held.push((file, g, at)),
                None => of.push((ty, vec![(file, g, at)])),
            }
        }
    }
    for (_, held) in &mut of {
        held.sort_by_key(|h| h.1.nodes.len());
    }
    of
}

/// The components of node type `ty` that stand in structures: a generator sharing a technique's
/// declaration has its type, but stands outside them.
pub fn standing<'a>(made: &'a Made, ty: &'a str) -> impl Iterator<Item = &'a Part> {
    made.of_type(ty).filter(|q| q.meaning != Some(Meaning::Generator))
}
