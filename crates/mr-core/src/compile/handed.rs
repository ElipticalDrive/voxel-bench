//! Another structure taken by a running program.
//!
//! Handed a structure ([`Program::take_structure`]), the program compiles it beside itself, on its
//! engines and any more it needs, for the outputs asked for, and runs on until it is ready (waited
//! for where builds are: [`Options::builds`](super::Options)); it then takes over what runs, between
//! two runs, as a switch does ([`super::switch`]). Nodes are the same by their names: one of the
//! same component reading the same keeps its object and its state, and the late values of its
//! outputs go on, whatever outputs the structure has. What is made otherwise (another component,
//! another edge into it) starts over with all made of it, over late edges too; a node only the new
//! structure has starts as compiled, one only the old one has is dropped. The input nodes filling
//! state that starts are named ([`Program::restarted`]). The knobs and inputs set stay set, over
//! what the structure says, and so do the features switched; what was set at a node the structure has
//! not is forgotten, one of that name handed later another node. The set it states as switchable is
//! its own.
//!
//! Work is linear in what is handed: one compile a structure, made again where a node's knob or a
//! switch changed what it was compiled with. One handed while another is compiled replaces it.
//!
//! What cannot be taken over is refused, saying why, and the program runs on as it was
//! ([`Program::took_structure`]): a structure refused itself, one of other units (what runs is
//! placed on them) or with something else on a far machine (which runs what its own source puts
//! there, held to it by both ends, [`crate::far`]: it is handed no structure; what stands on a machine
//! lost runs here, [`super::diverted`], and may be anything), and what keeps its state where it cannot be copied from and would have to be made anew. A renderer
//! made of the structure can still run it, its state lost.
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use crate::{Library, input::Input, of_system::Requests, renderer::Knob, structure::BuiltStructure};
use super::{Builds, Invalid, Program, Source, program::{Beside, Running}, switch::{Combination, Member, Switches}};

/// A structure handed, not taken over yet.
pub(super) struct Handed {
    structure: Box<BuiltStructure>,
    /// The program of it being compiled; none before its first compile, or where what it was
    /// compiled with changed.
    compiling: Option<Compiling>,
}

/// What a structure handed is compiled with: where the switches lead, the knobs set on nodes.
pub(super) type With = (Option<Combination>, Vec<Knob>);

/// The program of a structure handed and the switchable set it states, or why there is none.
pub(super) type Made = Result<(Beside, Vec<Member>), Vec<Invalid>>;

/// A structure handed being compiled in the background.
pub(super) struct Compiling {
    pub(super) with: With,
    /// The structure, its features requested as switched.
    pub(super) structure: BuiltStructure,
    pub(super) arrive: Receiver<Made>,
}

/// The program of `structure` compiled beside one running, with the switchable set it states; its
/// members checked too. The nodes of `outer` refused where they are generators.
fn beside(structure: &BuiltStructure, lib: &Library, options: super::Options, running: Running, outer: Option<&BuiltStructure>) -> Made {
    let (set, mut refused) = super::switch::stated(structure, lib);
    let made = Program::compiled_beside(structure, lib, options, running, outer);
    match made {
        Ok(made) if refused.is_empty() => {
            refused = super::switch::unswitchable(structure, lib, options, &set);
            if refused.is_empty() { Ok((made, set)) } else { Err(refused) }
        }
        Ok(_) => Err(refused),
        Err(e) => Err(e.into_iter().chain(refused).collect()),
    }
}

/// Whether `structure` has a node or an input node `name`: what is set there stays set over it.
pub(crate) fn has(structure: &BuiltStructure, name: &str) -> bool {
    structure.nodes.iter().any(|n| n.id == name) || structure.inputs.iter().any(|i| i.name == name)
}

impl Program {
    /// Takes `structure` over (module doc): at once where builds are waited for, else before the
    /// first run after it is compiled. [`Program::took_structure`] tells when it did, or why not.
    pub fn take_structure(&mut self, structure: &BuiltStructure) {
        self.caller.took = None;
        self.caller.handed = Some(Handed { structure: Box::new(structure.clone()), compiling: None });
        self.follow_lost(None, false);
        self.follow_handed();
    }

    /// Whether the structure last handed ([`Program::take_structure`]) took over, or why it did
    /// not, since this was last asked; none while it is compiled. Asking takes it.
    pub fn took_structure(&mut self) -> Option<Result<(), String>> {
        self.caller.took.take()
    }

    /// Whether a structure handed is being compiled.
    pub(crate) fn awaits_structure(&self) -> bool {
        self.caller.handed.is_some()
    }

    /// Whether the structure handed has output `name`.
    pub(super) fn awaits_output(&self, name: &str) -> bool {
        self.caller.handed.as_ref().is_some_and(|h| h.structure.outputs.iter().any(|o| o.0 == name))
    }

    /// The structure that took over since this was last asked, with what it is compiled with: what
    /// makes this program again.
    pub(crate) fn makes_again(&mut self) -> Option<(BuiltStructure, Library, super::Options)> {
        let taken = self.caller.taken.take()?;
        Some((*taken, self.lib.clone(), self.options))
    }

    /// Follows the structure handed (module doc): taken over where it is ready, compiled where it
    /// is not being, or no longer with what is set. After what is to run without a machine lost,
    /// where that is compiled.
    pub(super) fn follow_handed(&mut self) {
        if self.diverting.is_some() {
            return;
        }
        let Some(mut handed) = self.caller.handed.take() else { return };
        if let Some(f) = &self.failed {
            return self.caller.took = Some(Err(format!("the program failed: {f}")));
        }
        let with = self.compiled_with();
        loop {
            let compiling = match handed.compiling.take().filter(|c| c.with == with) {
                Some(c) => c,
                None => match self.compile_handed(&handed.structure, with.clone()) {
                    Ok(c) => c,
                    Err(e) => return self.caller.took = Some(Err(e)),
                },
            };
            let arrived = match self.options.builds {
                Builds::Wait => compiling.arrive.recv().map_err(|_| TryRecvError::Disconnected),
                _ => compiling.arrive.try_recv(),
            };
            let made = match arrived {
                Ok(made) => made,
                Err(TryRecvError::Empty) => {
                    handed.compiling = Some(compiling);
                    self.caller.handed = Some(handed);
                    return;
                }
                Err(TryRecvError::Disconnected) => return self.caller.took = Some(Err("the thread compiling it ended".into())),
            };
            let took = match made {
                // A producer came or went meanwhile: compiled again beside those there now.
                Ok((made, _)) if !made.goes_on(&self.running()) => continue,
                Ok((made, set)) => self.become_handed(made, set, &compiling.structure),
                Err(e) => Err(super::said(&e)),
            };
            if took.is_ok() {
                self.caller.taken = Some(handed.structure);
            }
            return self.caller.took = Some(took);
        }
    }

    /// What a structure handed is compiled with now. A knob of an input node is its value's, set
    /// on it as it runs, but for those switched.
    pub(super) fn compiled_with(&self) -> With {
        let of_input = |node: &str| self.input_element(node).is_ok() || self.switched_away(node);
        let knobs = self.caller.knobs.iter().filter(|k| !of_input(&k.0)).cloned().collect();
        (self.switch.as_ref().map(|s| s.heading()), knobs)
    }

    /// Compiles `structure` in the background, beside this program, or says why it cannot take
    /// over whatever it compiles to.
    fn compile_handed(&self, structure: &BuiltStructure, with: With) -> Result<Compiling, String> {
        let Source::BuiltStructure(present) = &self.source else {
            return Err("a producer's program takes what the program holding the run takes".into());
        };
        if present.topology != structure.topology {
            return Err("it has other units than those what runs is placed on".into());
        }
        let structure = self.as_switched(structure);
        let there = |g: &BuiltStructure, m: &str| crate::far::cut(g, &self.lib, m).ok();
        // What it runs without runs here, whatever the structure puts there.
        let runs = |m: &&str| !self.diverted.iter().any(|l| l.machine == *m);
        let mut machines = present.topology.far_machines().into_iter().filter(runs);
        if let Some(m) = machines.find(|m| there(present, m) != there(&structure, m)) {
            return Err(format!("it runs something else on far machine `{m}`, whose state stays with its program there"));
        }
        self.compile_aside(structure, with, Running { computes: self.asked(), ..self.running() }, true)
    }

    /// Compiles `structure`, its features requested as switched, in the background with `running`;
    /// `own`: a structure of the caller's, whose nodes are refused where they are generators.
    pub(super) fn compile_aside(&self, structure: BuiltStructure, with: With, running: Running, own: bool) -> Result<Compiling, String> {
        let (lib, options) = (self.lib.clone(), self.options);
        let (send, arrive) = channel();
        let given = structure.clone();
        let thread = std::thread::Builder::new().name("a structure handed compiled".into());
        let spawned = thread.spawn(move || {
            let _ = send.send(beside(&given, &lib, options, running, own.then_some(&given)));
        });
        spawned.map_err(|e| format!("no thread to compile it on: {e}"))?;
        Ok(Compiling { with, structure, arrive })
    }

    /// Takes `structure` over at once, waiting for its compile: the one it runs, but for what is
    /// observed or told of its input nodes. A structure handed goes on being awaited.
    pub(super) fn take_now(&mut self, structure: &BuiltStructure) -> Result<(), String> {
        self.follow_lost(None, true);
        let structure = self.as_switched(structure);
        let running = Running { computes: self.asked(), ..self.running() };
        let (new, set) = beside(&structure, &self.lib, self.options, running, None).map_err(|e| super::said(&e))?;
        self.become_handed(new, set, &structure)
    }

    /// Becomes `new`, compiled of `structure` stating the switchable set `set`, which takes over
    /// what runs; refused where it cannot, this program unchanged.
    pub(super) fn become_handed(&mut self, new: Beside, set: Vec<Member>, structure: &BuiltStructure) -> Result<(), String> {
        let mut new = new.takes_over(self).map_err(|e| super::said(&e))?;
        // What was compiled for other outputs asked for is of the structure before.
        std::mem::swap(&mut new.asking, &mut self.asking);
        new.asking.forget();
        new.caller.knobs.retain(|k| has(structure, &k.0));
        // The nodes of a machine it runs without are of this one.
        let Source::BuiltStructure(made) = &new.source else { unreachable!("made of a structure") };
        new.requests.follow(Requests::of(made, &new.lib).0);
        for (node, knob, value) in &new.caller.knobs {
            // One of a view the structure has not is requested by nothing.
            let _ = new.requests.set(node, knob, *value);
        }
        if !set.is_empty() {
            let (lib, options) = (new.lib.clone(), new.options);
            new.switch = Some(Box::new(Switches::start(&new, set, structure, options, &lib)));
        }
        *self = new;
        Ok(())
    }

    /// Gives each of `inputs` whose value the structure says otherwise than that of `old` did what
    /// it says now, then what the caller set there again.
    pub(super) fn given_as_said(&mut self, old: &Program, inputs: &[Input]) {
        let (Source::BuiltStructure(now), Source::BuiltStructure(was)) = (&self.source, &old.source) else { return };
        let of = |g: &BuiltStructure, i: &Input| {
            let spec = g.inputs.iter().find(|s| s.name == i.node)?;
            let words = crate::input::with_fields(i.port(), None, &spec.fields).ok()?;
            Some((words, crate::input::knobs(i.port(), &spec.fields).iter().map(|k| k.1).collect::<Vec<_>>()))
        };
        let other = |i: &&Input| of(was, i).is_some_and(|was| Some(was) != of(now, i));
        for i in inputs.iter().filter(other).cloned().collect::<Vec<_>>() {
            let words = i.given().cloned().unwrap_or_else(|| crate::input::empty(i.port()));
            // Refused only by a program that failed, as its next run says.
            self.caller.whole.insert(i.node.clone());
            let _ = self.give_input(&i.node, i.element(), words.into());
            if let Some(at) = self.caller.inputs.iter().position(|s| s.name == i.node) {
                let set = self.caller.inputs.remove(at);
                let _ = self.set_input_again(&set);
            }
        }
    }
}
