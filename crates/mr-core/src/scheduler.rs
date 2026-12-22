//! The scheduler of a program: what runs when, and on which cores.
//!
//! What it runs are tasks ([`Work`]): the parts a graph falls into at its asynchronous edges
//! ([`crate::asynchronous`]). A task is roused when something changed for it (a value came or
//! was taken, the caller set something); it then does one step on a core of the program's unit,
//! which looks whether what it needs is there, and is ready again for as long as its steps do
//! something. No task has a thread of its own: as many threads as the unit has cores, at most,
//! run the ready ones, oldest first, a thread started only where a task is ready, a core free
//! and no thread idle.
//!
//! A step that waits for what no core works on (a device, a gate's gap) says so ([`waiting`]):
//! its core is another task's meanwhile, and it takes one again before it goes on, before any
//! ready task does.
//!
//! The caller's part is run by the caller, on the thread it asks on, when it asks for values: it
//! is there already, so nothing is handed over and no core of the scheduler is taken.
//!
//! Deterministic ([`crate::Options::deterministic`]), it has no threads: roused tasks only stand
//! ready, and each time the caller asked they run on its thread, each once at most, in the order
//! of the graph's parts ([`Scheduler::round`]). So the same inputs give the same order of runs.

use std::{
    cell::RefCell,
    collections::VecDeque,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Condvar, Mutex, MutexGuard},
};

/// What a step of a task did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// It ran its part.
    Ran,
    /// It gave what it had finished, running nothing.
    Gave,
    /// Nothing: what it needs is not there. It is roused when that changes.
    Waits,
}

/// Something the scheduler runs, step by step, one step at a time.
pub(crate) trait Work: Send + Sync {
    /// Where it stands with the scheduler.
    fn task(&self) -> &Task;
    /// Does one step.
    fn step(&self) -> Step;
}

/// Where a task stands with its scheduler.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum At {
    /// It waits: nothing roused it since its last step, which did nothing.
    #[default]
    Idle,
    /// It is among the ready ones.
    Ready,
    /// A step of it is under way.
    Stepping,
    /// A step of it is under way, and it was roused since the step began.
    Roused,
}

/// Where a task stands with its scheduler: changed only with the scheduler's state locked.
#[derive(Debug, Default)]
pub(crate) struct Task(Mutex<At>);

impl Task {
    fn at(&self) -> At {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set(&self, at: At) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = at;
    }
}

#[derive(Default)]
struct State {
    /// The tasks ready to step, oldest first.
    ready: VecDeque<Arc<dyn Work>>,
    /// Cores no thread holds.
    free: usize,
    /// Threads with nothing to do, and how many cores were handed to them that none took yet.
    idle: usize,
    handed: usize,
    /// Threads that waited for something and want a core again.
    back: usize,
    /// Threads started, idle ones among them.
    threads: usize,
    /// The scheduler was dropped: its threads end.
    closed: bool,
}

/// What the threads of a scheduler share.
struct Cores {
    state: Mutex<State>,
    /// A core was handed to an idle thread.
    called: Condvar,
    /// A core is free for a thread that waited.
    freed: Condvar,
}

/// The scheduler of a program (see the module's documentation).
pub(crate) struct Scheduler {
    /// None: deterministic, its tasks run where the caller asks.
    cores: Option<Arc<Cores>>,
}

thread_local! {
    /// The cores this thread is one of, while it steps tasks.
    static ON: RefCell<Option<Arc<Cores>>> = const { RefCell::new(None) };
}

/// Runs `wait`, which waits for what no core works on: a thread of a scheduler leaves its core
/// to another task meanwhile; on any other thread, `wait` alone.
pub(crate) fn waiting<T>(wait: impl FnOnce() -> T) -> T {
    /// Takes a core again when dropped, on a panic too.
    struct Back(Arc<Cores>);
    impl Drop for Back {
        fn drop(&mut self) {
            let mut state = self.0.lock();
            state.back += 1;
            while state.free == 0 {
                state = self.0.freed.wait(state).unwrap_or_else(|e| e.into_inner());
            }
            state.back -= 1;
            state.free -= 1;
            drop(state);
            ON.set(Some(self.0.clone()));
        }
    }
    let _back = ON.take().map(|cores| {
        cores.leave(&mut cores.lock());
        Back(cores)
    });
    wait()
}

impl Cores {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The thread calling holds its core no longer.
    fn leave(self: &Arc<Self>, state: &mut State) {
        state.free += 1;
        self.dispatch(state);
    }

    /// Hands every free core on: to the threads that waited, then, one per ready task, to idle
    /// threads or new ones.
    fn dispatch(self: &Arc<Self>, state: &mut State) {
        for _ in 0..state.back.min(state.free) {
            self.freed.notify_one();
        }
        while state.free > state.back && state.ready.len() > state.handed {
            if state.idle == 0 && !self.start(state) {
                // The threads there are take what is ready in turn.
                return;
            }
            state.idle -= 1;
            state.handed += 1;
            state.free -= 1;
            self.called.notify_one();
        }
    }

    /// Starts a thread, idle; whether it could.
    fn start(self: &Arc<Self>, state: &mut State) -> bool {
        let cores = self.clone();
        let started = std::thread::Builder::new().name("a core of the scheduler".into()).spawn(move || cores.steps()).is_ok();
        state.threads += usize::from(started);
        state.idle += usize::from(started);
        started
    }

    /// A thread of the scheduler: steps the ready tasks while it holds a core, idle until one is
    /// handed to it, until the scheduler is dropped.
    fn steps(self: Arc<Self>) {
        ON.set(Some(self.clone()));
        let mut state = self.lock();
        loop {
            while state.handed == 0 {
                if state.closed {
                    state.threads -= 1;
                    state.idle -= 1;
                    return;
                }
                state = self.called.wait(state).unwrap_or_else(|e| e.into_inner());
            }
            state.handed -= 1;
            // A thread that waited goes on before the next task begins.
            while state.back == 0
                && let Some(work) = state.ready.pop_front()
            {
                work.task().set(At::Stepping);
                drop(state);
                let step = stepped(&*work);
                state = self.lock();
                if step != Step::Waits || work.task().at() == At::Roused {
                    work.task().set(At::Ready);
                    state.ready.push_back(work);
                } else {
                    work.task().set(At::Idle);
                    // The last hold on it may be this one: what goes with it needs no lock.
                    drop(state);
                    drop(work);
                    state = self.lock();
                }
            }
            state.idle += 1;
            self.leave(&mut state);
        }
    }
}

/// One step of `work`; one that crashes past what the work itself contains does nothing more.
fn stepped(work: &dyn Work) -> Step {
    catch_unwind(AssertUnwindSafe(|| work.step())).unwrap_or(Step::Waits)
}

impl Scheduler {
    /// A scheduler on as many cores as the machine has ([`crate::cores::Pool::machine`]).
    pub(crate) fn free() -> Scheduler {
        Scheduler::on(crate::cores::Pool::machine().size())
    }

    /// A scheduler on `cores` cores.
    fn on(cores: usize) -> Scheduler {
        let state = Mutex::new(State { free: cores.max(1), ..State::default() });
        Scheduler { cores: Some(Arc::new(Cores { state, called: Condvar::new(), freed: Condvar::new() })) }
    }

    /// The deterministic one: tasks run only in its rounds ([`Scheduler::round`]).
    pub(crate) fn deterministic() -> Scheduler {
        Scheduler { cores: None }
    }

    /// Sees that a thread is there to step tasks; why there is none otherwise.
    pub(crate) fn staffed(&self) -> Result<(), String> {
        let Some(cores) = &self.cores else { return Ok(()) };
        let mut state = cores.lock();
        match state.threads > 0 || cores.start(&mut state) {
            true => Ok(()),
            false => Err("no thread to run it could start".into()),
        }
    }

    /// Something changed for `work`: it is ready to step.
    pub(crate) fn rouse(&self, work: Arc<dyn Work>) {
        let Some(cores) = &self.cores else { return };
        let mut state = cores.lock();
        match work.task().at() {
            At::Idle => {
                work.task().set(At::Ready);
                state.ready.push_back(work);
                cores.dispatch(&mut state);
            }
            At::Stepping => work.task().set(At::Roused),
            At::Ready | At::Roused => {}
        }
    }

    /// Whether none of `tasks` is ready or stepping, seen at one moment: they do nothing until
    /// something from outside them rouses one.
    pub(crate) fn settled<'a>(&self, mut tasks: impl Iterator<Item = &'a Task>) -> bool {
        let Some(cores) = &self.cores else { return true };
        let _state = cores.lock();
        tasks.all(|t| t.at() == At::Idle)
    }

    /// Deterministic: runs each of `works` once at most, in their order, those that wait for
    /// another's run after it, until none left can run. With threads of its own, nothing.
    pub(crate) fn round(&self, mut works: Vec<&dyn Work>) {
        if self.cores.is_some() {
            return;
        }
        loop {
            let mut did = false;
            works.retain(|w| {
                let step = stepped(*w);
                did |= step != Step::Waits;
                step != Step::Ran
            });
            if !did {
                return;
            }
        }
    }
}

impl Drop for Scheduler {
    /// Its threads end, each after the step it is in.
    fn drop(&mut self) {
        let Some(cores) = &self.cores else { return };
        let left = {
            let mut state = cores.lock();
            state.closed = true;
            std::mem::take(&mut state.ready)
        };
        cores.called.notify_all();
        drop(left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::{AtomicUsize, Ordering}, mpsc};
    use std::time::Duration;

    /// Steps `left` times; each step does `each`.
    struct Counted<F> {
        task: Task,
        left: AtomicUsize,
        each: F,
    }

    impl<F: Fn() + Send + Sync> Work for Counted<F> {
        fn task(&self) -> &Task {
            &self.task
        }

        fn step(&self) -> Step {
            if self.left.load(Ordering::SeqCst) == 0 {
                return Step::Waits;
            }
            (self.each)();
            self.left.fetch_sub(1, Ordering::SeqCst);
            Step::Ran
        }
    }

    fn counted<F: Fn() + Send + Sync + 'static>(times: usize, each: F) -> Arc<Counted<F>> {
        Arc::new(Counted { task: Task::default(), left: AtomicUsize::new(times), each })
    }

    fn settle(scheduler: &Scheduler, works: &[Arc<dyn Work>]) {
        let start = std::time::Instant::now();
        while !scheduler.settled(works.iter().map(|w| w.task())) {
            assert!(start.elapsed() < Duration::from_secs(30), "the tasks never settled");
            std::thread::yield_now();
        }
    }

    /// Twenty tasks on two cores: every step done, never more than two at once, on two threads.
    #[test]
    fn many_tasks_share_the_cores() {
        let scheduler = Scheduler::on(2);
        let (now, most, done) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let works: Vec<Arc<dyn Work>> = (0..20)
            .map(|_| {
                let (now, most, done) = (now.clone(), most.clone(), done.clone());
                counted(50, move || {
                    most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    std::thread::yield_now();
                    now.fetch_sub(1, Ordering::SeqCst);
                    done.fetch_add(1, Ordering::SeqCst);
                }) as Arc<dyn Work>
            })
            .collect();
        works.iter().for_each(|w| scheduler.rouse(w.clone()));
        settle(&scheduler, &works);
        assert_eq!(done.load(Ordering::SeqCst), 20 * 50);
        assert!(most.load(Ordering::SeqCst) <= 2);
        assert!(scheduler.cores.as_ref().unwrap().lock().threads <= 2);
    }

    /// On one core, a step waiting for what another task does leaves it the core.
    #[test]
    fn a_step_that_waits_leaves_its_core() {
        let scheduler = Scheduler::on(1);
        let (tell, told) = mpsc::channel();
        let told = Mutex::new(told);
        let waits = counted(1, move || {
            waiting(|| told.lock().unwrap().recv_timeout(Duration::from_secs(30))).expect("the other task ran");
        });
        let tells = counted(1, move || tell.send(()).unwrap());
        let works: [Arc<dyn Work>; 2] = [waits.clone(), tells];
        works.iter().for_each(|w| scheduler.rouse(w.clone()));
        settle(&scheduler, &works);
        assert_eq!(waits.left.load(Ordering::SeqCst), 0);
    }
}
