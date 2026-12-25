//! Features switched while a program runs, without waiting for it to be compiled again.
//!
//! A view input states the set of its features that may be switched at run time by its knobs
//! `switchable.FEATURE` (1: in the set; 0, or not given: not), one per feature its type states
//! ([`crate::Parts::stated`]). The set empty, nothing here is made and nothing is paid for. A
//! member the structure cannot be switched to (requested, or no longer requested, where its program
//! would be refused) is refused with its name and the reasons the request gives.
//!
//! A switch is the feature's own knob of the view (`lighting`, set as any knob is:
//! [`Program::set_knob`] on the input node), needing no recompilation: it chooses between
//! programs compiled for the combinations of the set, each folded for its own combination, so no
//! path carries a flag for it. Work is linear in the set: beside the present combination, the
//! ones a single switch away are compiled in the background (k for k features, never 2^k), on
//! the present program's engines, their code found in the back ends' caches where unchanged;
//! after a switch, the new neighbours. A combination left is kept, up to the cap of
//! [`Options::kept_paths`] besides the neighbours, the least recently used dropped, and
//! while no producer came or went since it was compiled. A switch to one compiled is made at
//! once, between two runs; to one not compiled yet (several switches at once) the present program runs on until it is, and [`Program::switching`] says it waits.
//!
//! The program switched to takes over what runs by the rule a program compiled anew has
//! ([`Program::observe`]): every node both hold keeps its object and its state; a node only the
//! new one has starts as compiled; one only the old one has is dropped with it. What is made,
//! however far back and over late edges too, of something now made otherwise starts over, state
//! and late values, and the input nodes filling such state are named ([`Program::restarted`]); in
//! another section, as the first value made otherwise arrives there ([`super::since`]);
//! what keeps histories of the outputs outside is told too ([`Program::switched`]). Input values
//! set are kept, also for input nodes the new one lacks, and given again where a later switch
//! brings them back.
//!
//! What the set's programs take and give is stated once, over all its combinations: the input
//! nodes any of them has, which one requesting every member does (a feature brings ports, and
//! takes none away), and the outputs each computes, those the running program does. Every program
//! is compiled for them, and compiled again as the outputs asked for change ([`super::asked`]),
//! so a switch finds none made for others. Their devices need no stating: every node of the
//! structure stands in every combination, so each runs on the same ones.
//!
//! A producer of asynchronous edges is taken over with its state as a program
//! compiled anew takes it over, by the same function ([`Beside::takes_over`]): compiled beside the
//! running one, on its producers' lines, a combination starts no producer of its own; switched
//! to, each running producer is compiled anew from its part there where that differs.
use std::sync::mpsc::{Receiver, Sender, channel};

use crate::{Library, structure::BuiltStructure};
use super::{Invalid, Options, Program, asked::Asked, failure::invalid, program::{Beside, Running}};

/// The prefix of a view's knobs stating the switchable set: `switchable.FEATURE`.
pub const SWITCHABLE: &str = "switchable.";

crate::wire::wired! {
    /// One feature of the set: the input node stating it and the feature.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Member {
        /// The view input node.
        pub input: String,
        /// The feature, as its type states it.
        pub feature: String,
    }
}

/// A combination of the set: per member, in the set's order, whether it is on.
pub type Combination = Vec<bool>;

crate::wire::wired! {
    /// What [`Program::switching`] says of the switchable set.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Switching {
        /// The set, in the order the combinations list it.
        pub set: Vec<Member>,
        /// The combination running.
        pub present: Combination,
        /// The combinations compiled and ready, the least recently used first.
        pub prepared: Vec<Combination>,
        /// The combinations being compiled.
        pub preparing: Vec<Combination>,
        /// A combination switched to that is not ready yet: the present one runs until it is.
        pub waiting: Option<Combination>,
        /// The programs compiled for the set since the first, which is among them.
        pub compiled: usize,
        /// Combinations whose program could not be made, and why: never switched to.
        pub refused: Vec<(Combination, String)>,
    }
}

/// A program compiled for a combination: made with the knobs of `generation`.
type Prepared = (Combination, u64, Beside);

/// What comes back from the background: the combination, the generation it was asked in, the
/// program or why there is none.
type Arrived = (Combination, u64, Result<Beside, Vec<Invalid>>);

/// The switchable set of a running program and the programs compiled for it.
pub(crate) struct Switches {
    set: Vec<Member>,
    present: Combination,
    /// The structure as given, for the present combination.
    structure: BuiltStructure,
    options: Options,
    lib: Library,
    /// The input nodes of all its combinations.
    inputs: Vec<String>,
    /// The outputs every program of the set computes: those the running one does.
    outputs: Asked,
    prepared: Vec<Prepared>,
    preparing: Vec<(Combination, u64)>,
    waiting: Option<Combination>,
    compiled: usize,
    refused: Vec<(Combination, String)>,
    /// Counts changes of what its programs are compiled with (knobs outside the set, the outputs
    /// computed): a program compiled before one is not used.
    generation: u64,
    send: Sender<Arrived>,
    arrive: Receiver<Arrived>,
}

/// Whether input node `input` of `structure` requests `feature` (its knob of that name is 1).
fn requests(structure: &BuiltStructure, input: &str, feature: &str) -> bool {
    let spec = structure.inputs.iter().find(|i| i.name == input);
    spec.and_then(|i| i.fields.iter().rev().find(|f| f.0 == feature)).is_some_and(|f| f.1 == 1.0)
}

/// `structure` requesting the features of `set` as `c` says.
fn with(structure: &BuiltStructure, set: &[Member], c: &[bool]) -> BuiltStructure {
    let mut g = structure.clone();
    for (m, &on) in set.iter().zip(c) {
        // Another structure handed may have no such input node.
        let Some(spec) = g.inputs.iter_mut().find(|i| i.name == m.input) else { continue };
        spec.fields.retain(|f| f.0 != m.feature);
        spec.fields.push((m.feature.clone(), f64::from(u8::from(on))));
    }
    g
}

/// The combinations one switch away from `c`.
fn neighbours(c: &[bool]) -> impl Iterator<Item = Combination> + '_ {
    (0..c.len()).map(move |k| {
        let mut n = c.to_vec();
        n[k] = !n[k];
        n
    })
}

/// The input nodes `structure` has as compiled: those of its members among them, those nothing
/// reads or a feature off leaves out not; no code made.
fn input_nodes(structure: &BuiltStructure, lib: &Library) -> Vec<String> {
    let made = super::stages(structure, lib, &[]);
    let ((_, inputs), _) = crate::input::expand(&made.traced, &made.lib);
    inputs.into_iter().map(|i| i.node).collect()
}

/// The set `structure` states (module doc), in the order of its input nodes and their knobs; with
/// the refusals of what it states: a knob of a feature the input's type does not state, a value
/// other than 0 or 1.
pub(crate) fn stated(structure: &BuiltStructure, lib: &Library) -> (Vec<Member>, Vec<Invalid>) {
    let (mut set, mut refused) = (vec![], vec![]);
    for i in &structure.inputs {
        let named = i.fields.iter().filter_map(|(f, v)| Some((f.strip_prefix(SWITCHABLE)?, *v)));
        for (name, v) in named {
            let stated = crate::features::stated_by(lib, &i.ty);
            let Some(feature) = stated.iter().find(|s| **s == name).map(|f| f.to_string()) else {
                let why = format!("knob `{SWITCHABLE}{name}`: its type `{}` states no feature `{name}`", i.ty);
                refused.push(invalid(&i.name, why));
                continue;
            };
            let member = Member { input: i.name.clone(), feature };
            match v {
                0.0 => set.retain(|m| *m != member),
                1.0 if !set.contains(&member) => set.push(member),
                1.0 => {}
                v => refused.push(invalid(&i.name, format!("knob `{SWITCHABLE}{name}` is 1 (switchable) or 0, not {v}"))),
            }
        }
    }
    (set, refused)
}

/// The refusals of the members of `set` for `structure` (itself not refused): each combination one
/// switch away checked as compiling it would, no code made, its refusals named by the member.
pub(crate) fn unswitchable(structure: &BuiltStructure, lib: &Library, options: Options, set: &[Member]) -> Vec<Invalid> {
    let present: Combination = set.iter().map(|m| requests(structure, &m.input, &m.feature)).collect();
    let mut refused = vec![];
    for (k, (m, c)) in set.iter().zip(neighbours(&present)).enumerate() {
        let on = c[k];
        for e in Program::refused(&with(structure, set, &c), lib, options) {
            let why = format!(
                "`{}` of the switchable set cannot be switched {}: {}: {}",
                m.feature,
                if on { "on" } else { "off" },
                e.at,
                e.reason
            );
            refused.push(invalid(&m.input, why));
        }
    }
    refused
}

impl Switches {
    /// The set `set` of `program` (compiled from `structure` with `options`), its neighbours being
    /// compiled.
    pub(crate) fn start(program: &Program, set: Vec<Member>, structure: &BuiltStructure, options: Options, lib: &Library) -> Switches {
        let present: Combination = set.iter().map(|m| requests(structure, &m.input, &m.feature)).collect();
        let inputs = input_nodes(&with(structure, &set, &vec![true; set.len()]), lib);
        let (send, arrive) = channel();
        let mut s = Switches {
            set,
            present,
            structure: structure.clone(),
            options,
            lib: lib.clone(),
            inputs,
            outputs: program.computes.clone(),
            prepared: vec![],
            preparing: vec![],
            waiting: None,
            compiled: 1,
            refused: vec![],
            generation: 0,
            send,
            arrive,
        };
        s.prepare_around(program);
        s
    }

    /// The port of an input node of the type named `ty`, where its values are changes.
    pub(crate) fn port_of(&self, ty: &str) -> Option<crate::Port> {
        crate::input::stored_type(&self.lib, ty).ok().filter(|p| p.changes.is_some())
    }

    /// The member `(input, knob)` is, if any.
    pub(crate) fn member(&self, input: &str, knob: &str) -> Option<usize> {
        self.set.iter().position(|m| m.input == input && m.feature == knob)
    }

    /// The combination switches lead to: the one waited for, else the present one.
    pub(crate) fn heading(&self) -> Combination {
        self.waiting.clone().unwrap_or_else(|| self.present.clone())
    }

    /// Compiles `c` in the background, beside `program`, unless it is ready or being compiled.
    fn prepare(&mut self, c: Combination, program: &Program) {
        let known = |p: &Combination| *p == c;
        let generation = self.generation;
        if self.prepared.iter().any(|p| known(&p.0)) || self.preparing.iter().any(|p| known(&p.0) && p.1 == generation) {
            return;
        }
        let structure = with(&self.structure, &self.set, &c);
        let (lib, options) = (self.lib.clone(), self.options);
        let running = Running { computes: self.outputs.clone(), ..program.running() };
        let send = self.send.clone();
        self.preparing.push((c.clone(), generation));
        let spawned = std::thread::Builder::new().name("a switch prepared".into()).spawn(move || {
            let made = Program::compiled_beside(&structure, &lib, options, running, Some(&structure));
            let _ = send.send((c, generation, made));
        });
        if let Err(e) = spawned {
            let c = self.preparing.pop().expect("pushed").0;
            self.refused.push((c, format!("no thread to compile it on: {e}")));
        }
    }

    /// Drops what cannot take over from `program`: compiled before a producer, or what the
    /// caller's part gives them, came or went.
    fn drop_stale(&mut self, program: &Program) {
        let now = program.running();
        self.prepared.retain(|p| p.2.goes_on(&now));
    }

    /// Compiles the neighbours of the present combination and the one waited for.
    fn prepare_around(&mut self, program: &Program) {
        self.drop_stale(program);
        let around: Vec<Combination> = neighbours(&self.present).chain(self.waiting.clone()).collect();
        around.into_iter().for_each(|c| self.prepare(c, program));
    }

    /// What its programs are compiled with changed: all but `program`, which runs, compiled again.
    fn prepare_anew(&mut self, program: &Program) {
        self.generation += 1;
        self.prepared.clear();
        self.prepare_around(program);
    }

    /// `program`, computing other outputs, runs from now on: so does every program of the set.
    pub(super) fn computing_as(&mut self, program: &Program) {
        self.outputs = program.computes.clone();
        self.prepare_anew(program);
    }

    /// Takes what arrived from the background; `wait`: until nothing is being compiled.
    fn arrived(&mut self, wait: bool) {
        loop {
            let next = match wait && !self.preparing.is_empty() {
                true => self.arrive.recv().ok(),
                false => self.arrive.try_recv().ok(),
            };
            let Some((c, generation, made)) = next else { break };
            self.preparing.retain(|p| (&p.0, p.1) != (&c, generation));
            if generation != self.generation {
                continue;
            }
            match made {
                Ok(p) => {
                    self.compiled += 1;
                    self.prepared.push((c, generation, p));
                }
                Err(e) => {
                    if self.waiting.as_ref() == Some(&c) {
                        self.waiting = None;
                    }
                    self.refused.push((c, super::said(&e)));
                }
            }
        }
        self.trim();
    }

    /// Drops the least recently used beyond the neighbours and the cap.
    fn trim(&mut self) {
        let near: Vec<Combination> = neighbours(&self.present).chain(self.waiting.clone()).collect();
        let mut others = self.prepared.iter().filter(|p| !near.contains(&p.0)).count();
        let cap = self.options.kept_paths as usize;
        let mut k = 0;
        while others > cap && k < self.prepared.len() {
            if near.contains(&self.prepared[k].0) {
                k += 1;
                continue;
            }
            self.prepared.remove(k);
            others -= 1;
        }
    }

    /// Heads for `c`: its program if ready (taken out, `c` the present one from now), else none,
    /// `c` waited for and being compiled.
    fn take(&mut self, c: Combination, program: &Program) -> Option<Beside> {
        self.arrived(false);
        self.drop_stale(program);
        if c == self.present {
            self.waiting = None;
            return None;
        }
        match self.prepared.iter().position(|p| p.0 == c) {
            Some(k) => Some(self.prepared.remove(k).2),
            None => {
                self.waiting = Some(c.clone());
                self.prepare(c, program);
                None
            }
        }
    }
}

impl Program {
    /// The switchable set (module doc): what runs, what is ready and what is being compiled, as
    /// of the last switch, run or [`Program::finish_preparing`]; none where the structure states
    /// none.
    pub fn switching(&self) -> Option<Switching> {
        let s = self.switch.as_ref()?;
        Some(Switching {
            set: s.set.clone(),
            present: s.present.clone(),
            prepared: s.prepared.iter().map(|p| p.0.clone()).collect(),
            preparing: s.preparing.iter().map(|p| p.0.clone()).collect(),
            waiting: s.waiting.clone(),
            compiled: s.compiled,
            refused: s.refused.clone(),
        })
    }

    /// `structure`, handed to take over, requesting the members of the set as last switched.
    pub(super) fn as_switched(&self, structure: &BuiltStructure) -> BuiltStructure {
        self.switch.as_ref().map_or_else(|| structure.clone(), |s| with(structure, &s.set, &s.heading()))
    }

    /// Whether a feature was switched, or a structure taken over made something otherwise, since this was last asked: what runs on its outputs, a
    /// program of its own, starts its histories over with it, as this one did its own. Asking
    /// takes it.
    pub fn switched(&mut self) -> bool {
        std::mem::take(&mut self.caller.switched)
    }

    /// Whether input node `name` is one only other combinations of the switchable set have.
    pub(super) fn switched_away(&self, name: &str) -> bool {
        let Some(s) = &self.switch else { return false };
        s.inputs.iter().any(|i| i == name) && self.input_element(name).is_err()
    }

    /// Waits until every combination being compiled for the switchable set is ready (or
    /// refused), and makes a switch waiting for one; nothing where there is no set.
    pub fn finish_preparing(&mut self) -> Result<(), String> {
        if let Some(s) = self.switch.as_mut() {
            s.arrived(true);
        }
        self.switch_waiting()
    }

    /// Sets knob `knob` of input node `input` to `value` where it switches a member of the set:
    /// none where it is no member.
    pub(super) fn switch_knob(&mut self, input: &str, knob: &str, value: f64) -> Option<Result<(), String>> {
        let s = self.switch.as_mut()?;
        let m = s.member(input, knob)?;
        if value != 0.0 && value != 1.0 {
            return Some(Err(format!("knob `{knob}` of `{input}` switches a feature: 1 (on) or 0, not {value}")));
        }
        let mut c = s.heading();
        c[m] = value == 1.0;
        Some(self.switch_to(c))
    }

    /// Switches to `c` if it is ready (module doc), else waits for it.
    fn switch_to(&mut self, c: Combination) -> Result<(), String> {
        let mut s = self.switch.take().expect("a set");
        let made = s.take(c.clone(), self);
        self.switch = Some(s);
        match made {
            Some(p) => self.become_switched(p, c),
            None => Ok(()),
        }
    }

    /// Makes a switch waiting for a combination now ready; called between two runs.
    pub(super) fn switch_waiting(&mut self) -> Result<(), String> {
        let Some(c) = self.switch.as_mut().and_then(|s| {
            s.arrived(false);
            s.waiting.clone()
        }) else {
            return Ok(());
        };
        self.switch_to(c)
    }

    /// Knobs outside the set changed: what was compiled before is compiled again; for the
    /// outputs asked for, when they are asked for.
    pub(super) fn knobs_changed(&mut self) {
        self.asking.forget();
        let Some(mut s) = self.switch.take() else { return };
        s.prepare_anew(self);
        self.switch = Some(s);
    }

    /// Becomes `new`, compiled for `c`, which takes over what runs (module doc).
    fn become_switched(&mut self, new: Beside, c: Combination) -> Result<(), String> {
        let to = said(&self.switch.as_ref().expect("a set").set, &c);
        let mut new = new.takes_over(self).map_err(|e| format!("switching to {to}: {}", super::said(&e)))?;
        // What was compiled for other outputs asked for is of the combination left.
        std::mem::swap(&mut new.asking, &mut self.asking);
        new.asking.forget();
        let mut s = self.switch.take().expect("a set");
        s.present = c;
        if s.waiting.as_ref() == Some(&s.present) {
            s.waiting = None;
        }
        s.prepare_around(&new);
        s.trim();
        new.switch = Some(s);
        new.caller.switched = true;
        *self = new;
        Ok(())
    }
}

/// Combination `c` of `set`, said: each member on or off.
fn said(set: &[Member], c: &[bool]) -> String {
    let each: Vec<String> = set.iter().zip(c).map(|(m, on)| format!("`{}` {}", m.feature, if *on { "on" } else { "off" })).collect();
    each.join(", ")
}
