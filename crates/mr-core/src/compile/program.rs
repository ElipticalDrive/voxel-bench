//! Compiling: a structure and its library made into a program, step by step.

use std::{borrow::Cow, collections::{BTreeSet, HashMap, HashSet}, panic::{AssertUnwindSafe, catch_unwind}, sync::Arc};

use crate::{
    Library,
    asynchronous::{self, Arrival, Feed, Lines, Producer},
    backend::Plan,
    gate,
    structure::BuiltStructure,
    far::{Fault, Lost},
    input::InputSet,
    of_system::Requests,
    renderer::Knob,
    scheduler::{Placed, Scheduler},
};
use super::{
    Call, CallerSet, Counted, Node, NodeState, Program, Slot, Source, each_once,
    asked::Asked,
    arrived::{Arriving, arrived_shadows, far_after, far_open, sized_after},
    bind::{Edges, Slots, bind_edges, observed, offers, outputs, slots},
    builds::{Alive, BuildWhen, Form, build_now, to_build, unfit},
    edges::{EdgeHow, EdgeShown, bound, check_marks, edge_report},
    engines::Engine,
    failure::{Invalid, Refusals, invalid, panic_text},
    fuse::{Taken, fused_schedule, fusions, mark_unread, used, used_for},
    late::{LATE, Late, shadow_copies},
    nodes::{Given, Making, Planned, SystemNode, make_nodes, plan_nodes, units_refused},
    options::{Builds, Options},
    order::order,
    over_gates::{OverGates, crossed_shadows, given_after},
    place::{handles, host_reads, place, words_refused},
    rounds::rounds_of,
    take_over::Mapping,
};

/// The nodes made again for what arrives, late or across a gate.
struct MadeAgain {
    arriving: Vec<Arriving>,
    over_gates: OverGates,
    /// Per node made again, its original (itself where it is given words).
    shadow: HashMap<usize, usize>,
}

/// Makes the nodes made again for what arrives, late or across a gate. What arrived first: open
/// functions crossing a gate may call it; then the gates, making the late edges' nodes their
/// open functions call; then the other late edges'.
fn made_again(m: &mut Making, given: Given, late: &mut Late, errors: &mut Vec<Invalid>) -> MadeAgain {
    let mut shadow = HashMap::new();
    // Refused only where the library lacks a component the split found in it: never beside another.
    let arriving = arrived_shadows(m, given, &mut shadow).unwrap_or_else(|e| {
        errors.extend(e);
        vec![]
    });
    let arrived_own: HashMap<Call, usize> = arriving.iter().flat_map(|a| a.own.iter().copied()).collect();
    let (over_gates, refused) = crossed_shadows(m, given, late, &arrived_own);
    errors.extend(refused);
    if let Err(e) = late.make(m, &late.rest()) {
        errors.extend(e);
    }
    shadow.extend(late.of.iter().map(|(&o, &s)| (s, o)));
    for c in &over_gates.all {
        shadow.extend(c.shadows.iter().map(|&s| (s, s)));
    }
    MadeAgain { arriving, over_gates, shadow }
}

/// A generator ([`crate::Meaning::Generator`]) is no node of a structure: it feeds an input node
/// from outside ([`crate::feed::Generated`]). Each node of one in `structure` refused.
fn no_generator(structure: &BuiltStructure, lib: &Library) -> Result<(), Vec<Invalid>> {
    let made = lib.made();
    let refused: Vec<Invalid> = structure
        .nodes
        .iter()
        .filter(|n| made.part(&n.component).is_some_and(|p| p.meaning == Some(crate::Meaning::Generator)))
        .map(|n| {
            let why = format!("`{}` is a generator: it belongs outside the structure, feeding an input node", n.component);
            Invalid::new(&n.id, why)
        })
        .collect();
    if refused.is_empty() { Ok(()) } else { Err(refused) }
}

/// What the compiler makes of a structure before its inputs are expanded ([`stages`]): the library
/// with the generic parts made for the types bound to them; the structure with its features traced
/// ([`crate::features`]: what each output supports, per edge the edge given it is kept of); that
/// structure with its members traced (per edge the edge of `featured` it is of); what the stages
/// refused, in their order, `lacking` of them refusals of support (given where no other masks them).
pub(crate) struct Staged<'a> {
    pub(crate) lib: Cow<'a, Library>,
    pub(crate) featured: BuiltStructure,
    pub(crate) features: Vec<crate::features::Supported>,
    pub(crate) origins: Vec<usize>,
    pub(crate) traced: BuiltStructure,
    pub(crate) split_of: Vec<usize>,
    pub(crate) refused: Vec<Invalid>,
    pub(crate) lacking: usize,
}

/// What the first of [`stages`] make, the prefix ending with features traced
/// ([`crate::members::Through::Features`]); its fields as [`Staged`]'s.
pub(crate) struct Featured<'a> {
    pub(crate) lib: Cow<'a, Library>,
    pub(crate) featured: BuiltStructure,
    pub(crate) features: Vec<crate::features::Supported>,
    pub(crate) origins: Vec<usize>,
    pub(crate) refused: Vec<Invalid>,
    pub(crate) lacking: usize,
}

/// The first of [`stages`]: the edges into optional inputs its components do without left out
/// ([`crate::meta::taken`]), its nodes given the members of their lists
/// ([`crate::lists::listed`]), its generic parts made for the types bound to them
/// ([`crate::split::typed`]), its features traced; what each refuses gathered.
pub(crate) fn featured<'a>(structure: &'a BuiltStructure, lib: &'a Library) -> Featured<'a> {
    let (structure, kept) = crate::meta::taken(structure, lib);
    let (structure, listed_with, mut refused) = crate::lists::listed(structure, lib);
    let ((typed, made_with), wrong) = crate::split::typed(&structure, &listed_with);
    refused.extend(wrong);
    // Parts made for types are in a library of their own, holding the lists' too.
    let split_with = if let Cow::Owned(l) = made_with { Some(l) } else { None };
    let made_with = split_with.map_or(listed_with, Cow::Owned);
    let ((featured, features, origins, lacking), wrong) = crate::features::gathered(&typed, &made_with);
    let origins = origins.into_iter().map(|k| kept[k]).collect();
    let count = lacking.len();
    refused.extend(wrong.into_iter().chain(lacking));
    Featured { lib: made_with, featured, features, origins, refused, lacking: count }
}

/// The stages a structure goes through before its inputs are expanded, in their order: the first
/// ([`featured`]), the knobs `knobs` set on the nodes as made, its members traced
/// ([`crate::members`]); what each refuses gathered, those after it going on.
pub(crate) fn stages<'a>(structure: &'a BuiltStructure, lib: &'a Library, knobs: &[Knob]) -> Staged<'a> {
    let Featured { lib, mut featured, features, origins, mut refused, lacking: count } = featured(structure, lib);
    for (node, knob, value) in knobs {
        if let Some(n) = featured.nodes.iter_mut().find(|n| n.id == *node) {
            n.knobs.retain(|(k, _)| k != knob);
            n.knobs.push((knob.clone(), *value));
        }
    }
    let ((traced, split_of), wrong) = crate::members::gathered(&featured, &lib);
    refused.extend(wrong);
    Staged { lib, featured, features, origins, traced, split_of, refused, lacking: count }
}

/// What the refusals of a structure are gathered for ([`Program::gathered`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum To {
    /// To say them.
    Judge,
    /// To say those of a structure on a fallback, its other fallbacks judged apart.
    JudgeDiverted,
    /// To make its program where there is none.
    Make,
}

/// What a program compiled anew from a running one takes of it as it is compiled
/// ([`Program::running`]).
pub(super) struct Running {
    pub(super) engines: Vec<Engine>,
    /// Per producer, its nodes and the engines it runs on: its program compiled anew runs on them.
    pub(super) producers: Vec<(Arc<BTreeSet<String>>, Vec<Engine>)>,
    /// Its producers' lines.
    pub(super) lines: Lines,
    /// The knobs set on it: the nodes made anew take the values its nodes run with.
    pub(super) knobs: Vec<Knob>,
    /// The outputs it computes.
    pub(super) computes: Asked,
    /// Where its gates count: those of the new program too.
    pub(super) traffic: Arc<gate::Traffic>,
    /// What its views request of the system: the new program's too.
    pub(super) requests: Arc<Requests>,
    /// The far machines lost that it runs without: the new program too ([`super::diverted`]).
    pub(super) diverted: Vec<Lost>,
}

/// What gathering a structure's refusals came to, where it has none ([`Program::gathered_on`]).
enum Gathered {
    /// Nothing made, as asked.
    Judged,
    Made(Box<Beside>),
    /// Far machines naming a fallback do not answer: what is to run without them, from this.
    Without(Box<Running>),
}

/// A program made that does not run yet: its producers are neither started nor taken over.
pub(super) struct Beside {
    program: Program,
    unstarted: Unstarted,
}

/// What a program made still does once it is to run: its producers started, or taken over from
/// the program it takes over from and compiled anew as a recompile does, and its edges shown.
struct Unstarted {
    split: asynchronous::Split,
    gated: gate::Expanded,
    inputs: Vec<crate::input::Input>,
    lib: Library,
    joined: Vec<crate::groups::Joined>,
    /// The lines it was compiled to go on with.
    lines: Lines,
}

impl Beside {
    /// Whether it can take over from the program `now` runs in: compiled beside it, or beside one
    /// whose producers' lines are the same ones, and without every machine that one runs without.
    pub(super) fn goes_on(&self, now: &Running) -> bool {
        let without = |lost: &Lost| self.program.diverted.iter().any(|l| l.machine == lost.machine);
        self.unstarted.lines.are(&now.lines) && now.diverted.iter().all(without)
    }

    /// The program, its producers started.
    fn starts(mut self) -> Result<Program, Vec<Invalid>> {
        self.program.finish(self.unstarted, None)?;
        Ok(self.program)
    }

    /// The program, taking over what runs in `old` ([`Program::take_over`]); refused where it
    /// cannot be made ready, `old` then unchanged.
    pub(super) fn takes_over(mut self, old: &mut Program) -> Result<Program, Vec<Invalid>> {
        let refused = |e| vec![invalid("the program", e)];
        let map = self.program.mapping(old).map_err(refused)?;
        self.program.make_ready(old, &map).map_err(refused)?;
        self.program.finish(self.unstarted, Some((old, &map)))?;
        Ok(self.program)
    }
}

/// `make`, compiling `structure`, counted; a crash in it a refusal of the compiler's.
fn compiling<T>(structure: &BuiltStructure, make: impl FnOnce() -> Result<T, Vec<Invalid>>) -> Result<T, Vec<Invalid>> {
    let key = crate::tally::key(&structure.to_string());
    crate::tally::time("compile", Some(key), || {
        catch_unwind(AssertUnwindSafe(make))
            .unwrap_or_else(|panic| Err(vec![invalid("the compiler", format!("panicked: {}", panic_text(&*panic)))]))
    })
}

impl Program {
    /// Checks `structure` and prepares it to run on the devices the library's APIs reach on this
    /// host, with the default [`Options`]. Every problem found is returned, each on the node or
    /// edge at fault.
    pub fn compile(structure: &BuiltStructure, lib: &Library) -> Result<Program, Vec<Invalid>> {
        Program::compile_with(structure, lib, Options::default())
    }

    /// [`Program::compile`] with `options`. A crash while compiling (in the compiler, or in a
    /// part it calls into) is returned as a problem of "the compiler"; the caller lives on.
    pub fn compile_with(
        structure: &BuiltStructure,
        lib: &Library,
        options: Options,
    ) -> Result<Program, Vec<Invalid>> {
        Program::with_set(structure, lib, options, Some(structure))
    }

    /// Every refusal of `structure` as [`Program::compile_with`] gathers them before any code of it
    /// is made; none if it is made. No code is made.
    pub fn refused(structure: &BuiltStructure, lib: &Library, options: Options) -> Vec<Invalid> {
        Program::refused_in(structure, lib, options, Some(structure))
    }

    /// [`Program::refused`], the nodes of `outer` refused where they are generators.
    fn refused_in(structure: &BuiltStructure, lib: &Library, options: Options, outer: Option<&BuiltStructure>) -> Vec<Invalid> {
        compiling(structure, || Program::gathered(structure, lib, options, None, outer, To::Judge)).err().unwrap_or_default()
    }

    /// A structure fed from outside ([`crate::feed::Generated`]): it and the generators feeding its
    /// input nodes compiled as one, so they may run together on any device.
    pub fn compile_fed(fed: &crate::feed::Generated, lib: &Library, options: Options) -> Result<Program, Vec<Invalid>> {
        Program::with_set(&fed.joined(), lib, options, Some(&fed.structure))
    }

    /// `structure` gathered and made ([`Program::gathered`]), with the switchable set it states
    /// ([`super::switch`]): its refusals among the structure's, its members checked once the
    /// structure is not refused, and the combinations one switch away compiled in the background.
    fn with_set(
        structure: &BuiltStructure,
        lib: &Library,
        options: Options,
        outer: Option<&BuiltStructure>,
    ) -> Result<Program, Vec<Invalid>> {
        let (set, mut refused) = super::switch::stated(structure, lib);
        let made = || {
            compiling(structure, || Program::gathered(structure, lib, options, None, outer, To::Make)?.expect("made").starts())
        };
        if set.is_empty() && refused.is_empty() {
            return made();
        }
        // The structure's refusals and the set's together, before any code is made; then the
        // members'.
        let mut errors = Program::refused_in(structure, lib, options, outer);
        errors.append(&mut refused);
        if errors.is_empty() {
            errors = super::switch::unswitchable(structure, lib, options, &set);
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let mut program = made()?;
        program.switch = Some(Box::new(super::switch::Switches::start(&program, set, structure, options, lib)));
        Ok(program)
    }

    /// [`Program::compile_with`] of `structure`, beside a running program (`running`), to take over
    /// from it later ([`super::switch`], [`super::asked`]): no switchable set of its own.
    /// The nodes of `outer` refused where they are generators.
    pub(super) fn compiled_beside(
        structure: &BuiltStructure,
        lib: &Library,
        options: Options,
        running: Running,
        outer: Option<&BuiltStructure>,
    ) -> Result<Beside, Vec<Invalid>> {
        let made = || Program::gathered(structure, lib, options, Some(running), outer, To::Make);
        compiling(structure, made).map(|p| p.expect("made"))
    }

    /// Every refusal of `structure` gathered ([`Refusals`]), directly before any code of it is
    /// made, those of each fallback its machines name among them ([`Program::on_fallbacks`]); with
    /// none, its program made if `to` make it (nothing made else): compiled anew from the
    /// program `running` where one is given. The nodes of `outer` refused where they are generators.
    /// What stands on the machines that one runs without stands on the fallbacks they name, and so
    /// does what stands on one that does not answer now, gathered again so: at most once a machine.
    fn gathered(
        structure: &BuiltStructure,
        lib: &Library,
        options: Options,
        mut running: Option<Running>,
        outer: Option<&BuiltStructure>,
        to: To,
    ) -> Result<Option<Beside>, Vec<Invalid>> {
        loop {
            let lost: Vec<String> = running.iter().flat_map(|r| &r.diverted).map(|l| l.machine.clone()).collect();
            let on = (!lost.is_empty()).then(|| crate::far::diverted(structure, lost.iter().map(String::as_str)));
            running = match Program::gathered_on(on.as_ref().unwrap_or(structure), lib, options, running, outer, to)? {
                Gathered::Judged => return Ok(None),
                Gathered::Made(made) => return Ok(Some(*made)),
                Gathered::Without(without) => Some(*without),
            };
        }
    }

    /// [`Program::gathered`] of `structure` as it stands, what a program runs without left out.
    fn gathered_on(
        structure: &BuiltStructure,
        lib: &Library,
        options: Options,
        running: Option<Running>,
        outer: Option<&BuiltStructure>,
        to: To,
    ) -> Result<Gathered, Vec<Invalid>> {
        let mut refused = Refusals::default();
        refused.add(outer.map(|g| no_generator(g, lib)).and_then(Result::err).into_iter().flatten());
        let (asked_of_system, wrong) = Requests::of(structure, lib);
        let asked_at = asked_of_system.nodes();
        // Compiled anew, the program goes on with the running one's producers' lines.
        let running = running.unwrap_or_else(|| {
            // First: what a topology cannot be depends on nothing else of the structure.
            let topology = &structure.topology;
            let machine = crate::cores::Pool::machine();
            let mut driven = topology.driven(lib, machine.size());
            refused.add(std::mem::take(&mut driven.refused));
            let units = topology.units.iter().map(|u| &u.name);
            let scheduler = Scheduler::new(driven, units, options.deterministic).sharing(machine.group());
            let lines = Lines::of(&[], None, Arc::new(scheduler));
            let (traffic, requests) = (Arc::default(), Arc::new(asked_of_system));
            Running { engines: vec![], producers: vec![], lines, knobs: vec![], computes: None, traffic, requests, diverted: vec![] }
        });
        refused.add(units_refused(structure, lib));
        refused.add(wrong);
        let Running { engines, producers, lines, knobs, computes, traffic, requests, mut diverted } = running;
        // The generic parts made for the types bound to them; the structure as given is kept.
        let (given_structure, given_lib) = (structure, lib);
        // What it puts on each far machine it names, as that machine is asked.
        let there = crate::far::there(structure, lib);
        refused.add(crate::far::underived(structure, lib));
        let Staged { lib: made_with, featured, features, origins, traced, split_of, refused: wrong, .. } =
            stages(structure, lib, &knobs);
        refused.add(wrong);
        let lib = &*made_with;
        let joined = crate::groups::joins(&featured, &traced, &split_of);
        let apart = if to == To::Make { crate::identity::apart_in((given_structure, given_lib), &traced, lib) } else { vec![] };
        let mut featured = traced;
        // The system's own knobs are read as it runs: no part is compiled for them.
        for n in featured.nodes.iter_mut().filter(|n| asked_at.contains(&n.id)) {
            n.knobs.retain(|(k, _)| crate::model::NODE_KNOBS.iter().all(|d| d.name != k));
        }
        let origins: Vec<usize> = split_of.iter().map(|&k| origins[k]).collect();
        let (expanded, inputs) = &refused.of(crate::input::expand(&featured, lib));
        let mut gated = refused.of(gate::expand(expanded, lib, options.gates_async, inputs, (&there, &origins)));
        let together = gated.together(&joined);
        gated.sharing(&traffic, &requests);
        let mut split = refused.of(asynchronous::split(&gated.structure, lib, &gated.gates, inputs, &lines, &together, options.merge));
        // Every producer's part and the caller's checked, no code made: what makes each,
        // kept for where it is made.
        refused.add(split.check_parts(lib, options, &requests, (&gated.gates, inputs), &producers));
        let given = (&split.arrivals[..], &gated.gates[..], &inputs[..]);
        let planned = refused.of(plan_nodes(&split.callers, lib, given));
        let gives: Vec<asynchronous::Gift> = split.gives.iter().flat_map(|g| g.gifts()).cloned().collect();
        let caller = (lines.scheduler(), &requests, &gives[..], Some(computes.as_deref()));
        let callers = Program::checked(&split.callers, lib, options, given, &engines, &planned, caller);
        let make_callers = callers.map_err(|e| refused.add(e));
        if to != To::JudgeDiverted {
            let own = refused.found().to_vec();
            refused.add(Program::on_fallbacks(given_structure, given_lib, options, outer, &own));
        }
        // Directly before any code is made: every refusal of the structure, or none.
        refused.done()?;
        let Ok(make_callers) = make_callers else { unreachable!("not made only where something is refused") };
        if to != To::Make {
            return Ok(Gathered::Judged);
        }
        // What fails from here on is no validity fault of the structure: a machine not reached, a
        // build, what the machine gives, what the running program can take over.
        let (mut faults, mut lost): (Vec<Invalid>, Vec<Lost>) = (vec![], vec![]);
        for run in gated.gates.iter_mut().filter_map(gate::Gate::far_mut) {
            match run.connect(options.machine_wait) {
                Ok(()) => {}
                Err(Fault::Lost(l)) if l.fallback.is_some() => {
                    if !lost.iter().any(|m| m.machine == l.machine) {
                        lost.push(l);
                    }
                }
                Err(fault) => faults.push(invalid(run.node(), fault)),
            }
        }
        if !faults.is_empty() {
            return Err(faults);
        }
        if !lost.is_empty() {
            lost.iter().for_each(|l| eprintln!("{}", l.warning()));
            // The nodes there are of this machine from now on.
            let on = crate::far::diverted(given_structure, lost.iter().map(|l| l.machine.as_str()));
            requests.hold_too(Requests::of(&on, given_lib).0, &knobs);
            diverted.extend(lost);
            let without = Running { engines, producers, lines, knobs, computes, traffic, requests, diverted };
            return Ok(Gathered::Without(Box::new(without)));
        }
        let given = (&split.arrivals[..], &gated.gates[..], &inputs[..]);
        let mut program = (make_callers.make)(&split.callers, lib, given)?;
        program.counted.traffic = traffic;
        program.edge_of = origins;
        program.source = Source::BuiltStructure(Box::new(given_structure.clone()));
        program.features = features;
        program.apart = apart;
        program.diverted = diverted;
        let unstarted = Unstarted { split, gated, inputs: inputs.clone(), lib: lib.clone(), joined, lines };
        Ok(Gathered::Made(Box::new(Beside { program, unstarted })))
    }

    /// The refusals of `structure` with each far machine naming a fallback lost, one at a time (a
    /// node's place depends on its own unit alone), its nodes on that ([`crate::far::diverted`]):
    /// each saying so, but for those it has anyway (`own`). Whether a machine answers changes none.
    fn on_fallbacks(structure: &BuiltStructure, lib: &Library, options: Options, outer: Option<&BuiltStructure>, own: &[Invalid]) -> Vec<Invalid> {
        let mut refused = vec![];
        for machine in structure.topology.far_machines() {
            let Some(unit) = structure.topology.fallback(machine) else { continue };
            let there = |n: &crate::structure::NodeSpec| structure.topology.machine_of(n).far() == Some(machine);
            if !structure.nodes.iter().any(there) {
                continue;
            }
            let on = crate::far::diverted(structure, [machine]);
            let wrong = Program::gathered(&on, lib, options, None, outer, To::JudgeDiverted).err().unwrap_or_default();
            refused.extend(wrong.into_iter().filter(|e| !own.contains(e)).map(|mut e| {
                e.reason = format!("with machine `{machine}` lost, on its fallback unit `{}`: {}", unit.name, e.reason);
                e
            }));
        }
        refused
    }

    /// Does what `unstarted` says is still to do ([`Unstarted`]): over `over` (the running program
    /// it takes over from, and how their nodes and slots map), each producer there compiled anew
    /// from its part here where that differs, with the queues an observation adds, taking over
    /// what it runs, and the queues no longer needed removed (nothing changed where any part
    /// cannot take over); with none, its producers started. A recompile and a switch both
    /// take over so.
    fn finish(&mut self, unstarted: Unstarted, over: Option<(&mut Program, &Mapping)>) -> Result<(), Vec<Invalid>> {
        let Unstarted { mut split, gated, inputs, lib, joined, .. } = unstarted;
        let (lib, inputs) = (&lib, &inputs[..]);
        let gives = split.gives.take();
        let split_lockstep = std::mem::take(&mut split.lockstep);
        let in_callers = std::mem::take(&mut split.edges);
        match over {
            Some((old, map)) => {
                let ran: Vec<_> = old.producers.iter().map(|p| p.runs_on().0).collect();
                let switch = super::another();
                let mut producers = std::mem::take(&mut old.producers);
                let remade = split.remake(&mut producers, lib, &gated.gates, inputs, (&*old, switch));
                old.producers = producers;
                let taken = remade?;
                self.take_over(old, map, switch);
                self.given_as_said(old, inputs);
                taken.restarted.iter().for_each(|i| self.restart(i.clone()));
                // A producer begun now holds what the caller set before it was (at an input node
                // new here or holding other parts, it was given with the rest), and is given what
                // fills its state.
                let held = |set: &&InputSet| map.held.iter().any(|(n, e)| *n == set.name && self.input_element(n).ok() == Some(e));
                let set: Vec<InputSet> = self.caller.inputs.iter().filter(held).cloned().collect();
                for p in self.producers.iter_mut().filter(|p| !ran.contains(&p.runs_on().0)) {
                    set.iter().for_each(|set| p.given_before(set));
                }
                let begun = self.producers.iter().filter(|p| !ran.contains(&p.runs_on().0));
                let filling: Vec<String> = begun.flat_map(|p| p.state_inputs.clone()).collect();
                filling.into_iter().for_each(|i| self.restart(i));
                split.prune();
                asynchronous::mark_read(&self.feeds, &self.producers, gives.as_ref());
                taken.end(self, switch);
            }
            None => {
                self.producers = split.start(lib, &gated.gates, inputs)?;
                asynchronous::mark_read(&self.feeds, &self.producers, gives.as_ref());
            }
        }
        let mut shown = vec![None; gated.structure.edges.len()];
        for (k, e) in in_callers.into_iter().zip(std::mem::take(&mut self.edges)) {
            shown[k] = Some(e);
        }
        for (k, e) in self.producers.iter().flat_map(|p| &p.edges) {
            shown[*k] = Some(e.clone());
        }
        // What this structure's caller's part gives, none of what the old one's did; what waits goes on, on
        // the line both are on.
        if let Some(gives) = gives {
            self.hold_gives(gives, &gated.structure, &mut shown);
        }
        // An edge in lockstep is shown as asked, with how it came out within its part.
        for ((e, shown), lockstep) in gated.structure.edges.iter().zip(&mut shown).zip(split_lockstep) {
            let (Some(shown), Some(lockstep)) = (shown, lockstep) else { continue };
            shown.lockstep = Some(lockstep.map(|()| {
                let waiting = asynchronous::waiting(e).expect("checked when the structure was split");
                std::mem::replace(&mut shown.how, EdgeHow::Asynchronous { waiting })
            }));
        }
        self.edges = gated.show(shown);
        for j in &joined {
            j.reads.iter().flatten().for_each(|&e| self.edges[e].joined = Some(j.join.name.clone()));
        }
        self.joins = joined.into_iter().map(|j| j.join).collect();
        self.not_read();
        Ok(())
    }

    /// What it takes from the producers it reads.
    pub(crate) fn feeds(&self) -> &[Feed] {
        &self.feeds
    }

    /// What a program compiled anew from it takes of it as it is compiled ([`Running`]).
    pub(super) fn running(&self) -> Running {
        Running {
            engines: self.engines.clone(),
            producers: self.producers.iter().map(Producer::runs_on).collect(),
            lines: Lines::of(&self.producers, self.gives.as_ref().map(|g| &g.0), self.scheduler.clone()),
            knobs: self.caller.knobs.clone(),
            computes: self.computes.clone(),
            traffic: self.counted.traffic.clone(),
            requests: self.requests.clone(),
            diverted: self.diverted.clone(),
        }
    }

    /// Holds what the caller's part gives its readers, of `structure` (its gates expanded):
    /// the outputs it gives are no outputs of the structure, and the edges from it (`shown`, per
    /// edge of `structure`) replace what waits untaken.
    fn hold_gives(&mut self, gives: asynchronous::Gives, structure: &BuiltStructure, shown: &mut [Option<EdgeShown>]) {
        let names: HashSet<&String> = gives.names().collect();
        let (given, outputs) = self.outputs.drain(..).partition(|(n, _)| names.contains(n));
        self.outputs = outputs;
        for (e, shown) in structure.edges.iter().zip(shown) {
            if e.asynchronous && gives.gives(&e.from.node) && self.producers.iter().any(|p| p.has(&e.to.node)) {
                shown.as_mut().expect("in one part").replaces = true;
            }
        }
        self.gives = Some((gives, given));
    }

    /// A part of a structure (the caller's, a producer's), expanded and split, checked as
    /// [`Program::compile_with`] compiles it, its arrivals, gates and input nodes given, its nodes
    /// `planned` ([`plan_nodes`]), run by `scheduler`, handing `gifts` on to other parts (the
    /// caller's part: said so by the outputs it computes, all where it names none), what the views request of the system in `requests`, on the engines `reuse` where it runs on them, no
    /// code made (the engines it runs on opened, and the node objects asked whether they take
    /// words made: [`words_refused`]): every refusal
    /// of it but those of `planned` and those marked in `structure` (none where nothing else is),
    /// or what makes its objects, its code and its program. A check that needs what is refused of a
    /// node passes that node over, and only it. Its making fails only where what is made says so: a
    /// backend's build, a mark read from built code, a gate's link that cannot be opened.
    pub(crate) fn checked(
        structure: &BuiltStructure,
        lib: &Library,
        options: Options,
        (arrivals, gates, inputs): Around,
        reuse: &[Engine],
        planned: &[Option<Planned>],
        (scheduler, requests, gifts, asked): (&Arc<Scheduler>, &Arc<Requests>, &[asynchronous::Gift], Option<CallersAsked>),
    ) -> Result<Checked, Vec<Invalid>> {
        // The caller's part is given the outputs it computes (none named: all); those of its
        // outputs another part reads it always computes.
        let callers = asked.is_some();
        let computes: Asked = asked.flatten().map(<[String]>::to_vec);
        let read_beside: Vec<&String> = gifts.iter().filter_map(asynchronous::Gift::stored).collect();
        let given = Given { arrivals, gates, inputs };
        let (mut m, mut errors) = make_nodes(structure, lib, given, reuse, planned);
        let mut edges = bind_edges(&mut m, structure, arrivals, &mut errors);
        let MadeAgain { arriving, over_gates, shadow } = made_again(&mut m, given, &mut edges.late, &mut errors);
        let OverGates { all: over_gates, own: crossed_own, root: crossed_root, lost } = over_gates;
        let far_open = far_open(&m, given, &arriving);
        // The open functions leaving a far machine's part of a program: their state is handed on.
        let handed = |o: &crate::structure::Opened| structure.outputs.iter().any(|(n, _)| *n == o.name);
        let hands: Vec<(String, asynchronous::Gift)> =
            structure.opened.iter().filter(|o| handed(o)).filter_map(|o| Some((o.name.clone(), o.over.as_ref()?.gift()))).collect();
        let Slots { late, copies, ports, writer } = slots(&mut m, &edges.late.stored, &edges.iterated);
        // The nodes of which it is not known what they do or where they run, refused already: an
        // input bound to what is refused, or left without what it needs, or no engine.
        let mut unsure = std::mem::take(&mut edges.unsure);
        unsure.extend(lost);
        unsure.extend((0..m.nodes.len()).filter(|&n| m.exec[n].is_empty()));
        for (n, node) in m.nodes.iter_mut().enumerate() {
            // A late edge whose nodes were refused as they were made.
            for b in node.bound.iter_mut().filter(|b| **b == Some(LATE)) {
                *b = None;
                unsure.insert(n);
            }
        }
        offers(&mut m, &ports, &structure.unoffered);
        let mut outputs = outputs(&m, structure, &mut unsure, &mut errors);
        let observed = observed(&m, structure, &edges, &crossed_root, &arriving, &mut outputs, &mut unsure, &mut errors);
        let Edges { mut iterated, ends, .. } = edges;
        // An input whose start is left unbound by what is refused starts no rounds.
        iterated.retain(|it| m.nodes[it.input.0].bound[it.input.1].is_some());
        let Making { nodes, mut objects, exec, engines, slot_count, empty, feature_own, mut misfits, homeless, .. } = m;
        // A gate on an edge hands on what it reads; a far machine's run makes what it gives.
        let is_gate = |n: &Node| matches!(SystemNode::of(given, &n.id), Some(SystemNode::Gate(g)) if given.gates[g].far().is_none());
        let mut hands_on: HashSet<usize> = (0..nodes.len()).filter(|&n| is_gate(&nodes[n])).collect();
        let mut plan = Plan {
            nodes,
            writer,
            late,
            copies,
            ports,
            shadow,
            empty,
            inline: HashSet::new(),
            for_machine: options.for_machine,
            fold: options.fold,
            caches: lib.apis().iter().map(|(_, api)| api.cache).collect(),
        };
        let states: Vec<NodeState> = plan
            .nodes
            .iter()
            .enumerate()
            .map(|(n, node)| NodeState {
                // A node writing state is never split: its one engine.
                owner: exec[n]
                    .first()
                    .copied()
                    .filter(|&e| !engines[e].facts.native && node.decl.functions.iter().any(|f| f.writes_state())),
                ..NodeState::default()
            })
            .collect();
        // What observes open functions reads their value, as the system's outputs are read.
        // The outputs the structure states narrow to those asked for; what another part reads,
        // never.
        let computed = |o: &&(String, usize)| {
            computes.as_ref().is_none_or(|c| c.contains(&o.0)) || read_beside.contains(&&o.0)
        };
        let watched: Vec<(String, usize)> = outputs
            .iter()
            .filter(computed)
            .cloned()
            .chain(observed.iter().map(|o| (o.0.clone(), plan.nodes[o.1.0].slots[o.1.1])))
            .collect();
        let (first, refused) = pieces_first(&plan, structure);
        errors.extend(refused);
        let after = [given_after(&plan, &over_gates), far_after(&plan, &far_open, &arriving), first].concat();
        let ((full, blocks), refused) = order(&plan, &iterated, &after, sized_after(&plan, given, &hands_on), &unsure);
        errors.extend(refused);
        let (mut rounds, refused) = rounds_of(&plan, &iterated, blocks, &outputs);
        errors.extend(refused);
        // What is read beside the functions' reads: what rounds feed back, what open functions handed
        // on are made over, and what is watched.
        let mut handed = Taken::default().and(rounds.iter().flat_map(|r| &r.fed).map(|f| f.slot));
        over_gates.iter().for_each(|c| handed.open(&plan, &c.closure, &c.values));
        let far = far_open.iter().flat_map(|o| &o.gifts).map(|g| &g.1);
        gifts.iter().chain(hands.iter().map(|h| &h.1)).chain(far).for_each(|g| handed.gift(&plan, g));
        let kept = handed.and(watched.iter().map(|w| w.1));
        // What nothing reads is asked nowhere whether it can run where it stands; what only an
        // output not asked for reads is, as that may be asked for as the program runs.
        let any = kept.and(outputs.iter().map(|o| o.1));
        let used = used(&plan, &any);
        misfits.retain(|(n, _)| used.iter().any(|c| c.0 == *n));
        unsure.extend(misfits.iter().map(|u| u.0).filter(|n| homeless.contains(n)));
        let ((mut native_open, shadow_engines, wanted), mut misplaced) = place(&plan, &engines, &exec, &states, &unsure, &used);
        misplaced.append(&mut misfits);
        let wanted = wanted.into_iter().filter(|(n, _)| !unsure.contains(n)).collect();
        misplaced.extend(words_refused(wanted, &mut objects, &plan.nodes, given));
        // What cannot run where it stands and is used for a feature alone is refused for it.
        let needed_for = if misplaced.is_empty() { vec![] } else { used_for(&plan, &any) };
        let (misplaced, unplaced): (Vec<usize>, Vec<Invalid>) = misplaced
            .into_iter()
            .map(|(n, mut e)| {
                let features: Vec<&str> = needed_for.iter().filter(|f| e.unfit && f.1.contains(&n)).map(|f| f.0).collect();
                if !features.is_empty() {
                    let what = if features.len() == 1 { "the feature" } else { "the features" };
                    e.reason = format!("{}; it runs for {what} {} alone", e.reason, crate::features::named(features));
                }
                (n, e)
            })
            .unzip();
        errors.extend(unplaced);
        // What nothing reads is written nowhere, and joined over no rounds.
        let (read, states_read) = mark_unread(&mut plan, &full, &kept);
        rounds.iter_mut().for_each(|r| r.collect.retain(|c| read.contains(&c.0)));
        // The arriving nodes something reads, themselves or as the nodes made again for the open
        // functions arriving there: what arrives at any other is not taken.
        let is_read = |n: usize| states_read.contains(&n) || plan.nodes[n].slots.iter().any(|s| read.contains(s));
        let mut heard: HashSet<String> = (0..plan.nodes.len()).filter(|&n| is_read(n)).map(|n| plan.nodes[n].id.clone()).collect();
        heard.extend(arriving.iter().filter(|a| a.shadows.iter().any(|&s| is_read(s))).filter_map(|a| Some(a.tap.arriving()?.to_string())));
        let (scheduler, requests) = (scheduler.clone(), requests.clone());
        // Where the calls of the nodes the program placed run; the system's own run where their
        // part does.
        let place = |spec: &crate::structure::NodeSpec| {
            SystemNode::of(given, &spec.id).is_none().then(|| (spec.id.clone(), scheduler.placed(&spec.id, spec.unit.as_deref(), callers)))
        };
        let by_id: HashMap<String, Placed> = structure.nodes.iter().filter_map(place).collect();
        let places: Vec<Option<Placed>> = plan.nodes.iter().map(|n| by_id.get(&n.id).cloned()).collect();
        // Where each member of a work group runs its share of a node on the group.
        let shared = |spec: &crate::structure::NodeSpec| {
            let group = structure.topology.unit(spec.unit.as_deref()?).filter(|u| u.is_group())?;
            let members = group.members.iter().map(|m| scheduler.placed(&spec.id, Some(m), false)).collect();
            Some((spec.id.clone(), members))
        };
        let by_id: HashMap<String, Vec<Placed>> = structure.nodes.iter().filter_map(shared).collect();
        let members: Vec<Vec<Placed>> = plan.nodes.iter().map(|n| by_id.get(&n.id).cloned().unwrap_or_default()).collect();
        let marks: HashMap<(usize, usize), bool> = structure
            .edges
            .iter()
            .zip(&ends)
            .filter_map(|(e, end)| Some(((*end)?, e.fuse?)))
            .collect();
        let on = options.fuse;
        // The marks asked of the fused form as it stands before any build: whether an edge fuses
        // needs both its ends known and placed (not the order, which decides of open functions
        // alone), so nothing is said of one at a node refused.
        let refused: HashSet<usize> = unsure.iter().copied().chain(misplaced).collect();
        let (inline, why) = fusions(&plan, &engines, &exec, &marks, on, (&full, &kept), (&refused, &places));
        let known = |&(_, (n, i)): &(_, (usize, usize))| {
            let writer = plan.nodes[n].bound[i].and_then(|s| plan.writer.get(&s));
            !refused.contains(&n) && writer.is_some_and(|w| !refused.contains(&w.0))
        };
        let marked: Vec<_> = bound(structure, &ends).into_iter().filter(known).collect();
        let shown = edge_report(&plan, &engines, &exec, structure, &marked, &inline, &why);
        errors.extend(check_marks(&marked, &shown, options.fuse).err().into_iter().flatten());
        if !errors.is_empty() || !unsure.is_empty() {
            return Err(errors);
        }
        let shadow_copy = shadow_copies(&plan, &full, &rounds, &states, &shadow_engines);
        let opened = engines.clone();
        let make = move |structure: &BuiltStructure, lib: &Library, (arrivals, gates, inputs): Around| {
            let given = Given { arrivals, gates, inputs };
            // The node objects not made for a check; a gate's link that cannot be opened is a
            // failure of the machine's network, no fault of the structure.
            let mut made = vec![];
            let mut refused = vec![];
            for (object, node) in objects.into_iter().zip(&plan.nodes) {
                match object.make(node, given) {
                    Ok(object) => made.push(object),
                    Err(e) => refused.push(e),
                }
            }
            if !refused.is_empty() {
                return Err(refused);
            }
            let mut dynamic = made;
            hands_on.extend((0..dynamic.len()).filter(|&n| dynamic[n].hands_on()));
            let handles = handles(&plan, &engines, &exec, &states, &dynamic, &mut native_open, observed);
            // Nodes kept apart: their objects are not of the types their built code takes (a node
            // made by other than its component's code: wrapped, substituted).
            let mut apart = HashSet::new();
            let bound = bound(structure, &ends);
            let (edges, form, pending, built, build_costs, fused_keys) = loop {
                let (inline, why) = fusions(&plan, &engines, &exec, &marks, on, (&full, &kept), (&apart, &places));
                let edges = edge_report(&plan, &engines, &exec, structure, &bound, &inline, &why);
                // Checked already as the structure stands: refused here only where built code took
                // a node apart.
                check_marks(&bound, &edges, options.fuse)?;
                // The dynamic form runs every function something reads, every output stored.
                let read = fused_schedule(&plan, &HashSet::new(), &full, &kept);
                let schedule = if on { fused_schedule(&plan, &inline, &full, &kept) } else { read.clone() };
                let reads = |schedule: &[Call]| host_reads(&plan, &exec, &engines, schedule, &native_open, &outputs, &rounds, options.join_on_device);
                let dynamic_form = Form { inline: HashSet::new(), host_reads: reads(&read), schedule: read };
                let fused_form = Form { inline, host_reads: reads(&schedule), schedule };
                let fused_keys: Vec<(usize, usize, usize)> = to_build(&plan, &exec, &engines, &fused_form)
                    .into_iter()
                    .filter(|&(n, f, _)| fused_form.inline.iter().any(|&(m, g, _)| (m, g) == (n, f)))
                    .collect();
                // Run at once in the dynamic form, the fused one built apart; or in the fused one.
                let (form, pending) = if options.builds == Builds::Background && !fused_keys.is_empty() {
                    (dynamic_form, Some((fused_form, fused_keys.clone())))
                } else {
                    (fused_form, None)
                };
                plan.inline = form.inline.clone();
                // A back end's own failure to build.
                let (built, build_costs) = build_now(&plan, &engines, to_build(&plan, &exec, &engines, &form))?;
                let unfit = unfit(&engines, &mut dynamic, &built);
                if unfit.is_subset(&apart) {
                    break (edges, form, pending, built, build_costs, fused_keys);
                }
                apart.extend(unfit);
            };
            let known = super::Known::of(&plan, arrivals);
            let mut program = Program {
                plan,
                dynamic,
                exec,
                places,
                members,
                mates: HashMap::new(),
                pieces: HashMap::new(),
                scheduler,
                engines,
                schedule: form.schedule,
                rounds,
                keys: HashMap::new(),
                native_open,
                shadow_engines,
                shadow_copy,
                empty_now: HashSet::new(),
                emptied: HashSet::new(),
                own_fn: arriving.iter().flat_map(|a| a.own.iter().copied()).chain(crossed_own).chain(feature_own).collect(),
                over_gates,
                far_open,
                hands,
                given: HashMap::new(),
                given_knobs: HashMap::new(),
                kept_nodes: HashSet::new(),
                arrived_root: arriving.iter().flat_map(|a| a.shadows.iter().map(move |&s| (s, a.root))).collect(),
                arriving,
                slots: (0..slot_count).map(|_| Slot::default()).collect(),
                starting: HashSet::new(),
                last: (0..slot_count).map(|_| Slot::default()).collect(),
                scratch: vec![vec![]; slot_count],
                read: HashMap::new(),
                outputs_read: 0,
                words_copied: 0,
                shares: HashMap::new(),
                unwanted: HashSet::new(),
                host_reads: form.host_reads,
                outputs,
                hands_on,
                handles,
                source: Source::Part,
                features: vec![],
                apart: vec![],
                edge_of: vec![],
                joins: vec![],
                built,
                states,
                emit_room: HashMap::new(),
                round: 0,
                waits: 0,
                uploaded: 0,
                downloaded: 0,
                rounds_run: 0,
                batches_run: 0,
                times: vec![],
                parts: vec![],
                shot: None,
                host_words: HashMap::new(),
                edges,
                fused_build: None,
                alive: Alive::new(),
                build_failures: vec![],
                checking: None,
                swap_checks: options.swap_checks,
                options,
                checks: vec![],
                starts: HashMap::new(),
                running: vec![],
                submitted: vec![],
                inside: None,
                failed: None,
                producers: vec![],
                feeds: asynchronous::feeds(arrivals, &heard),
                gives: None,
                known,
                caller: CallerSet::default(),
                counted: Counted { build_costs, ..Counted::default() },
                lib: lib.clone(),
                unchanged: Default::default(),
                requests,
                switch: None,
                computes,
                asking: Default::default(),
                diverted: vec![],
                diverting: None,
            };
            if let Some((form, keys)) = pending {
                program.build_later(form, keys);
            } else if program.swap_checks > 0 {
                let functions = each_once(fused_keys.iter().map(|&(n, f, _)| (n, f)));
                program.check_beside(functions, BuildWhen::Compile);
            }
            Ok(program)
        };
        Ok(Checked { engines: opened, make: Box::new(make) })
    }
}

/// What the caller's part is asked to compute ([`Program::checked`]): the outputs asked for (all
/// where none are named).
pub(crate) type CallersAsked<'a> = Option<&'a [String]>;

/// The arrivals, gates and input nodes of a part of a structure ([`Program::checked`]).
pub(crate) type Around<'a> = (&'a [Arrival], &'a [gate::Gate], &'a [crate::input::Input]);

/// A part of a structure checked ([`Program::checked`]): the engines it runs on, opened, and what
/// makes its objects, its code and its program, given the part again.
pub(crate) struct Checked {
    pub(crate) engines: Vec<Engine>,
    pub(crate) make: Make,
}

/// What makes a checked part's objects, code and program ([`Checked`]).
pub(crate) type Make = Box<dyn FnOnce(&BuiltStructure, &Library, Around) -> Result<Program, Vec<Invalid>> + Send>;

/// What must run before what for the pieces a work group's members write of a type stating no
/// split, kept as pieces: a node on a group of the same members, each member reading its own,
/// before any other reader (what joins them) takes them all. Each pair: the later call, the
/// earlier; per edge. A member reading its own piece and, directly or through others, what is
/// made of the reader taking them all cannot be ordered so: refused, naming both reads.
fn pieces_first(plan: &Plan, structure: &BuiltStructure) -> (Vec<(Call, Call)>, Vec<Invalid>) {
    let group = |s: &crate::structure::NodeSpec| structure.topology.unit(s.unit.as_deref()?).filter(|u| u.is_group());
    let by_id: HashMap<&str, &Vec<String>> = structure.nodes.iter().filter_map(|s| Some((s.id.as_str(), &group(s)?.members))).collect();
    let on: Vec<Option<&Vec<String>>> = plan.nodes.iter().map(|n| by_id.get(n.id.as_str()).copied()).collect();
    // Per slot of pieces, its readers on a group of its writer's members, and the others.
    let mut readers: HashMap<usize, [Vec<usize>; 2]> = HashMap::new();
    for (m, node) in plan.nodes.iter().enumerate() {
        for &slot in node.bound.iter().flatten() {
            let Some(&(w, _)) = plan.writer.get(&slot) else { continue };
            if on[w].is_none() || !plan.ports[slot].splittings.is_empty() || plan.late.contains_key(&slot) {
                continue;
            }
            readers.entry(slot).or_default()[usize::from(on[m] != on[w])].push(m);
        }
    }
    if readers.values().all(|[each, all]| each.is_empty() || all.is_empty()) {
        return (vec![], vec![]);
    }
    let calls = |n: usize| (0..plan.nodes[n].decl.functions.len()).map(move |f| (n, f));
    let before = super::order::read_before(plan);
    // Whether a call of node `e` runs after one of node `a` by what it reads.
    let reads_of = |e: usize, a: usize| calls(e).any(|c| before(c).iter().any(|b| b.0 == a));
    let mut after = vec![];
    let mut refused = vec![];
    let mut slots: Vec<_> = readers.iter().collect();
    slots.sort_unstable_by_key(|s| s.0);
    for (&slot, [each, all]) in slots {
        for (&a, &e) in all.iter().flat_map(|a| each.iter().map(move |e| (a, e))) {
            if reads_of(e, a) {
                refused.push(made_of_the_join(plan, (slot, e, a), &before));
                continue;
            }
            after.extend(calls(a).flat_map(|later| calls(e).map(move |earlier| (later, earlier))));
        }
    }
    (after, refused)
}

/// Why member node `e` cannot read its own piece of `slot` and also what is made of node `a`
/// taking all the pieces ([`pieces_first`]): its two reads by name.
fn made_of_the_join(plan: &Plan, (slot, e, a): (usize, usize, usize), before: &impl Fn(Call) -> HashSet<Call>) -> Invalid {
    let node = &plan.nodes[e];
    let input = |i: usize| node.decl.inputs[i].name.to_string();
    let own = node.bound.iter().position(|s| *s == Some(slot)).map_or_else(String::new, input);
    let of_join = |s: usize| plan.writer.get(&s).is_some_and(|&w| w.0 == a || before(w).iter().any(|b| b.0 == a));
    let other = node.bound.iter().position(|s| s.is_some_and(|s| s != slot && of_join(s))).map_or_else(String::new, input);
    let (writer, taker) = (&plan.nodes[plan.writer[&slot].0].id, &plan.nodes[a].id);
    invalid(
        &node.id,
        format!(
            "reads on `{own}` the piece its own member of `{writer}` wrote, and on `{other}` what is made of `{taker}` \
             taking all those pieces: they are taken whole once every member read its own, so no member reads what \
             comes of them"
        ),
    )
}
