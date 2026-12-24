//! A component in the place of another of its node type: the shipped graphs holding a type, the
//! smallest first, and such a graph with any component of the type at that node, anywhere its
//! code runs. What is asked of every component once goes through here, so that a component adds
//! its own graph and a graph none.
use mr_core::check::Place;
use mr_core::graph::End;
use mr_core::meta::{Made, Part};
use mr_core::{Component, Graph, Meaning, Need, Port, UnitSpec};

/// The port of `to` standing where `from`'s port `port` stood: of the same type and the same
/// rank among `from`'s ports of that type.
fn port_of(from: &Component, to: &Component, port: &str) -> Option<String> {
    let at = |ports: &[Port]| ports.iter().position(|p| p.name == port).map(|i| (ports[i].ty, ports[..i].iter().filter(|p| p.ty == ports[i].ty).count()));
    let find = |ports: &[Port], (ty, rank): (std::any::TypeId, usize)| ports.iter().filter(|p| p.ty == ty).nth(rank).map(|p| p.name.to_string());
    match (at(&from.inputs), at(&from.outputs)) {
        (Some(i), _) => find(&to.inputs, i),
        (_, Some(o)) => find(&to.outputs, o),
        _ => None,
    }
}

/// `g` with component `name` (`c`) at node `at` instead of what stands there (`was`), knobs set
/// to `knobs` (those it declares of the node's own when `None`), its ports renamed. An edge into
/// an optional input of what stood there goes where `c` has no such input: `c` does without it.
/// A reference standing in a technique's place gets the node's knobs it declares, then its
/// policy's setting.
pub fn swapped(g: &Graph, at: usize, was: &Component, (name, c): (&str, &Component), knobs: Option<Vec<(String, f64)>>) -> Graph {
    let mut g = g.clone();
    let id = g.nodes[at].id.clone();
    let node = &mut g.nodes[at];
    node.component = name.to_string();
    node.knobs = knobs.unwrap_or_else(|| node.knobs.iter().filter(|(k, _)| c.knobs.iter().any(|d| d.name == k)).cloned().collect());
    let optional = |port: &str| was.inputs.iter().any(|p| p.name == port && p.need == Need::Optional);
    g.edges.retain(|e| e.to.node != id || !optional(&e.to.port) || port_of(was, c, &e.to.port).is_some());
    let rename = |end: &mut End| {
        if end.node == id {
            end.port = port_of(was, c, &end.port).unwrap_or_else(|| panic!("`{name}` has a port where `{}` stood", end.port));
        }
    };
    for e in &mut g.edges {
        rename(&mut e.from);
        rename(&mut e.to);
    }
    for (_, end) in &mut g.outputs {
        rename(end);
    }
    g
}

/// `g` with node `at` placed at `place`: in a unit of `g` on its device (one added where `g`
/// has none), in the default unit where it is the host's.
pub fn placed(g: &Graph, at: usize, place: &Place) -> Graph {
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

/// A graph (by name) and the node of it where components are swapped in.
pub type Holder<'a> = (&'a str, &'a Graph, usize);

/// Per node type `graphs` hold, in the order met, its first node in each graph holding it, the
/// graph of the fewest nodes first (of equal ones the first in `graphs`' order): that one is
/// the type's context.
pub fn holders<'a>(made: &Made, graphs: &'a [(String, Graph)]) -> Vec<(&'static str, Vec<Holder<'a>>)> {
    let mut of: Vec<(&'static str, Vec<Holder<'a>>)> = vec![];
    for (file, g) in graphs {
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

/// The components of node type `ty` that stand in graphs: a generator sharing a technique's
/// declaration has its type, but stands outside them.
pub fn standing<'a>(made: &'a Made, ty: &'a str) -> impl Iterator<Item = &'a Part> {
    made.of_type(ty).filter(|q| q.meaning != Some(Meaning::Generator))
}
