//! One open program running, in a renderer isolated by a worker process.
//!
//! The session follows its document ([`Session::follow`]). A change of node knobs alone goes to
//! the running program, and so does one of an input node's fields (the editor's: it sets them
//! as knobs of the input node; a part it requests is refused so, and compiled anew). Observing
//! another edge compiles anew; so does any other change, starting a renderer of its own from
//! the edited structure, compiling on its thread (of a source: its worker compiles the structure
//! shown, [`Worker::start_built`], in place of its own); the program running until
//! then goes on, and is shown, until the new one gave its first frame (it is then dropped) or
//! failed to compile (it then stays, and the reasons are kept). What is run is the structure
//! followed, its views asking for what the worlds fed use where they say nothing
//! ([`boundary::asked`]); a feature asked for or no longer is compiled anew at once, but for one
//! stated switchable. A knob the program refuses
//! makes the structure compile anew, which tells the reasons where they belong. The structure
//! followed is the document's; what [`crate::switched`] says is laid over it. A program that failed is shown failed, and is made anew only by
//! [`Session::restart`] or an edit that compiles the structure anew.
//!
//! A program written as Rust source not built in runs in the worker of its host
//! ([`mr_parts::host`], [`Session::hosted`]); everything after the command that starts the
//! worker is shared. Its files are watched: a change builds the host again on a thread, starts
//! its worker, and that worker's program replaces the one running as any new program does, its
//! structure then being the document's ([`Session::rebuilt`]); the knobs set live are set on it
//! again where its nodes still take them, and said where they do not. A build that fails keeps
//! the program running, cargo's diagnostics its reasons.
//!
//! The chain of post effects ([`crate::chain`]) is nodes of the copy of the structure its program
//! is handed ([`appended`]), never of the document's or the session's own. Another chain is another
//! structure the running program takes over ([`Isolated::take_structure`]), what runs going on; one
//! it cannot take is compiled by a program of its own. Its knobs are set as any node's. A frame
//! that does not continue the last (the view or the world jumped) starts its nodes over; what a
//! feature switched makes otherwise starts over in the program by itself.
//!
//! What its program is fed is [`Boundary`]'s; when it is asked for frames, [`Live`]'s, on a
//! thread of its own ([`drive`]): the window takes the newest frame whenever it draws.
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, channel},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use mr_core::of_system::OF_SYSTEM;
use mr_core::{Failure, BuiltStructure, Invalid, Isolated, Knob, Library, Options, Program, Renderer, Shot, Status, SwapCheck, Worker, compile::{Format, Output, said}, features::Supported, requested::Judgement, worker::Reported, structure::{InputSpec, NodeSpec, Settings}};
use mr_parts::{
    chain::{Effect, appended},
    flown::Pose,
    host::{self, Diagnostic, Host},
    paced::Live,
    sink::{self, Sink},
};

use crate::{
    doc::EdgeId,
    boundary::{self, Around, Boundary, Values},
    describe,
    said::{Kind, Said},
    switched::{self, Laid},
    window::{self, Window},
};

/// A size is applied once it has rested this long.
const REST: Duration = Duration::from_millis(150);
/// The running program's status is asked for this often.
const TOLD: Duration = Duration::from_millis(250);
/// The stretch frame rates are counted over.
const STRETCH: Duration = Duration::from_secs(1);
/// The stretch frame times are kept for.
pub(crate) const SEEN: Duration = Duration::from_secs(10);

/// How a session's renderer is started.
#[derive(Clone, Copy)]
pub enum Launch {
    /// In a worker process: the command that serves as one, compiling with the options given.
    Process(fn(&Options) -> Result<Command, String>),
    /// On a thread of this process: a test harness's, which has no worker program to start;
    /// never a user's choice (a hard crash there takes the editor down).
    TestThread,
}

impl Default for Launch {
    /// This program as its subcommand `worker`, naming no renderer: it is handed the name of
    /// the shipped program it runs and the structure to compile.
    fn default() -> Launch {
        Launch::Process(|options| {
            let me = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
            let mut command = Command::new(me);
            command.arg("worker").stdout(std::process::Stdio::null());
            // Each option that is not at its default, as the worker's command line takes it.
            command.args(host::option_args(options));
            Ok(command)
        })
    }
}

/// How every session is driven this frame.
#[derive(Clone, Copy, Default)]
pub struct Drive<'a> {
    /// The pose flown.
    pub pose: Option<&'a Pose>,
    /// No frame is asked for (but the first of a new program, and one after a knob or a jump).
    pub paused: bool,
    /// The worlds' values are held.
    pub held: bool,
    /// The frame cap and the rate wanted.
    pub cap: Option<f64>,
    pub want: Option<f64>,
    pub launch: Launch,
    /// The chain of post effects run behind every program's structure.
    pub chain: &'a crate::chain::Setting,
}

/// The state of an open program, always one of these.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Running as shown; what its outputs leave out.
    Runs { left_out: Vec<String> },
    /// Being compiled, its structure anew or for an output asked for that its program does not
    /// compute; whether a program runs meanwhile.
    Compiling { runs: bool },
    /// Running in its dynamic form while builds are under way.
    Building,
    /// Does not compile (so many reasons); the last structure that did runs.
    NotAsShown(usize),
    /// Does not compile (so many reasons); nothing runs.
    NothingRuns(usize),
    Failed(Failure),
}

impl std::fmt::Display for State {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let reasons = |n: &usize| if *n == 1 { "1 reason".to_string() } else { format!("{n} reasons") };
        match self {
            State::Runs { left_out } if left_out.is_empty() => write!(f, "runs"),
            State::Runs { left_out } => write!(f, "runs; left out: {}", left_out.join(", ")),
            State::Compiling { runs: false } => write!(f, "compiling…"),
            State::Compiling { runs: true } => write!(f, "compiling… (the old program still runs)"),
            State::Building => write!(f, "runs in its dynamic form; builds under way"),
            State::NotAsShown(n) => write!(f, "does not compile ({}); still running the last program that did", reasons(n)),
            State::NothingRuns(n) => write!(f, "does not compile ({})", reasons(n)),
            State::Failed(why) => write!(f, "failed at {}: {}", why.at, why.reason),
        }
    }
}

/// What a renderer answers to one request for a frame.
struct Given {
    shot: Shot,
    /// The knobs refused, each with its node, apart from the inputs (which are `shot`'s).
    knobs_refused: Vec<(String, String)>,
    /// What the frame took.
    seconds: f64,
    /// What setting the knobs took, before the frame.
    knobs_took: Duration,
    /// Whether the structure handed last took over, or why not, where that was told.
    took: Option<Result<(), String>>,
}

/// What one frame of a driver cost, measured where its program measures its own (the option
/// `time_functions`): the whole of the driver's turn giving it, each part of it the driver ran
/// outside the renderer's shot by name, and the program's status of that frame (its functions'
/// times, its shot's parts and its shot's own time).
#[derive(Clone, Debug)]
pub struct Cost {
    pub whole: Duration,
    pub parts: Vec<(&'static str, Duration)>,
    pub status: Arc<Status>,
}

/// What a program's driver is told, and what it got since it was last looked at.
struct Shares {
    pose: Option<Pose>,
    paused: bool,
    held: bool,
    size: Option<[u32; 2]>,
    around: Arc<Around>,
    /// The outputs shown or used, beside those written every frame (`None`: all).
    shown: Option<Vec<String>>,
    /// The outputs whose reader takes them in shared memory ([`Session::share`]).
    shared: Vec<String>,
    /// A frame is made though paused ([`Session::again`]).
    again: bool,
    /// The outputs the last frame was asked for ([`Shares::wanted`]; all before the first).
    asked: Option<Vec<String>>,
    /// Knobs to set before its next frame.
    knobs: Vec<Knob>,
    /// The structure to hand its program before its next frame, and its number among those handed.
    take: Option<(u64, BuiltStructure)>,
    /// The number of the one handed, until its program tells whether it took over.
    taking: Option<u64>,
    /// The nodes of the chain of post effects.
    chain: Vec<String>,
    /// This frame does not continue the last (the view or the world jumped): the chain's nodes
    /// start over with it.
    jumped: bool,
    pace: Live,
    stop: bool,
    /// A frame is under way.
    asking: bool,
    got: Got,
}

/// What a driver got.
#[derive(Default)]
struct Got {
    /// Frames given.
    frames: u64,
    /// The newest one's.
    outputs: Option<Arc<Vec<Output>>>,
    /// Those shown no more: large, they are let go of by the driver.
    spent: Vec<Arc<Vec<Output>>>,
    /// What was written last, per output, or why not.
    written: Vec<(String, Result<String, String>)>,
    /// When each was given, and what it took.
    times: Vec<(Instant, f64)>,
    /// The knobs refused, each with its node; the inputs refused and what else there is to say.
    refused: Vec<(String, String)>,
    said: Vec<String>,
    /// The structures handed, by number, that took over, or why one did not.
    took: Vec<(u64, Result<(), String>)>,
    failure: Option<Failure>,
    building: bool,
    status: Option<Arc<Status>>,
    cost: Option<Arc<Cost>>,
    /// An output asked for is not computed yet, its program being compiled; and the count of
    /// frames with the one that last ended such a wait.
    awaited: bool,
    answered: u64,
}

/// A program's renderer is driven on a thread of its own: its next frame is asked for as soon
/// as the last was given (or the cap allows), whenever the window looks.
struct Shared {
    shares: Mutex<Shares>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Shares> {
        self.shares.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What a driver does next.
enum Next {
    Frame { pose: Option<Pose>, size: Option<[u32; 2]>, held: bool, around: Arc<Around>, wanted: Option<Vec<String>>, shared: Vec<String>, set: Box<Set> },
    Status,
    Stop,
}

/// What is done to a program before a frame, in this order.
struct Set {
    /// The structure it is handed.
    take: Option<BuiltStructure>,
    knobs: Vec<Knob>,
    /// The nodes started over (one it does not compute has nothing to start over).
    over: Vec<String>,
}

/// Waits for what there is to do; while a structure handed is waited for, frames are made though
/// paused (a program takes one over as a run begins), the worlds held; `first`: a frame is made at once, as the first is; `told`: when the status
/// was last asked for.
fn next(shared: &Shared, first: bool, told: Option<Instant>) -> Next {
    let mut s = shared.lock();
    loop {
        if s.stop {
            return Next::Stop;
        }
        if s.got.failure.is_some() {
            s = shared.wake.wait(s).unwrap_or_else(PoisonError::into_inner);
            continue;
        }
        if first || s.take.is_some() || !s.knobs.is_empty() || s.jumped || s.again || s.goes_on() && s.pace.due() {
            s.asking = true;
            let knobs = std::mem::take(&mut s.knobs);
            let held = s.held || s.paused && (s.takes() || s.again);
            s.again = false;
            let (at, take) = s.take.take().unzip();
            s.taking = at.or(s.taking);
            s.got.awaited |= s.asks_more();
            let (around, wanted, shared) = (s.around.clone(), s.wanted(), s.shares());
            s.asked.clone_from(&wanted);
            let over = if std::mem::take(&mut s.jumped) { s.chain.clone() } else { vec![] };
            return Next::Frame { pose: s.pose, size: s.size, held, around, wanted, shared, set: Box::new(Set { take, knobs, over }) };
        }
        let stale = told.map_or(Duration::ZERO, |t| TOLD.saturating_sub(t.elapsed()));
        if stale.is_zero() {
            return Next::Status;
        }
        let due = s.pace.wait().filter(|_| s.goes_on()).unwrap_or(stale);
        s = shared.wake.wait_timeout(s, due.min(stale)).unwrap_or_else(PoisonError::into_inner).0;
    }
}

/// Does as `set` says, then makes a frame of inputs `values`, the inputs whose readers a knob remade
/// given what is held now of them by `boundary`; what the frame took.
/// `wants`: the outputs asked for from this frame on, where they changed, named once the knobs are
/// set: what is compiled for them is of the features switched.
/// `shares`: those of them asked for in shared memory, where these changed, the others as words.
/// `restarted`: the inputs the frame before left to give so (a switch that waited for its
/// program is made as a frame begins), and then those this one leaves to the next.
fn shot(
    renderer: &dyn Isolated,
    set: Set,
    mut values: Values,
    boundary: Option<&mut Boundary>,
    restarted: &mut Vec<String>,
    wants: Option<Option<Vec<String>>>,
    shares: Option<Vec<String>>,
) -> Result<Given, Failure> {
    let k = Instant::now();
    let mut took = None;
    if let Some(structure) = &set.take {
        took = renderer.take_structure(structure).wait()?.err().map(Err);
    }
    let mut knobs_refused = vec![];
    for knob in set.knobs {
        let node = knob.0.clone();
        let shot = renderer.shoot(vec![knob], false).wait()?;
        knobs_refused.extend(shot.refused.into_iter().map(|why| (node.clone(), why)));
        restarted.extend(shot.restarted);
        took = took.or(shot.took);
    }
    for node in set.over {
        // Refused only of a node not computed, or by a failed program, as the frame says.
        let _ = renderer.start_over(vec![node]).wait()?;
    }
    if let Some(names) = wants {
        // Answered before the frame, on the same thread; its failure is the frame's.
        let _ = renderer.want_outputs(names);
    }
    if let Some(names) = shares {
        let _ = renderer.give_as(names.into_iter().map(|n| (n, Format::Shared)).collect());
    }
    if let Some(b) = boundary.filter(|_| !restarted.is_empty()) {
        let refed = b.refed(restarted);
        values.worlds.retain(|w| !refed.iter().any(|r| r.0 == w.0));
        values.worlds.extend(refed);
    }
    let t = Instant::now();
    let inputs = values.driven.into_iter().chain(values.worlds).collect();
    let mut shot = renderer.shoot_with(vec![], inputs, true).wait()?;
    *restarted = std::mem::take(&mut shot.restarted);
    took = took.or(shot.took.take());
    Ok(Given { shot, knobs_refused, seconds: t.elapsed().as_secs_f64(), knobs_took: t - k, took })
}

impl Shares {
    /// Whether a structure is to be handed, or handed and not told of yet.
    fn takes(&self) -> bool {
        self.take.is_some() || self.taking.is_some()
    }

    /// Whether frames are asked for at its pace.
    fn goes_on(&self) -> bool {
        !self.paused || self.takes()
    }

    /// The outputs a frame is to give: those shown (`None`: all) and those written every frame,
    /// each once, in order.
    fn wanted(&self) -> Option<Vec<String>> {
        let mut names = self.shown.clone()?;
        names.extend(self.around.write.iter().cloned());
        names.sort();
        names.dedup();
        Some(names)
    }

    /// The outputs a frame is to give in shared memory: those its reader takes so, but for any
    /// written every frame, which is written of its words.
    fn shares(&self) -> Vec<String> {
        self.shared.iter().filter(|n| !self.around.write.contains(n)).cloned().collect()
    }

    /// Whether the next frame is asked for an output the last was not.
    fn asks_more(&self) -> bool {
        let Some(asked) = &self.asked else { return false };
        self.wanted().is_none_or(|w| w.iter().any(|n| !asked.contains(n)))
    }
}

/// Drives `renderer`, running `graph`, until told to stop.
fn drive(shared: &Shared, renderer: &dyn Isolated, graph: &BuiltStructure, lib: &Library, around: &Around) {
    let mut boundary = Boundary::of(graph, lib, around);
    let (mut first, mut told) = (true, None::<Instant>);
    // The outputs last asked of the renderer: all, as it starts.
    let mut asked_for = None::<Vec<String>>;
    // Those last asked for in shared memory: none, as it starts.
    let mut shared_so = vec![];
    // The inputs the next frame gives what is held now of: it is made at once.
    let mut restarted = vec![];
    loop {
        let mut given = None;
        let mut frame = None;
        let (mut asks, mut withheld) = (false, false);
        // The driver's turn giving a frame, and each part of it the driver ran itself.
        let (mut turn, mut parts) = (None, vec![]);
        match next(shared, first || !restarted.is_empty(), told) {
            Next::Stop => return,
            Next::Status => {}
            Next::Frame { pose, size, held, around, wanted, shared: shares, set } => {
                let fed = Instant::now();
                turn = Some(fed);
                // Named again to a structure handed: it may give what the one before did not.
                let wants = (wanted != asked_for || set.take.is_some()).then(|| wanted.clone());
                asked_for = wanted;
                let shares = (shares != shared_so || set.take.is_some()).then(|| shares.clone());
                if let Some(names) = &shares {
                    shared_so.clone_from(names);
                }
                let values = match &mut boundary {
                    Ok(b) => {
                        b.follow(&around);
                        b.values(pose.as_ref(), size, held)
                    }
                    // Its compilation says why, where it belongs.
                    Err(_) => Ok(Values::default()),
                };
                let values = values.unwrap_or_else(|e| {
                    shared.lock().got.said.push(e);
                    Values::default()
                });
                parts.push(("inputs: the worlds' and the driven values", fed.elapsed()));
                let mut s = shared.lock();
                // Whether an output waited for came is the program's to say, of this frame.
                asks = first || !set.knobs.is_empty() || s.got.awaited;
                s.pace.asked();
                drop(s);
                given = Some(shot(renderer, *set, values, boundary.as_mut().ok(), &mut restarted, wants, shares));
                if let Some(Ok(g)) = &given {
                    parts.push(("set changed knobs", g.knobs_took));
                }
                let mut s = shared.lock();
                s.pace.given();
                if let Some(Ok(g)) = &mut given
                    && let Some(how) = g.took.take()
                    && let Some(n) = s.taking.take()
                {
                    s.got.took.push((n, how));
                }
                // The first shown is of what it is handed.
                withheld = first && s.taking.is_some();
                drop(s);
                frame = Some((around, size));
            }
        }
        let mut written = vec![];
        let wrote = Instant::now();
        if let (Some((around, size)), Some(Ok(Given { shot: Shot { outputs: Ok(outputs), .. }, .. }))) = (&frame, &given) {
            for output in outputs.iter().filter(|o| !withheld && around.write.contains(&o.name)) {
                let to = around.files(&output.name);
                if !to.is_empty() {
                    written.push((output.name.clone(), write(output, &to, *size)));
                }
            }
        }
        parts.push(("write outputs to files", wrote.elapsed()));
        let failed = given.as_ref().is_some_and(|g| g.as_ref().map_or(true, |g| g.shot.outputs.is_err()));
        let mut status = None;
        let measured = frame.as_ref().is_some_and(|f| f.0.options.time_functions);
        if failed || asks || told.is_none_or(|t| t.elapsed() >= TOLD) {
            let asked = Instant::now();
            status = Some(renderer.status().wait());
            parts.push(("ask the renderer's status", asked.elapsed()));
            told = Some(Instant::now());
        }
        let seconds = given.as_ref().and_then(|g| g.as_ref().ok()).map(|g| g.seconds);
        let mut spent = std::mem::take(&mut shared.lock().got.spent);
        let mut s = shared.lock();
        s.asking &= given.is_none();
        first &= given.is_none() || withheld;
        let got = &mut s.got;
        match given {
            Some(Ok(given)) => {
                got.said.extend(given.shot.refused);
                got.refused.extend(given.knobs_refused);
                got.written.retain(|w| !written.iter().any(|n| n.0 == w.0));
                got.written.append(&mut written);
                match given.shot.outputs {
                    Ok(_) if withheld => {}
                    Ok(outputs) => {
                        got.frames += 1;
                        spent.extend(got.outputs.replace(Arc::new(outputs)));
                        got.times.push((Instant::now(), given.seconds));
                    }
                    Err(f) => got.failure = Some(f),
                }
            }
            Some(Err(f)) => got.failure = Some(f),
            None => {}
        }
        let status = status.map(|s| s.map(Arc::new));
        // A program compiled before the measuring was asked for measures nothing.
        let shot = status.as_ref().and_then(|s| s.as_ref().ok()).and_then(|s| s.shot);
        if let (true, Some(turn), Some(seconds), Some(shot), Some(Ok(status))) = (measured, turn, seconds, shot, &status) {
            // The renderer's shot is measured inside the frame asked of it: the rest of that is
            // the hand-over between the threads (or processes).
            parts.push(("hand the frame to the renderer and back", Duration::from_secs_f64(seconds).saturating_sub(shot)));
            got.cost = Some(Arc::new(Cost { whole: turn.elapsed(), parts, status: status.clone() }));
        }
        match status {
            Some(Ok(status)) => {
                got.building = !status.building.is_empty();
                if std::mem::replace(&mut got.awaited, status.asking.awaited()) && !got.awaited {
                    got.answered = got.frames;
                }
                got.failure = got.failure.take().or(status.failure.clone());
                got.status = Some(status);
            }
            Some(Err(f)) => got.failure = got.failure.take().or(Some(f)),
            None => {}
        }
    }
}

/// How a swap check came out.
pub(crate) fn swapped(c: &SwapCheck) -> String {
    let frames = if c.runs == 1 { "1 frame".to_string() } else { format!("{} frames", c.runs) };
    match &c.equal {
        Ok(share) if *share >= 1.0 => format!("100 % equal over {frames}"),
        Ok(share) => format!("{:.2} % equal in the worst of {frames}", (share * 1e4).floor() / 100.0),
        Err(why) => format!("not compared: {why}"),
    }
}

/// Writes `output` to every file of `to`; what is said of it, or, once all were tried, why one
/// or more were not written.
fn write(output: &Output, to: &[Sink], size: Option<[u32; 2]>) -> Result<String, String> {
    let (mut wrote, mut failed) = (vec![], vec![]);
    for to in to {
        match sink::deliver(output, to, size).and_then(|path| path.ok_or("it goes to no file".into())) {
            Ok(path) => wrote.push(format!("wrote {}", path.display())),
            Err(why) => failed.push(why),
        }
    }
    if failed.is_empty() { Ok(wrote.join("; ")) } else { Err(failed.into_iter().chain(wrote).collect::<Vec<_>>().join("; ")) }
}

/// An output of the last frame, to be written once to every file it goes to.
pub(crate) struct WriteOne {
    given: Arc<Vec<Output>>,
    at: usize,
    pub to: Vec<Sink>,
    size: Option<[u32; 2]>,
    /// What reads its words back where it came in shared memory.
    window: Option<Arc<Window>>,
}

impl WriteOne {
    /// Writes it (any thread): where, in words, or why not.
    pub fn write(&self) -> Result<String, String> {
        let output = &self.given[self.at];
        let written = window::worded(output, self.window.as_deref()).and_then(|o| write(&o, &self.to, self.size));
        written.map_err(|e| format!("output `{}`: {e}", output.name))
    }
}

/// The outputs of frame `new` with the last value of each of `old` it does not give (one not
/// asked for now), and what is left of `old` (moved out of it where nothing else holds it).
fn kept(new: Arc<Vec<Output>>, old: Arc<Vec<Output>>) -> (Arc<Vec<Output>>, Arc<Vec<Output>>) {
    let missing = |o: &Output| !new.iter().any(|n| n.name == o.name);
    if !old.iter().any(missing) {
        return (new, old);
    }
    let (left, spent): (Vec<Output>, _) = match Arc::try_unwrap(old) {
        Ok(old) => {
            let (left, spent): (Vec<Output>, Vec<Output>) = old.into_iter().partition(missing);
            (left, Arc::new(spent))
        }
        Err(old) => (old.iter().filter(|o| missing(o)).cloned().collect(), old),
    };
    let mut all = Arc::unwrap_or_clone(new);
    all.extend(left);
    (Arc::new(all), spent)
}

/// A program in its renderer, its driver, and what was last taken from it.
struct Run {
    /// The structure it runs, the knobs set since among it, without the chain's nodes.
    of: BuiltStructure,
    /// What its program runs now, the chain's nodes among it, and, each by its number, the
    /// structures handed since that it has not told of.
    runs: BuiltStructure,
    handed: Vec<(u64, BuiltStructure)>,
    /// How many structures it was handed.
    count: u64,
    /// Why its program could not take over the one handed last.
    untaken: Option<String>,
    /// Of a source built anew: what the session is once it is shown.
    rebuilt: Option<Box<Rebuilt>>,
    around: Arc<Around>,
    shared: Arc<Shared>,
    driver: Option<JoinHandle<()>>,
    /// Frames taken.
    frames: u64,
    outputs: Arc<Vec<Output>>,
    failure: Option<Failure>,
    building: bool,
    status: Option<Arc<Status>>,
    /// With times measured, what the last frame measured cost.
    cost: Option<Arc<Cost>>,
    /// When each of the last frames was given, and what it took.
    times: VecDeque<(Instant, f64)>,
    told: Told,
}

/// What a program is started to run: the structure it was compiled of, and the same with the
/// chain's nodes, which are named; the program is handed that where it was not compiled of it.
struct Begun {
    of: BuiltStructure,
    chained: BuiltStructure,
    nodes: Vec<String>,
    with_chain: bool,
}

/// What the log was told of a program: of its builds, and of its structure.
#[derive(Default)]
struct Told {
    builds: usize,
    failures: Vec<Invalid>,
    swaps: Vec<SwapCheck>,
    features: Vec<String>,
    apart: Vec<mr_core::identity::Apart>,
}

impl Told {
    /// What was told holds of the program taking its place too: what is said of the structure, not
    /// of its builds, which are that program's own.
    fn passed_on(&self) -> Told {
        Told { features: self.features.clone(), apart: self.apart.clone(), ..Told::default() }
    }
}

impl Run {
    /// `begun` of `lib` running in `renderer`, which sets `knobs` first.
    fn start(begun: Begun, lib: &Library, (renderer, knobs): (Box<dyn Isolated + Send>, Vec<Knob>), around: Arc<Around>, (shown, shared): (&Option<Vec<String>>, &[String]), size: Option<[u32; 2]>, drive: &Drive) -> Run {
        let name = renderer.name().to_string();
        let Begun { of, chained, nodes, with_chain } = begun;
        let handed = if with_chain || chained == of { vec![] } else { vec![(1, chained.clone())] };
        let runs = if with_chain { chained } else { of.clone() };
        let shares = Shares {
            take: handed.last().cloned(),
            taking: None,
            pose: drive.pose.copied(),
            paused: drive.paused,
            held: drive.held,
            size,
            around: around.clone(),
            shown: shown.clone(),
            shared: shared.to_vec(),
            again: false,
            asked: None,
            knobs,
            jumped: false,
            chain: nodes,
            pace: Live::new(&name, size, drive.cap, drive.want).expect("rates accepted before"),
            stop: false,
            asking: true,
            got: Got::default(),
        };
        let shared = Arc::new(Shared { shares: Mutex::new(shares), wake: Condvar::new() });
        let (own, made, fed, lib) = (shared.clone(), runs.clone(), around.clone(), lib.clone());
        let driver = std::thread::Builder::new().name(format!("{name} driven")).spawn(move || self::drive(&own, &*renderer, &made, &lib, &fed));
        let (driver, failure) = match driver {
            Ok(d) => (Some(d), None),
            Err(e) => (None, Some(Failure::new("the renderer's driver", e.to_string()))),
        };
        shared.lock().got.failure = failure;
        Run {
            count: handed.len() as u64,
            of,
            runs,
            handed,
            untaken: None,
            rebuilt: None,
            around,
            shared,
            driver,
            frames: 0,
            outputs: Arc::default(),
            failure: None,
            building: false,
            status: None,
            cost: None,
            times: VecDeque::new(),
            told: Told::default(),
        }
    }

    /// Changes what its driver is told.
    fn tell(&self, change: impl FnOnce(&mut Shares)) {
        change(&mut self.shared.lock());
        self.shared.wake.notify_all();
    }

    /// Runs `chained`, the structure `of` with the chain's `nodes`, from now on: by the knobs that
    /// differ where nothing else does, else handed it.
    fn become_of(&mut self, of: BuiltStructure, (chained, nodes): (BuiltStructure, Vec<String>), lib: &Library) {
        let knobs = knobs_of_both(&self.runs, &chained, lib).unwrap_or_default();
        let same = bare(&self.runs) == bare(&chained);
        let newest = self.handed.last().map(|h| &h.1);
        let hand = newest.map_or(!same, |n| *n != chained);
        for g in std::iter::once(&mut self.runs).chain(self.handed.iter_mut().map(|h| &mut h.1)) {
            set_as(g, &chained);
        }
        if hand {
            self.count += 1;
            self.handed.push((self.count, chained.clone()));
        }
        self.of = of;
        let take = hand.then_some((self.count, chained));
        self.tell(|s| {
            s.knobs.extend(knobs);
            s.chain = nodes;
            s.take = take.or(s.take.take());
        });
    }

    /// Takes over what `took` tells of the structures handed; an output only the one before gave is
    /// given no more.
    fn told_of(&mut self, took: Vec<(u64, Result<(), String>)>) {
        for (n, how) in took {
            let Some(at) = self.handed.iter().position(|h| h.0 == n) else { continue };
            let (_, runs) = self.handed.drain(..=at).next_back().expect("found");
            match how {
                Ok(()) => {
                    let before = std::mem::replace(&mut self.runs, runs);
                    let gone = |o: &Output| before.outputs.iter().any(|b| b.0 == o.name) && !self.runs.outputs.iter().any(|r| r.0 == o.name);
                    if self.outputs.iter().any(gone) {
                        let outputs = self.outputs.iter().filter(|o| !gone(o)).cloned().collect();
                        self.outputs = Arc::new(outputs);
                    }
                }
                // Another handed since may be taken.
                Err(why) if self.handed.is_empty() => self.untaken = Some(why),
                Err(_) => {}
            }
        }
    }

    /// Takes what its driver got (`written`: what was last written); the knobs refused, if a frame
    /// or a failure came.
    fn take(&mut self, written: &mut Vec<(String, String)>, say: &mut Vec<Said>) -> Option<Vec<(String, String)>> {
        let mut s = self.shared.lock();
        let got = &mut s.got;
        say.extend(got.said.drain(..).map(|t| Said::new(Kind::Refused, "", t)));
        let came = got.frames != self.frames || got.failure.is_some() && self.failure.is_none();
        self.frames = got.frames;
        self.failure.clone_from(&got.failure);
        self.building = got.building;
        self.status.clone_from(&got.status);
        if !self.around.options.time_functions {
            got.cost = None;
        }
        self.cost.clone_from(&got.cost);
        self.times.extend(got.times.drain(..));
        let now = Instant::now();
        while self.times.front().is_some_and(|(t, _)| now - *t > SEEN) {
            self.times.pop_front();
        }
        if let Some(outputs) = got.outputs.take() {
            let (outputs, old) = kept(outputs, std::mem::take(&mut self.outputs));
            self.outputs = outputs;
            got.spent.push(old);
        }
        for (output, wrote) in got.written.drain(..) {
            let text = match wrote {
                Ok(w) => w,
                Err(e) => format!("not written: {e}"),
            };
            let was = written.iter().find(|w| w.0 == output).map(|w| w.1.clone());
            if was.as_ref() != Some(&text) {
                say.push(Said::new(Kind::File, output.clone(), format!("output {output}: {text}")));
                written.retain(|w| w.0 != output);
                written.push((output, text));
            }
        }
        let (refused, took) = (came.then(|| std::mem::take(&mut got.refused)), std::mem::take(&mut got.took));
        drop(s);
        self.told_of(took);
        refused
    }

    /// Says what its status tells of builds and swap checks for the first time, `laid` over its
    /// structure.
    fn news(&mut self, laid: &Laid, say: &mut Vec<Said>) {
        let (Some(s), told) = (&self.status, &mut self.told) else { return };
        for b in s.builds.iter().skip(told.builds) {
            say.push(Said::new(Kind::Build, b.function.clone(), format!("built {b}")));
        }
        told.builds = s.builds.len();
        // The value before the chain is the one its program's output gives.
        let own = s.features.iter().filter(|f| self.runs.outputs.iter().all(|o| o.0 != f.output) || self.of.outputs.iter().any(|o| o.0 == f.output));
        let unrequested: Vec<String> = own.filter_map(|f| laid.notice(f)).collect();
        for n in unrequested.iter().filter(|n| !told.features.contains(n)) {
            say.push(Said::new(Kind::Other, "", n.clone()));
        }
        told.features = unrequested;
        for a in s.apart.iter().filter(|a| !told.apart.contains(a)) {
            say.push(Said::new(Kind::Other, a.node.clone(), a.to_string()));
        }
        told.apart.clone_from(&s.apart);
        // One said as a build of its own is not said twice.
        let known = |f: &Invalid| s.builds.iter().any(|b| b.function == f.at && b.how.is_err());
        for f in s.build_failures.iter().filter(|f| !told.failures.contains(f) && !known(f)) {
            say.push(Said::new(Kind::Build, f.at.clone(), format!("not built: {f}")));
        }
        told.failures.clone_from(&s.build_failures);
        // Its frames are counted while it is made.
        if s.building.is_empty() {
            for c in s.swap_checks.iter().filter(|c| !told.swaps.contains(c)) {
                say.push(Said::new(Kind::Swap, c.function.clone(), format!("swap check of {}: {}", c.function, swapped(c))));
            }
            told.swaps.clone_from(&s.swap_checks);
        }
    }

    /// Whether its program was never made.
    fn unmade(&self) -> bool {
        self.failure.is_some() && self.status.as_ref().is_none_or(|s| !s.made)
    }

    /// Whether an output asked for is still to come in a frame, its program not computing it
    /// yet, or a structure handed is not taken over yet. No output while paused: no frame is asked
    /// for, so none brings it.
    fn awaits(&self) -> bool {
        let s = self.shared.lock();
        s.got.failure.is_none() && (s.takes() || !s.got.took.is_empty() || !s.paused && (s.got.awaited || s.got.answered > self.frames || s.asks_more()))
    }

    /// Whether a frame is under way, was given and not taken, or is to come for a knob or with
    /// an output asked for.
    fn busy(&self) -> bool {
        if self.awaits() {
            return true;
        }
        let s = self.shared.lock();
        s.got.failure.is_none() && (s.asking || !s.knobs.is_empty() || s.got.frames != self.frames)
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.tell(|s| s.stop = true);
        if let Some(d) = self.driver.take() {
            let _ = d.join();
        }
    }
}

/// Threads dropping renderers (a renderer waits for its thread, which may be compiling).
#[derive(Clone, Default)]
pub struct Leaving(Arc<Mutex<Vec<JoinHandle<()>>>>);

impl Leaving {
    /// Drops `what` on a thread of its own.
    pub fn leave<T: Send + 'static>(&self, what: T) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|t| !t.is_finished());
        all.push(std::thread::spawn(move || drop(what)));
    }

    /// Does `work` on a thread of its own.
    pub(crate) fn spawn(&self, work: impl FnOnce() + Send + 'static) {
        self.leave(Work(Some(work)));
    }

    /// Waits for every one.
    pub fn wait(&self) {
        let all: Vec<_> = self.0.lock().unwrap_or_else(PoisonError::into_inner).drain(..).collect();
        for t in all {
            let _ = t.join();
        }
    }
}

/// Work done when dropped.
struct Work<F: FnOnce()>(Option<F>);

impl<F: FnOnce()> Drop for Work<F> {
    fn drop(&mut self) {
        if let Some(work) = self.0.take() {
            work();
        }
    }
}

fn failed(f: &Failure) -> Said {
    Said::new(Kind::Failure, f.at.clone(), format!("failed at {}: {}", f.at, f.reason))
}

/// The frames given over a stretch: how many, how many a second, and their times in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speed {
    pub frames: usize,
    pub fps: f64,
    pub mean: f64,
    /// The 99th percentile of the times, and the longest.
    pub p99: f64,
    pub worst: f64,
}

/// Why the chain of a source whose worker cannot be handed a structure is not shown.
const UNHANDED: &str = "the program running is its source's own, which cannot be handed another structure";

/// An open program running.
pub struct Session {
    name: String,
    lib: Library,
    /// The structure followed, as its program and the user say it.
    graph: BuiltStructure,
    /// The structure the newest program is made of ([`Session::run_as`]), the knobs set since among
    /// it.
    runs: BuiltStructure,
    /// What is laid over the structure in what runs.
    laid: Laid,
    /// The program shown.
    current: Option<Run>,
    /// The program replacing it once it gave its first frame.
    next: Option<Run>,
    /// Why `graph` does not compile.
    reasons: Vec<Invalid>,
    /// The frame's size applied, and one asked for since when.
    size: Option<[u32; 2]>,
    resting: Option<([u32; 2], Instant)>,
    /// Programs started, frames given, all told.
    started: u64,
    frames: u64,
    rates: (Option<f64>, Option<f64>),
    around: Arc<Around>,
    /// The outputs shown or used ([`Session::show`]).
    shown: Option<Vec<String>>,
    /// Those taken in shared memory ([`Session::share`]).
    shared: Vec<String>,
    /// The chain of post effects run behind its programs' structures, and why it is not shown.
    chain: crate::chain::Setting,
    unchained: Option<String>,
    /// The structures last looked at with the chain's nodes, or with its closing step alone, each
    /// without the knobs of its nodes, the options, and why it is refused.
    looked: Vec<(BuiltStructure, Options, Option<String>)>,
    /// What there is to say at the next look.
    unsaid: Vec<Said>,
    /// What was written last, per output.
    written: Vec<(String, String)>,
    leaving: Leaving,
    /// Of a program built from its source by a host: the host, and the watch on its files.
    hosted: Option<Hosted>,
    /// Of a source, whether the program compiled last was not handed the structure shown (it could
    /// not be: [`Worker::start_built`]), its knobs set on its own structure.
    unhanded: bool,
    /// Of a shipped program: its name, handed a worker process started by [`Launch`] with the
    /// structure shown.
    shipped: Option<String>,
    /// The structure a source built anew gave, once its program is shown ([`Session::rebuilt`]).
    rebuilt: Option<Rebuilt>,
}

/// A program built from its Rust source by its host ([`mr_parts::host`]): the source's file,
/// the host, the structure its worker reported, and that worker, started with the default
/// options and the settings it was opened with (each worker started for it later is given them
/// too); the source's text it was built from. A source that did not build has no host, the
/// structure it reported is empty and nothing runs: its reasons are why.
pub struct Source {
    pub file: PathBuf,
    pub host: Option<Host>,
    pub reported: Reported,
    pub started: Option<Worker>,
    pub settings: Settings,
    pub text: String,
    pub reasons: Vec<Invalid>,
}

/// What a source built anew is once its program is shown.
#[derive(Clone)]
pub struct Rebuilt {
    /// Its structure, the knobs set live set on it again.
    pub graph: BuiltStructure,
    /// The structure as its worker reported it, the components it defines among it.
    pub reported: Reported,
    /// The library it is shown and fed by ([`host::library`]).
    pub lib: Library,
    host: Host,
    /// The source's text it was built from.
    pub text: String,
    /// The structure its program is made of.
    runs: BuiltStructure,
}

/// How often a source's files are looked at.
const WATCHED: Duration = Duration::from_millis(200);

/// The host of a session's source, and its files watched.
struct Hosted {
    /// The source's file, and its host as built last; `None`: it never built, nothing runs.
    file: PathBuf,
    host: Option<Host>,
    /// The settings it was opened with, given every worker started for it.
    settings: Settings,
    /// The structure as its worker last reported it (the knobs set since: [`Session::graph`]'s).
    base: BuiltStructure,
    watch: Watch,
    /// The worker of a host built anew, until it reports its structure, and the source's text
    /// it was built from.
    pending: Option<(Pending, String)>,
    /// The source's text the program shown was built from; `None`: none runs.
    runs: Option<String>,
}

/// A host built anew, its worker, and the structure that worker is to report.
type Pending = (Host, Worker, mr_core::Reply<Result<Reported, String>>);

/// A thread building a host anew whenever one of the files it was built from changes.
struct Watch {
    stop: Arc<AtomicBool>,
    /// Building now.
    building: Arc<AtomicBool>,
    /// Each build, with the source's text it read.
    built: Receiver<(Result<Host, Vec<Diagnostic>>, String)>,
    thread: Option<JoinHandle<()>>,
}

impl Watch {
    /// Of the source `source`, its host built from the files `files` (none where it never
    /// built) and its text `text`: the files' times are taken here, so a change from now on is
    /// seen however late the thread starts; the source no longer `text` already is built at
    /// the first look.
    fn of(source: &Path, files: &[PathBuf], text: &str) -> Watch {
        let (stop, building) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (tell, built) = channel();
        let (source, mut files) = (source.to_path_buf(), files.to_vec());
        if !files.contains(&source) {
            files.push(source.clone());
        }
        let (stopped, busy) = (stop.clone(), building.clone());
        let stamps = |files: &[PathBuf]| files.iter().map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok()).collect::<Vec<_>>();
        let mut seen = stamps(&files);
        if std::fs::read_to_string(&source).is_ok_and(|t| t != text) {
            let at = files.iter().position(|f| *f == source).expect("pushed");
            seen[at] = None;
        }
        let thread = std::thread::Builder::new().name(format!("{} watched", source.display())).spawn(move || {
            while !stopped.load(Ordering::Relaxed) {
                std::thread::sleep(WATCHED);
                if stamps(&files) == seen {
                    continue;
                }
                // A file being written is read once it rested; one written while it is built is
                // seen at the next look (the times are taken before the build).
                std::thread::sleep(WATCHED);
                busy.store(true, Ordering::Relaxed);
                seen = stamps(&files);
                let text = std::fs::read_to_string(&source).unwrap_or_default();
                let built = host::build(&source);
                if let Ok(h) = &built {
                    let mut now = h.sources.clone();
                    if !now.contains(&source) {
                        now.push(source.clone());
                    }
                    // A file watched before keeps the time it had before the build.
                    let had = |f: &PathBuf| files.iter().position(|g| g == f).map(|i| seen[i]);
                    seen = now.iter().map(|f| had(f).unwrap_or_else(|| stamps(std::slice::from_ref(f))[0])).collect();
                    files = now;
                }
                let gone = tell.send((built, text)).is_err();
                busy.store(false, Ordering::Relaxed);
                if gone {
                    return;
                }
            }
        });
        Watch { stop, building, built, thread: thread.ok() }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Each diagnostic of a build as a reason, at its place.
pub(crate) fn diagnosed(all: &[Diagnostic]) -> Vec<Invalid> {
    let at = |d: &Diagnostic| d.file.as_ref().map_or("cargo".into(), |f| format!("{}:{}:{}", f.display(), d.line, d.column));
    all.iter().filter(|d| d.error).map(|d| Invalid::new(at(d), &d.message)).collect()
}

/// `g` without what is set as it runs: the knobs of its nodes, its input nodes' fields, and which
/// edges are observed.
fn bare(g: &BuiltStructure) -> BuiltStructure {
    let mut g = g.clone();
    g.nodes.iter_mut().for_each(|n| n.knobs.clear());
    g.inputs.iter_mut().for_each(|i| i.fields.clear());
    g.edges.iter_mut().for_each(|e| e.observe = None);
    g
}

/// The knobs to set to go from `a` to `b` (of nodes, and of input nodes: their fields), when
/// nothing else differs but which edges are observed.
fn knobs_between(a: &BuiltStructure, b: &BuiltStructure, lib: &Library) -> Option<Vec<Knob>> {
    if bare(a) == bare(b) { knobs_of_both(a, b, lib) } else { None }
}

/// The input nodes `a` and `b` both have, each of both.
fn both_inputs<'a>(a: &'a BuiltStructure, b: &'a BuiltStructure) -> impl Iterator<Item = (&'a InputSpec, &'a InputSpec)> {
    b.inputs.iter().filter_map(|j| Some((a.inputs.iter().find(|i| i.name == j.name && i.ty == j.ty)?, j)))
}

/// The nodes `a` and `b` both have, of one component, each of both.
fn both_nodes<'a>(a: &'a BuiltStructure, b: &'a BuiltStructure) -> impl Iterator<Item = (&'a NodeSpec, &'a NodeSpec)> {
    b.nodes.iter().filter_map(|n| Some((a.nodes.iter().find(|m| m.id == n.id && m.component == n.component)?, n)))
}

/// The knobs to set for the nodes and input nodes `a` and `b` both have to be as in `b`; none where
/// a knob set in `a` alone has no default known.
fn knobs_of_both(a: &BuiltStructure, b: &BuiltStructure, lib: &Library) -> Option<Vec<Knob>> {
    let mut out = vec![];
    for (i, j) in both_inputs(a, b) {
        for (field, v) in j.fields.iter().filter(|f| !i.fields.contains(f)) {
            out.push((j.name.clone(), field.clone(), *v));
        }
        // A feature of the system said no longer is as where unsaid.
        for f in OF_SYSTEM {
            let said = |i: &InputSpec| i.fields.iter().any(|(n, _)| n == f.name);
            if said(i) && !said(j) {
                out.push((j.name.clone(), f.name.into(), f64::from(u8::from(f.default))));
            }
        }
    }
    for (m, n) in both_nodes(a, b) {
        for (knob, v) in n.knobs.iter().filter(|k| !m.knobs.contains(k)) {
            out.push((n.id.clone(), knob.clone(), *v));
        }
        for (knob, _) in m.knobs.iter().filter(|(k, _)| !n.knobs.iter().any(|(l, _)| l == k)) {
            out.push((n.id.clone(), knob.clone(), describe::knob_default(lib, &n.component, knob)?));
        }
    }
    Some(out)
}

/// What the views of `g`, of `lib`, say of features: input node, feature, value.
fn features_of(g: &BuiltStructure, lib: &Library) -> Vec<(String, &'static str, f64)> {
    let of = |i: &mr_core::structure::InputSpec| {
        let parts = mr_core::input::stored_type(lib, &i.ty).ok().and_then(|p| p.parts);
        let said = |f: &str| i.fields.iter().rev().find(|g| g.0 == f).map_or(0.0, |g| g.1);
        parts.map_or(&[][..], |p| p.stated).iter().map(|f| (i.name.clone(), *f, said(f))).collect::<Vec<_>>()
    };
    g.inputs.iter().flat_map(of).collect()
}

/// The nodes and input nodes `g` and `as_in` both have are set in `g` as in `as_in`.
fn set_as(g: &mut BuiltStructure, as_in: &BuiltStructure) {
    let fields: Vec<_> = both_inputs(g, as_in).map(|(_, j)| (j.name.clone(), j.fields.clone())).collect();
    let knobs: Vec<_> = both_nodes(g, as_in).map(|(_, n)| (n.id.clone(), n.knobs.clone())).collect();
    for (name, fields) in fields {
        g.inputs.iter_mut().filter(|i| i.name == name).for_each(|i| i.fields.clone_from(&fields));
    }
    for (id, knobs) in knobs {
        g.nodes.iter_mut().filter(|n| n.id == id).for_each(|n| n.knobs.clone_from(&knobs));
    }
}

impl Session {
    /// Starts `graph` running.
    pub fn start(name: &str, graph: &BuiltStructure, around: &Around, drive: &Drive, leaving: Leaving) -> Session {
        Session::with_library(name, graph, mr_parts::library(), around, drive, leaving)
    }

    /// Starts `graph` of `lib` running (compiled with it where it runs on a thread).
    pub fn with_library(name: &str, graph: &BuiltStructure, lib: Library, around: &Around, drive: &Drive, leaving: Leaving) -> Session {
        let mut s = Session::new(name, graph, lib, around, drive, leaving);
        s.compile(drive);
        s
    }

    /// Starts `graph` running, `laid` over it; the structure of the shipped program `program`, where
    /// it is one's, in a worker process ([`Launch::Process`]) handed its name and that structure.
    pub(crate) fn laid_over(name: &str, program: Option<&str>, graph: &BuiltStructure, laid: &Laid, around: &Around, drive: &Drive, leaving: Leaving) -> Session {
        let mut s = Session::new(name, graph, mr_parts::library(), around, drive, leaving);
        s.lay(laid);
        s.runs = s.run_as(graph);
        s.shipped = program.map(str::to_string);
        s.compile(drive);
        s
    }

    /// `graph` as it is run: its views asking for what the worlds fed use where they say nothing,
    /// what is laid over it over that.
    fn run_as(&self, graph: &BuiltStructure) -> BuiltStructure {
        self.laid.over(&boundary::asked(graph, &self.lib, &self.around).structure)
    }

    /// Starts the program `source` builds running in its host's worker (the one it was opened
    /// with, where it compiles with the options `around` gives and its views ask for nothing more
    /// than the source says), its files watched. Of a source
    /// that did not build nothing runs, its reasons are the session's, as after a build that
    /// failed: its program runs once its files changed and it built.
    pub fn hosted(name: &str, mut source: Source, around: &Around, drive: &Drive, leaving: Leaving) -> Session {
        let (graph, lib) = (source.reported.structure.clone(), host::library(&source.reported));
        let mut s = Session::new(name, &graph, lib, around, drive, leaving);
        let files = source.host.as_ref().map_or(vec![], |h| h.sources.clone());
        let watch = Watch::of(&source.file, &files, &source.text);
        let runs = source.host.is_some().then(|| source.text.clone());
        s.reasons = std::mem::take(&mut source.reasons);
        s.hosted = Some(Hosted { file: source.file, host: source.host, settings: source.settings, base: graph, watch, pending: None, runs });
        match source.started.take().filter(|_| around.options == Options::default() && features_of(&s.runs, &s.lib) == features_of(&s.graph, &s.lib)) {
            Some(worker) => {
                let begun = s.begun(&s.runs.clone(), false);
                s.run(Box::new(worker), vec![], begun, drive);
            }
            None => s.compile(drive),
        }
        s
    }

    fn new(name: &str, graph: &BuiltStructure, lib: Library, around: &Around, drive: &Drive, leaving: Leaving) -> Session {
        Session {
            name: name.into(),
            runs: boundary::asked(graph, &lib, around).structure,
            lib,
            graph: graph.clone(),
            laid: Laid::default(),
            current: None,
            next: None,
            reasons: vec![],
            size: None,
            resting: None,
            started: 0,
            frames: 0,
            rates: (drive.cap, drive.want),
            around: Arc::new(around.clone()),
            shown: None,
            shared: vec![],
            chain: drive.chain.clone(),
            unchained: None,
            looked: vec![],
            unsaid: vec![],
            written: vec![],
            leaving,
            hosted: None,
            unhanded: false,
            shipped: None,
            rebuilt: None,
        }
    }

    /// `graph` with the chain's nodes behind it and those nodes; where the chain is refused, with
    /// the step closing it alone, the reason said once; `graph` where that is refused too. One whose
    /// program would be refused is refused here, so a chain never keeps a program from running.
    fn chained(&mut self, graph: &BuiltStructure, lib: &Library) -> (BuiltStructure, Vec<String>) {
        let effects = self.chain.effects.clone();
        let mut made = self.behind(graph, lib, &effects);
        self.unshown(made.as_ref().err().cloned());
        if made.is_err() && !effects.is_empty() {
            made = self.behind(graph, lib, &[]);
        }
        let made = made.unwrap_or_else(|_| graph.clone());
        let nodes = made.nodes[graph.nodes.len()..].iter().map(|n| n.id.clone()).collect();
        (made, nodes)
    }

    /// `graph` with `effects` and the step closing the chain behind it, or why it is refused.
    fn behind(&mut self, graph: &BuiltStructure, lib: &Library, effects: &[Effect]) -> Result<BuiltStructure, String> {
        let g = appended(graph, lib, effects, self.chain.closing.as_ref(), self.chain.refines.as_deref())?;
        if g == *graph {
            return Ok(g);
        }
        let options = self.around.options;
        let mut form = g.clone();
        form.nodes.iter_mut().for_each(|n| n.knobs.clear());
        if !self.looked.iter().any(|l| (&l.0, l.1) == (&form, options)) {
            let mut refused = Program::refused(&g, lib, options);
            // Not for the chain: what the structure alone is refused for (it is the
            // program's to say), as a source's own components, which run in its worker.
            if !refused.is_empty() {
                let own = Program::refused(graph, lib, options);
                refused.retain(|r| !own.contains(r));
            }
            self.looked.truncate(1);
            self.looked.insert(0, (form.clone(), options, (!refused.is_empty()).then(|| said(&refused))));
        }
        match self.looked.iter().find(|l| (&l.0, l.1) == (&form, options)).and_then(|l| l.2.clone()) {
            Some(why) => Err(why),
            None => Ok(g),
        }
    }

    /// Why a program of `of` that can be handed no structure is not all the user asked for, if so: the
    /// chain holds effects, or its closing step is needed.
    fn unhanded_chain(&self, of: &BuiltStructure, lib: &Library) -> Option<String> {
        let closed = || appended(of, lib, &[], self.chain.closing.as_ref(), self.chain.refines.as_deref()).map_or(true, |g| g != *of);
        (!self.chain.effects.is_empty() || closed()).then(|| UNHANDED.into())
    }

    /// Why the chain is not shown, said where it was not already.
    fn unshown(&mut self, why: Option<String>) {
        if self.unchained != why {
            self.unsaid.extend(why.iter().map(|w| Said::new(Kind::Refused, "", format!("the chain of post effects is not shown: {w}"))));
            self.unchained = why;
        }
    }

    /// What a program compiled of `of` is started to run, or, where `with_chain`, of it with the
    /// chain's nodes.
    fn begun(&mut self, of: &BuiltStructure, with_chain: bool) -> Begun {
        let (chained, nodes) = self.chained(of, &self.lib.clone());
        Begun { of: of.clone(), chained, nodes, with_chain }
    }

    /// Every program runs the chain as it is now.
    fn rechain(&mut self) {
        if self.unhanded {
            let of = self.next.as_ref().or(self.current.as_ref()).map(|r| r.of.clone());
            let why = of.and_then(|of| self.unhanded_chain(&of, &self.lib));
            return self.unshown(why);
        }
        let (mut current, mut next) = (self.current.take(), self.next.take());
        for run in current.iter_mut().chain(&mut next) {
            let lib = run.rebuilt.as_ref().map_or(&self.lib, |r| &r.lib).clone();
            let of = run.of.clone();
            let chained = self.chained(&of, &lib);
            run.become_of(of, chained, &lib);
        }
        (self.current, self.next) = (current, next);
    }

    /// The outputs the chain gives beside its program's: the bare value of the one it refines.
    pub fn beside(&self) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for run in self.current.iter().chain(&self.next) {
            let given = &run.handed.last().map_or(&run.runs, |h| &h.1).outputs;
            let more = given.iter().filter(|o| run.of.outputs.iter().all(|p| p.0 != o.0)).map(|o| o.0.clone());
            for name in more {
                if !out.contains(&name) {
                    out.push(name);
                }
            }
        }
        out
    }

    /// Makes a program of the structure anew, beside the one running: in its host's worker, the
    /// knobs set live set first, or as `drive` launches one; of a source that never built,
    /// none.
    fn compile(&mut self, drive: &Drive) {
        if self.hosted.as_ref().is_some_and(|h| h.host.is_none()) {
            return;
        }
        let mut begun = self.begun(&self.runs.clone(), true);
        let graph = &begun.chained;
        let (name, options) = (&self.name, self.around.options);
        let (renderer, knobs): (Box<dyn Isolated + Send>, _) = match (&self.hosted, drive.launch) {
            (Some(Hosted { host: None, .. }), _) => return,
            (Some(Hosted { host: Some(host), base, settings, .. }), _) => {
                // Its structure with what the editor sets over it (the edges observed, the
                // fields of its inputs, the knobs set live) is handed to its worker, compiled in
                // place of the one built: no build. One it cannot be handed (what only the
                // system sets), its own, the knobs of its nodes set on it.
                let command = || {
                    let mut command = host::command(host, &options);
                    command.args(settings.words());
                    command
                };
                let handed = Worker::start_built(name, command(), "", graph);
                self.unhanded = handed.is_err();
                match handed {
                    Ok(worker) => (Box::new(worker), vec![]),
                    Err(_) => {
                        let mut knobs = knobs_between(base, &self.graph, &self.lib).unwrap_or_default();
                        knobs.retain(|k| !self.graph.inputs.iter().any(|i| i.name == k.0));
                        (Box::new(Worker::start(name, command(), "")), knobs)
                    }
                }
            }
            (None, Launch::TestThread) => {
                let (graph, lib) = (graph.clone(), self.lib.clone());
                (Box::new(Renderer::start(name, move || Program::compile_with(&graph, &lib, options))), vec![])
            }
            (None, Launch::Process(command)) => match (command(&options), &self.shipped) {
                // The structure shown, as opened with its settings and set live since, compiled
                // with the library the program of that name assembles. A shipped program's
                // structure holds nothing only the system sets.
                (Ok(command), Some(program)) => match Worker::start_built(name, command, program, graph) {
                    Ok(worker) => (Box::new(worker), vec![]),
                    Err(e) => (Box::new(Renderer::start(name, move || Err(e.clone()))), vec![]),
                },
                // No worker started: the renderer's failure, said as any other is.
                (Err(e), _) => (Box::new(Renderer::start(name, move || Err(e.clone()))), vec![]),
                (_, None) => {
                    let e = format!("{name}: neither a shipped program nor a source built by its host, so no worker process runs it");
                    (Box::new(Renderer::start(name, move || Err(e.clone()))), vec![])
                }
            },
        };
        if self.unhanded {
            (begun.chained, begun.nodes) = (begun.of.clone(), vec![]);
            let why = self.unhanded_chain(&begun.of, &self.lib);
            self.unshown(why);
        }
        self.run(renderer, knobs, begun, drive);
    }

    /// Runs `begun` in `renderer` (setting `knobs` first) beside the one running.
    fn run(&mut self, renderer: Box<dyn Isolated + Send>, knobs: Vec<Knob>, begun: Begun, drive: &Drive) {
        self.started += 1;
        let run = Run::start(begun, &self.lib, (renderer, knobs), self.around.clone(), (&self.shown, &self.shared), self.size, drive);
        if let Some(old) = self.next.replace(run) {
            self.leaving.leave(old);
        }
    }

    /// Takes what the watch on its source's files built: a host built anew is started; its
    /// worker, once it reported its structure, runs that structure beside the program running (one
    /// started for it, where its views ask for more than the source says), the knobs set live set on
    /// it again where its nodes take them, said where they do not. A
    /// build that fails is said, its diagnostics the reasons, the program running kept.
    fn rebuild(&mut self, drive: &Drive, say: &mut Vec<Said>) {
        let Some(h) = &mut self.hosted else { return };
        match h.watch.built.try_recv() {
            Ok((Ok(host), text)) => {
                let worker = host::start_with(&host, &self.around.options, &h.settings);
                let reply = worker.structure();
                if let Some(((_, old, _), _)) = h.pending.replace(((host, worker, reply), text)) {
                    self.leaving.leave(old);
                }
            }
            Ok((Err(diagnostics), _)) => {
                self.reasons = diagnosed(&diagnostics);
                if self.reasons.is_empty() {
                    self.reasons = vec![Invalid::new(h.file.display().to_string(), "its build failed")];
                }
                say.extend(self.reasons.iter().map(|r| Said::new(Kind::Reason, r.at.clone(), format!("does not build: {r}"))));
            }
            Err(_) => {}
        }
        let Some(answer) = h.pending.as_ref().and_then(|p| p.0.2.ready()) else { return };
        let ((host, worker, _), text) = h.pending.take().expect("just looked at");
        let reported = match answer {
            Ok(Ok(reported)) => reported,
            Ok(Err(why)) | Err(Failure { reason: why, .. }) => {
                self.reasons = vec![Invalid::new(host.source.display().to_string(), &why)];
                say.push(Said::new(Kind::Reason, "", format!("does not build: {}", self.reasons[0])));
                self.leaving.leave(worker);
                return;
            }
        };
        let lib = host::library(&reported);
        let mut graph = reported.structure.clone();
        // The same with the fields the editor sets.
        let mut set = graph.clone();
        let mut knobs = vec![];
        for (node, knob, value) in knobs_between(&h.base, &self.graph, &self.lib).unwrap_or_default() {
            // An input node's field is the editor's: shown over the structure, set on it again.
            if let Some(i) = set.inputs.iter_mut().find(|i| i.name == node) {
                i.fields.retain(|f| f.0 != knob);
                i.fields.push((knob.clone(), value));
                knobs.push((node, knob, value));
                continue;
            }
            let took = graph.nodes.iter_mut().find(|n| n.id == node).filter(|n| describe::knob_default(&lib, &n.component, &knob).is_some());
            match took {
                Some(n) => {
                    n.knobs.retain(|k| k.0 != knob);
                    n.knobs.push((knob.clone(), value));
                    knobs.push((node, knob, value));
                }
                None => say.push(Said::new(Kind::Refused, node.clone(), format!("knob {knob} of node {node}, set live, not set again: the source builds no node {node} taking it"))),
            }
        }
        set.nodes.clone_from(&graph.nodes);
        // Its own structure is what its worker compiles: asked for other features, another is handed
        // the whole.
        let asked = boundary::asked(&set, &lib, &self.around).structure;
        let handed = (features_of(&asked, &lib) != features_of(&reported.structure, &lib)).then(|| {
            let mut command = host::command(&host, &self.around.options);
            command.args(h.settings.words());
            Worker::start_built(&self.name, command, "", &asked)
        });
        let (worker, knobs) = match handed {
            Some(Ok(handed)) => {
                self.leaving.leave(worker);
                (handed, vec![])
            }
            _ => (worker, knobs),
        };
        let rebuilt = Rebuilt { graph, reported, lib: lib.clone(), host, text, runs: asked.clone() };
        let (old_runs, old_lib) = (std::mem::replace(&mut self.runs, asked), std::mem::replace(&mut self.lib, lib));
        let begun = self.begun(&self.runs.clone(), false);
        self.unhanded = false;
        self.run(Box::new(worker), knobs, begun, drive);
        (self.runs, self.lib) = (old_runs, old_lib);
        if let Some(run) = &mut self.next {
            run.rebuilt = Some(Box::new(rebuilt));
        }
    }

    /// The structure of a source built anew whose program is shown now, once: the document's
    /// from now on.
    pub fn rebuilt(&mut self) -> Option<Rebuilt> {
        self.rebuilt.take()
    }

    /// Of a program built from its source, the source's text the program shown was built from.
    pub fn runs(&self) -> Option<&str> {
        self.hosted.as_ref().and_then(|h| h.runs.as_deref())
    }

    /// The library its structure is shown and fed by.
    pub fn library(&self) -> &Library {
        &self.lib
    }

    /// Runs `graph` from now on: what changed goes to the running program (node knobs) or is
    /// compiled. Of a source, its structure is what it builds: a structure shown that differs
    /// waits for the build of the text, the knobs of nodes that run set live.
    pub fn follow(&mut self, graph: &BuiltStructure, drive: &Drive) {
        let runs = self.run_as(graph);
        self.graph = graph.clone();
        if runs == self.runs {
            return;
        }
        let mut knobs = knobs_between(&self.runs, &runs, &self.lib);
        // Observing another edge takes a program compiled anew (by its worker, of its own
        // structure: no build), as another feature stated switchable does.
        let observed = |g: &BuiltStructure| g.edges.iter().map(|e| (EdgeId::of(e), e.observe.clone())).collect::<Vec<_>>();
        let more = |now: &[(&str, &str)]| switched::stated(&runs).iter().any(|f| !now.contains(f));
        // So does a feature asked for, or no longer, that is not stated switchable: a program may be
        // being refused for the one there is, and would never be told.
        let kept = |g: &BuiltStructure| features_of(g, &self.lib).into_iter().filter(|(i, f, _)| !switched::states(&runs, i, f)).collect::<Vec<_>>();
        if observed(&self.runs) != observed(&runs) || more(&switched::stated(&self.runs)) || kept(&self.runs) != kept(&runs) {
            knobs = None;
        }
        self.runs = runs;
        if let Some(h) = &self.hosted {
            // Another structure than the one built waits for its build.
            if knobs_between(&h.base, graph, &self.lib).is_none() {
                return;
            }
            if let Some(knobs) = knobs.as_mut() {
                knobs.retain(|k| h.base.nodes.iter().any(|n| n.id == k.0) || h.base.inputs.iter().any(|i| i.name == k.0));
            }
        }
        match (knobs, self.next.as_mut().or(self.current.as_mut())) {
            // Set on a failed program, a knob would be refused: it is in the structure, for the
            // restart.
            // A source's reasons are its build's: its program runs.
            (Some(knobs), Some(run)) if self.reasons.is_empty() || self.hosted.is_some() => match self.unhanded {
                true => {
                    run.of = self.runs.clone();
                    run.tell(|s| s.knobs.extend(knobs));
                }
                false => {
                    let lib = run.rebuilt.as_ref().map_or(&self.lib, |r| &r.lib).clone();
                    let chained = self.chained(&self.runs.clone(), &lib);
                    let run = self.next.as_mut().or(self.current.as_mut()).expect("just looked at");
                    run.become_of(self.runs.clone(), chained, &lib);
                }
            },
            _ => self.compile(drive),
        }
    }

    /// Says what is laid over the document's structure in the one run ([`Session::follow`]).
    pub(crate) fn lay(&mut self, laid: &Laid) {
        self.laid.clone_from(laid);
    }

    /// What is laid over the document's structure in the one run.
    pub fn laid(&self) -> &Laid {
        &self.laid
    }

    /// Feeds and runs its structure as `around` says from now on: by the newest program, or by one
    /// made anew where it takes one.
    pub(crate) fn surround(&mut self, around: &Around, drive: &Drive) {
        if *self.around == *around {
            return;
        }
        let anew = self.around.anew(around);
        self.around = Arc::new(around.clone());
        if anew {
            self.runs = self.run_as(&self.graph);
        }
        match self.next.as_mut().or(self.current.as_mut()) {
            Some(run) if !anew => run.tell(|s| {
                s.around = self.around.clone();
                s.jumped = true;
            }),
            _ => self.compile(drive),
        }
    }

    /// Says the next frame does not continue the last (the view was set, not moved on): the
    /// chain of post effects starts every history over with it.
    pub fn jump(&mut self) {
        for run in self.current.iter_mut().chain(&mut self.next) {
            run.tell(|s| s.jumped = true);
        }
    }

    /// Writes `output` of the frame shown to the files it goes to; what is said of it.
    pub(crate) fn write_one(&self, around: &Around, output: &str, window: Option<Arc<Window>>) -> Result<WriteOne, String> {
        let to = around.files(output);
        if to.is_empty() {
            return Err(format!("output `{output}` goes to no file"));
        }
        let given = self.given();
        let at = given.iter().position(|o| o.name == output).ok_or(format!("no frame gave output `{output}` yet"))?;
        Ok(WriteOne { given, at, to, size: self.size, window })
    }

    /// Says that `output` was written once ([`WriteOne::write`] said how).
    pub(crate) fn wrote_one(&mut self, output: &str, said: String) -> Said {
        self.written.retain(|w| w.0 != output);
        self.written.push((output.into(), said.clone()));
        Said::new(Kind::File, output, format!("output {output}: {said}"))
    }

    /// Makes a program of the structure anew, as asked.
    pub fn restart(&mut self, drive: &Drive) {
        self.compile(drive);
    }

    /// Names the outputs shown or used (`None`: all, as it starts): its frames give those and
    /// the ones written every frame; [`Session::outputs`] keeps the last value of the others.
    pub fn show(&mut self, outputs: Option<Vec<String>>) {
        if self.shown == outputs {
            return;
        }
        self.shown = outputs;
        for run in self.current.iter_mut().chain(&mut self.next) {
            run.tell(|s| s.shown.clone_from(&self.shown));
        }
    }

    /// Names the outputs whose reader takes them in shared memory, without words (none, as it
    /// starts): they come so from the next frame on, but for those written every frame, or as
    /// words with the reason ([`Output::instead`]).
    pub fn share(&mut self, outputs: Vec<String>) {
        if self.shared == outputs {
            return;
        }
        self.shared = outputs;
        for run in self.current.iter_mut().chain(&mut self.next) {
            run.tell(|s| s.shared.clone_from(&self.shared));
        }
    }

    /// Asks for a frame though paused, the worlds held: the last gave something its reader could
    /// not open.
    pub fn again(&mut self) {
        self.current.iter().for_each(|run| run.tell(|s| s.again = true));
    }

    /// The size of the tile its frames are shown in, in pixels.
    pub fn shown_at(&mut self, size: [u32; 2]) {
        if size.contains(&0) || self.size == Some(size) {
            self.resting = None;
        } else if self.size.is_none() {
            self.resize(size);
        } else if self.resting.is_none_or(|(s, _)| s != size) {
            self.resting = Some((size, Instant::now()));
        }
    }

    fn resize(&mut self, size: [u32; 2]) {
        self.size = Some(size);
        self.resting = None;
        for run in self.current.iter_mut().chain(&mut self.next) {
            run.tell(|s| {
                s.size = size.into();
                s.pace.resized(s.size);
            });
        }
    }

    /// Takes what its renderers gave and asks them for more; `say`: what happened.
    pub fn tick(&mut self, drive: &Drive, say: &mut Vec<Said>) {
        if let Some((size, since)) = self.resting
            && since.elapsed() >= REST
        {
            self.resize(size);
        }
        if self.chain != *drive.chain {
            self.chain = drive.chain.clone();
            self.rechain();
        }
        say.append(&mut self.unsaid);
        let rates = (self.rates != (drive.cap, drive.want)).then_some((drive.cap, drive.want));
        self.rates = (drive.cap, drive.want);
        for run in self.current.iter_mut().chain(&mut self.next) {
            run.tell(|s| {
                (s.pose, s.paused, s.held) = (drive.pose.copied(), drive.paused, drive.held);
                if let Some((cap, want)) = rates {
                    s.pace.set(cap, want);
                }
            });
        }
        self.rebuild(drive, say);
        if let Some(refused) = self.next.as_mut().and_then(|next| next.take(&mut self.written, say)) {
            let mut run = self.next.take().expect("just taken from");
            match &run.failure {
                // Not compiled (or crashed while compiling): the old program stays.
                Some(f) if run.unmade() => {
                    let invalid = run.status.as_ref().map_or(vec![], |s| s.invalid.clone());
                    self.reasons = if invalid.is_empty() { vec![Invalid::new(&f.at, &f.reason)] } else { invalid };
                    say.extend(self.reasons.iter().map(|r| Said::new(Kind::Reason, r.at.clone(), format!("does not compile: {r}"))));
                    self.leaving.leave(run);
                    if let Some(run) = &self.current {
                        run.tell(|s| s.around = self.around.clone());
                    }
                }
                failure => {
                    self.reasons.clear();
                    if let Some(rebuilt) = run.rebuilt.clone() {
                        let (h, r) = (self.hosted.as_mut().expect("rebuilt from its source"), *rebuilt);
                        (h.host, h.base, h.runs) = (Some(r.host.clone()), r.reported.structure.clone(), Some(r.text.clone()));
                        (self.graph, self.runs, self.lib) = (r.graph.clone(), r.runs.clone(), r.lib.clone());
                        self.rebuilt = Some(r);
                    }
                    match failure {
                        Some(f) => say.push(failed(f)),
                        None => say.push(Said::new(Kind::Compiled, "", "compiled")),
                    }
                    self.frames += run.frames;
                    if let Some(old) = &self.current {
                        run.told = old.told.passed_on();
                    }
                    if let Some(old) = self.current.replace(run) {
                        self.leaving.leave(old);
                    }
                    self.refused(refused, drive, say);
                }
            }
        }
        if let Some(run) = &mut self.current {
            let before = run.frames;
            if let Some(refused) = run.take(&mut self.written, say) {
                self.frames += run.frames - before;
                if let Some(f) = &run.failure {
                    say.push(failed(f));
                }
                self.refused(refused, drive, say);
            }
            if let Some(run) = &mut self.current {
                run.news(&self.laid, say);
            }
            if let Some(why) = self.current.as_mut().and_then(|r| r.untaken.take())
                && self.next.is_none()
            {
                say.push(Said::new(Kind::Other, "", format!("the chain of post effects is compiled into a new program: {why}")));
                self.compile(drive);
            }
        }
    }

    /// Knobs the current program refused: the structure is compiled anew with them, unless that is
    /// under way. Of a source whose worker could not be handed the structure shown, one compiled
    /// anew would be set them and refuse them again: they are the reasons the program does not
    /// run as shown, on their nodes.
    fn refused(&mut self, refused: Vec<(String, String)>, drive: &Drive, say: &mut Vec<Said>) {
        let again = self.hosted.is_some() && self.unhanded;
        if !refused.is_empty() {
            if again {
                for (node, why) in &refused {
                    self.reasons.retain(|r| (&r.at, &r.reason) != (node, why));
                    self.reasons.push(Invalid::new(node.clone(), why));
                }
            }
            say.extend(refused.into_iter().map(|(node, why)| Said::new(Kind::Refused, node, why)));
            if self.next.is_none() && !again {
                self.compile(drive);
            }
        }
    }

    /// The state of its structure now.
    pub fn state(&self) -> State {
        let runs = self.current.as_ref().is_some_and(|r| r.failure.is_none());
        match &self.current {
            _ if self.next.is_some() || self.hosted.as_ref().is_some_and(|h| h.pending.is_some() || h.watch.building.load(Ordering::Relaxed)) => State::Compiling { runs },
            _ if !self.reasons.is_empty() && runs => State::NotAsShown(self.reasons.len()),
            _ if !self.reasons.is_empty() => State::NothingRuns(self.reasons.len()),
            Some(Run { failure: Some(f), .. }) => State::Failed(f.clone()),
            Some(r) if r.awaits() => State::Compiling { runs },
            Some(r) if r.building => State::Building,
            Some(r) => {
                let own = |f: &&Supported| r.of.outputs.iter().any(|o| o.0 == f.output) || r.runs.outputs.iter().all(|o| o.0 != f.output);
                let features = r.status.iter().flat_map(|s| &s.features).filter(own);
                let left_out = features.flat_map(|f| self.laid.left_out(f).into_iter().map(|l| format!("{l} ({})", f.output)));
                State::Runs { left_out: left_out.collect() }
            }
            None => State::NothingRuns(0),
        }
    }

    /// Why the structure does not compile (empty when it does, or is being compiled for the first
    /// time).
    pub fn reasons(&self) -> &[Invalid] {
        &self.reasons
    }

    /// The last frame's outputs, and the last value of each not asked for since
    /// ([`Session::show`]).
    pub fn outputs(&self) -> &[Output] {
        self.current.as_ref().map_or(&[], |r| &r.outputs)
    }

    /// The same, to be kept.
    pub fn given(&self) -> Arc<Vec<Output>> {
        self.current.as_ref().map_or_else(Arc::default, |r| r.outputs.clone())
    }

    /// Frames per second and the mean frame time (seconds) over the last second.
    pub fn speed(&self) -> Option<(f64, f64)> {
        self.over(STRETCH).map(|s| (s.fps, s.mean))
    }

    /// The speed over the last `stretch` (at most [`SEEN`]); `None`: no frame is given.
    pub fn over(&self, stretch: Duration) -> Option<Speed> {
        let all = &self.current.as_ref()?.times;
        let now = Instant::now();
        let times: Vec<_> = all.iter().filter(|t| now - t.0 <= stretch).collect();
        let (first, last) = (times.first()?.0, times.last()?.0);
        // None given for a while: no rate.
        if times.len() < 2 || now - last > STRETCH {
            return None;
        }
        let n = times.len();
        let mut took: Vec<f64> = times.iter().map(|t| t.1).collect();
        took.sort_by(f64::total_cmp);
        let p99 = took[(0.99 * n as f64).ceil() as usize - 1];
        let fps = (n as f64 - 1.0) / (last - first).as_secs_f64();
        Some(Speed { frames: n, fps, mean: took.iter().sum::<f64>() / n as f64, p99, worst: took[n - 1] })
    }

    /// The last frames: how many seconds ago each was given, and the seconds it took.
    pub fn times(&self) -> Vec<(f64, f64)> {
        let now = Instant::now();
        let times = self.current.iter().flat_map(|r| &r.times);
        times.map(|(t, took)| ((now - *t).as_secs_f64(), *took)).collect()
    }

    /// The rate it is judged against, and the last judgement of each circumstance.
    pub fn judged(&self) -> (Option<f64>, Vec<Judgement>) {
        let judged = self.current.as_ref().map_or(vec![], |r| r.shared.lock().pace.judged().to_vec());
        (self.rates.1.or(self.rates.0), judged)
    }

    /// The cap and how the rate wanted is kept, when either is given.
    pub fn paced(&self) -> Option<String> {
        let said = self.current.as_ref()?.shared.lock().pace.said();
        (self.rates != (None, None)).then(|| said.trim_start_matches([' ', '|']).to_string())
    }

    /// Programs started and frames given, all told.
    pub fn counts(&self) -> (u64, u64) {
        (self.started, self.frames)
    }

    /// The frame's size applied (`None`: the structure's own).
    pub fn size(&self) -> Option<[u32; 2]> {
        self.size
    }

    /// What the program shown last told of itself.
    pub fn status(&self) -> Option<&Status> {
        self.current.as_ref()?.status.as_deref()
    }

    /// With the times of its frames measured (the option `time_functions`), what the last
    /// frame measured cost; none before one was measured, or off.
    pub fn cost(&self) -> Option<&Cost> {
        self.current.as_ref()?.cost.as_deref()
    }

    /// What it says it observes: the name, and the edge of its structure ([`Status::observed`]).
    pub fn observed(&self) -> &[(String, String)] {
        self.status().map_or(&[], |s| &s.observed)
    }

    /// Its failure, if it failed.
    pub(crate) fn failure(&self) -> Option<&Failure> {
        self.current.as_ref()?.failure.as_ref()
    }

    /// What was written last, per output.
    pub fn written(&self) -> &[(String, String)] {
        &self.written
    }

    /// The functions being built for the program shown.
    pub fn building(&self) -> &[String] {
        self.status().map_or(&[], |s| &s.building)
    }

    /// Whether something is being compiled or asked of its program.
    pub fn busy(&self) -> bool {
        self.next.is_some() || self.resting.is_some() || self.current.as_ref().is_some_and(Run::busy)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        for run in self.current.take().into_iter().chain(self.next.take()) {
            self.leaving.leave(run);
        }
        if let Some(h) = self.hosted.take() {
            self.leaving.leave(h);
        }
    }
}
