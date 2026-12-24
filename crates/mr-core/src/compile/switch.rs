//! Features switched while a program runs, without waiting for it to be compiled again.
//!
//! A view input states the set of its features that may be switched at run time by its knobs
//! `switchable.FEATURE` (1: in the set; 0, or not given: not), one per feature its type states
//! ([`crate::Parts::stated`]). The set empty, nothing here is made and nothing is paid for. A
//! member the graph cannot be switched to (requested, or no longer requested, where its program
//! would be refused) is refused with its name and the reasons the request gives.
//!
//! A switch is the feature's own knob of the view (`lighting`, set as any knob is:
//! [`Program::set_knob`] on the input node), needing no recompilation: it chooses between
//! programs compiled for the combinations of the set, each folded for its own combination, so no
//! path carries a flag for it. Work is linear in the set: beside the present combination, the
//! ones a single switch away are compiled in the background (k for k features, never 2^k), on
//! the present program's engines, their code found in the back ends' caches where unchanged;
//! after a switch, the new neighbours. A combination left is kept, up to the cap of
//! [`Options::kept_paths`] besides the neighbours, the least recently used dropped. A switch to
//! one compiled is made at once, between two runs; to one not compiled yet (several switches
//! at once) the present program runs on until it is, and [`Program::switching`] says it waits.
//!
//! The program switched to takes over what runs by the rule a program compiled anew has
//! ([`Program::observe`]): every node both hold keeps its object and its state; a node only the
//! new one has starts as compiled; one only the old one has is dropped with it. Input values
//! set are kept, also for input nodes the new one lacks, and given again where a later switch
//! brings them back. A producer of asynchronous edges is taken over with its state as a program
//! compiled anew takes it over, by the same function ([`Program::finish`]): compiled beside the
//! running one, on its producers' lines, a combination starts no producer of its own; switched
//! to, each running producer is compiled anew from its part there where that differs.
use std::sync::mpsc::{Receiver, Sender, channel};

use crate::{Library, graph::Graph, renderer::Knob};
use super::{Engine, Invalid, Options, Program, failure::invalid};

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
type Prepared = (Combination, u64, Program);

/// What comes back from the background: the combination, the generation it was asked in, the
/// program or why there is none.
type Arrived = (Combination, u64, Result<Program, Vec<Invalid>>);

/// The switchable set of a running program and the programs compiled for it.
pub(crate) struct Switches {
    set: Vec<Member>,
    present: Combination,
    /// The graph as given, for the present combination.
    graph: Graph,
    options: Options,
    lib: Library,
    /// The input nodes of the present combination and those a switch away.
    inputs: Vec<String>,
    prepared: Vec<Prepared>,
    preparing: Vec<(Combination, u64)>,
    waiting: Option<Combination>,
    compiled: usize,
    refused: Vec<(Combination, String)>,
    /// Counts changes of knobs outside the set: a program compiled before one is not used.
    generation: u64,
    send: Sender<Arrived>,
    arrive: Receiver<Arrived>,
}

/// Whether input node `input` of `graph` requests `feature` (its knob of that name is 1).
fn requests(graph: &Graph, input: &str, feature: &str) -> bool {
    let spec = graph.inputs.iter().find(|i| i.name == input);
    spec.and_then(|i| i.fields.iter().rev().find(|f| f.0 == feature)).is_some_and(|f| f.1 == 1.0)
}

/// `graph` requesting the features of `set` as `c` says.
fn with(graph: &Graph, set: &[Member], c: &[bool]) -> Graph {
    let mut g = graph.clone();
    for (m, &on) in set.iter().zip(c) {
        let spec = g.inputs.iter_mut().find(|i| i.name == m.input).expect("a member's input");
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

/// The input nodes `graph` has as compiled: those of its members among them, those nothing reads
/// or a feature off leaves out not; no code made.
fn input_nodes(graph: &Graph, lib: &Library) -> Vec<String> {
    let ((typed, made_with), _) = crate::split::typed(graph, lib);
    let ((featured, ..), _) = crate::features::gathered(&typed, &made_with);
    let ((traced, _), _) = crate::members::gathered(&featured, &made_with);
    let ((_, inputs), _) = crate::input::expand(&traced, &made_with);
    inputs.into_iter().map(|i| i.node).collect()
}

/// The set `graph` states (module doc), in the order of its input nodes and their knobs; with the
/// refusals of what it states: a knob of a feature the input's type does not state, a value
/// other than 0 or 1.
pub(crate) fn stated(graph: &Graph, lib: &Library) -> (Vec<Member>, Vec<Invalid>) {
    let (mut set, mut refused) = (vec![], vec![]);
    for i in &graph.inputs {
        let named = i.fields.iter().filter_map(|(f, v)| Some((f.strip_prefix(SWITCHABLE)?, *v)));
        for (name, v) in named {
            let port = crate::input::stored_type(lib, &i.ty).ok();
            let stated = port.as_ref().and_then(|p| p.parts.as_ref()).map_or(&[][..], |p| p.stated);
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

/// The refusals of the members of `set` for `graph` (itself not refused): each combination one
/// switch away checked as compiling it would, no code made, its refusals named by the member.
pub(crate) fn unswitchable(graph: &Graph, lib: &Library, options: Options, set: &[Member]) -> Vec<Invalid> {
    let present: Combination = set.iter().map(|m| requests(graph, &m.input, &m.feature)).collect();
    let mut refused = vec![];
    for (k, (m, c)) in set.iter().zip(neighbours(&present)).enumerate() {
        let on = c[k];
        for e in Program::refused(&with(graph, set, &c), lib, options) {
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
    /// The set `set` of `program` (compiled from `graph` with `options`), its neighbours being
    /// compiled.
    pub(crate) fn start(program: &Program, set: Vec<Member>, graph: &Graph, options: Options, lib: &Library) -> Switches {
        let present: Combination = set.iter().map(|m| requests(graph, &m.input, &m.feature)).collect();
        let mut inputs: Vec<String> = program.inputs().into_iter().map(|i| i.0).collect();
        for c in neighbours(&present) {
            inputs.extend(input_nodes(&with(graph, &set, &c), lib).into_iter().filter(|i| !inputs.contains(i)).collect::<Vec<_>>());
        }
        let (send, arrive) = channel();
        let mut s = Switches {
            set,
            present,
            graph: graph.clone(),
            options,
            lib: lib.clone(),
            inputs,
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

    /// The member `(input, knob)` is, if any.
    pub(crate) fn member(&self, input: &str, knob: &str) -> Option<usize> {
        self.set.iter().position(|m| m.input == input && m.feature == knob)
    }

    /// The combination switches lead to: the one waited for, else the present one.
    pub(crate) fn heading(&self) -> Combination {
        self.waiting.clone().unwrap_or_else(|| self.present.clone())
    }

    /// The knobs `program` has set outside the set: those a program compiled for it is made with.
    fn knobs(&self, program: &Program) -> Vec<Knob> {
        let member = |k: &&Knob| self.member(&k.0, &k.1).is_some();
        program.knobs_set.iter().filter(|k| !member(k)).cloned().collect()
    }

    /// Compiles `c` in the background, beside `program`, unless it is ready or being compiled.
    fn prepare(&mut self, c: Combination, program: &Program) {
        let known = |p: &Combination| *p == c;
        let generation = self.generation;
        if self.prepared.iter().any(|p| known(&p.0)) || self.preparing.iter().any(|p| known(&p.0) && p.1 == generation) {
            return;
        }
        let graph = with(&self.graph, &self.set, &c);
        let (lib, options, engines, knobs) = (self.lib.clone(), self.options, program.engines.clone(), self.knobs(program));
        let (lines, asked) = (program.lines(), program.computes.clone());
        let send = self.send.clone();
        self.preparing.push((c.clone(), generation));
        let spawned = std::thread::Builder::new().name("a switch prepared".into()).spawn(move || {
            let made = Program::compiled_beside(&graph, &lib, options, (engines, lines, asked), &knobs);
            let _ = send.send((c, generation, made));
        });
        if let Err(e) = spawned {
            let c = self.preparing.pop().expect("pushed").0;
            self.refused.push((c, format!("no thread to compile it on: {e}")));
        }
    }

    /// Compiles the neighbours of the present combination and the one waited for.
    fn prepare_around(&mut self, program: &Program) {
        let around: Vec<Combination> = neighbours(&self.present).chain(self.waiting.clone()).collect();
        around.into_iter().for_each(|c| self.prepare(c, program));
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
    fn take(&mut self, c: Combination, program: &Program) -> Option<Program> {
        self.arrived(false);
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
    /// [`Program::compile_with`] of `graph`, beside a running program on its engines `engines`
    /// and its producers' lines, the knobs `knobs` set on its nodes, computing the outputs
    /// `asked`: no switchable set of its own.
    pub(super) fn compiled_beside(
        graph: &Graph,
        lib: &Library,
        options: Options,
        (engines, lines, asked): (Vec<Engine>, crate::asynchronous::Lines, super::asked::Asked),
        knobs: &[Knob],
    ) -> Result<Program, Vec<Invalid>> {
        let beside = super::program::Base::Beside(engines, knobs, lines, asked);
        Program::gathered(graph, lib, options, beside, Some(graph), true).map(|p| p.expect("made"))
    }

    /// The switchable set (module doc): what runs, what is ready and what is being compiled, as
    /// of the last switch, run or [`Program::finish_preparing`]; none where the graph states none.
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
        s.generation += 1;
        s.prepared.clear();
        s.prepare_around(self);
        self.switch = Some(s);
    }

    /// Becomes `new`, compiled for `c`, which takes over what runs (module doc).
    fn become_switched(&mut self, mut new: Program, c: Combination) -> Result<(), String> {
        let to = said(&self.switch.as_ref().expect("a set").set, &c);
        new.takes_over(self).map_err(|e| format!("switching to {to}: {e}"))?;
        // What was compiled for other outputs asked for is of the combination left.
        std::mem::swap(&mut new.asking, &mut self.asking);
        new.asking.forget();
        let mut s = self.switch.take().expect("a set");
        s.present = c;
        if s.waiting.as_ref() == Some(&s.present) {
            s.waiting = None;
        }
        for c in neighbours(&s.present) {
            let more = input_nodes(&with(&s.graph, &s.set, &c), &s.lib);
            s.inputs.extend(more.into_iter().filter(|i| !s.inputs.contains(i)).collect::<Vec<_>>());
        }
        s.prepare_around(&new);
        s.trim();
        new.switch = Some(s);
        *self = new;
        Ok(())
    }

    /// Takes over what runs in `old`, beside which it was compiled (module doc): node objects
    /// and state, producers, input values set (kept where it lacks their input node, given again
    /// where `old` lacked it), the outputs asked for and those handed out where they live.
    /// Refused where it cannot be made ready, `old` then unchanged.
    pub(super) fn takes_over(&mut self, old: &mut Program) -> Result<(), String> {
        let map = self.mapping(old)?;
        self.make_ready(old, &map)?;
        let sets = old.inputs_set.clone();
        let unstarted = self.unstarted.take().expect("compiled beside");
        self.finish(*unstarted, Some((old, &map))).map_err(|e| super::said(&e))?;
        // Inputs set that the new program lacks are kept; those it has but the old one lacked
        // are given again.
        for set in sets {
            let had = map.held.iter().any(|(n, _)| *n == set.name);
            match self.input_element(&set.name) {
                Err(_) => self.inputs_set.push(set),
                Ok(_) if !had => drop(self.set_input_again(&set)),
                Ok(_) => {}
            }
        }
        let outputs = self.outputs();
        let known = |n: &String| outputs.iter().any(|o| o.0 == *n);
        self.wanted = old.wanted.take().map(|w| w.into_iter().filter(known).collect());
        self.lives = std::mem::take(&mut old.lives).into_iter().filter(known).collect();
        self.not_read();
        Ok(())
    }
}

/// Combination `c` of `set`, said: each member on or off.
fn said(set: &[Member], c: &[bool]) -> String {
    let each: Vec<String> = set.iter().zip(c).map(|(m, on)| format!("`{}` {}", m.feature, if *on { "on" } else { "off" })).collect();
    each.join(", ")
}
