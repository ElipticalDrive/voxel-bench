//! The structure a worker's program built, as the worker reports it: a graph as a
//! [`Structure`](crate::Structure) builds it, with the places of its calls. An internal report
//! between the two ends of a connection, no form for writing graphs.
use std::io;

use super::{count, list, option, optional, strings_in, strings_out};
use crate::{
    Graph, UnitSpec,
    graph::{End, EdgeSpec, GateSpec, GroupSpec, InputSpec, NodeSpec},
    source::{Call, Place, Places},
    wire::{In, Out},
};

/// `graph` reported, or why it cannot be: it holds what only the system sets, which no
/// structure builds.
pub(super) fn graph_out(m: Out, graph: &Graph) -> Result<Out, String> {
    // Every field named: one added is either reported below or the system's.
    let Graph { topology, inputs, nodes, groups, edges, outputs, without, held, asked, stated, gated, refused, checked, places } = graph;
    let set = [!without.is_empty(), !held.is_empty(), !asked.is_empty(), !stated.is_empty(), !gated.is_empty(), !refused.is_empty(), *checked];
    if set.contains(&true) || inputs.iter().any(|i| !i.knobs.is_empty()) {
        return Err("the graph holds what only the system sets".into());
    }
    let m = count(m, &topology.units, |m, u| {
        let UnitSpec { name, machine: _, devices, cores, driver, members, places } = u;
        let m = option(strings_out(m.str(name), devices), cores, |m, c| m.u64(*c as u64));
        places_out(strings_out(option(m, driver, |m, d| m.str(d)), members), places)
    });
    let m = option(m, &topology.default, |m, d| m.str(d));
    let m = count(m, inputs, |m, i| places_out(numbers_out(m.str(&i.name).str(&i.ty), &i.fields), &i.places));
    let m = count(m, nodes, |m, n| {
        let m = numbers_out(m.str(&n.id).str(&n.component), &n.knobs);
        let m = option(option(m, &n.unit, |m, u| m.str(u)), &n.api, |m, a| m.str(a));
        places_out(strings_out(m, &n.on), &n.places)
    });
    let m = count(m, groups, |m, g| {
        let m = count(m.str(&g.name).str(&g.ty), &g.members, |m, (name, end)| end_out(m.str(name), end));
        places_out(m, &g.places)
    });
    let m = count(m, edges, |m, e| {
        let m = end_out(end_out(m, &e.from), &e.to);
        let m = option(m, &e.fuse, |m, f| m.u32(*f as u32));
        let m = numbers_out(m.u32(e.iterated as u32).u32(e.late as u32).u32(e.asynchronous as u32), &e.knobs);
        let m = count(m, &e.gates, |m, g| places_out(numbers_out(m, &g.knobs), &g.places));
        places_out(option(m, &e.observe, |m, o| m.str(o)), &e.places)
    });
    let m = count(m, outputs, |m, (name, end)| end_out(m.str(name), end));
    Ok(places_out(m, places))
}

/// A graph reported ([`graph_out`]).
pub(super) fn graph_in(m: &mut In) -> io::Result<Graph> {
    let mut g = Graph::default();
    g.topology.units = list(m, |m| {
        let (name, devices, cores) = (m.str()?, strings_in(m)?, optional(m, |m| m.u64())?);
        let (driver, members) = (optional(m, |m| m.str())?, strings_in(m)?);
        let cores = cores.map(|c| c as usize);
        Ok(UnitSpec { name, devices, cores, driver, members, places: places_in(m)?, ..UnitSpec::default() })
    })?;
    g.topology.default = optional(m, |m| m.str())?;
    g.inputs = list(m, |m| {
        let (name, ty, fields) = (m.str()?, m.str()?, numbers_in(m)?);
        Ok(InputSpec { name, ty, fields, knobs: vec![], places: places_in(m)? })
    })?;
    g.nodes = list(m, |m| {
        let (id, component, knobs) = (m.str()?, m.str()?, numbers_in(m)?);
        let (unit, api) = (optional(m, |m| m.str())?, optional(m, |m| m.str())?);
        Ok(NodeSpec { id, component, knobs, unit, api, on: strings_in(m)?, places: places_in(m)? })
    })?;
    g.groups = list(m, |m| {
        let (name, ty) = (m.str()?, m.str()?);
        let members = list(m, |m| Ok((m.str()?, end_in(m)?)))?;
        Ok(GroupSpec { name, ty, members, places: places_in(m)? })
    })?;
    g.edges = list(m, |m| {
        let (from, to, fuse) = (end_in(m)?, end_in(m)?, optional(m, |m| m.u32().map(|f| f != 0))?);
        let (iterated, late, asynchronous) = (m.u32()? != 0, m.u32()? != 0, m.u32()? != 0);
        let knobs = numbers_in(m)?;
        let gates = list(m, |m| Ok(GateSpec { knobs: numbers_in(m)?, places: places_in(m)? }))?;
        let observe = optional(m, |m| m.str())?;
        Ok(EdgeSpec { from, to, fuse, iterated, late, asynchronous, knobs, gates, observe, places: places_in(m)? })
    })?;
    g.outputs = list(m, |m| Ok((m.str()?, end_in(m)?)))?;
    g.places = places_in(m)?;
    Ok(g)
}

fn numbers_out(m: Out, v: &[(String, f64)]) -> Out {
    count(m, v, |m, (n, x)| m.str(n).f64(*x))
}

fn numbers_in(m: &mut In) -> io::Result<Vec<(String, f64)>> {
    list(m, |m| Ok((m.str()?, m.f64()?)))
}

fn end_out(m: Out, e: &End) -> Out {
    m.str(&e.node).str(&e.port)
}

fn end_in(m: &mut In) -> io::Result<End> {
    Ok(End { node: m.str()?, port: m.str()? })
}

fn place_out(m: Out, p: &Place) -> Out {
    m.str(p.file).u32(p.line).u32(p.column)
}

fn place_in(m: &mut In) -> io::Result<Place> {
    Ok(Place { file: m.name()?, line: m.u32()?, column: m.u32()? })
}

fn places_out(m: Out, p: &Places) -> Out {
    let calls: Vec<_> = p.calls().collect();
    let number = |c: Call| Call::ALL.iter().position(|&a| a == c).expect("every call is numbered") as u32;
    count(option(m, &p.made, place_out), &calls, |m, (call, of, at)| place_out(m.u32(number(*call)).str(of), at))
}

fn places_in(m: &mut In) -> io::Result<Places> {
    let mut places = optional(m, place_in)?.map_or_else(Places::default, Places::made_at);
    for _ in 0..m.u64()? {
        let call = Call::ALL.get(m.u32()? as usize).copied();
        let call = call.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "a call of no number"))?;
        let of = m.str()?;
        places.say(call, &of, place_in(m)?);
    }
    Ok(places)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Structure;

    /// A structure stating units, a group of units, the default unit, an input node, a node of
    /// every call, a group, an edge of every mark and gate, and an output comes back equal,
    /// with the place of every call.
    #[test]
    fn a_structure_comes_back_with_its_places() {
        let s = Structure::default();
        let k = s.unit(&["dev"]).named("k").cores(2);
        let both = s.unit(&["dev", "dev1"]);
        k.driven_by(both);
        let all = s.work_group(&[k, both]);
        s.default_unit(k);
        let view = s.input("some category").named("view").field("x", 1);
        let cam = s.node("some_camera").knob("tilt", 0.5).within(all).api("some_api").on(&["dev"]);
        let g = s.group("some members").member("a", view);
        cam.read("view", view).asynchronous().knob("latency", 2).observe("seen");
        cam.read("more", g).fuse().gate(crate::structure::Gate::default().knob("latency", 3));
        s.output(cam.out("out")).named("shown");
        let graph = s.graph().unwrap();
        let sent = graph_out(Out::new(), &graph).unwrap();
        let mut bytes = vec![];
        sent.send(&mut bytes).unwrap();
        let back = graph_in(&mut In::receive(&mut bytes.as_slice()).unwrap()).unwrap();
        assert_eq!(back, graph);
        let all_places = |g: &Graph| {
            let mut p: Vec<&Places> = g.topology.units.iter().map(|u| &u.places).collect();
            p.extend(g.inputs.iter().map(|i| &i.places).chain(g.nodes.iter().map(|n| &n.places)));
            p.extend(g.groups.iter().map(|x| &x.places).chain(g.edges.iter().map(|e| &e.places)));
            p.extend(g.edges.iter().flat_map(|e| &e.gates).map(|x| &x.places));
            p.push(&g.places);
            p.into_iter().map(|p| (p.made, p.calls().map(|(c, o, at)| (c, o.to_string(), at)).collect::<Vec<_>>())).collect::<Vec<_>>()
        };
        assert_eq!(all_places(&back), all_places(&graph));
        assert!(graph.nodes.iter().all(|n| n.places.made.is_some_and(|m| m.file.ends_with("report.rs"))));
    }
}
