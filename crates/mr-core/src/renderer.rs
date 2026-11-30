//! A renderer isolated by a thread: a program made and run on a thread of its own, so several
//! run side by side and one failing leaves the others (and the caller) going on.
//!
//! The caller hands the renderer work as closures over its [`Program`]; each runs on the
//! renderer's thread in the order given, and its answer comes back as a [`Reply`] the caller
//! waits for or polls. A crash the program contains (a frame, a knob change, the compiler) is
//! the program's own failure, as everywhere; a crash anywhere else on the thread (in the work
//! handed over, or while making the program) fails the renderer: every later piece of work
//! gives that failure. A thread shares memory with the rest of the process, so a hard crash
//! (an abort) still takes everything.
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::mpsc::{Receiver, Sender, TryRecvError, channel},
    thread::JoinHandle,
};

use crate::compile::{Failure, Program, panic_text};

/// Work for the renderer's thread: its program, or why it has none.
type Job = Box<dyn FnOnce(&mut Result<Program, Failure>) + Send>;

/// Where a failure of the renderer itself (not of its program) is said to be.
const THREAD: &str = "the renderer's thread";

/// A program on a thread of its own.
pub struct Renderer {
    name: String,
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

/// The answer to one piece of work handed to a [`Renderer`].
pub struct Reply<T> {
    answer: Receiver<Result<T, Failure>>,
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
    /// renderer's failure, at "making the program".
    pub fn start(
        name: &str,
        make: impl FnOnce() -> Result<Program, String> + Send + 'static,
    ) -> Renderer {
        let (jobs, inbox) = channel::<Job>();
        let thread = std::thread::Builder::new()
            .name(name.to_string())
            .spawn(move || {
                let mut program = match catch_unwind(AssertUnwindSafe(make)) {
                    Ok(made) => made,
                    Err(panic) => Err(format!("panicked: {}", panic_text(&*panic))),
                }
                .map_err(|reason| Failure {
                    at: "making the program".into(),
                    reason,
                });
                for job in inbox {
                    job(&mut program);
                }
            })
            .ok();
        Renderer {
            name: name.to_string(),
            jobs: thread.is_some().then_some(jobs),
            thread,
        }
    }

    /// The name it was started with.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Hands `work` to the renderer's thread, to run after the work handed before it. A crash
    /// in it fails the renderer (its program is dropped): this and every later answer is that
    /// failure.
    pub fn ask<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Program) -> T + Send + 'static,
    ) -> Reply<T> {
        let (tell, answer) = channel();
        let job: Job = Box::new(move |program| {
            let out = match program {
                Err(f) => Err(f.clone()),
                Ok(p) => catch_unwind(AssertUnwindSafe(|| work(p))).map_err(|panic| Failure {
                    at: THREAD.into(),
                    reason: format!("panicked: {}", panic_text(&*panic)),
                }),
            };
            if let Err(f) = &out
                && program.is_ok()
            {
                // Its state may be half-written: dropped, and a crash while dropping it is
                // the same failure.
                let dropped = std::mem::replace(program, Err(f.clone()));
                let _ = catch_unwind(AssertUnwindSafe(move || drop(dropped)));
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

impl Drop for Renderer {
    /// Lets the thread finish the work handed to it, and waits for it.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
