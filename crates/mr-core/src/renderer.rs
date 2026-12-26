//! A renderer isolated by a thread: a program made and run on a thread of its own, so several
//! run side by side and one failing leaves the others (and the caller) going on.
//!
//! The caller hands the renderer work as closures over its [`Program`]; each runs on the
//! renderer's thread in the order given, and its answer comes back as a [`Reply`] the caller
//! waits for or polls. A crash the program contains (a run, a knob change, the compiler) is
//! the program's own failure, as everywhere; a crash anywhere else on the thread (in the work
//! handed over, or while making the program) fails the renderer: every later piece of work
//! gives that failure. A thread shares memory with the rest of the process, so a hard crash
//! (an abort) still takes everything; a [`Worker`](crate::Worker) survives that, at the cost of
//! a process. Both are [`Isolated`]: asked the same way.
//!
//! A failed renderer stays failed until it is restarted ([`Isolated::restart`], never by
//! itself): its program is compiled anew by what first made it, the knobs and inputs set since
//! are set again, and its state starts over as at the first run. The renderer keeps those
//! apart from the program, so they outlive its failure.
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{Receiver, Sender, TryRecvError, channel},
    },
    thread::JoinHandle,
    time::Duration,
};

use crate::{
    compile::{
        BuildCost, EdgeShown, Failure, Format, Invalid, Output, Program, SwapCheck, panic_text,
    },
    features::Supported,
    input::{InputElement, InputSet},
    structure::BuiltStructure,
    wire::{In, Out, Wire},
};

/// A knob to set: node, knob, value.
pub type Knob = (String, String, f64);

/// An input node's value to set: its name, what the value is made of and the value in its
/// type's stored form.
pub type InputValue = (String, InputElement, Vec<u32>);

/// What one shot gives: its outputs' next values or why the run failed (none when none were
/// asked for), the knobs refused and why, the device waits the run took.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    /// The outputs' next values, or why the run failed; `Ok` with none when none were asked for.
    pub outputs: Result<Vec<Output>, Failure>,
    /// The knobs refused, each with the reason.
    pub refused: Vec<String>,
    /// The times the run waited for a device.
    pub waits: usize,
    /// The input nodes whose readers a knob set here remade, or whose state a switch made here
    /// started over ([`Program::restarted`]), as a structure taken over does: the caller gives each
    /// what is held now.
    pub restarted: Vec<String>,
    /// A feature was switched, by a knob set here or as the run began ([`Program::switched`]):
    /// what keeps histories of the outputs starts them over with these.
    pub switched: bool,
    /// Whether the structure last handed ([`Isolated::take_structure`]) took over before this
    /// shot, or why it did not, told once; none while it is compiled, or none was handed.
    pub took: Option<Result<(), String>>,
}

/// What a restart gives ([`Isolated::restart`]): the knobs and inputs set again but refused,
/// and the input nodes whose readers' state started over, as [`Shot::restarted`] names them.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Restarted {
    /// The knobs and inputs refused this time, each with the reason.
    pub refused: Vec<String>,
    /// The input nodes filling the state of the program made anew
    /// ([`Program::state_inputs`]): the caller gives each what is held now (of a world's
    /// changes: the whole world with every change since joined into it).
    pub restarted: Vec<String>,
}

/// Why a renderer's program was not made: the text its failure carries, and, where the
/// compiler gave them, the reasons with their places.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Unmade {
    /// The failure's text.
    pub text: String,
    /// The reasons with their places, where the compiler gave them; empty otherwise.
    pub invalid: Vec<Invalid>,
}

impl Unmade {
    /// A failure with text `text` and reasons `invalid`.
    pub fn new(text: impl ToString, invalid: Vec<Invalid>) -> Unmade {
        Unmade {
            text: text.to_string(),
            invalid,
        }
    }
}

impl From<String> for Unmade {
    fn from(text: String) -> Unmade {
        Unmade::new(text, vec![])
    }
}

impl From<&str> for Unmade {
    fn from(text: &str) -> Unmade {
        Unmade::new(text, vec![])
    }
}

/// The reasons of the compiler as one text (each as `place: reason`, joined by "; ") and as
/// themselves.
impl From<Vec<Invalid>> for Unmade {
    fn from(invalid: Vec<Invalid>) -> Unmade {
        Unmade { text: crate::compile::said(&invalid), invalid }
    }
}

/// What the last run cost of one node ([`Status::node_times`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NodeTime {
    /// The wall time of its functions that were measured.
    pub took: Duration,
    /// How many of its functions ran where their time is not measured (on a device).
    pub unmeasured: usize,
}

crate::wire::wired! {
    /// Everything a running renderer reports, as [`Isolated::status`] gives it: what the program
    /// shows ([`Program`]'s accessors, by the same names), or, of a renderer with no program, why
    /// there is none.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Status {
        /// Whether the renderer has a program (it may have failed: see `failure`).
        pub made: bool,
        /// Why there is none, where the compiler gave its reasons, each with its place.
        pub invalid: Vec<Invalid>,
        /// The failure of the program or, with none made, of the renderer.
        pub failure: Option<Failure>,
        /// Every edge of the structure and how it came out ([`Program::edges`]).
        pub edges: Vec<EdgeShown>,
        /// Per edge of `edges`, the edge of the structure it is made from ([`Program::made_from`]).
        pub made_from: Vec<String>,
        /// Every build made so far and what it cost ([`Program::builds`]).
        pub builds: Vec<BuildCost>,
        /// The functions being built; none: no build is under way.
        pub building: Vec<String>,
        /// The builds that failed.
        pub build_failures: Vec<Invalid>,
        /// How the fused functions compared with the dynamic form before the swap.
        pub swap_checks: Vec<SwapCheck>,
        /// Per output node, the features it supports.
        pub features: Vec<Supported>,
        /// Per node, where it runs (`API on DEVICE`, several when split).
        pub placement: Vec<(String, Vec<String>)>,
        /// The names of the devices the program opened back ends on.
        pub device_names: Vec<String>,
        /// Per source node, the values a newer one replaced before a reader took them.
        pub replaced: Vec<(String, u64)>,
        /// Per source node of an asynchronous edge, how many values have arrived.
        pub arrived: Vec<(String, u64)>,
        /// The input nodes filling its nodes' state ([`Program::state_inputs`]).
        pub state_inputs: Vec<String>,
        /// The switchable set and what is compiled for it ([`Program::switching`]).
        pub switching: Option<crate::compile::Switching>,
        /// The outputs computed and asked for, and what was compiled for them
        /// ([`Program::asking`]).
        pub asking: crate::compile::Asking,
        /// The times the last run waited for a device.
        pub waits: usize,
        /// The functions the last run called, in order, as `node.function`, each as often as it ran
        /// ([`Program::ran`]).
        pub ran: Vec<String>,
        /// The batches the last run made ([`Program::batches`]).
        pub batches: usize,
        /// With the option `time_functions`, the wall time of each function the last run called,
        /// as `node.function`; none: run on a device, not measured ([`Program::times`]).
        pub times: Vec<(String, Option<Duration>)>,
        /// With the option `time_functions`, the parts of the last shot outside its functions and
        /// their wall times ([`Program::parts`]).
        pub parts: Vec<(String, Duration)>,
        /// With the option `time_functions`, the wall time of the last shot ([`Program::shot_time`]).
        pub shot: Option<Duration>,
        /// The knobs set since compilation, each once with its latest value.
        pub knobs_set: Vec<Knob>,
        /// The input nodes: name and type.
        pub inputs: Vec<(String, String)>,
        /// The output nodes: name and type.
        pub outputs: Vec<(String, String)>,
        /// The observed open functions: name, and whether a handle is handed out or why not.
        pub handles: Vec<(String, Result<(), String>)>,
        /// Its joining parts ([`Program::joins`]).
        pub joins: Vec<crate::groups::Join>,
        /// What is observed: the name, and the edge of the structure it is of
        /// ([`Program::observed`]).
        pub observed: Vec<(String, String)>,
        /// Bytes the relays of the program's gates have passed on ([`crate::gate::Traffic::relayed`]).
        pub relayed: u64,
        /// Pieces they have dropped ([`crate::gate::Traffic::dropped`]).
        pub dropped: u64,
        /// Where its units together own more cores than the machine has: those they own, and
        /// those it has ([`Program::cores_over`]).
        pub cores_over: Option<(usize, usize)>,
        /// Per far machine lost that it runs without, the warning ([`Program::diverted`]).
        pub diverted: Vec<String>,
        /// The inputs expected to be of the same data that nothing guarantees to be
        /// ([`Program::apart`]).
        pub apart: Vec<crate::identity::Apart>,
    }
}

impl Status {
    /// What `program` shows.
    pub fn of(program: &Program) -> Status {
        Status {
            made: true,
            failure: program.failure().cloned(),
            edges: program.edges().to_vec(),
            made_from: program.made_from(),
            builds: program.builds().to_vec(),
            building: program.building(),
            build_failures: program.build_failures().to_vec(),
            swap_checks: program.swap_checks().to_vec(),
            features: program.features().to_vec(),
            placement: program.placement(),
            device_names: program.device_names(),
            replaced: program.replaced(),
            arrived: program.arrived(),
            state_inputs: program.state_inputs(),
            switching: program.switching(),
            asking: program.asking(),
            waits: program.waits(),
            ran: program.ran(),
            batches: program.batches(),
            times: program.times(),
            parts: program.parts(),
            shot: program.shot_time(),
            knobs_set: program.knobs_set().to_vec(),
            inputs: program.inputs(),
            outputs: program.outputs(),
            handles: program.handles(),
            joins: program.joins().to_vec(),
            observed: program.observed(),
            relayed: program.traffic().relayed(),
            dropped: program.traffic().dropped(),
            cores_over: program.cores_over(),
            diverted: program.diverted(),
            apart: program.apart().to_vec(),
            ..Status::unmade(None, vec![])
        }
    }

    /// How the edge made from `edge` of the structure, `A.x -> B.y`, came out; none where a feature
    /// its view does not request left it out (an edge of the structure is made at most once).
    pub fn edge_shown(&self, edge: &str) -> Option<&EdgeShown> {
        self.edges.iter().zip(&self.made_from).find(|(_, of)| *of == edge).map(|(e, _)| e)
    }

    /// Per node with a function in `times`, in their order, its functions' measured time and
    /// how many of them were not measured: what the last run cost per node.
    pub fn node_times(&self) -> Vec<(String, NodeTime)> {
        let mut per: Vec<(String, NodeTime)> = vec![];
        for (name, took) in &self.times {
            let node = name.rsplit_once('.').map_or(name.as_str(), |(n, _)| n);
            let at = match per.iter().position(|(n, _)| n == node) {
                Some(at) => at,
                None => {
                    per.push((node.to_string(), NodeTime::default()));
                    per.len() - 1
                }
            };
            match took {
                Some(t) => per[at].1.took += *t,
                None => per[at].1.unmeasured += 1,
            }
        }
        per
    }

    /// What a renderer with no program shows: `failure`, and the reasons if the compiler gave
    /// them.
    pub fn unmade(failure: Option<Failure>, invalid: Vec<Invalid>) -> Status {
        Status {
            made: false,
            invalid,
            failure,
            edges: vec![],
            made_from: vec![],
            builds: vec![],
            building: vec![],
            build_failures: vec![],
            swap_checks: vec![],
            features: vec![],
            placement: vec![],
            device_names: vec![],
            replaced: vec![],
            arrived: vec![],
            state_inputs: vec![],
            switching: None,
            asking: Default::default(),
            waits: 0,
            ran: vec![],
            batches: 0,
            times: vec![],
            parts: vec![],
            shot: None,
            knobs_set: vec![],
            inputs: vec![],
            outputs: vec![],
            handles: vec![],
            joins: vec![],
            observed: vec![],
            relayed: 0,
            dropped: 0,
            cores_over: None,
            diverted: vec![],
            apart: vec![],
        }
    }
}

/// A renderer isolated from its caller, by a thread ([`Renderer`]) or by a process
/// ([`Worker`](crate::Worker)): what is asked of either, the same way.
pub trait Isolated {
    /// The name it was started with.
    fn name(&self) -> &str;

    /// Sets `knobs` in order, then asks for the outputs' next values if `ask`. The reply is the
    /// renderer's own failure if it has failed (or was never made), else the shot. Asking for
    /// no knobs and no values tells whether it was made and, in the shot's outputs, whether its
    /// program has failed.
    fn shoot(&self, knobs: Vec<Knob>, ask: bool) -> Reply<Shot> {
        self.shoot_with(knobs, vec![], ask)
    }

    /// [`Isolated::shoot`], setting `inputs` after the knobs ([`Program::set_input`]); an input
    /// refused is among the shot's refused. To a worker process the values cross in their
    /// stored form.
    fn shoot_with(&self, knobs: Vec<Knob>, inputs: Vec<InputValue>, ask: bool) -> Reply<Shot>;

    /// Starts the renderer anew, after the work handed to it before (a worker process is ended at
    /// once, that work failing where it has not answered it), whether it failed or not:
    /// its program (and a thread or process that died) is dropped, the program is made again
    /// from the same as at the start, and the knobs and inputs set since then
    /// ([`Program::knobs_set`], [`Program::inputs_set`]) are set again. The reply is the knobs
    /// and inputs refused this time and why (the program runs without them; they are kept for
    /// the next restart) with the input nodes whose readers' state started over, or why there
    /// is no running program: the failure later answers give too, until a restart succeeds. A
    /// failed restart keeps them all, so it may be tried again. An input's last value is set
    /// again as it was: a world's last edits, not the world; the caller gives the inputs the
    /// reply names what is held now with the next run ([`Program::restarted`]).
    fn restart(&mut self) -> Reply<Restarted>;

    /// Everything the renderer reports ([`Status`]), in one call, as of the work handed to it
    /// before. Answered by a renderer whose program failed (the status of that program, with
    /// its failure) and by one whose program was never made (the failure and the reasons
    /// the compiler gave); the reply is the renderer's own failure only when it cannot answer
    /// (its thread or process is gone).
    fn status(&self) -> Reply<Status>;

    /// Names the outputs it gives from now on ([`Program::want_outputs`]; `None`: all,
    /// as it starts); a name of no output of its program is left out. Kept across a restart.
    fn want_outputs(&self, names: Option<Vec<String>>) -> Reply<()>;

    /// Names the format each output is given in from now on ([`Program::give_as`]; one not
    /// named as its words, as it starts); a name of no output of its program is left out. Kept
    /// across a restart. An output that cannot be given so comes as its words with the reason
    /// ([`Output::instead`]); from a worker process none is given where it lives.
    fn give_as(&self, formats: Vec<(String, Format)>) -> Reply<()>;

    /// Hands it `structure`, to take over from the one it runs ([`Program::take_structure`]): a
    /// later shot says when it did, or why it did not ([`Shot::took`]). A restart makes it again of
    /// the last one that took over, and hands it the one still waited for again. The reply is why it
    /// cannot be handed at all, naming what of it would be lost.
    fn take_structure(&self, structure: &BuiltStructure) -> Reply<Result<(), String>>;

    /// Starts each of `nodes` over ([`Program::start_over`]), in order; the reply is why the first
    /// refused was, those before it started over. The next shot names the input nodes filling
    /// their state ([`Shot::restarted`]).
    fn start_over(&self, nodes: Vec<String>) -> Reply<Result<(), String>>;
}

/// What is asked of a renderer's outputs, kept apart from its program.
#[derive(Clone, Default)]
pub(crate) struct Asked {
    /// Those given ([`Isolated::want_outputs`]).
    pub names: Option<Vec<String>>,
    /// The format each is given in ([`Isolated::give_as`]).
    pub formats: Vec<(String, Format)>,
}

impl Wire for Asked {
    fn put(&self, m: Out) -> Out {
        self.formats.put(self.names.put(m))
    }

    fn take(m: &mut In) -> std::io::Result<Asked> {
        Ok(Asked { names: Wire::take(m)?, formats: Wire::take(m)? })
    }
}

/// Asks `asked` of `program`'s outputs, what names none of them left out.
pub(crate) fn want(program: &mut Program, asked: &Asked) {
    let known = |n: &str| program.names_output(n);
    let names: Option<Vec<&str>> = asked.names.as_ref().map(|n| n.iter().map(String::as_str).filter(|n| known(n)).collect());
    let formats: Vec<(&str, Format)> = asked.formats.iter().map(|(n, f)| (n.as_str(), *f)).filter(|f| known(f.0)).collect();
    program.want_outputs(names.as_deref()).and_then(|()| program.give_as(&formats)).expect("only its outputs are named");
}

/// The shot `shoot` asks for, taken on `program` (by work handed to a renderer, as by
/// [`Isolated::shoot_with`]).
pub fn shoot(program: &mut Program, knobs: Vec<Knob>, inputs: Vec<InputValue>, ask: bool) -> Shot {
    let start = std::time::Instant::now();
    let (refused, _) = set(program, &knobs, inputs);
    let set_took = start.elapsed();
    let outputs = match ask {
        true => program.next_values(),
        false => program.failure().map_or(Ok(vec![]), |f| Err(f.clone())),
    };
    if ask && program.timing() {
        program.add_part("set knobs and inputs", set_took);
        program.shot_took(start.elapsed());
    }
    Shot {
        outputs,
        refused,
        waits: program.waits(),
        restarted: program.restarted(),
        switched: program.switched(),
        took: program.took_structure(),
    }
}

/// Sets `knobs`, then `inputs`: those refused and why, and per input whether it was taken.
pub(crate) fn set(program: &mut Program, knobs: &[Knob], inputs: Vec<InputValue>) -> (Vec<String>, Vec<bool>) {
    let mut refused: Vec<String> = knobs.iter().filter_map(|(node, knob, v)| program.set_knob(node, knob, *v).err()).collect();
    let given: Vec<Result<(), String>> = inputs.into_iter().map(|(name, element, words)| program.set_input(&name, &element, words)).collect();
    let taken = given.iter().map(Result::is_ok).collect();
    refused.extend(given.into_iter().filter_map(Result::err));
    (refused, taken)
}

/// Work for the renderer's thread: its program, or why it has none.
type Job = Box<dyn FnOnce(&mut Result<Program, Failure>) + Send>;

/// What makes a renderer's program, at its start and at every restart.
type Make = Box<dyn FnMut() -> Result<Program, Unmade> + Send>;

/// Where a failure of the renderer itself (not of its program) is said to be.
const THREAD: &str = "the renderer's thread";

/// Adds the knobs `set` to those `record` keeps, each once with its latest value, in the order
/// of their latest change. None is forgotten: a program that failed part way through a restart
/// loses nothing.
pub(crate) fn keep(record: &mut Vec<Knob>, set: &[Knob]) {
    for knob in set {
        record.retain(|k| (&k.0, &k.1) != (&knob.0, &knob.1));
        record.push(knob.clone());
    }
}

/// [`keep`], for inputs.
pub(crate) fn keep_inputs(record: &mut Vec<InputSet>, set: &[InputSet]) {
    for input in set {
        record.retain(|i| i.name != input.name);
        record.push(input.clone());
    }
}

/// A program on a thread of its own.
pub struct Renderer {
    name: String,
    make: Arc<Mutex<Make>>,
    /// The reasons the last making of the program gave, where it was not made.
    reasons: Arc<Mutex<Vec<Invalid>>>,
    /// The knobs set on the program, kept apart from it.
    knobs: Arc<Mutex<Vec<Knob>>>,
    /// The inputs set on the program, kept apart from it.
    inputs: Arc<Mutex<Vec<InputSet>>>,
    /// What is asked of its outputs, kept apart from it.
    wanted: Arc<Mutex<Asked>>,
    /// The structure handed and not taken over yet, kept apart from it.
    handed: Arc<Mutex<Option<BuiltStructure>>>,
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

/// A lock no crash poisons: what it holds is replaced whole.
pub(crate) fn lock<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The answer to one piece of work handed to a [`Renderer`].
pub struct Reply<T> {
    pub(crate) answer: Receiver<Result<T, Failure>>,
}

impl<T> Reply<T> {
    /// Waits for the answer.
    pub fn wait(self) -> Result<T, Failure> {
        self.answer.recv().unwrap_or_else(|_| Err(ended()))
    }

    /// The answer if it has come, without waiting.
    pub fn ready(&self) -> Option<Result<T, Failure>> {
        match self.answer.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(ended())),
        }
    }
}

fn ended() -> Failure {
    Failure::new(THREAD, "ended before answering")
}

impl Renderer {
    /// Starts a thread named `name` and makes its program there with `make` (compiling a structure,
    /// say). If `make` gives an error or crashes, every piece of work gives that as the
    /// renderer's failure, at "making the program" (with the reasons as [`Status::invalid`]
    /// where `make`'s error gives them: see [`Unmade`]). `make` is kept: a restart calls it
    /// again.
    pub fn start<E: Into<Unmade>>(
        name: &str,
        mut make: impl FnMut() -> Result<Program, E> + Send + 'static,
    ) -> Renderer {
        let mut renderer = Renderer {
            name: name.to_string(),
            make: Arc::new(Mutex::new(Box::new(move || make().map_err(Into::into)))),
            reasons: Arc::default(),
            knobs: Arc::default(),
            inputs: Arc::default(),
            wanted: Arc::default(),
            handed: Arc::default(),
            jobs: None,
            thread: None,
        };
        renderer.spawn(None);
        renderer
    }

    /// A new thread doing the work handed to it, first making its program, or, for a restart,
    /// doing `restart` (which makes it).
    fn spawn(&mut self, restart: Option<Job>) {
        let (jobs, inbox) = channel::<Job>();
        let (make, reasons) = (self.make.clone(), self.reasons.clone());
        self.thread = std::thread::Builder::new()
            .name(self.name.clone())
            .spawn(move || {
                let mut program = match restart {
                    None => made(&make, &reasons),
                    Some(restart) => {
                        let mut program = Err(ended());
                        restart(&mut program);
                        program
                    }
                };
                for job in inbox {
                    job(&mut program);
                }
            })
            .ok();
        self.jobs = self.thread.is_some().then_some(jobs);
    }

    /// Lets the thread finish the work handed to it, and waits for it.
    fn end(&mut self) {
        self.jobs = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }

    /// The name it was started with.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Changes what is asked of its outputs, and asks it.
    pub(crate) fn asked(&self, change: impl FnOnce(&mut Asked)) -> Reply<()> {
        let asked = {
            let mut wanted = lock(&self.wanted);
            change(&mut wanted);
            wanted.clone()
        };
        self.ask(move |p| want(p, &asked))
    }

    /// The knobs set on its program, as of the last work done: what a restart sets again.
    pub(crate) fn knobs_set(&self) -> Vec<Knob> {
        lock(&self.knobs).clone()
    }

    /// Hands `work` to the renderer's thread, to run after the work handed before it. A crash
    /// in it fails the renderer (its program is dropped): this and every later answer is that
    /// failure, until a restart.
    pub fn ask<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Program) -> T + Send + 'static,
    ) -> Reply<T> {
        let (tell, answer) = channel();
        let (record, inputs) = (self.knobs.clone(), self.inputs.clone());
        let (make, handed) = (self.make.clone(), self.handed.clone());
        let job: Job = Box::new(move |program| {
            let out = match program {
                Err(f) => Err(f.clone()),
                Ok(p) => catch_unwind(AssertUnwindSafe(|| work(p)))
                    .map_err(|panic| Failure::new(THREAD, format!("panicked: {}", panic_text(&*panic)))),
            };
            if let Ok(p) = program {
                keep(&mut lock(&record), p.knobs_set());
                keep_inputs(&mut lock(&inputs), p.inputs_set());
                if let Some((structure, lib, options)) = p.makes_again() {
                    lock(&record).retain(|k| crate::compile::handed_has(&structure, &k.0));
                    *lock(&make) = Box::new(move || Program::compile_with(&structure, &lib, options).map_err(Into::into));
                }
                if !p.awaits_structure() {
                    *lock(&handed) = None;
                }
            }
            if let Err(f) = &out
                && program.is_ok()
            {
                // Its state may be half-written.
                discard(program, f.clone());
            }
            let _ = tell.send(out);
        });
        if let Some(jobs) = &self.jobs {
            // A send fails only when the thread has gone; the reply then says so.
            let _ = jobs.send(job);
        }
        Reply { answer }
    }
}

/// The program `make` gives, or why there is none.
fn made(make: &Mutex<Make>, reasons: &Mutex<Vec<Invalid>>) -> Result<Program, Failure> {
    let mut make = lock(make);
    let made = match catch_unwind(AssertUnwindSafe(&mut *make)) {
        Ok(made) => made,
        Err(panic) => Err(format!("panicked: {}", panic_text(&*panic)).into()),
    };
    *lock(reasons) = made.as_ref().err().map_or(vec![], |u| u.invalid.clone());
    made.map_err(|u| Failure::new("making the program", u.text))
}

/// Drops the program, leaving `why` there is none; a crash while dropping it changes nothing.
fn discard(program: &mut Result<Program, Failure>, why: Failure) {
    let dropped = std::mem::replace(program, Err(why));
    let _ = catch_unwind(AssertUnwindSafe(move || drop(dropped)));
}

/// A restart's work on the renderer's thread: the old program dropped, a new one made and the
/// recorded knobs, inputs and outputs asked for set on it.
fn remake(
    program: &mut Result<Program, Failure>,
    make: &Mutex<Make>,
    reasons: &Mutex<Vec<Invalid>>,
    record: &Mutex<Vec<Knob>>,
    inputs: &Mutex<Vec<InputSet>>,
    (wanted, handed): (&Mutex<Asked>, &Mutex<Option<BuiltStructure>>),
) -> Result<Restarted, Failure> {
    discard(program, ended());
    *program = made(make, reasons);
    let p = program.as_mut().map_err(|f| f.clone())?;
    if let Some(structure) = &*lock(handed) {
        p.take_structure(structure);
    }
    want(p, &lock(wanted));
    let knobs = lock(record).clone();
    let mut refused: Vec<String> = knobs
        .iter()
        .filter_map(|(node, knob, v)| p.set_knob(node, knob, *v).err())
        .collect();
    let inputs = lock(inputs).clone();
    refused.extend(inputs.iter().filter_map(|i| p.set_input_again(i).err()));
    // Those the knobs set again remade are among the program's own.
    p.restarted();
    let restarted = p.begun();
    // A crash while setting them fails the new program.
    p.failure().map_or(Ok(Restarted { refused, restarted }), |f| Err(f.clone()))
}

impl Isolated for Renderer {
    fn name(&self) -> &str {
        &self.name
    }

    fn shoot_with(&self, knobs: Vec<Knob>, inputs: Vec<InputValue>, ask: bool) -> Reply<Shot> {
        self.ask(move |p| shoot(p, knobs, inputs, ask))
    }

    fn status(&self) -> Reply<Status> {
        let (tell, answer) = channel();
        let reasons = self.reasons.clone();
        let job: Job = Box::new(move |program| {
            let status = match program {
                Ok(p) => catch_unwind(AssertUnwindSafe(|| Status::of(p)))
                    .map_err(|panic| Failure::new(THREAD, format!("panicked: {}", panic_text(&*panic)))),
                Err(f) => Ok(Status::unmade(Some(f.clone()), lock(&reasons).clone())),
            };
            let _ = tell.send(status);
        });
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
        Reply { answer }
    }

    fn want_outputs(&self, names: Option<Vec<String>>) -> Reply<()> {
        self.asked(|a| a.names = names)
    }

    fn give_as(&self, formats: Vec<(String, Format)>) -> Reply<()> {
        self.asked(|a| a.formats = formats)
    }

    fn take_structure(&self, structure: &BuiltStructure) -> Reply<Result<(), String>> {
        let (structure, handed) = (structure.clone(), self.handed.clone());
        self.ask(move |p| {
            p.take_structure(&structure);
            *lock(&handed) = Some(structure);
            Ok(())
        })
    }

    fn start_over(&self, nodes: Vec<String>) -> Reply<Result<(), String>> {
        self.ask(move |p| nodes.iter().try_for_each(|n| p.start_over(n)))
    }

    /// On the renderer's thread, or on a new one if that died.
    fn restart(&mut self) -> Reply<Restarted> {
        let (tell, answer) = channel();
        let (make, record, inputs) = (self.make.clone(), self.knobs.clone(), self.inputs.clone());
        let (reasons, wanted) = (self.reasons.clone(), (self.wanted.clone(), self.handed.clone()));
        let job: Job = Box::new(move |program| {
            let _ = tell.send(remake(program, &make, &reasons, &record, &inputs, (&wanted.0, &wanted.1)));
        });
        let alive = self.thread.as_ref().is_some_and(|t| !t.is_finished());
        let unsent = match &self.jobs {
            Some(jobs) if alive => jobs.send(job).err().map(|e| e.0),
            _ => Some(job),
        };
        if let Some(job) = unsent {
            self.end();
            self.spawn(Some(job));
        }
        Reply { answer }
    }
}

impl Drop for Renderer {
    /// Lets the thread finish the work handed to it, and waits for it.
    fn drop(&mut self) {
        self.end();
    }
}
