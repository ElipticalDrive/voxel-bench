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
//! What its program is fed is [`Boundary`]'s; when it is asked for frames, [`Live`]'s.
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, PoisonError},
    thread::JoinHandle,
    time::{Duration, Instant},
};

use mr_core::{Failure, Graph, Invalid, Knob, Library, Options, Program, Renderer, Reply, Shot, compile::Output, renderer::shoot};
use mr_parts::{flown::Pose, paced::Live};

use crate::{boundary::Boundary, describe};

/// A size is applied once it has rested this long.
const REST: Duration = Duration::from_millis(150);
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

/// A program in its renderer, and how it is fed and asked.
struct Run {
    renderer: Renderer,
    /// Why its graph did not compile, once it did not.
    invalid: Arc<Mutex<Vec<Invalid>>>,
    boundary: Result<Boundary, String>,
    pace: Live,
    asked: Option<Reply<Given>>,
    /// Knobs to set before its next frame.
    knobs: Vec<Knob>,
    outputs: Vec<Output>,
    failure: Option<Failure>,
    building: bool,
    left_out: Vec<String>,
    /// When each of the last frames was given, and what it took.
    times: VecDeque<(Instant, f64)>,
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

impl Run {
    fn start(name: &str, graph: &Graph, lib: &Library, size: Option<[u32; 2]>, drive: &Drive) -> Run {
        let invalid: Arc<Mutex<Vec<Invalid>>> = Arc::default();
        let (tell, compiled) = (invalid.clone(), graph.clone());
        let renderer = Renderer::start(name, move || {
            Program::compile_with(&compiled, &mr_parts::library(), Options::default()).map_err(|all| {
                let text = all.iter().map(Invalid::to_string).collect::<Vec<_>>().join("\n");
                *tell.lock().unwrap_or_else(PoisonError::into_inner) = all;
                text
            })
        });
        Run {
            renderer,
            invalid,
            boundary: Boundary::of(graph, lib),
            pace: Live::new(name, size, drive.cap, drive.want).expect("rates accepted before"),
            asked: None,
            knobs: vec![],
            outputs: vec![],
            failure: None,
            building: false,
            left_out: vec![],
            times: VecDeque::new(),
        }
    }

    /// Asks for the next frame.
    fn ask(&mut self, drive: &Drive, size: Option<[u32; 2]>, say: &mut Vec<String>) {
        let inputs = match &mut self.boundary {
            Ok(b) => b.values(drive.pose, size, drive.held),
            // Its compilation says why, where it belongs.
            Err(_) => Ok(vec![]),
        };
        let inputs = inputs.unwrap_or_else(|e| {
            say.push(e);
            vec![]
        });
        let knobs = std::mem::take(&mut self.knobs);
        self.pace.asked();
        self.asked = Some(self.renderer.ask(move |p| {
            let knobs_refused = shoot(p, knobs, vec![], false).refused;
            let t = Instant::now();
            let shot = shoot(p, vec![], inputs, true);
            let left_out = p.features().iter().flat_map(|f| f.left_out.iter().map(|l| format!("{l} ({})", f.output)));
            Given { shot, knobs_refused, seconds: t.elapsed().as_secs_f64(), building: p.building(), left_out: left_out.collect() }
        }));
    }

    /// Takes the frame given, if it came: the knobs refused, or the renderer's own failure.
    fn take(&mut self, say: &mut Vec<String>) -> Option<Result<Vec<String>, Failure>> {
        let answer = self.asked.as_ref()?.ready()?;
        self.asked = None;
        self.pace.given();
        Some(match answer {
            Ok(given) => {
                say.extend(given.shot.refused);
                self.building = given.building;
                self.left_out = given.left_out;
                match given.shot.outputs {
                    Ok(outputs) => {
                        self.outputs = outputs;
                        let now = Instant::now();
                        self.times.push_back((now, given.seconds));
                        while self.times.front().is_some_and(|(t, _)| now - *t > STRETCH) {
                            self.times.pop_front();
                        }
                        Ok(given.knobs_refused)
                    }
                    Err(f) => {
                        self.failure = Some(f);
                        Ok(vec![])
                    }
                }
            }
            Err(f) => {
                self.failure = Some(f.clone());
                Err(f)
            }
        })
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
        let run = Run::start(&self.name, &self.graph, &self.lib, self.size, drive);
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
            (Some(knobs), Some(run)) if self.reasons.is_empty() => run.knobs.extend(knobs),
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
            run.pace.resized(self.size);
        }
    }

    /// Takes what its renderers gave and asks them for more; `say`: what happened.
    pub fn tick(&mut self, drive: &Drive, say: &mut Vec<String>) {
        if let Some((size, since)) = self.resting
            && since.elapsed() >= REST
        {
            self.resize(size);
        }
        if self.rates != (drive.cap, drive.want) {
            self.rates = (drive.cap, drive.want);
            for run in self.current.iter_mut().chain(&mut self.next) {
                run.pace.set(drive.cap, drive.want);
            }
        }
        if let Some(next) = &mut self.next
            && let Some(first) = next.take(say)
        {
            let run = self.next.take().expect("just asked");
            let invalid = run.invalid.lock().unwrap_or_else(PoisonError::into_inner).clone();
            match first {
                // Not compiled (or crashed while compiling): the old program stays.
                Err(f) if run.times.is_empty() => {
                    self.reasons = if invalid.is_empty() { vec![Invalid { at: f.at, reason: f.reason }] } else { invalid };
                    say.push(format!("does not compile: {}", self.reasons.iter().map(Invalid::to_string).collect::<Vec<_>>().join("; ")));
                    self.leaving.leave(run);
                }
                first => {
                    self.reasons.clear();
                    match &run.failure {
                        Some(f) => say.push(format!("failed at {}: {}", f.at, f.reason)),
                        None => {
                            say.push("compiled".into());
                            self.frames += 1;
                        }
                    }
                    if let Some(old) = self.current.replace(run) {
                        self.leaving.leave(old);
                    }
                    self.refused(first, drive, say);
                }
            }
        }
        if let Some(run) = &mut self.current
            && let Some(given) = run.take(say)
        {
            match &run.failure {
                Some(f) => say.push(format!("failed at {}: {}", f.at, f.reason)),
                None => self.frames += 1,
            }
            self.refused(given, drive, say);
        }
        let size = self.size;
        if let Some(next) = &mut self.next
            && next.asked.is_none()
        {
            next.ask(drive, size, say);
        }
        if let Some(run) = &mut self.current
            && run.asked.is_none()
            && run.failure.is_none()
            && (!run.knobs.is_empty() || !drive.paused && run.pace.due())
        {
            run.ask(drive, size, say);
        }
    }

    /// Knobs the current program refused: the graph is compiled anew with them, unless that is
    /// under way.
    fn refused(&mut self, given: Result<Vec<String>, Failure>, drive: &Drive, say: &mut Vec<String>) {
        let refused = given.unwrap_or_default();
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
    pub fn paced(&mut self) -> Option<String> {
        let said = self.current.as_mut()?.pace.said();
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

    /// Whether something is being compiled or asked of its program.
    pub fn busy(&self) -> bool {
        self.next.is_some() || self.resting.is_some() || self.current.as_ref().is_some_and(|r| r.failure.is_none() && (r.asked.is_some() || !r.knobs.is_empty()))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        for run in self.current.take().into_iter().chain(self.next.take()) {
            self.leaving.leave(run);
        }
    }
}
