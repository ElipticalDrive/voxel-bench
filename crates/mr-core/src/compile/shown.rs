//! What a program says of itself: where its nodes run, its ports, calls, handles.

use crate::{Value, check::Stated};
use super::Program;

impl Program {
    /// The callable value of the open function observed as `name` in the last frame (the
    /// edge type's Rust value, as its native readers get it), or why there is none: no such
    /// observation, no frame yet, or the facts of where the function runs.
    pub fn handle(&self, name: &str) -> Result<&Value, String> {
        let (_, slot) = self
            .handles
            .iter()
            .find(|(n, _)| n == name)
            .ok_or(format!("no observed open function `{name}`"))?;
        let slot = *slot.as_ref().map_err(Clone::clone)?;
        match &self.slots[slot].native {
            Some(v) => Ok(v),
            None if self.empty_now.contains(&slot) => {
                Err(format!("`{name}`: nothing arrived from its producer this frame, and its type states no empty value"))
            }
            None => Err(format!("`{name}` has no value before a frame")),
        }
    }

    /// The observed open functions: name, and whether a handle is handed out or why not.
    pub fn handles(&self) -> Vec<(String, Result<(), String>)> {
        self.handles.iter().map(|(n, h)| (n.clone(), h.as_ref().map(|_| ()).map_err(Clone::clone))).collect()
    }

    /// The choices the code of node `id` tested and how they are answered: the variant of its
    /// code it was made in ([`crate::Knobs::choices`]; of every node compiled from it, each
    /// once).
    pub fn choices_of(&self, id: &str) -> Vec<(crate::Choice, bool)> {
        let mut all: Vec<(crate::Choice, bool)> = self.plan.nodes.iter().filter(|n| n.id == id).flat_map(|n| n.knobs.choices()).collect();
        all.sort();
        all.dedup();
        all
    }

    /// The nodes a change of the knob needing recompilation `knob` ([`crate::InputKnob`]) to
    /// `value` leaves stale: those whose code asked it ([`crate::Knobs::recompiled`]) and was
    /// made at another value. The change is complete only once each is compiled again; none:
    /// it is complete.
    pub fn incomplete(&self, knob: &str, value: f64) -> Vec<String> {
        let stale = |k: &crate::Knobs| k.asked_recompiling().iter().any(|&(n, v)| n == knob && v != value);
        let mut ids: Vec<String> = self.plan.nodes.iter().filter(|n| stale(&n.knobs)).map(|n| n.id.clone()).collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// The names of the devices the program opened back ends on, where a device has a name of
    /// its own (`Backend::device_name`), each once, in the order opened.
    pub fn device_names(&self) -> Vec<String> {
        let mut names: Vec<String> = vec![];
        for e in &self.engines {
            let name = e.backend.device_name();
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// Where each node runs: its id and its engines (`API on DEVICE`, several when split).
    pub fn placement(&self) -> Vec<(String, Vec<String>)> {
        self.plan
            .nodes
            .iter()
            .zip(&self.exec)
            .map(|(n, e)| (n.id.clone(), e.iter().map(|&e| format!("{} on {}", self.engines[e].api, self.engines[e].device)).collect()))
            .collect()
    }

    /// The modes its nodes keep of corner cases, as each states them where it is placed
    /// ([`crate::check::stated`]); those its producers run too.
    pub fn stated(&self) -> Vec<Stated> {
        let mut out: Vec<Stated> = vec![];
        for (n, node) in self.plan.nodes.iter().enumerate() {
            // A shadow is another node's, which states them itself.
            if self.plan.shadow.contains_key(&n) {
                continue;
            }
            for &e in &self.exec[n] {
                let api = self.engines[e].api;
                let kept = crate::check::stated(&self.lib, &node.decl, Some(api));
                out.extend(kept.into_iter().map(|(c, m)| Stated { node: node.id.clone(), api: api.into(), case: c.into(), mode: m.into() }));
            }
        }
        for p in &self.producers {
            out.extend(p.stated.iter().cloned());
        }
        // A node split over devices of one API states each once.
        let mut once: Vec<Stated> = vec![];
        for s in out {
            if !once.contains(&s) {
                once.push(s);
            }
        }
        once
    }

    /// Its joining parts: one for each group whose members read together are made by several
    /// nodes, in the order the graph states the groups ([`crate::groups`]). Within a frame one
    /// has nothing to wait for, so no function among [`Program::calls`].
    pub fn joins(&self) -> &[crate::groups::Join] {
        &self.joins
    }

    /// Per output node, the features it supports, those left out and those of the library
    /// nothing on its path gives ([`crate::features`]).
    pub fn features(&self) -> &[crate::features::Supported] {
        &self.features
    }

    /// The output nodes: name and type ([`crate::Port::category_name`]).
    pub fn outputs(&self) -> Vec<(String, String)> {
        self.outputs.iter().map(|(name, slot)| (name.clone(), self.plan.ports[*slot].category_name())).collect()
    }

    /// The input nodes it reads: name and type ([`crate::Port::category_name`]).
    pub fn inputs(&self) -> Vec<(String, String)> {
        self.input_elements().into_iter().map(|(name, e)| (name, e.ty)).collect()
    }

    /// The input nodes it reads: name and what each holds.
    pub(crate) fn input_elements(&self) -> Vec<(String, crate::input::InputElement)> {
        let mut all = vec![];
        for (n, d) in self.dynamic.iter().enumerate() {
            let id = &self.plan.nodes[n].id;
            // An input node a producer reads is the producer's: here it stands for its values.
            if let Some(g) = d.as_any().downcast_ref::<crate::input::Giver>()
                && !self.producers.iter().any(|p| p.has(id))
            {
                all.push((id.clone(), g.element.clone()));
            }
        }
        all.extend(self.producers.iter().flat_map(|p| p.inputs.iter().cloned()));
        all
    }

    /// The functions run each frame, in order, as `node.function` (fused writers are not
    /// among them unless something reads their output stored).
    pub fn calls(&self) -> Vec<String> {
        self.schedule
            .iter()
            .map(|&(n, f)| self.plan.name(n, f))
            .collect()
    }

    /// How many times the last frame waited for a device (to read a value back, or to check a
    /// unit's end).
    pub fn waits(&self) -> usize {
        self.waits
    }

    /// How many bytes the last frame wrote from the host to devices (values and states put
    /// there): only the words differing from those last sent into a buffer kept across frames,
    /// so a frame in which no value changed writes none.
    pub fn uploaded(&self) -> usize {
        self.uploaded
    }

    /// How many bytes the last frame read back from devices to the host (values, counts,
    /// checks and states).
    pub fn downloaded(&self) -> usize {
        self.downloaded
    }

    /// How many values the last frame read back to the host for its outputs and the producers
    /// reading it: an output given last frame's value again, its writer not run since it was
    /// read, is handed its words as read then, not read again.
    pub fn outputs_read(&self) -> usize {
        self.outputs_read
    }

    /// How many words the last frame copied into the values it handed its outputs and the
    /// producers reading it: each word of a value read once, from the slot's Rust value or
    /// from what the device gave back; none for a value handed out again as read before.
    pub fn words_copied(&self) -> usize {
        self.words_copied
    }

    /// The functions the last frame ran, in order, as `node.function`, each as often as it ran
    /// (in rounds, once a round): a pure function reading the same values and state as when it
    /// last ran is not run again, its outputs keeping their values.
    pub fn ran(&self) -> Vec<String> {
        self.unchanged.ran.iter().map(|&(n, f)| self.plan.name(n, f)).collect()
    }

    /// With `Options::time_functions` on, each function the last frame ran, as `node.function`
    /// in the order first run, and its wall time: summed over its runs (rounds, a split's shares
    /// with their join), measured on the thread running the frame (a function's own threads are
    /// inside its time, not summed); none where it ran on a device, whose time is not measured
    /// (the host's wait is not the function's). Off, empty.
    pub fn times(&self) -> Vec<(String, Option<std::time::Duration>)> {
        self.times.iter().map(|&((n, f), t)| (self.plan.name(n, f), t)).collect()
    }

    /// How many rounds the last frame ran, over every block of iterated edges.
    pub fn rounds(&self) -> usize {
        self.rounds_run
    }

    /// How many times the last frame ran a unit (consecutive calls on one engine holding words,
    /// driven from its device): a unit run again, its emission having outgrown its room or a
    /// state having grown, counted again.
    pub fn units(&self) -> usize {
        self.units_run
    }
}
