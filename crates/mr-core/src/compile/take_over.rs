//! A program compiled anew from a running one (an edge observed, or no longer), taking over
//! what runs.

use std::collections::HashMap;

use crate::{gate, DynNode, Library, asynchronous::Arrival, backend::Plan, graph::Graph};
use super::{NodeState, Program, failure::{Invalid, invalid}, options::Options};

/// Per node and per slot of a program compiled anew, the same one of the running program it
/// takes over from ([`Program::mapping`]).
pub(super) struct Mapping {
    nodes: Vec<Option<usize>>,
    slots: Vec<Option<usize>>,
}

impl Program {
    /// Per node and per slot of this program, the same one of `old` (a program of the same
    /// graph but for what is observed, on the same engines), where it has one: nodes by id
    /// (the k-th of an id the k-th), an output's slot by its node and port, a late slot or a
    /// copy by the slot it carries. Refused where engines differ or a node of both has other
    /// outputs.
    pub(super) fn mapping(&self, old: &Program) -> Result<Mapping, String> {
        if old.engines.len() != self.engines.len() {
            return Err("compiled anew, it has other engines than before".into());
        }
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let mut by_id: HashMap<(&str, usize), usize> = HashMap::new();
        for (m, node) in old.plan.nodes.iter().enumerate() {
            let k = seen.entry(&node.id).or_default();
            by_id.insert((&node.id, *k), m);
            *k += 1;
        }
        seen.clear();
        let mut nodes = vec![None; self.plan.nodes.len()];
        let mut slots = vec![None; self.slots.len()];
        for (n, node) in self.plan.nodes.iter().enumerate() {
            let k = seen.entry(&node.id).or_default();
            let m = by_id.get(&(node.id.as_str(), *k)).copied();
            *k += 1;
            let Some(m) = m else { continue };
            if old.plan.nodes[m].slots.len() != node.slots.len() {
                return Err(format!("compiled anew, node `{}` has other outputs than before", node.id));
            }
            nodes[n] = Some(m);
            for (&s, &o) in node.slots.iter().zip(&old.plan.nodes[m].slots) {
                slots[s] = Some(o);
            }
        }
        // Late slots and copies, by what they carry (late ones carrying late ones in turn).
        loop {
            let mut more = false;
            for carried in [(&self.plan.late, &old.plan.late), (&self.plan.copies, &old.plan.copies)] {
                for (&l, &from) in carried.0 {
                    let Some(o) = slots[from].filter(|_| slots[l].is_none()) else { continue };
                    if let Some((&ol, _)) = carried.1.iter().find(|&(_, &of)| of == o) {
                        slots[l] = Some(ol);
                        more = true;
                    }
                }
            }
            if !more {
                break;
            }
        }
        Ok(Mapping { nodes, slots })
    }

    /// Takes over what runs in `old` by `map` ([`Program::mapping`]): node objects, state
    /// copies, slots (late values among them), the words nodes made again were given,
    /// producers, knobs set, failure. A node or slot `old` has not starts as compiled.
    pub(super) fn take_over(&mut self, old: &mut Program, map: &Mapping) {
        let mut dynamic: Vec<Option<Box<dyn DynNode>>> = std::mem::take(&mut old.dynamic).into_iter().map(Some).collect();
        let mut states: Vec<Option<NodeState>> = std::mem::take(&mut old.states).into_iter().map(Some).collect();
        let back: HashMap<usize, usize> = map.nodes.iter().enumerate().filter_map(|(n, m)| Some(((*m)?, n))).collect();
        for (n, m) in map.nodes.iter().enumerate() {
            let Some(m) = *m else { continue };
            if let Some(d) = dynamic[m].take() {
                self.dynamic[n] = d;
            }
            if let Some(st) = states[m].take() {
                self.states[n] = st;
            }
        }
        let slot_back: HashMap<usize, usize> = map.slots.iter().enumerate().filter_map(|(s, o)| Some(((*o)?, s))).collect();
        for (s, o) in map.slots.iter().enumerate() {
            let Some(o) = *o else { continue };
            self.slots[s] = std::mem::take(&mut old.slots[o]);
            self.last[s] = std::mem::take(&mut old.last[o]);
            self.scratch[s] = std::mem::take(&mut old.scratch[o]);
        }
        let slot = |o: &usize| slot_back.get(o).copied();
        self.emit_room = old.emit_room.iter().filter_map(|(o, &r)| Some((slot(o)?, r))).collect();
        self.empty_now = old.empty_now.iter().filter_map(slot).collect();
        self.given = std::mem::take(&mut old.given).into_iter().filter_map(|(m, w)| Some((*back.get(&m)?, w))).collect();
        self.given_knobs = std::mem::take(&mut old.given_knobs).into_iter().filter_map(|(m, k)| Some((*back.get(&m)?, k))).collect();
        self.kept = old.kept.iter().filter_map(|m| back.get(m).copied()).collect();
        self.producers = std::mem::take(&mut old.producers);
        self.knobs_set = std::mem::take(&mut old.knobs_set);
        self.inputs_set = std::mem::take(&mut old.inputs_set);
        self.failed = old.failed.take();
        self.gives = old.gives.take();
        self.frames_run = old.frames_run;
        let mut costs = std::mem::take(&mut old.build_costs);
        costs.append(&mut self.build_costs);
        self.build_costs = costs;
        // Nodes made again whose state was made with other knobs than now set keep them, as
        // their objects do, until given state made with these.
        let of = |p: &Plan, n: usize| -> Vec<f64> { p.nodes[n].knobs.values.iter().map(|(_, v)| *v).collect() };
        let shadows = map.nodes.iter().enumerate().filter(|(n, _)| self.plan.shadow.contains_key(n));
        let had: Vec<(usize, Vec<f64>)> = shadows
            .filter_map(|(n, m)| Some((n, of(&old.plan, (*m)?))))
            .filter(|(n, knobs)| *knobs != of(&self.plan, *n))
            .collect();
        if !had.is_empty() && let Err(e) = self.rebuild(&had) {
            panic!("with the knobs it ran with: {e}");
        }
    }

    /// A producer's program compiled anew from its part `graph` (the same nodes, other
    /// observations) on its engines, taking over what runs; nothing changed where it cannot.
    pub(crate) fn remake(
        &mut self,
        graph: &Graph,
        lib: &Library,
        options: Options,
        arrivals: &[Arrival],
        gates: &[gate::Gate],
        inputs: &[crate::input::Input],
    ) -> Result<(), Vec<Invalid>> {
        let mut program = Program::compile_unguarded(graph, lib, options, arrivals, gates, inputs, &self.engines)?;
        let map = program.mapping(self).map_err(|e| vec![invalid("the producer's program", e)])?;
        program.take_over(self, &map);
        *self = program;
        Ok(())
    }

    /// Observes edge `edge` (`A.x -> B.y`, as the graph names it) under `name`, or, given
    /// `None`, observes it no longer: the program is compiled anew where that changes what it
    /// stores (a fused value is then also written for the observer), on the same engines, and
    /// takes over what runs (node objects and their state, slots, late values, producers,
    /// knobs set, input values; a producer reading the edge compiled anew on its thread and
    /// taking over its own), so frames go on as before. Refused, nothing changed, where
    /// the graph has no such edge or the observation cannot be (as in the graph's text).
    pub fn observe(&mut self, edge: &str, name: Option<&str>) -> Result<(), String> {
        let Some((mut graph, options)) = self.source.clone() else {
            return Err("a producer's program is observed through the program holding the frame".into());
        };
        let e = graph
            .edges
            .iter_mut()
            .find(|e| format!("{} -> {}", e.from, e.to) == edge)
            .ok_or(format!("no edge `{edge}`"))?;
        e.observe = name.map(str::to_string);
        // The knobs as set since: the nodes made anew take the values the old ones run with.
        for (node, knob, value) in &self.knobs_set {
            if let Some(n) = graph.nodes.iter_mut().find(|n| n.id == *node) {
                n.knobs.retain(|(k, _)| k != knob);
                n.knobs.push((knob.clone(), *value));
            }
        }
        let lib = self.lib.clone();
        let program = Program::compile_from(&graph, &lib, options, Some(self)).map_err(|errors| {
            errors.iter().map(|e| format!("{}: {}", e.at, e.reason)).collect::<Vec<_>>().join("; ")
        })?;
        let mut program = program;
        // The graph as given keeps the observation, not the knobs.
        if let Some((g, _)) = &mut program.source {
            *g = self.source.take().expect("checked").0;
            g.edges.iter_mut().find(|e| format!("{} -> {}", e.from, e.to) == edge).expect("found").observe =
                name.map(str::to_string);
        }
        *self = program;
        Ok(())
    }
}
