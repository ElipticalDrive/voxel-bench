//! The scheduler of a program: what runs when, and on which of its units' cores.
//!
//! What it runs are tasks ([`Work`]): the parts a graph falls into at its asynchronous edges
//! ([`crate::asynchronous`]). A task is roused when something changed for it (a value came or
//! was taken, the caller set something); it then does one step on a core of its unit, which
//! looks whether what it needs is there, and is ready again for as long as its steps do
//! something. No task has a thread of its own: as many threads as the unit has cores, at most,
//! run the ready ones, oldest first, a thread started only where a task is ready, a core free
//! and no thread idle.
//!
//! Every unit's work runs on one group of cores ([`crate::topology`]: its own, or those of the
//! unit driving it), each group scheduled by itself, all by the same rules. A task's unit is
//! that of the first node of its part that is the program's; what the system adds to a part
//! (what arrives, joined or not, a gate, an input node) runs there. A call of a node on another
//! group runs on a core of that group, the task's own core another task's meanwhile
//! ([`Placed::run`]): so a value crosses between units within a part as it does between devices,
//! by one run going on there, and no group ever runs more than its cores.
//!
//! A step that waits for what no core works on (a device, a gate's gap) says so ([`waiting`]):
//! its core is another task's meanwhile, and it takes one again before it goes on, before any
//! ready task does.
//!
//! The caller's part is run by the caller, on the thread it asks on, when it asks for values: it
//! is there already, so nothing is handed over and no core is taken for what is on the default
//! unit; a node of it placed on other cores runs on those.
//!
//! Deterministic ([`crate::Options::deterministic`]), it has no threads: roused tasks only stand
//! ready, and each time the caller asked they run on its thread, each once at most, in the order
//! of the graph's parts ([`Scheduler::round`]). So the same inputs give the same order of runs.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, VecDeque},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Condvar, Mutex, MutexGuard, atomic::{AtomicU64, Ordering}},
};

use crate::topology::{Driven, RanOn};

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

/// Where a task stands with its scheduler (changed only with the state of its group of cores
/// locked) and the group it runs on.
#[derive(Debug, Default)]
pub(crate) struct Task {
    at: Mutex<At>,
    home: usize,
}

impl Task {
    /// A task of the group `home` ([`Scheduler::group`]).
    pub(crate) fn on(home: usize) -> Task {
        Task { home, ..Task::default() }
    }

    fn at(&self) -> At {
        *self.at.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set(&self, at: At) {
        *self.at.lock().unwrap_or_else(|e| e.into_inner()) = at;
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
    /// The most cores threads held at once.
    most: usize,
    /// The scheduler was dropped: its threads end.
    closed: bool,
}

/// A group of cores, as the threads on it share it.
struct Cores {
    /// The units whose work it runs.
    units: Vec<String>,
    size: usize,
    /// No thread of its own: its work runs where the caller asks.
    deterministic: bool,
    /// Per node run on it, how many calls.
    calls: Mutex<BTreeMap<String, Arc<AtomicU64>>>,
    state: Mutex<State>,
    /// A core was handed to an idle thread.
    called: Condvar,
    /// A core is free for a thread that waited.
    freed: Condvar,
}

/// The scheduler of a program (see the module's documentation).
pub(crate) struct Scheduler {
    groups: Vec<Arc<Cores>>,
    /// Per unit, by name, its group.
    of: HashMap<String, usize>,
    /// The default unit's.
    default: usize,
    /// Its tasks run where the caller asks.
    deterministic: bool,
}

/// Where a node's calls run.
#[derive(Clone)]
pub(crate) struct Placed {
    cores: Arc<Cores>,
    calls: Arc<AtomicU64>,
    /// On the default unit and in the caller's part: the caller's thread is what runs it.
    callers: bool,
}

impl Placed {
    /// Whether both run on the same cores.
    pub(crate) fn beside(&self, other: &Placed) -> bool {
        Arc::ptr_eq(&self.cores, &other.cores)
    }

    /// Runs `run`, `calls` calls of the node's, on a core of its own: the one the thread holds,
    /// or else one it takes for as long, giving up the one it holds.
    pub(crate) fn run<T>(&self, calls: usize, run: impl FnOnce() -> T) -> T {
        /// Gives the core back when dropped and takes one of those before, on a panic too.
        struct Back(Option<Arc<Cores>>);
        impl Drop for Back {
            fn drop(&mut self) {
                give();
                if let Some(from) = &self.0 {
                    from.take();
                }
            }
        }
        if self.callers {
            return run();
        }
        self.calls.fetch_add(calls as u64, Ordering::Relaxed);
        let here = ON.with_borrow(|on| on.as_ref().is_some_and(|on| Arc::ptr_eq(on, &self.cores)));
        if here || self.cores.deterministic {
            return run();
        }
        let from = give();
        self.cores.take();
        let _back = Back(from);
        run()
    }
}

/// The thread calling gives up the core it holds, if any; which group's it was.
fn give() -> Option<Arc<Cores>> {
    let on = ON.take()?;
    on.leave(&mut on.lock());
    Some(on)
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
            self.0.take();
        }
    }
    let _back = give().map(Back);
    wait()
}

impl Cores {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The thread calling holds one of them from here on, once one is free.
    fn take(self: &Arc<Self>) {
        let mut state = self.lock();
        state.back += 1;
        while state.free == 0 {
            state = self.freed.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        state.back -= 1;
        self.held(&mut state);
        drop(state);
        ON.set(Some(self.clone()));
    }

    /// One more of them is held.
    fn held(&self, state: &mut State) {
        state.free -= 1;
        state.most = state.most.max(self.size - state.free);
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
            self.held(state);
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
    /// A scheduler of the groups of cores `driven` says, for the units named `units`; `deterministic`:
    /// tasks run only in its rounds ([`Scheduler::round`]).
    pub(crate) fn new<'a>(driven: Driven, units: impl Iterator<Item = &'a String>, deterministic: bool) -> Scheduler {
        let mut of = HashMap::new();
        for (name, &group) in units.zip(&driven.of) {
            of.entry(name.clone()).or_insert(group);
        }
        let group = |c: crate::topology::Cores| {
            let state = Mutex::new(State { free: c.size, ..State::default() });
            let (calls, called, freed) = (Mutex::default(), Condvar::new(), Condvar::new());
            Arc::new(Cores { units: c.units, size: c.size, deterministic, calls, state, called, freed })
        };
        Scheduler { groups: driven.groups.into_iter().map(group).collect(), of, default: driven.default, deterministic }
    }

    /// The group of cores running the work of unit `unit` (none: of the default one).
    pub(crate) fn group(&self, unit: Option<&str>) -> usize {
        unit.and_then(|u| self.of.get(u)).copied().unwrap_or(self.default)
    }

    /// Where the calls of node `node`, on unit `unit`, run; `callers`: it is of the caller's part.
    pub(crate) fn placed(&self, node: &str, unit: Option<&str>, callers: bool) -> Placed {
        let group = self.group(unit);
        let cores = self.groups[group].clone();
        let calls = cores.calls.lock().unwrap_or_else(|e| e.into_inner()).entry(node.into()).or_default().clone();
        Placed { cores, calls, callers: callers && group == self.default }
    }

    /// What each group with a unit ran so far.
    pub(crate) fn ran_on(&self) -> Vec<RanOn> {
        let ran = |c: &Arc<Cores>| {
            let calls = c.calls.lock().unwrap_or_else(|e| e.into_inner());
            let calls = calls.iter().map(|(n, k)| (n.clone(), k.load(Ordering::Relaxed))).filter(|c| c.1 > 0).collect();
            RanOn { units: c.units.clone(), cores: c.size, at_once: c.lock().most, calls }
        };
        self.groups.iter().filter(|c| !c.units.is_empty()).map(ran).collect()
    }

    /// Sees that a thread is there to step `task`; why there is none otherwise.
    pub(crate) fn staffed(&self, task: &Task) -> Result<(), String> {
        let cores = &self.groups[task.home];
        let mut state = cores.lock();
        match self.deterministic || state.threads > 0 || cores.start(&mut state) {
            true => Ok(()),
            false => Err("no thread to run it could start".into()),
        }
    }

    /// Something changed for `work`: it is ready to step.
    pub(crate) fn rouse(&self, work: Arc<dyn Work>) {
        if self.deterministic {
            return;
        }
        let cores = &self.groups[work.task().home];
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
        // Nothing else holds two groups' states at once.
        let _states: Vec<_> = self.groups.iter().map(|c| c.lock()).collect();
        self.deterministic || tasks.all(|t| t.at() == At::Idle)
    }

    /// Deterministic: runs each of `works` once at most, in their order, those that wait for
    /// another's run after it, until none left can run. With threads of its own, nothing.
    pub(crate) fn round(&self, mut works: Vec<&dyn Work>) {
        if !self.deterministic {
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
        for cores in &self.groups {
            let left = {
                let mut state = cores.lock();
                state.closed = true;
                std::mem::take(&mut state.ready)
            };
            cores.called.notify_all();
            drop(left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::AtomicUsize, mpsc};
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

    /// One group of `cores` cores.
    fn on(cores: usize) -> Scheduler {
        let groups = vec![crate::topology::Cores { units: vec![], size: cores }];
        Scheduler::new(Driven { groups, of: vec![], default: 0, refused: vec![] }, [].into_iter(), false)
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
        let scheduler = on(2);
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
        assert!(scheduler.groups[0].lock().threads <= 2);
    }

    /// On one core, a step waiting for what another task does leaves it the core.
    #[test]
    fn a_step_that_waits_leaves_its_core() {
        let scheduler = on(1);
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
