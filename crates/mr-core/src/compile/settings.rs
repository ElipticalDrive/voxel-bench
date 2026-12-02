//! Knobs and inputs set on a running program.

use std::collections::HashSet;
use std::sync::Arc;

use crate::{input::InputSet, renderer::Knob};
use super::{
    Program, each_once,
    builds::{BuildWhen, build_timed},
    checks::{Checking, Shown},
    failure::{Failure, panic_text},
};

impl Program {
    /// The value `word` gives knob `knob` of node `node`: a number, or the name of one of the
    /// modes the knob declares.
    pub fn knob_value(&self, node: &str, knob: &str, word: &str) -> Result<f64, String> {
        let n = self.plan.nodes.iter().find(|p| p.id == node).ok_or(format!("no node `{node}`"))?;
        crate::model::knob_value(&n.decl.knobs, knob, word)
    }

    /// Sets knob `knob` of node `node` to `value`, live: the node is made anew from its knobs
    /// (its state starts over, as at the first frame), its words are uploaded again where
    /// used, and code holding knob values (by `Backend::bakes_knobs`) is rebuilt on its
    /// engine. If that code does not build with the new value, the change is refused and the
    /// program runs on as before. A crash while changing it fails the program
    /// ([`Program::failure`]), as a crash in a frame does; a failed program refuses changes.
    pub fn set_knob(&mut self, node: &str, knob: &str, value: f64) -> Result<(), String> {
        self.change_knob(node, knob, value)?;
        self.knobs_set.retain(|(n, k, _)| (n.as_str(), k.as_str()) != (node, knob));
        self.knobs_set.push((node.into(), knob.into(), value));
        Ok(())
    }

    /// Sets input node `name`'s value (in its type's stored form) from the next frame on, until
    /// set again. Unlike a knob it remakes no node and builds nothing. Refused, with nothing
    /// changed, when there is no such input (one nothing reads is dropped), when the words are
    /// not whole elements of its type, or when the program has failed.
    pub fn set_input(&mut self, name: &str, words: Vec<u32>) -> Result<(), String> {
        let words = Arc::new(words);
        self.give_input(name, words.clone())?;
        self.inputs_set.retain(|i| i.name != name);
        self.inputs_set.push(InputSet { name: name.into(), words: Some(words), fields: vec![] });
        Ok(())
    }

    /// [`Program::set_input`], without keeping what was set.
    pub(crate) fn give_input(&mut self, name: &str, words: Arc<Vec<u32>>) -> Result<(), String> {
        if let Some(f) = &self.failed {
            return Err(f.to_string());
        }
        if let Some(p) = self.producers.iter_mut().find(|p| p.has(name)) {
            return p.set_input(name, words);
        }
        self.giver(name)?.set(words)
    }

    /// Sets field `field` of input node `name`'s value (in its first element) to `value`, the
    /// rest as it was ([`crate::Field`]); refused as [`Program::set_input`] is, or when the
    /// type has no such field.
    pub fn set_input_field(&mut self, name: &str, field: &str, value: f64) -> Result<(), String> {
        self.give_input_field(name, field, value)?;
        let at = self.inputs_set.iter().position(|i| i.name == name);
        let mut set = at.map_or_else(|| InputSet { name: name.into(), words: None, fields: vec![] }, |i| self.inputs_set.remove(i));
        set.fields.retain(|(f, _)| f != field);
        set.fields.push((field.into(), value));
        self.inputs_set.push(set);
        Ok(())
    }

    /// Sets an input node as `set` says: its whole value, then its fields, as given before.
    pub fn set_input_again(&mut self, set: &InputSet) -> Result<(), String> {
        if let Some(words) = &set.words {
            self.set_input(&set.name, words.to_vec())?;
        }
        set.fields.iter().try_for_each(|(f, v)| self.set_input_field(&set.name, f, *v))
    }

    /// What the caller set at its input nodes since compilation, each once, in the order of
    /// their latest change: what a program compiled anew needs to be given as this one is.
    pub fn inputs_set(&self) -> &[InputSet] {
        &self.inputs_set
    }

    /// [`Program::set_input_field`], without keeping what was set.
    fn give_input_field(&mut self, name: &str, field: &str, value: f64) -> Result<(), String> {
        if let Some(f) = &self.failed {
            return Err(f.to_string());
        }
        if let Some(p) = self.producers.iter_mut().find(|p| p.has(name)) {
            return p.set_input_field(name, field, value);
        }
        let giver = self.giver(name)?;
        let words = crate::input::with_fields(&giver.port, giver.value.as_ref().map(|v| v.to_vec()), &[(field.to_string(), value)])?;
        giver.set(Arc::new(words.expect("fields given")))
    }

    /// The node object of input node `name`.
    fn giver(&mut self, name: &str) -> Result<&mut crate::input::Giver, String> {
        let n = self.plan.nodes.iter().position(|p| p.id == name);
        n.and_then(|n| self.dynamic[n].as_any_mut().downcast_mut::<crate::input::Giver>())
            .ok_or(format!("no input node `{name}`"))
    }

    /// The knobs [`Program::set_knob`] set since compilation, each once with its latest value,
    /// in the order of their latest change: what a program compiled anew needs to be set as
    /// this one is.
    pub fn knobs_set(&self) -> &[Knob] {
        &self.knobs_set
    }

    /// [`Program::set_knob`], without keeping what was set.
    fn change_knob(&mut self, node: &str, knob: &str, value: f64) -> Result<(), String> {
        if let Some(f) = &self.failed {
            return Err(f.to_string());
        }
        if let Some(p) = self.producers.iter().find(|p| p.has(node)) {
            return p.set_knob(node, knob, value);
        }
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.set_knob_unguarded(node, knob, value)
        }));
        out.unwrap_or_else(|panic| {
            let failure = Failure {
                at: node.to_string(),
                reason: format!("panicked while knob `{knob}` changed: {}", panic_text(&*panic)),
            };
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
        let old = self.plan.nodes[n].knobs.values[k].1;
        if old == value {
            return Ok(());
        }
        // The node's shadow ([`Plan::shadow`]) is made with its knobs.
        let mut set: Vec<usize> = self.plan.shadow.iter().filter(|&(_, &o)| o == n).map(|(&s, _)| s).collect();
        set.push(n);
        for &m in &set {
            self.plan.nodes[m].knobs.values[k].1 = value;
        }
        // Code holding knob values is built with the new one first: if any fails, the change
        // is refused with nothing else changed.
        let mut rebuild = HashSet::new();
        for e in self.built.keys().map(|k| k.2) {
            if set.iter().any(|&m| self.engines[e].backend.bakes_knobs(&self.plan, m)) {
                rebuild.insert(e);
            }
        }
        let mut remade = vec![];
        for &key @ (m, f, e) in self.built.keys() {
            if rebuild.contains(&e) {
                let engine = &self.engines[e];
                let (b, cost) =
                    build_timed(&*engine.backend, engine.api, &self.plan, (m, f), BuildWhen::Knob);
                self.build_costs.push(cost);
                match b {
                    Ok(b) => remade.push((key, b)),
                    Err(err) => {
                        for &m in &set {
                            self.plan.nodes[m].knobs.values[k].1 = old;
                        }
                        return Err(format!("knob `{knob}` of `{node}` refused: {err}"));
                    }
                }
            }
        }
        // Built code rebuilt (a function with fused reads) is compared with the dynamic form of
        // the remade node.
        let mut functions: Vec<(usize, usize)> = remade
            .iter()
            .map(|&((m, f, _), _)| (m, f))
            .filter(|&(m, f)| self.plan.inline.iter().any(|&(a, b, _)| (a, b) == (m, f)))
            .collect();
        self.built.extend(remade);
        self.knob_changes += 1;
        let p = &self.plan.nodes[n];
        self.dynamic[n] = (p.decl.new)(&p.knobs);
        self.states[n].copies.clear();
        self.states[n].stale = false;
        // A fused form built or being checked holds code made with the old value: built again.
        match self.checking.take() {
            Some(Checking { shown: Shown::Dynamic { form, made }, .. }) => {
                let keys = made.iter().map(|(k, _)| *k).collect();
                self.build_later(form, keys);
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
