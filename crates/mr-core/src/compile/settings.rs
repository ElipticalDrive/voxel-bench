//! Knobs and inputs set on a running program.

use std::collections::HashSet;
use std::sync::Arc;

use crate::{input::{InputElement, InputSet}, renderer::Knob};
use super::{
    Program, Slot, Source, each_once,
    builds::{BuildWhen, Made, build_timed},
    engines::Engine,
    failure::{Failure, Invalid, panic_text},
    swap_checks::{Checking, Shown},
};

/// Nodes and the values of their knobs.
type KnobsOf = Vec<(usize, Vec<f64>)>;

impl Program {
    /// The value `word` gives knob `knob` of node `node`: a number, or the name of one of the
    /// modes the knob declares.
    pub fn knob_value(&self, node: &str, knob: &str, word: &str) -> Result<f64, String> {
        self.settable(node)?;
        // One on a far machine is of a component the library here has too.
        if let Source::BuiltStructure(s) = &self.source
            && crate::far::run_with(s, node).is_some()
            && let Some(c) = s.nodes.iter().find(|n| n.id == node).and_then(|n| self.lib.component(&n.component))
        {
            return crate::model::knob_value(&c.knobs, knob, word);
        }
        let n = self.plan.nodes.iter().find(|p| p.id == node).ok_or(format!("no node `{node}`"))?;
        crate::model::knob_value(&n.decl.knobs, knob, word)
    }

    /// Sets knob `knob` of node `node` to `value`, live: the node is made anew from its knobs
    /// (its state starts over, as at the first run), its words are uploaded again where
    /// used, and code holding knob values (by `Backend::bakes_knobs`) is rebuilt on its
    /// engine. The nodes made again for its open functions (late, past a gate, arrived in
    /// another program) take the value with the first state made with it, and have no knobs of
    /// their own to set: refused, naming the node they are made again for. If that code does
    /// not build with the new value, the change is refused and the program runs on as before. A crash while changing it fails the program
    /// ([`Program::failure`]), as a crash in a run does; a failed program refuses changes. The
    /// value is taken to the knob's steps first, as when compiled ([`crate::model::as_read`]).
    ///
    /// A knob of a view input switching a feature of the switchable set ([`super::switch`])
    /// remakes nothing: the program compiled for the combination it leads to takes over, at once
    /// where it is ready, else from the first run after it is ([`Program::switching`]). Any
    /// other knob of an input node is one of its fields, set as [`Program::set_input_field`]
    /// sets it; a part it requests, or a knob it takes, is refused as a knob of no node is.
    ///
    /// A knob of a view requesting a feature of the system ([`crate::of_system`]) remakes and
    /// compiles nothing either: every part does as asked from its next run on. So does one the
    /// system gives a node ([`crate::model::NODE_KNOBS`]): its state goes on.
    ///
    /// One of a node on a far machine is set there, by the same rules ([`crate::far`]).
    pub fn set_knob(&mut self, node: &str, knob: &str, value: f64) -> Result<(), String> {
        self.follow_lost(None, true);
        if let Some(asked) = self.requests.set(node, knob, value) {
            asked?;
            self.keep_knob(node, knob, value);
            return Ok(());
        }
        let switched = match self.switch_knob(node, knob, value) {
            Some(switched) => switched.map(|()| true)?,
            None if self.giver(node).is_ok_and(|g| !crate::input::passed_over(&g.port, knob)) => {
                self.set_input_field(node, knob, value).map(|()| true)?
            }
            None => self.change_knob(node, knob, value).map(|()| false)?,
        };
        self.unchanged.run_anew();
        self.keep_knob(node, knob, value);
        if !switched {
            self.knobs_changed();
        }
        Ok(())
    }

    /// Knob `knob` of `node` joins those set ([`Program::knobs_set`]) at `value`.
    fn keep_knob(&mut self, node: &str, knob: &str, value: f64) {
        self.caller.knobs.retain(|(n, k, _)| (n.as_str(), k.as_str()) != (node, knob));
        self.caller.knobs.push((node.into(), knob.into(), value));
    }

    /// Names the outputs the runs from now on give and read back ([`Program::next_values`]): `None`
    /// all, as a program starts. An output not named is not read back to the host, and once
    /// asked for fewer long enough, not computed ([`Program::asking`]); named again later, a run
    /// gives its value once a program computing it runs (the next, where builds are waited for).
    /// A name of no output is refused, the outputs given as before.
    pub fn want_outputs(&mut self, names: Option<&[&str]>) -> Result<(), String> {
        if let Some(names) = names {
            self.known_outputs(names)?;
        }
        let wanted = names.map(|n| n.iter().map(|n| n.to_string()).collect());
        let changed = wanted != self.caller.wanted;
        self.caller.wanted = wanted;
        self.not_read();
        self.follow_asked(changed);
        Ok(())
    }

    /// Refuses the first of `names` naming no output.
    pub(super) fn known_outputs(&self, names: &[&str]) -> Result<(), String> {
        match names.iter().find(|n| !self.names_output(n)) {
            Some(n) => Err(format!("no output `{n}`")),
            None => Ok(()),
        }
    }

    /// Whether `name` names one of its outputs, or of the structure to take over from it
    /// ([`Program::take_structure`]).
    pub(crate) fn names_output(&self, name: &str) -> bool {
        self.outputs.iter().any(|o| o.0 == name) || self.awaits_output(name)
    }

    /// Sets the slots a batch writing one does not read back at its end: those of outputs not
    /// given as words, unless an output given as words has the same slot.
    pub(super) fn not_read(&mut self) {
        let words = |name: &str| self.wants(name) && self.computes(name) && self.format(name) == super::Format::Words;
        let kept: HashSet<usize> =
            self.outputs.iter().filter(|o| words(&o.0)).map(|o| o.1).collect();
        self.unwanted = self.outputs.iter().map(|o| o.1).filter(|s| !kept.contains(s)).collect();
    }

    /// Whether the runs give output `name` ([`Program::want_outputs`]).
    pub(super) fn wants(&self, name: &str) -> bool {
        self.caller.wanted.as_ref().is_none_or(|w| w.contains(name))
    }

    /// What input node `name` holds: its type and the parts of it its readers read. A value
    /// set at it is of exactly that.
    pub fn input_element(&self, name: &str) -> Result<&InputElement, String> {
        let of_producer = || self.producers.iter().flat_map(|p| &p.inputs).find(|(n, _)| n == name).map(|(_, e)| e);
        self.own_input(name).or_else(of_producer).ok_or(format!("no input node `{name}`"))
    }

    /// What input node `name` holds in this program's own part, if it is there.
    fn own_input(&self, name: &str) -> Option<&InputElement> {
        let n = self.plan.nodes.iter().position(|p| p.id == name)?;
        self.dynamic[n].as_any().downcast_ref::<crate::input::Giver>().map(|g| &g.element)
    }

    /// Sets input node `name`'s value (in its type's stored form), made of `element`, from the
    /// next run on, until set again; one of a type of changes for the next run alone, which
    /// receives it ([`Program::changes_received`]), joined with those set before it since the
    /// last run, oldest first ([`crate::Port::changes`]), but the first after the input was
    /// named as one to give whole ([`Program::restarted`]), which replaces them. Unlike a knob it remakes no node and builds
    /// nothing. A value holding parts besides those its readers read is taken without them
    /// ([`crate::input::narrowed`]). Refused, with nothing changed, when there is no such input
    /// (one nothing reads is dropped), when it holds another element than `element` (but for
    /// such parts besides, [`Program::input_element`]),
    /// when the words are not whole elements, or when the program has failed. An input node
    /// only another combination of the switchable set has keeps the value for when a switch
    /// brings it ([`super::switch`]).
    pub fn set_input(&mut self, name: &str, element: &InputElement, words: Vec<u32>) -> Result<(), String> {
        let words: Arc<[u32]> = words.into();
        let whole = self.caller.whole.contains(name);
        let away = self.switched_away(name);
        let waits = match away {
            _ if whole => None,
            true => self.switch.as_ref().and_then(|s| s.port_of(&element.ty)),
            false => self.waiting(name),
        };
        match away {
            true => _ = self.caller.whole.remove(name),
            false => self.give_input(name, element, words.clone())?,
        }
        crate::input::set_whole(&mut self.caller.inputs, name, element, words, waits.as_ref());
        Ok(())
    }

    /// The port of input node `name`, of a type of changes, where changes set at it wait for a
    /// run to take them.
    fn waiting(&mut self, name: &str) -> Option<crate::Port> {
        let own = self.giver(name).ok().filter(|g| g.value.as_ref().is_some_and(|v| !v.is_empty())).map(|g| &g.port);
        let own = own.filter(|p| p.changes.is_some()).cloned();
        own.or_else(|| self.producers.iter().find_map(|p| p.waiting(name)))
    }

    /// [`Program::set_input`], without keeping what was set.
    pub(crate) fn give_input(&mut self, name: &str, element: &InputElement, words: Arc<[u32]>) -> Result<(), String> {
        if let Some(f) = &self.failed {
            return Err(f.to_string());
        }
        // An input node read by several parts is in each: every one is given the value; one it
        // is no value for, none is.
        let held: Vec<usize> = (0..self.producers.len()).filter(|&p| self.producers[p].has(name)).collect();
        let theirs = held.iter().map(|&p| self.producers[p].takes(name, element, &words)).collect::<Result<Vec<_>, _>>()?;
        let mine = match (self.giver(name), held.is_empty()) {
            (Ok(g), _) => Some(crate::input::taken(&g.port, &g.element, name, element, &words)?),
            (Err(none), true) => return Err(none),
            (Err(_), false) => None,
        };
        let whole = self.caller.whole.remove(name);
        for (p, words) in held.into_iter().zip(theirs) {
            self.producers[p].set_input(name, words, whole)?;
        }
        if let Some(words) = mine {
            let compared = self.unchanged.counts();
            let changed = self.giver(name)?.set(words, compared, whole)?;
            self.input_changed(name, changed);
        }
        Ok(())
    }

    /// The run just made received the changes set at its input nodes: each of a type of changes
    /// ([`crate::Port::changes`]) holds the empty change from now on, until set again, so that
    /// one left standing is taken in by no second run. A state it filled that starts over later
    /// is given what is held then by the program around ([`Program::restarted`]).
    pub(super) fn changes_received(&mut self) {
        self.emptied.clear();
        let compared = self.unchanged.counts();
        for n in 0..self.plan.nodes.len() {
            let Some(giver) = self.dynamic[n].as_any_mut().downcast_mut::<crate::input::Giver>() else { continue };
            if giver.port.changes.is_none() || giver.value.as_ref().is_none_or(crate::input::SetWords::is_empty) {
                continue;
            }
            let changed = giver.set(Arc::from([]), compared, true).expect("no words are whole elements");
            let name = self.plan.nodes[n].id.clone();
            self.input_changed(&name, changed);
        }
    }

    /// Sets field `field` of input node `name`'s value (in its first element) to `value`, the
    /// rest as it was ([`crate::Field`]); refused as [`Program::set_input`] is, or when the
    /// type has no such field.
    pub fn set_input_field(&mut self, name: &str, field: &str, value: f64) -> Result<(), String> {
        if !self.switched_away(name) {
            self.give_input_field(name, field, value)?;
        }
        crate::input::set_field(&mut self.caller.inputs, name, field, value);
        Ok(())
    }

    /// Sets an input node as `set` says: its whole value, then its fields, as given before.
    pub(crate) fn set_input_again(&mut self, set: &InputSet) -> Result<(), String> {
        if let Some((element, words)) = &set.words {
            self.set_input(&set.name, element, words.one().to_vec())?;
        }
        set.fields.iter().try_for_each(|(f, v)| self.set_input_field(&set.name, f, *v))
    }

    /// What the caller set at its input nodes since compilation, each once, in the order of
    /// their latest change: what a program compiled anew needs to be given as this one is.
    pub(crate) fn inputs_set(&self) -> &[InputSet] {
        &self.caller.inputs
    }

    /// [`Program::set_input_field`], without keeping what was set.
    pub(crate) fn give_input_field(&mut self, name: &str, field: &str, value: f64) -> Result<(), String> {
        if let Some(f) = &self.failed {
            return Err(f.to_string());
        }
        // In every part holding it ([`Program::give_input`]).
        let mut held = false;
        for p in self.producers.iter_mut().filter(|p| p.has(name)) {
            p.set_input_field(name, field, value)?;
            held = true;
        }
        if held && self.own_input(name).is_none() {
            return Ok(());
        }
        let compared = self.unchanged.counts();
        let giver = self.giver(name)?;
        let words = crate::input::with_fields(&giver.port, giver.value.as_ref().map(|v| v.one().to_vec()), &[(field.to_string(), value)])?;
        let changed = giver.set(words.expect("fields given").into(), compared, true)?;
        self.input_changed(name, changed);
        Ok(())
    }

    /// The node object of input node `name`.
    pub(super) fn giver(&mut self, name: &str) -> Result<&mut crate::input::Giver, String> {
        let n = self.plan.nodes.iter().position(|p| p.id == name);
        n.and_then(|n| self.dynamic[n].as_any_mut().downcast_mut::<crate::input::Giver>())
            .ok_or(format!("no input node `{name}`"))
    }

    /// The input nodes read (at any depth) by a node [`Program::set_knob`] remade, or whose state
    /// started over (a switch, a structure taken over, [`Program::start_over`]), since this was last asked, each once: their readers' state started
    /// over, as at the first run, so the program around gives each what is held now: of a world's
    /// changes, the whole world with every change since joined into it, which replaces what waits
    /// there; what waited on the edges from there to that state alone is dropped. Asking takes them.
    pub fn restarted(&mut self) -> Vec<String> {
        // Those filling state a far machine started over, by the values entering it.
        for n in 0..self.plan.nodes.len() {
            let Some(run) = self.far_run(n) else { continue };
            let slots = run.restarted().into_iter().filter_map(|k| self.plan.nodes[n].bound[k]).collect();
            self.inputs_behind(slots).into_iter().for_each(|i| self.restart(i));
        }
        // Those filling state a producer started over as a value arrived there.
        for i in self.producers.iter().flat_map(|p| p.take_restarted()).collect::<Vec<_>>() {
            self.restart(i);
        }
        let named = std::mem::take(&mut self.caller.restarted);
        self.caller.whole.extend(named.iter().cloned());
        named
    }

    /// Input node `input` is one of [`Program::restarted`], named once.
    pub(super) fn restart(&mut self, input: String) {
        if !self.caller.restarted.contains(&input) {
            self.caller.restarted.push(input);
        }
    }

    /// The knobs [`Program::set_knob`] set since compilation, each once with its latest value,
    /// in the order of their latest change: what a program compiled anew needs to be set as
    /// this one is.
    pub fn knobs_set(&self) -> &[Knob] {
        &self.caller.knobs
    }

    /// [`Program::set_knob`], without keeping what was set.
    fn change_knob(&mut self, node: &str, knob: &str, value: f64) -> Result<(), String> {
        if let Some(f) = &self.failed {
            return Err(f.to_string());
        }
        self.settable(node)?;
        // The programs calling open functions over the node as they arrive are told first
        // whether their code builds with the value: they take it with the state made with it.
        for p in self.producers.iter().filter(|p| !p.has(node)) {
            p.try_knob(node, knob, value)?;
        }
        // The part running a far machine's node is the one its run is of.
        let run = match &self.source {
            Source::BuiltStructure(s) => crate::far::run_with(s, node),
            Source::Part => None,
        };
        if let Some(p) = self.producers.iter().position(|p| p.has(run.as_deref().unwrap_or(node))) {
            self.try_knob(node, knob, value)?;
            let restarted = self.producers[p].set_knob(node, knob, value)?;
            restarted.into_iter().for_each(|i| self.restart(i));
            return Ok(());
        }
        if let Some(run) = (0..self.plan.nodes.len()).filter_map(|n| self.far_run(n)).find(|r| r.has(node)) {
            return run.set_knob(node, knob, value);
        }
        self.knob_contained(node, knob, |p| p.set_knob_unguarded(node, knob, value))
    }

    /// Refuses knob `knob` of node `node` of another program at `value` where code of this one
    /// calling open functions over it as they arrived would not build with it; changes nothing.
    pub(crate) fn try_knob(&mut self, node: &str, knob: &str, value: f64) -> Result<(), String> {
        if let Some(f) = &self.failed {
            return Err(f.to_string());
        }
        let arrived: Vec<usize> = self.arrived_of(node);
        self.knob_contained(node, knob, |p| {
            let at = p.followers(&arrived).into_iter().chain(arrived).collect();
            p.try_builds(p.with_knob(at, knob, value)).map_err(|e| format!("knob `{knob}` of `{node}` refused: {e}"))
        })
    }

    /// Refuses a node made again, naming the node it is made again for.
    fn settable(&self, node: &str) -> Result<(), String> {
        let n = self.plan.nodes.iter().position(|p| p.id == node);
        match n.and_then(|n| self.made_again_for(n)) {
            Some(of) => Err(format!("`{node}` is made again over the state of `{of}`, and takes the knobs of `{of}`: set them there")),
            None => Ok(()),
        }
    }

    /// The node as made of the structure that node `n` is made again for, at any depth, if it is.
    pub(super) fn made_again_for(&self, n: usize) -> Option<&str> {
        let again = |m: usize| {
            let late = self.plan.shadow.get(&m).copied().filter(|&o| o != m);
            let crossed = || self.over_gates.iter().find_map(|c| Some(c.closure[c.shadows.iter().position(|&s| s == m)?]));
            late.or_else(crossed)
        };
        let mut at = n;
        while let Some(o) = again(at) {
            at = o;
        }
        let arrived = self.arriving.iter().find_map(|a| Some(&a.origins[a.shadows.iter().position(|&s| s == at)?]));
        arrived.map(String::as_str).or_else(|| (at != n).then(|| self.plan.nodes[at].id.as_str()))
    }

    /// The nodes made again for node `node` of another program as it arrived.
    fn arrived_of(&self, node: &str) -> Vec<usize> {
        let all = self.arriving.iter().flat_map(|a| a.shadows.iter().zip(&a.origins));
        all.filter(|(_, o)| *o == node).map(|(&s, _)| s).collect()
    }

    /// `change` of knob `knob` of node `node`, a crash in it failing the program.
    fn knob_contained(&mut self, node: &str, knob: &str, change: impl FnOnce(&mut Program) -> Result<(), String>) -> Result<(), String> {
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| change(self)));
        out.unwrap_or_else(|panic| {
            let failure = Failure::new(node, format!("panicked while knob `{knob}` changed: {}", panic_text(&*panic)));
            let text = failure.to_string();
            self.failed = Some(failure);
            Err(text)
        })
    }

    /// [`Program::set_knob`] on a node this program runs, a crash not contained.
    fn set_knob_unguarded(&mut self, node: &str, knob: &str, value: f64) -> Result<(), String> {
        let n = self
            .plan
            .nodes
            .iter()
            .position(|p| p.id == node)
            .ok_or(format!("no node `{node}`"))?;
        let k = self.plan.nodes[n]
            .knobs
            .values
            .iter()
            .position(|(name, _)| *name == knob)
            .ok_or(format!("`{node}` has no knob `{knob}`"))?;
        let value = crate::model::as_read(&self.plan.nodes[n].decl.knobs, knob, value);
        if self.plan.nodes[n].knobs.values[k].1 == value {
            return Ok(());
        }
        let refused = |e| format!("knob `{knob}` of `{node}` refused: {e}");
        // The nodes made again for it given its state, made with the value, before anything
        // calls them take the value now; the others, once they are given state made with it.
        let now = self.given_next(n);
        let arrived = self.arrived_of(node);
        let mut later = self.followers(&[n]);
        later.extend(self.followers(&arrived).into_iter().chain(arrived));
        later.retain(|m| !now.contains(m));
        if !later.is_empty() {
            self.try_builds(self.with_knob(now.iter().copied().chain(later).collect(), knob, value)).map_err(refused)?;
        }
        for &m in now.iter().filter(|&&m| m != n) {
            let old = self.words_knobs(m);
            self.given_knobs.insert(m, old);
        }
        self.make_anew(self.with_knob(now.clone(), knob, value)).map_err(refused)?;
        self.filled_again(&now);
        self.state_from_object(n);
        Ok(())
    }

    /// Starts node `node` over, live: its state as at the first run (the input nodes filling it
    /// named by [`Program::restarted`]) and what late edges carry of its outputs empty, each a
    /// grid's of the size it has where it is read, as a switch starts over what it makes otherwise
    /// ([`super::switch`]); nothing is compiled. A history the node reads of its own output starts
    /// again, and no other does: what other nodes made of it before stays. A node on a far
    /// machine starts over there ([`crate::far`]). Refused where there is
    /// no such node, where it is the system's own (an input node, a gate) or made again for
    /// another, and by a failed program.
    pub fn start_over(&mut self, node: &str) -> Result<(), String> {
        self.follow_lost(None, true);
        if let Some(f) = &self.failed {
            return Err(f.to_string());
        }
        self.settable(node)?;
        // The part running a far machine's node is the one its run is of.
        let run = match &self.source {
            Source::BuiltStructure(s) => crate::far::run_with(s, node),
            Source::Part => None,
        };
        let held = |p: &crate::asynchronous::Producer| p.has(run.as_deref().unwrap_or(node));
        // What it gives another part arrives there at a node of its name.
        let here = self.plan.nodes.iter().position(|p| p.id == node);
        if let Some(p) = self.producers.iter().position(held).filter(|_| here.is_none_or(|n| self.known().arrives(n))) {
            let restarted = self.producers[p].start_over(node)?;
            restarted.into_iter().for_each(|i| self.restart(i));
            return Ok(());
        }
        // One on a far machine starts over there.
        if let Some(run) = (0..self.plan.nodes.len()).filter_map(|n| self.far_run(n)).find(|r| r.has(node)) {
            return run.start_over(node);
        }
        let n = here.ok_or(format!("no node `{node}`"))?;
        if self.plan.nodes[n].component.is_empty() {
            return Err(format!("`{node}` is the system's own: it holds no state to start over"));
        }
        self.contained(|p| {
            let all = p.given_next(n);
            all.iter().for_each(|&m| p.object_anew(m));
            p.begin_again(&all);
        })
        .map_err(|f| f.to_string())
    }

    /// The state of `nodes` is what their objects, just made, hold, the input nodes filling it
    /// named, and what late edges carry of their outputs empty.
    pub(super) fn begin_again(&mut self, nodes: &[usize]) {
        nodes.iter().for_each(|&m| self.state_from_object(m));
        self.empty_values(nodes);
        self.filled_again(nodes);
        self.unchanged.run_anew();
    }

    /// The state of `nodes` started over: the input nodes filling it are named, to be given whole
    /// ([`Program::restarted`]), and the changes of theirs that still wait for it, on late and
    /// asynchronous edges, are dropped, being among what is given. Those another state, an output
    /// or another part is made of too stay, as do those made of more than those inputs, which
    /// nothing gives again.
    pub(super) fn filled_again(&mut self, nodes: &[usize]) {
        self.inputs_read(nodes).into_iter().for_each(|i| self.restart(i));
        // Per value read on the way from the inputs, its reader and its slot.
        let read = |p: &Program, n: usize| p.slots_read(n).into_iter().map(move |s| (n, s)).collect::<Vec<_>>();
        let mut todo: Vec<(usize, usize)> = nodes.iter().filter(|&&n| self.holds_state(n)).flat_map(|&n| read(self, n)).collect();
        let mut i = 0;
        while i < todo.len() {
            let (reader, slot) = todo[i];
            i += 1;
            let Some(&(w, _)) = self.plan.writer.get(&slot) else { continue };
            let dropped = self.plan.ports[slot].changes.is_some() && self.given_again(slot);
            if dropped && self.plan.late.contains_key(&slot) && self.fills_alone(reader, nodes) {
                self.emptied.insert(slot);
            }
            if self.known.arrives(w) {
                if dropped && self.fills_alone(w, nodes) {
                    self.feeds.iter().for_each(|f| f.empty(&self.plan.nodes[w].id));
                }
            } else if !self.holds_state(w) {
                let more = read(self, w).into_iter().filter(|r| !todo.contains(r)).collect::<Vec<_>>();
                todo.extend(more);
            }
        }
    }

    /// Whether the value of `slot` is made of input nodes alone, through nodes holding no state:
    /// given again, they make all of it again.
    fn given_again(&self, slot: usize) -> bool {
        let (mut slots, mut i) = (vec![slot], 0);
        while i < slots.len() {
            let Some(&(w, _)) = self.plan.writer.get(&slots[i]) else { return false };
            i += 1;
            if self.own_input(&self.plan.nodes[w].id).is_some() || self.known.given_again(w) {
                continue;
            }
            let read = self.slots_read(w);
            if read.is_empty() || self.known.arrives(w) || self.holds_state(w) || self.far_run(w).is_some() {
                return false;
            }
            slots.extend(read.into_iter().filter(|s| !slots.contains(s)).collect::<Vec<_>>());
        }
        true
    }

    /// Whether what node `n` reads goes into the state of `nodes` and nowhere else: into no other
    /// state, no output and no other part.
    fn fills_alone(&self, n: usize, nodes: &[usize]) -> bool {
        let given = self.gives.iter().flat_map(|g| &g.1);
        let shown: HashSet<usize> = self.outputs.iter().chain(given).map(|o| o.1).collect();
        let (mut made, mut i) = (vec![n], 0);
        while i < made.len() {
            let m = made[i];
            i += 1;
            if self.holds_state(m) && nodes.contains(&m) {
                continue;
            }
            let slots = &self.plan.nodes[m].slots;
            if self.holds_state(m) || self.far_run(m).is_some() || slots.iter().any(|s| shown.contains(s)) {
                return false;
            }
            let reads = |r: &usize| self.plan.nodes[*r].bound.iter().flatten().any(|&s| slots.contains(&self.plan.late_source(s)));
            made.extend((0..self.plan.nodes.len()).filter(|r| reads(r) && !made.contains(r)).collect::<Vec<_>>());
        }
        true
    }

    /// Empties what late edges carry of the outputs of `nodes`, which start over: what the next
    /// run reads of them is what the first would ([`Program::carry_late`], [`Program::carry_open`]).
    pub(super) fn empty_values(&mut self, nodes: &[usize]) {
        let outputs: HashSet<usize> = nodes.iter().flat_map(|&n| self.plan.nodes[n].slots.iter().copied()).collect();
        for s in (0..self.slots.len()).filter(|&s| outputs.contains(&self.plan.late_source(s))) {
            self.slots[s] = Slot::default();
        }
        self.empty_now.extend(outputs.into_iter().filter(|&s| self.plan.ports[s].stored.is_none()));
    }

    /// Makes the object of node `m` anew from its knobs, its state as at the first run.
    pub(super) fn object_anew(&mut self, m: usize) {
        let p = &self.plan.nodes[m];
        self.dynamic[m] = (p.decl.new)(&p.knobs);
        self.mates.remove(&m);
    }

    /// Those of [`Program::state_inputs`], each to be given whole next, as those
    /// [`Program::restarted`] names: of a program made anew, what was set before set again.
    pub(crate) fn begun(&mut self) -> Vec<String> {
        let named = self.state_inputs();
        self.caller.whole.extend(named.iter().cloned());
        named
    }

    /// The state of node `n` is what its object, just made, holds: every copy is made of it again.
    fn state_from_object(&mut self, n: usize) {
        self.states[n].copies.clear();
        self.states[n].stale = false;
    }

    /// The input nodes filling the state of every node holding state: those a program made anew
    /// is given what is held now of (of a world's changes: the whole world with every change
    /// since joined into it), as at the first run their first value; what
    /// [`Program::restarted`] names when every node is remade.
    pub(crate) fn state_inputs(&self) -> Vec<String> {
        let mut all = self.inputs_read(&(0..self.plan.nodes.len()).collect::<Vec<_>>());
        // A far machine's nodes may hold state filled by whatever enters it.
        let far = (0..self.plan.nodes.len()).filter(|&n| self.far_run(n).is_some());
        let far = self.inputs_behind(far.flat_map(|n| self.plan.nodes[n].bound.iter().copied().flatten()).collect());
        for i in far.iter().chain(self.producers.iter().flat_map(|p| &p.state_inputs)) {
            if !all.contains(i) {
                all.push(i.clone());
            }
        }
        all
    }

    /// The input nodes filling the state of those of `nodes` that hold state, as at the first
    /// run: those the functions writing the state read, directly or through nodes holding no
    /// state (whose outputs are made anew from their inputs each run). A node holding state
    /// on the way keeps its outputs: nothing behind it is given again.
    pub(super) fn inputs_read(&self, nodes: &[usize]) -> Vec<String> {
        self.inputs_behind(nodes.iter().filter(|&&m| self.holds_state(m)).flat_map(|&m| self.slots_read(m)).collect())
    }

    /// Whether node `m` holds state.
    fn holds_state(&self, m: usize) -> bool {
        use crate::model::{Read, Write};
        self.plan.nodes[m].decl.functions.iter().any(|f| f.writes.contains(&Write::State) || f.reads.contains(&Read::State))
    }

    /// The slots node `m` reads: of a node holding state, those its state's writers read.
    fn slots_read(&self, m: usize) -> Vec<usize> {
        use crate::model::{Read, Write};
        let node = &self.plan.nodes[m];
        let fns = node.decl.functions.iter().filter(|f| !self.holds_state(m) || f.writes.contains(&Write::State));
        let read = fns.flat_map(|f| f.reads.iter().filter_map(|r| match r {
            Read::Input { input, .. } => Some(*input),
            Read::State => None,
        }));
        read.filter_map(|k| node.bound.get(k).copied().flatten()).collect()
    }

    /// The input nodes the values of `slots` are made of, directly or through nodes holding no
    /// state, those of other sections too ([`Program::inputs_read`]).
    fn inputs_behind(&self, mut slots: Vec<usize>) -> Vec<String> {
        let inputs: Vec<String> = self.inputs().into_iter().map(|i| i.0).collect();
        let (mut seen, mut found, mut i): (_, Vec<String>, _) = (vec![], vec![], 0);
        while i < slots.len() {
            let writer = self.plan.writer.get(&slots[i]).map(|w| w.0);
            i += 1;
            let Some(w) = writer else { continue };
            let id = &self.plan.nodes[w].id;
            if let Some(fills) = self.known.fills(w) {
                let more: Vec<String> = fills.iter().filter(|i| !found.contains(i)).cloned().collect();
                found.extend(more);
            } else if inputs.contains(id) {
                if !found.contains(id) {
                    found.push(id.clone());
                }
            } else if !self.holds_state(w) && !seen.contains(&w) {
                seen.push(w);
                slots.extend(self.slots_read(w));
            }
        }
        found
    }

    /// The knobs of each of `nodes`, `knob` at `value`.
    fn with_knob(&self, nodes: Vec<usize>, knob: &str, value: f64) -> KnobsOf {
        let of = |m: usize| self.plan.nodes[m].knobs.values.iter().map(|(name, v)| if *name == knob { value } else { *v }).collect();
        nodes.into_iter().map(|m| (m, of(m))).collect()
    }

    /// The nodes made again given the state of one of `nodes`, at any depth: as it ended the
    /// run before, past a gate.
    fn followers(&self, nodes: &[usize]) -> Vec<usize> {
        let mut all: Vec<usize> = nodes.to_vec();
        let mut i = 0;
        while i < all.len() {
            let more: Vec<usize> = self.late_of(all[i]).chain(self.past_gates(all[i])).collect();
            all.extend(more.into_iter().filter(|m| !nodes.contains(m)));
            i += 1;
        }
        all.split_off(nodes.len())
    }

    /// Node `n`, and the nodes made again given its state as it stands now before anything
    /// calls them: as the run before ended, and past gates.
    fn given_next(&self, n: usize) -> Vec<usize> {
        let mut all: Vec<usize> = std::iter::once(n).chain(self.late_of(n)).collect();
        let mut i = 0;
        while i < all.len() {
            let more: Vec<usize> = self.past_gates(all[i]).collect();
            all.extend(more);
            i += 1;
        }
        all
    }

    /// The node made again as node `n` ended the run before, if one is.
    fn late_of(&self, n: usize) -> impl Iterator<Item = usize> {
        self.plan.shadow.iter().filter(move |&(&s, &o)| o == n && s != n).map(|(&s, _)| s)
    }

    /// The nodes made again for node `n` past the gates its state crosses.
    fn past_gates(&self, n: usize) -> impl Iterator<Item = usize> {
        self.over_gates.iter().flat_map(move |c| c.closure.iter().zip(&c.shadows).filter(move |(x, _)| **x == n).map(|(_, &s)| s))
    }

    /// The knobs the state node `m` holds was made with: its own, or, of a node made again,
    /// those its state was given with.
    pub(super) fn words_knobs(&self, m: usize) -> Vec<f64> {
        let own = || self.plan.nodes[m].knobs.values.iter().map(|(_, v)| *v).collect();
        self.given_knobs.get(&m).cloned().unwrap_or_else(own)
    }

    /// Node `m`, made again, is given state made with `knobs`: remade with them if it was made
    /// with others, its code rebuilt.
    pub(super) fn give_knobs(&mut self, m: usize, knobs: Vec<f64>) {
        if knobs.is_empty() {
            return;
        }
        if self.plan.nodes[m].knobs.values.iter().zip(&knobs).any(|((_, a), b)| a != b)
            && let Err(e) = self.make_anew(vec![(m, knobs.clone())])
        {
            panic!("with the knobs its state was made with: {e}");
        }
        self.given_knobs.insert(m, knobs);
    }

    /// Sets the knobs of each of `nodes`; returns those it had.
    fn put_knobs(&mut self, nodes: KnobsOf) -> KnobsOf {
        let mut had = vec![];
        for (m, values) in nodes {
            let knobs = self.plan.nodes[m].knobs.values.iter_mut();
            had.push((m, knobs.zip(values).map(|((_, old), v)| std::mem::replace(old, v)).collect()));
        }
        had
    }

    /// The nodes whose code function `f` of node `n` is compiled from: its own, that of the
    /// writers its reads fuse, and that of the open functions any of them calls, the empty value's
    /// a slot may hold instead among them.
    fn compiled_from(&self, n: usize, f: usize) -> Vec<usize> {
        let mut nodes: Vec<usize> = self.compiled_together(n, f).into_iter().map(|(m, _)| m).collect();
        let mut k = 0;
        while let Some(&m) = nodes.get(k) {
            let open = self.plan.nodes[m].bound.iter().flatten().filter(|&&s| self.plan.ports[s].stored.is_none());
            for s in open {
                let given = self.plan.writer.get(s).map(|w| w.0).into_iter().chain(self.plan.empty.get(s).copied());
                nodes.extend(given.filter(|m| !nodes.contains(m)).collect::<Vec<_>>());
            }
            k += 1;
        }
        nodes
    }

    /// Those of `keys` (node, function, engine) whose code, the reads fused as the plan has
    /// them, holds knob values of any of `nodes`.
    fn holding_now(&self, keys: impl Iterator<Item = (usize, usize, usize)>, nodes: &[usize]) -> Vec<(usize, usize, usize)> {
        // Per engine, those of `nodes` whose values its code holds.
        let bakes = |e: &Engine, m: usize| e.backend.bakes_knobs(&self.plan, m);
        let baked = |e: &Engine| nodes.iter().copied().filter(|&m| bakes(e, m)).collect();
        let baked: Vec<Vec<usize>> = self.engines.iter().map(baked).collect();
        let holds = |&(m, f, e): &(usize, usize, usize)| {
            !baked[e].is_empty() && self.compiled_from(m, f).iter().any(|n| baked[e].contains(n))
        };
        keys.filter(holds).collect()
    }

    /// [`Program::holding_now`] of builds made with the reads `inline` fused: a fused form not
    /// run yet.
    pub(super) fn holding(&mut self, keys: &[(usize, usize, usize)], inline: &HashSet<(usize, usize, usize)>, nodes: &[usize]) -> Vec<(usize, usize, usize)> {
        let own = std::mem::replace(&mut self.plan.inline, inline.clone());
        let holding = self.holding_now(keys.iter().copied(), nodes);
        self.plan.inline = own;
        holding
    }

    /// The code holding knob values of `nodes` (node, its knobs) built with them, where the
    /// rest is as it stands; refused, nothing changed, if any does not build.
    fn builds_with(&mut self, nodes: &[(usize, Vec<f64>)]) -> Result<(Made, KnobsOf), Invalid> {
        let had = self.put_knobs(nodes.to_vec());
        let of: Vec<usize> = nodes.iter().map(|n| n.0).collect();
        let mut rebuild = self.holding_now(self.built.keys().copied(), &of);
        rebuild.sort();
        let mut made = vec![];
        for key @ (m, f, e) in rebuild {
            let engine = &self.engines[e];
            let (b, cost) = build_timed(&*engine.backend, engine.api, &self.plan, (m, f), BuildWhen::Knob);
            self.counted.build_costs.push(cost);
            match b {
                Ok(b) => made.push((key, b)),
                Err(err) => {
                    self.put_knobs(had);
                    return Err(err);
                }
            }
        }
        Ok((made, had))
    }

    /// Whether the code holding knob values of `nodes` builds with them; changes nothing.
    fn try_builds(&mut self, nodes: KnobsOf) -> Result<(), Invalid> {
        let (_, had) = self.builds_with(&nodes)?;
        self.put_knobs(had);
        Ok(())
    }

    /// Makes `nodes` anew from the knobs given with each; code holding knob values is built
    /// with them first: if any fails, nothing is changed.
    fn make_anew(&mut self, nodes: KnobsOf) -> Result<(), Invalid> {
        self.rebuild(&nodes)?;
        nodes.into_iter().for_each(|(m, _)| self.object_anew(m));
        Ok(())
    }

    /// The code holding knob values of `nodes` built with those given and run from now on.
    pub(super) fn rebuild(&mut self, nodes: &[(usize, Vec<f64>)]) -> Result<(), Invalid> {
        let (remade, _) = self.builds_with(nodes)?;
        // Built code rebuilt (a function with fused reads) is compared with the dynamic form of
        // the remade node.
        let mut functions: Vec<(usize, usize)> = remade
            .iter()
            .map(|&((m, f, _), _)| (m, f))
            .filter(|&(m, f)| self.plan.inline.iter().any(|&(a, b, _)| (a, b) == (m, f)))
            .collect();
        self.built.extend(remade);
        // Of a fused form being built or checked, the code holding the old value is built again,
        // the rest stands: one being built finds what when it is taken ([`Program::take_builds`]).
        let of: Vec<usize> = nodes.iter().map(|n| n.0).collect();
        if let Some(p) = &mut self.fused_build {
            p.changed.extend(&of);
        }
        match self.checking.take() {
            Some(Checking { shown: Shown::Dynamic { form, mut made }, .. }) => {
                let keys: Vec<_> = made.iter().map(|(k, _)| *k).collect();
                let stale = self.holding(&keys, &form.inline, &of);
                made.retain(|(k, _)| !stale.contains(k));
                self.build_rest(form, keys, made, vec![]);
            }
            Some(Checking { functions: before, shown: Shown::Built { .. }, .. }) => functions.extend(before),
            None => {}
        }
        let functions = each_once(functions);
        if self.swap_checks > 0 && !functions.is_empty() {
            self.check_beside(functions, BuildWhen::Knob);
        }
        Ok(())
    }
}
