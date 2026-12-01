//! A renderer isolated by a thread: a program made and run on a thread of its own, so several
//! run side by side and one failing leaves the others (and the caller) going on.
//!
//! The caller hands the renderer work as closures over its [`Program`]; each runs on the
//! renderer's thread in the order given, and its answer comes back as a [`Reply`] the caller
//! waits for or polls. A crash the program contains (a frame, a knob change, the compiler) is
//! the program's own failure, as everywhere; a crash anywhere else on the thread (in the work
//! handed over, or while making the program) fails the renderer: every later piece of work
//! gives that failure. A thread shares memory with the rest of the process, so a hard crash
//! (an abort) still takes everything; a [`Worker`](crate::Worker) survives that, at the cost of
//! a process. Both are [`Isolated`]: asked the same way.
//!
//! A failed renderer stays failed until it is restarted ([`Isolated::restart`], never by
//! itself): its program is compiled anew by what first made it, the knobs set since are set
//! again, and its state starts over as at the first frame. The renderer keeps those knobs
//! apart from the program, so they outlive its failure.
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{Receiver, Sender, TryRecvError, channel},
    },
    thread::JoinHandle,
};

use crate::{
    Image, Screen,
    compile::{Failure, Program, panic_text},
};

/// A knob to set: node, knob, value.
pub type Knob = (String, String, f64);

/// An input node's value to set: its name and the value in its type's stored form.
pub type InputValue = (String, Vec<u32>);

/// What one shot gives: the frame's outputs or why it failed (none when no frame was asked
/// for), the knobs refused and why, the device waits the frame took.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub outputs: Result<Vec<(String, Image)>, Failure>,
    pub refused: Vec<String>,
    pub waits: usize,
}

/// A renderer isolated from its caller, by a thread ([`Renderer`]) or by a process
/// ([`Worker`](crate::Worker)): what is asked of either, the same way.
pub trait Isolated {
    /// The name it was started with.
    fn name(&self) -> &str;

    /// Sets `knobs` in order, then makes a frame of `screen` if one is given. The reply is the
    /// renderer's own failure if it has failed (or was never made), else the shot. Asking for
    /// no knobs and no frame tells whether it was made and, in the shot's outputs, whether its
    /// program has failed.
    fn shoot(&self, knobs: Vec<Knob>, screen: Option<Screen>) -> Reply<Shot> {
        self.shoot_with(knobs, vec![], screen)
    }

    /// [`Isolated::shoot`], setting `inputs` after the knobs ([`Program::set_input`]); an input
    /// refused is among the shot's refused. To a worker process the values cross in their
    /// stored form. A restart starts the inputs again at what the graph gives.
    fn shoot_with(&self, knobs: Vec<Knob>, inputs: Vec<InputValue>, screen: Option<Screen>) -> Reply<Shot>;

    /// Starts the renderer anew, after the work handed to it before, whether it failed or not:
    /// its program (and a thread or process that died) is dropped, the program is made again
    /// from the same as at the start, and the knobs set since then ([`Program::knobs_set`])
    /// are set again. The reply is the knobs refused this time and why (the program runs
    /// without them; they are kept for the next restart), or why there is no running program:
    /// the failure later answers give too, until a restart succeeds. A failed restart keeps
    /// the knobs, so it may be tried again.
    fn restart(&mut self) -> Reply<Vec<String>>;
}

/// The shot `shoot` asks for, taken on `program`.
pub(crate) fn shoot(program: &mut Program, knobs: Vec<Knob>, inputs: Vec<InputValue>, screen: Option<Screen>) -> Shot {
    let mut refused: Vec<String> = knobs
        .iter()
        .filter_map(|(node, knob, v)| program.set_knob(node, knob, *v).err())
        .collect();
    refused.extend(inputs.into_iter().filter_map(|(name, words)| program.set_input(&name, words).err()));
    let outputs = match screen {
        Some(s) => program.frame(s),
        None => program.failure().map_or(Ok(vec![]), |f| Err(f.clone())),
    };
    Shot {
        outputs,
        refused,
        waits: program.waits(),
    }
}

/// Work for the renderer's thread: its program, or why it has none.
type Job = Box<dyn FnOnce(&mut Result<Program, Failure>) + Send>;

/// What makes a renderer's program, at its start and at every restart.
type Make = Box<dyn FnMut() -> Result<Program, String> + Send>;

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

/// A program on a thread of its own.
pub struct Renderer {
    name: String,
    make: Arc<Mutex<Make>>,
    /// The knobs set on the program, kept apart from it.
    knobs: Arc<Mutex<Vec<Knob>>>,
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
    Failure {
        at: THREAD.into(),
        reason: "ended before answering".into(),
    }
}

impl Renderer {
    /// Starts a thread named `name` and makes its program there with `make` (compiling a graph,
    /// say). If `make` gives an error or crashes, every piece of work gives that as the
    /// renderer's failure, at "making the program". `make` is kept: a restart calls it again.
    pub fn start(
        name: &str,
        make: impl FnMut() -> Result<Program, String> + Send + 'static,
    ) -> Renderer {
        let mut renderer = Renderer {
            name: name.to_string(),
            make: Arc::new(Mutex::new(Box::new(make))),
            knobs: Arc::default(),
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
        let make = self.make.clone();
        self.thread = std::thread::Builder::new()
            .name(self.name.clone())
            .spawn(move || {
                let mut program = match restart {
                    None => made(&make),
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
        let record = self.knobs.clone();
        let job: Job = Box::new(move |program| {
            let out = match program {
                Err(f) => Err(f.clone()),
                Ok(p) => catch_unwind(AssertUnwindSafe(|| work(p))).map_err(|panic| Failure {
                    at: THREAD.into(),
                    reason: format!("panicked: {}", panic_text(&*panic)),
                }),
            };
            if let Ok(p) = program {
                keep(&mut lock(&record), p.knobs_set());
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
fn made(make: &Mutex<Make>) -> Result<Program, Failure> {
    let mut make = lock(make);
    match catch_unwind(AssertUnwindSafe(&mut *make)) {
        Ok(made) => made,
        Err(panic) => Err(format!("panicked: {}", panic_text(&*panic))),
    }
    .map_err(|reason| Failure {
        at: "making the program".into(),
        reason,
    })
}

/// Drops the program, leaving `why` there is none; a crash while dropping it changes nothing.
fn discard(program: &mut Result<Program, Failure>, why: Failure) {
    let dropped = std::mem::replace(program, Err(why));
    let _ = catch_unwind(AssertUnwindSafe(move || drop(dropped)));
}

/// A restart's work on the renderer's thread: the old program dropped, a new one made and the
/// recorded knobs set on it.
fn remake(
    program: &mut Result<Program, Failure>,
    make: &Mutex<Make>,
    record: &Mutex<Vec<Knob>>,
) -> Result<Vec<String>, Failure> {
    discard(program, ended());
    *program = made(make);
    let p = program.as_mut().map_err(|f| f.clone())?;
    let knobs = lock(record).clone();
    let refused = knobs
        .iter()
        .filter_map(|(node, knob, v)| p.set_knob(node, knob, *v).err())
        .collect();
    // A crash while setting them fails the new program.
    p.failure().map_or(Ok(refused), |f| Err(f.clone()))
}

impl Isolated for Renderer {
    fn name(&self) -> &str {
        &self.name
    }

    fn shoot_with(&self, knobs: Vec<Knob>, inputs: Vec<InputValue>, screen: Option<Screen>) -> Reply<Shot> {
        self.ask(move |p| shoot(p, knobs, inputs, screen))
    }

    /// On the renderer's thread, or on a new one if that died.
    fn restart(&mut self) -> Reply<Vec<String>> {
        let (tell, answer) = channel();
        let (make, record) = (self.make.clone(), self.knobs.clone());
        let job: Job = Box::new(move |program| {
            let _ = tell.send(remake(program, &make, &record));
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
