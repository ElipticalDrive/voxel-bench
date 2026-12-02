//! One open graph running, in a renderer isolated by a thread.
//!
//! The session follows its document ([`Session::follow`]). A change of node knobs alone goes to
//! the running program. Any other starts a renderer of its own from the edited graph, compiling
//! on its thread; the program running until then goes on, and is shown, until the new one gave
//! its first frame (it is then dropped) or failed to compile (it then stays, and the reasons
//! are kept). A knob the program refuses makes the graph compile anew, which tells the reasons
//! where they belong. A program that failed is shown failed, and is made anew only by
//! [`Session::restart`] or an edit that compiles the graph anew.
//!
//! What its program is fed is [`Boundary`]'s; when it is asked for frames, [`Live`]'s, on a
//! thread of its own ([`drive`]): the window takes the newest frame whenever it draws.
use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread::JoinHandle,
    time::{Duration, Instant},
};

use mr_core::{Failure, Graph, Invalid, Isolated, Knob, Library, Options, Program, Renderer, Shot, Status, compile::Output, renderer::shoot};
use mr_parts::{flown::Pose, paced::Live};

use crate::{boundary::Boundary, describe};

/// A size is applied once it has rested this long.
const REST: Duration = Duration::from_millis(150);
/// The running program's status is asked for this often.
const TOLD: Duration = Duration::from_millis(250);
/// The stretch frame rates are counted over.
const STRETCH: Duration = Duration::from_secs(1);

/// How every session is driven this frame.
#[derive(Clone, Copy, Default)]
pub struct Drive<'a> {
    /// The pose flown.
    pub pose: Option<&'a Pose>,
    /// No frame is asked for (but the first of a new program, and one after a knob).
    pub paused: bool,
    /// The worlds' values are held.
    pub held: bool,
    /// The frame cap and the rate wanted.
    pub cap: Option<f64>,
    pub want: Option<f64>,
}

/// The state of an open graph, always one of these.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Running as shown; what its outputs leave out.
    Runs { left_out: Vec<String> },
    /// Being compiled; whether a program runs meanwhile.
    Compiling { runs: bool },
    /// Running in its dynamic form while builds are under way.
    Building,
    /// Does not compile (so many reasons); the last graph that did runs.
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
            State::NotAsShown(n) => write!(f, "does not compile ({}); still running the last graph that did", reasons(n)),
            State::NothingRuns(n) => write!(f, "does not compile ({})", reasons(n)),
            State::Failed(why) => write!(f, "failed at {}: {}", why.at, why.reason),
        }
    }
}

/// What a renderer's thread answers to one request for a frame.
struct Given {
    shot: Shot,
    /// The knobs refused, apart from the inputs (which are `shot`'s).
    knobs_refused: Vec<String>,
    /// What the frame took there.
    seconds: f64,
    building: bool,
    left_out: Vec<String>,
}

/// What a program's driver is told, and what it got since it was last looked at.
struct Shares {
    pose: Option<Pose>,
    paused: bool,
    held: bool,
    size: Option<[u32; 2]>,
    /// Knobs to set before its next frame.
    knobs: Vec<Knob>,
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
    outputs: Option<Vec<Output>>,
    /// When each was given, and what it took.
    times: Vec<(Instant, f64)>,
    /// The knobs refused; the inputs refused and what else there is to say.
    refused: Vec<String>,
    said: Vec<String>,
    failure: Option<Failure>,
    building: bool,
    left_out: Vec<String>,
    status: Option<Arc<Status>>,
    /// The nodes with a knob set since the last time nothing was being built.
    rebuilding: Vec<String>,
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
    Frame { pose: Option<Pose>, size: Option<[u32; 2]>, held: bool, knobs: Vec<Knob> },
    Status,
    Stop,
}

/// Waits for what there is to do; `first`: no frame was asked for yet; `told`: when the status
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
        if first || !s.knobs.is_empty() || !s.paused && s.pace.due() {
            s.asking = true;
            let knobs = std::mem::take(&mut s.knobs);
            s.got.rebuilding.extend(knobs.iter().map(|k| k.0.clone()));
            return Next::Frame { pose: s.pose, size: s.size, held: s.held, knobs };
        }
        let stale = told.map_or(Duration::ZERO, |t| TOLD.saturating_sub(t.elapsed()));
        if stale.is_zero() {
            return Next::Status;
        }
        let due = s.pace.wait().filter(|_| !s.paused).unwrap_or(stale);
        s = shared.wake.wait_timeout(s, due.min(stale)).unwrap_or_else(PoisonError::into_inner).0;
    }
}

/// Drives `renderer`, running `graph`, until told to stop.
fn drive(shared: &Shared, renderer: &Renderer, graph: &Graph) {
    let mut boundary = Boundary::of(graph, &mr_parts::library());
    let (mut first, mut told) = (true, None::<Instant>);
    loop {
        let mut given = None;
        match next(shared, first, told) {
            Next::Stop => return,
            Next::Status => {}
            Next::Frame { pose, size, held, knobs } => {
                let inputs = match &mut boundary {
                    Ok(b) => b.values(pose.as_ref(), size, held),
                    // Its compilation says why, where it belongs.
                    Err(_) => Ok(vec![]),
                };
                let inputs = inputs.unwrap_or_else(|e| {
                    shared.lock().got.said.push(e);
                    vec![]
                });
                shared.lock().pace.asked();
                let asked = renderer.ask(move |p| {
                    let knobs_refused = shoot(p, knobs, vec![], false).refused;
                    let t = Instant::now();
                    let shot = shoot(p, vec![], inputs, true);
                    let left_out = p.features().iter().flat_map(|f| f.left_out.iter().map(|l| format!("{l} ({})", f.output)));
                    Given { shot, knobs_refused, seconds: t.elapsed().as_secs_f64(), building: p.building(), left_out: left_out.collect() }
                });
                given = Some(asked.wait());
                shared.lock().pace.given();
            }
        }
        let failed = given.as_ref().is_some_and(|g| g.as_ref().map_or(true, |g| g.shot.outputs.is_err()));
        let mut status = None;
        if failed || told.is_none_or(|t| t.elapsed() >= TOLD) {
            status = Some(renderer.status().wait());
            told = Some(Instant::now());
        }
        let mut s = shared.lock();
        s.asking &= given.is_none();
        first &= given.is_none();
        let got = &mut s.got;
        match given {
            Some(Ok(given)) => {
                got.said.extend(given.shot.refused);
                got.refused.extend(given.knobs_refused);
                got.building = given.building;
                got.left_out = given.left_out;
                match given.shot.outputs {
                    Ok(outputs) => {
                        got.frames += 1;
                        got.outputs = Some(outputs);
                        got.times.push((Instant::now(), given.seconds));
                    }
                    Err(f) => got.failure = Some(f),
                }
            }
            Some(Err(f)) => got.failure = Some(f),
            None => {}
        }
        match status {
            Some(Ok(status)) => {
                got.building = status.building;
                got.failure = got.failure.take().or(status.failure.clone());
                got.status = Some(Arc::new(status));
            }
            Some(Err(f)) => got.failure = got.failure.take().or(Some(f)),
            None => {}
        }
        if !got.building {
            got.rebuilding.clear();
        }
    }
}

/// A program in its renderer, its driver, and what was last taken from it.
struct Run {
    shared: Arc<Shared>,
    driver: Option<JoinHandle<()>>,
    /// Frames taken.
    frames: u64,
    outputs: Vec<Output>,
    failure: Option<Failure>,
    building: bool,
    left_out: Vec<String>,
    status: Option<Arc<Status>>,
    rebuilding: Vec<String>,
    /// When each of the last frames was given, and what it took.
    times: VecDeque<(Instant, f64)>,
}

impl Run {
    fn start(name: &str, graph: &Graph, size: Option<[u32; 2]>, drive: &Drive) -> Run {
        let compiled = graph.clone();
        let renderer = Renderer::start(name, move || Program::compile_with(&compiled, &mr_parts::library(), Options::default()));
        let shares = Shares {
            pose: drive.pose.copied(),
            paused: drive.paused,
            held: drive.held,
            size,
            knobs: vec![],
            pace: Live::new(name, size, drive.cap, drive.want).expect("rates accepted before"),
            stop: false,
            asking: true,
            got: Got::default(),
        };
        let shared = Arc::new(Shared { shares: Mutex::new(shares), wake: Condvar::new() });
        let (own, graph) = (shared.clone(), graph.clone());
        let driver = std::thread::Builder::new().name(format!("{name} driven")).spawn(move || self::drive(&own, &renderer, &graph));
        let (driver, failure) = match driver {
            Ok(d) => (Some(d), None),
            Err(e) => (None, Some(Failure { at: "the renderer's driver".into(), reason: e.to_string() })),
        };
        shared.lock().got.failure = failure;
        Run {
            shared,
            driver,
            frames: 0,
            outputs: vec![],
            failure: None,
            building: false,
            left_out: vec![],
            status: None,
            rebuilding: vec![],
            times: VecDeque::new(),
        }
    }

    /// Changes what its driver is told.
    fn tell(&self, change: impl FnOnce(&mut Shares)) {
        change(&mut self.shared.lock());
        self.shared.wake.notify_all();
    }

    /// Takes what its driver got; the knobs refused, if a frame or a failure came.
    fn take(&mut self, say: &mut Vec<String>) -> Option<Vec<String>> {
        let mut s = self.shared.lock();
        let got = &mut s.got;
        say.append(&mut got.said);
        let came = got.frames != self.frames || got.failure.is_some() && self.failure.is_none();
        self.frames = got.frames;
        self.failure.clone_from(&got.failure);
        self.building = got.building;
        self.left_out.clone_from(&got.left_out);
        self.status.clone_from(&got.status);
        self.rebuilding.clone_from(&got.rebuilding);
        self.times.extend(got.times.drain(..));
        let now = Instant::now();
        while self.times.front().is_some_and(|(t, _)| now - *t > STRETCH) {
            self.times.pop_front();
        }
        if let Some(outputs) = got.outputs.take() {
            self.outputs = outputs;
        }
        let refused = std::mem::take(&mut got.refused);
        self.rebuilding.extend(s.knobs.iter().map(|k| k.0.clone()));
        came.then_some(refused)
    }

    /// Whether its program was never made.
    fn unmade(&self) -> bool {
        self.failure.is_some() && self.status.as_ref().is_none_or(|s| !s.made)
    }

    /// Whether a frame is under way, was given and not taken, or is to come for a knob.
    fn busy(&self) -> bool {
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

    /// Waits for every one.
    pub fn wait(&self) {
        let all: Vec<_> = self.0.lock().unwrap_or_else(PoisonError::into_inner).drain(..).collect();
        for t in all {
            let _ = t.join();
        }
    }
}

/// An open graph running.
pub struct Session {
    name: String,
    lib: Library,
    /// The graph the newest program is made of, the knobs set since among it.
    graph: Graph,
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
    leaving: Leaving,
}

/// The node knobs to set to go from `a` to `b`, when nothing else differs.
fn knobs_between(a: &Graph, b: &Graph, lib: &Library) -> Option<Vec<Knob>> {
    let bare = |g: &Graph| {
        let mut g = g.clone();
        g.nodes.iter_mut().for_each(|n| n.knobs.clear());
        g
    };
    if bare(a) != bare(b) {
        return None;
    }
    let mut out = vec![];
    for (m, n) in a.nodes.iter().zip(&b.nodes) {
        for (knob, v) in n.knobs.iter().filter(|k| !m.knobs.contains(k)) {
            out.push((n.id.clone(), knob.clone(), *v));
        }
        for (knob, _) in m.knobs.iter().filter(|(k, _)| !n.knobs.iter().any(|(l, _)| l == k)) {
            out.push((n.id.clone(), knob.clone(), describe::knob_default(lib, &n.component, knob)?));
        }
    }
    Some(out)
}

impl Session {
    /// Starts `graph` running.
    pub fn start(name: &str, graph: &Graph, drive: &Drive, leaving: Leaving) -> Session {
        let mut s = Session {
            name: name.into(),
            lib: mr_parts::library(),
            graph: graph.clone(),
            current: None,
            next: None,
            reasons: vec![],
            size: None,
            resting: None,
            started: 0,
            frames: 0,
            rates: (drive.cap, drive.want),
            leaving,
        };
        s.compile(drive);
        s
    }

    /// Makes a program of the graph anew, beside the one running.
    fn compile(&mut self, drive: &Drive) {
        self.started += 1;
        let run = Run::start(&self.name, &self.graph, self.size, drive);
        if let Some(old) = self.next.replace(run) {
            self.leaving.leave(old);
        }
    }

    /// Runs `graph` from now on: what changed goes to the running program (node knobs) or is
    /// compiled.
    pub fn follow(&mut self, graph: &Graph, drive: &Drive) {
        if *graph == self.graph {
            return;
        }
        let knobs = knobs_between(&self.graph, graph, &self.lib);
        self.graph = graph.clone();
        match (knobs, self.next.as_mut().or(self.current.as_mut())) {
            // Set on a failed program, a knob would be refused: it is in the graph, for the
            // restart.
            (Some(knobs), Some(run)) if self.reasons.is_empty() => run.tell(|s| s.knobs.extend(knobs)),
            _ => self.compile(drive),
        }
    }

    /// Makes a program of the graph anew, as asked.
    pub fn restart(&mut self, drive: &Drive) {
        self.compile(drive);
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
    pub fn tick(&mut self, drive: &Drive, say: &mut Vec<String>) {
        if let Some((size, since)) = self.resting
            && since.elapsed() >= REST
        {
            self.resize(size);
        }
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
        if let Some(refused) = self.next.as_mut().and_then(|next| next.take(say)) {
            let run = self.next.take().expect("just taken from");
            match &run.failure {
                // Not compiled (or crashed while compiling): the old program stays.
                Some(f) if run.unmade() => {
                    let invalid = run.status.as_ref().map_or(vec![], |s| s.invalid.clone());
                    self.reasons = if invalid.is_empty() { vec![Invalid { at: f.at.clone(), reason: f.reason.clone() }] } else { invalid };
                    say.push(format!("does not compile: {}", self.reasons.iter().map(Invalid::to_string).collect::<Vec<_>>().join("; ")));
                    self.leaving.leave(run);
                }
                failure => {
                    self.reasons.clear();
                    match failure {
                        Some(f) => say.push(format!("failed at {}: {}", f.at, f.reason)),
                        None => say.push("compiled".into()),
                    }
                    self.frames += run.frames;
                    if let Some(old) = self.current.replace(run) {
                        self.leaving.leave(old);
                    }
                    self.refused(refused, drive, say);
                }
            }
        }
        if let Some(run) = &mut self.current {
            let before = run.frames;
            if let Some(refused) = run.take(say) {
                self.frames += run.frames - before;
                if let Some(f) = &run.failure {
                    say.push(format!("failed at {}: {}", f.at, f.reason));
                }
                self.refused(refused, drive, say);
            }
        }
    }

    /// Knobs the current program refused: the graph is compiled anew with them, unless that is
    /// under way.
    fn refused(&mut self, refused: Vec<String>, drive: &Drive, say: &mut Vec<String>) {
        if !refused.is_empty() {
            say.extend(refused);
            if self.next.is_none() {
                self.compile(drive);
            }
        }
    }

    /// The state of its graph now.
    pub fn state(&self) -> State {
        let runs = self.current.as_ref().is_some_and(|r| r.failure.is_none());
        match &self.current {
            _ if self.next.is_some() => State::Compiling { runs },
            _ if !self.reasons.is_empty() && runs => State::NotAsShown(self.reasons.len()),
            _ if !self.reasons.is_empty() => State::NothingRuns(self.reasons.len()),
            Some(Run { failure: Some(f), .. }) => State::Failed(f.clone()),
            Some(r) if r.building => State::Building,
            Some(r) => State::Runs { left_out: r.left_out.clone() },
            None => State::NothingRuns(0),
        }
    }

    /// Why the graph does not compile (empty when it does, or is being compiled for the first
    /// time).
    pub fn reasons(&self) -> &[Invalid] {
        &self.reasons
    }

    /// The last frame's outputs.
    pub fn outputs(&self) -> &[Output] {
        self.current.as_ref().map_or(&[], |r| &r.outputs)
    }

    /// Frames per second and the mean frame time (seconds, on the renderer's thread) over the
    /// last second.
    pub fn speed(&self) -> Option<(f64, f64)> {
        let times = &self.current.as_ref()?.times;
        let (first, last) = (times.front()?.0, times.back()?.0);
        // None given for a while: no rate.
        if times.len() < 2 || last.elapsed() > STRETCH {
            return None;
        }
        let n = times.len() as f64;
        Some(((n - 1.0) / (last - first).as_secs_f64(), times.iter().map(|t| t.1).sum::<f64>() / n))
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

    /// The frame's size applied (`None`: the graph's own).
    pub fn size(&self) -> Option<[u32; 2]> {
        self.size
    }

    /// What the program shown last told of itself.
    pub fn status(&self) -> Option<&Status> {
        self.current.as_ref()?.status.as_deref()
    }

    /// Its failure, if it failed.
    pub fn failure(&self) -> Option<&Failure> {
        self.current.as_ref()?.failure.as_ref()
    }

    /// The nodes whose code is being built anew for a knob.
    pub fn rebuilding(&self) -> &[String] {
        self.current.as_ref().map_or(&[], |r| &r.rebuilding)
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
    }
}
