//! The scheduler of a program: what runs when, and on which of its units' cores.
//!
//! What it runs are tasks ([`Work`]): the parts a structure falls into at its asynchronous edges
//! ([`crate::asynchronous`]). A task is roused when something changed for it (a value came or
//! was taken, the caller set something); it then does one step on a core of its unit, which
//! looks whether what it needs is there, and is ready again for as long as its steps do
//! something. No task has a thread of its own: as many threads as the unit has cores, at most,
//! run the ready ones, oldest first, a thread started only where a task is ready, a core free
//! and no thread idle.
//!
//! Every unit's work runs on one group of cores ([`crate::topology`]: its own, or those of the
//! unit driving it), each group ([`Group`]) scheduled by itself, all by the same rules. The whole
//! CPU is one group in the process ([`crate::cores::Pool::machine`]), whichever programs' units
//! run on it; what a program ran on a group is counted for itself ([`Share`]). A task's unit is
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
//! Work that falls into pieces (the members of a work group each on its own part of a value, the
//! checks of many components) runs on the same groups ([`at_once`]): the pieces are offered to
//! the groups they belong on as tasks, and the thread asking does, on a core of theirs, those no
//! other has begun. So no piece needs a thread, none is started for it beyond the group's cores,
//! and a call made inside a piece ends however busy the cores are. Two rules keep a thread that
//! holds a core from waiting on work that needs one: whatever waits for another's work gives its
//! core up ([`waiting`]), and asking a program for values lets what is ready have a turn
//! ([`turn`]).
//!
//! The caller's part is run by the caller, on the thread it asks on, when it asks for values: it
//! is there already, so nothing is handed over and no core is taken for what is on the default
//! unit; a node of it placed on other cores runs on those.
//!
//! Deterministic ([`crate::Options::deterministic`]), it has no threads: roused tasks only stand
//! ready, and each time the caller asked they run on its thread, each once at most, in the order
//! of the structure's parts ([`Scheduler::round`]). So the same inputs give the same order of runs.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, VecDeque},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Condvar, Mutex, MutexGuard, atomic::{AtomicU64, AtomicUsize, Ordering}},
};

use crate::{cores::Pool, topology::{Driven, RanOn, WHOLE}};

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
    /// Whether another thread does what it would where no thread steps it: none is started for
    /// it beyond the cores.
    fn offered(&self) -> bool {
        false
    }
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
    /// The tasks ready to step, oldest first, each with whose it is.
    ready: VecDeque<(Arc<Share>, Arc<dyn Work>)>,
    /// Cores no thread holds.
    free: usize,
    /// Threads with nothing to do, and how many cores were handed to them that none took yet.
    idle: usize,
    handed: usize,
    /// Threads that waited for something and want a core again.
    back: usize,
    /// Threads started, idle ones among them.
    threads: usize,
    /// Nobody can ask it for anything any more: its threads end.
    closed: bool,
}

/// A group of cores, as the threads on it share it.
struct Cores {
    /// What its threads are called.
    name: String,
    size: usize,
    state: Mutex<State>,
    /// A core was handed to an idle thread.
    called: Condvar,
    /// A core is free for a thread that waited.
    freed: Condvar,
}

/// A group of cores and its threads, which end once it is dropped, each after the step it is in.
pub(crate) struct Group(Arc<Cores>);

impl Group {
    /// A group of `size` cores, its threads called `name`; none is started yet.
    pub(crate) fn new(name: &str, size: usize) -> Arc<Group> {
        let state = Mutex::new(State { free: size, ..State::default() });
        let name = name.replace('\0', "");
        Arc::new(Group(Arc::new(Cores { name, size, state, called: Condvar::new(), freed: Condvar::new() })))
    }
}

impl std::fmt::Debug for Group {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Group {{ name: {:?}, size: {} }}", self.0.name, self.0.size)
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        // What is ready holds its group: nothing is.
        self.0.lock().closed = true;
        self.0.called.notify_all();
    }
}

/// What one asker (a program, a call of the checks) runs on a group of cores.
pub(crate) struct Share {
    group: Arc<Group>,
    /// The units whose work it is.
    units: Vec<String>,
    /// It takes no core and no thread: its work runs where the caller asks.
    deterministic: bool,
    /// Per node run on it, how many calls.
    calls: Mutex<BTreeMap<String, Arc<AtomicU64>>>,
    /// The cores held for it now, and the most at once.
    now: AtomicUsize,
    most: AtomicUsize,
}

impl Share {
    /// Of `group`, for the work of `units`.
    fn new(group: Arc<Group>, units: Vec<String>, deterministic: bool) -> Arc<Share> {
        let (now, most) = Default::default();
        Arc::new(Share { group, units, deterministic, calls: Mutex::default(), now, most })
    }

    /// Of `group`, for work of no unit.
    pub(crate) fn of(group: &Arc<Group>) -> Arc<Share> {
        Share::new(group.clone(), vec![], false)
    }

    fn cores(&self) -> &Arc<Cores> {
        &self.group.0
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.cores().lock()
    }

    /// Whether both are of the same cores.
    fn beside(&self, other: &Share) -> bool {
        Arc::ptr_eq(self.cores(), other.cores())
    }

    /// The core the thread calling holds is held for it from here on.
    fn enter(self: Arc<Self>) {
        self.most.fetch_max(self.now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        ON.set(Some(self));
    }

    /// Runs `run` on a core of it: the one the thread holds, or else one it takes for as long,
    /// giving up the one it holds.
    fn hold<T>(self: &Arc<Self>, run: impl FnOnce() -> T) -> T {
        /// Gives the core back when dropped and takes one of those before, on a panic too.
        struct Back {
            from: Option<Arc<Share>>,
            here: bool,
        }
        impl Drop for Back {
            fn drop(&mut self) {
                let on = exit().expect("held since");
                if !self.here {
                    on.cores().leave(&mut on.lock());
                }
                if let Some(from) = self.from.take() {
                    if !self.here {
                        from.cores().take();
                    }
                    from.enter();
                }
            }
        }
        if self.deterministic || ON.with_borrow(|on| on.as_ref().is_some_and(|on| Arc::ptr_eq(on, self))) {
            return run();
        }
        let from = exit();
        let here = from.as_ref().is_some_and(|f| f.beside(self));
        if !here {
            if let Some(from) = &from {
                from.cores().leave(&mut from.lock());
            }
            self.cores().take();
        }
        self.clone().enter();
        let _back = Back { from, here };
        run()
    }

    /// Something changed for `work`: it is ready to step.
    fn rouse(self: &Arc<Self>, work: Arc<dyn Work>) {
        let mut state = self.lock();
        match work.task().at() {
            At::Idle => {
                work.task().set(At::Ready);
                state.ready.push_back((self.clone(), work));
                self.cores().dispatch(&mut state);
            }
            At::Stepping => work.task().set(At::Roused),
            At::Ready | At::Roused => {}
        }
    }
}

/// The scheduler of a program (see the module's documentation).
pub(crate) struct Scheduler {
    groups: Vec<Arc<Share>>,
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
    share: Arc<Share>,
    calls: Arc<AtomicU64>,
    /// On the default unit and in the caller's part: the caller's thread is what runs it.
    callers: bool,
}

impl Placed {
    /// Whether both run on the same cores.
    pub(crate) fn beside(&self, other: &Placed) -> bool {
        self.share.beside(&other.share)
    }

    /// The cores it runs on.
    pub(crate) fn share(&self) -> &Arc<Share> {
        &self.share
    }

    /// Runs `run`, `calls` calls of the node's, on a core of its own ([`Share::hold`]).
    pub(crate) fn run<T>(&self, calls: usize, run: impl FnOnce() -> T) -> T {
        if self.callers {
            return run();
        }
        self.calls.fetch_add(calls as u64, Ordering::Relaxed);
        self.share.hold(run)
    }
}

thread_local! {
    /// Whose work this thread does on a core it holds.
    static ON: RefCell<Option<Arc<Share>>> = const { RefCell::new(None) };
    /// The name of the thread that asked for the piece this one does.
    static ASKER: RefCell<Option<Arc<str>>> = const { RefCell::new(None) };
}

/// The core the thread calling holds, if any, is held for nobody from here on; for whom it was.
fn exit() -> Option<Arc<Share>> {
    let on = ON.take()?;
    on.now.fetch_sub(1, Ordering::SeqCst);
    Some(on)
}

/// The name of the thread whose work the thread calling does: the one that asked for the piece it
/// does ([`at_once`]), else its own.
pub(crate) fn asker() -> Arc<str> {
    ASKER.with_borrow(Clone::clone).unwrap_or_else(|| std::thread::current().name().unwrap_or("?").into())
}

/// Runs `wait`, which waits for what no core works on or for another's work: a thread holding a
/// core leaves it to another task meanwhile; on any other thread, `wait` alone.
pub(crate) fn waiting<T>(wait: impl FnOnce() -> T) -> T {
    /// Takes a core again when dropped, on a panic too.
    struct Back(Option<Arc<Share>>);
    impl Drop for Back {
        fn drop(&mut self) {
            if let Some(from) = self.0.take() {
                from.cores().take();
                from.enter();
            }
        }
    }
    let from = exit();
    if let Some(from) = &from {
        from.cores().leave(&mut from.lock());
    }
    let _back = Back(from);
    wait()
}

/// Lets a task that is ready have the core the thread calling holds, for a step: a thread asking
/// again and again for what a task makes never keeps the task from running.
pub(crate) fn turn() {
    waiting(|| ());
}

/// Runs `run` on each of `items`, each on a core of the share it is given with, at once where
/// cores are free, no more than `most` of them; what it gave, in their order. The thread asking
/// does those no other thread has begun, in their order (all of them where the shares are
/// deterministic). A crash in one is raised again here once all have ended, the first's of several.
pub(crate) fn at_once<T: Send, R: Send>(items: Vec<(Arc<Share>, T)>, most: usize, run: impl Fn(T) -> R + Sync) -> Vec<R> {
    let mut lanes: Vec<Lane> = vec![];
    let (mut lane_of, mut given, mut gave) = (vec![], vec![], vec![]);
    for (k, (share, item)) in items.into_iter().enumerate() {
        let lane = lanes.iter().position(|l| Arc::ptr_eq(&l.share, &share)).unwrap_or_else(|| {
            lanes.push(Lane { share, items: vec![], next: AtomicUsize::new(0) });
            lanes.len() - 1
        });
        lanes[lane].items.push(k);
        lane_of.push(lane);
        given.push(Mutex::new(Some(item)));
        gave.push(Mutex::new(None));
    }
    let one = |k: usize| {
        let item = locked(&given[k]).take().expect("begun once");
        let out = catch_unwind(AssertUnwindSafe(|| run(item)));
        *locked(&gave[k]) = Some(out);
    };
    let one: *const (dyn Fn(usize) + Sync) = &one;
    // SAFETY: only the lifetime changes, which a pointer does not hold anyone to (see `Call`).
    let one = unsafe { std::mem::transmute::<*const (dyn Fn(usize) + Sync), *const (dyn Fn(usize) + Sync + 'static)>(one) };
    let left = Mutex::new(lane_of.len());
    let call = Arc::new(Call { lanes, run: one, asker: asker(), left, ended: Condvar::new() });
    // The thread asking does one of the first lane's; every other may have a thread.
    let mut more = most.max(1) - 1;
    for (k, lane) in call.lanes.iter().enumerate().filter(|(_, l)| !l.share.deterministic) {
        let wanted = (lane.items.len() - usize::from(k == 0)).min(lane.share.cores().size).min(more);
        more -= wanted;
        for _ in 0..wanted {
            lane.share.rouse(Arc::new(Offer { task: Task::default(), call: call.clone(), lane: k }));
        }
    }
    for &lane in &lane_of {
        if !call.lanes[lane].begun() {
            call.lanes[lane].share.hold(|| call.next(lane));
        }
    }
    call.join();
    let gave = gave.into_iter().map(|g| g.into_inner().unwrap_or_else(|e| e.into_inner()).expect("ended"));
    let crashed = |crash: Box<dyn std::any::Any + Send>| {
        // Said where it is raised: the thread it came from may be another asker's in what it prints.
        eprintln!("a piece of the work of {} panicked: {}", call.asker, crate::compile::panic_text(&*crash));
        std::panic::resume_unwind(crash)
    };
    gave.map(|g| g.unwrap_or_else(crashed)).collect()
}

fn locked<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|e| e.into_inner())
}

/// The items of a [`Call`] on the cores of one share.
struct Lane {
    share: Arc<Share>,
    items: Vec<usize>,
    /// How many were begun (more where asked for more).
    next: AtomicUsize,
}

impl Lane {
    /// Whether every one was begun.
    fn begun(&self) -> bool {
        self.next.load(Ordering::SeqCst) >= self.items.len()
    }
}

/// One call of [`at_once`]. It may be held (by an offer still among the ready tasks) after the
/// call has returned; what `run` points at is there until then only.
struct Call {
    lanes: Vec<Lane>,
    /// Does the item of that index; it never unwinds.
    run: *const (dyn Fn(usize) + Sync),
    /// Whose work it is.
    asker: Arc<str>,
    /// How many items have not ended.
    left: Mutex<usize>,
    ended: Condvar,
}

// SAFETY: `run` points at what any thread may call (`Sync`); the rest is shared by itself.
unsafe impl Send for Call {}
// SAFETY: as above.
unsafe impl Sync for Call {}

impl Call {
    /// Does the next item of lane `lane`; whether there was one.
    fn next(&self, lane: usize) -> bool {
        let lane = &self.lanes[lane];
        let Some(&k) = lane.items.get(lane.next.fetch_add(1, Ordering::SeqCst)) else { return false };
        let before = ASKER.replace(Some(self.asker.clone()));
        // SAFETY: an item was left to begin, and `at_once` neither returns nor unwinds before
        // every item has begun and ended: what `run` points at is there.
        unsafe { (*self.run)(k) };
        ASKER.set(before);
        let mut left = locked(&self.left);
        *left -= 1;
        if *left == 0 {
            self.ended.notify_all();
        }
        true
    }

    /// Waits until every item has ended, holding no core and no token meanwhile.
    fn join(&self) {
        if *locked(&self.left) == 0 {
            return;
        }
        Pool::waiting(|| {
            waiting(|| {
                let left = self.ended.wait_while(locked(&self.left), |left| *left > 0);
                drop(left.unwrap_or_else(|e| e.into_inner()));
            });
        });
    }
}

/// A [`Call`]'s lane as offered to its cores: each step does one item.
struct Offer {
    task: Task,
    call: Arc<Call>,
    lane: usize,
}

impl Work for Offer {
    fn task(&self) -> &Task {
        &self.task
    }

    fn step(&self) -> Step {
        if self.call.next(self.lane) { Step::Ran } else { Step::Waits }
    }

    fn offered(&self) -> bool {
        true
    }
}

impl Cores {
    fn lock(&self) -> MutexGuard<'_, State> {
        locked(&self.state)
    }

    /// The thread calling holds one of them from here on, once one is free.
    fn take(&self) {
        let mut state = self.lock();
        state.back += 1;
        while state.free == 0 {
            state = self.freed.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        state.back -= 1;
        state.free -= 1;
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
            if state.idle == 0 && !(self.lacks(state) && self.start(state)) {
                // The threads there are take what is ready in turn.
                return;
            }
            state.idle -= 1;
            state.handed += 1;
            state.free -= 1;
            self.called.notify_one();
        }
    }

    /// Whether what is ready needs one thread more: there are fewer than cores, or, those there
    /// are waiting, a task is ready that no other thread does.
    fn lacks(&self, state: &State) -> bool {
        state.threads < self.size || state.ready.iter().filter(|(_, w)| !w.offered()).count() > state.handed
    }

    /// Starts a thread, idle; whether it could.
    fn start(self: &Arc<Self>, state: &mut State) -> bool {
        let cores = self.clone();
        let started = std::thread::Builder::new().name(self.name.clone()).spawn(move || cores.steps()).is_ok();
        state.threads += usize::from(started);
        state.idle += usize::from(started);
        started
    }

    /// A thread of the group: steps the ready tasks while it holds a core, idle until one is
    /// handed to it, until the group is dropped.
    fn steps(self: Arc<Self>) {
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
            // A thread that waited goes on before the next task begins: this core is for it where
            // no free one is. (Leaving it where one is, it would be handed to this thread again.)
            while state.back <= state.free
                && let Some((share, work)) = state.ready.pop_front()
            {
                work.task().set(At::Stepping);
                drop(state);
                share.clone().enter();
                let step = stepped(&*work);
                drop(exit());
                state = self.lock();
                if step != Step::Waits || work.task().at() == At::Roused {
                    work.task().set(At::Ready);
                    state.ready.push_back((share, work));
                } else {
                    work.task().set(At::Idle);
                    // The last hold on it, or on the group, may be this one: what goes with
                    // them needs no lock.
                    drop(state);
                    drop((work, share));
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
    /// A scheduler of the groups of cores `driven` says, all its own, for the units named `units`;
    /// `deterministic`: tasks run only in its rounds ([`Scheduler::round`]).
    pub(crate) fn new<'a>(driven: Driven, units: impl Iterator<Item = &'a String>, deterministic: bool) -> Scheduler {
        let mut of = HashMap::new();
        for (name, &group) in units.zip(&driven.of) {
            of.entry(name.clone()).or_insert(group);
        }
        let share = |c: crate::topology::Cores| Share::new(Group::new(&c.units.join(", "), c.size), c.units, deterministic);
        Scheduler { groups: driven.groups.into_iter().map(share).collect(), of, default: driven.default, deterministic }
    }

    /// The same, the whole CPU being `group`, others' too.
    pub(crate) fn sharing(mut self, group: &Arc<Group>) -> Scheduler {
        let whole = &mut self.groups[WHOLE];
        *whole = Share::new(group.clone(), whole.units.clone(), self.deterministic);
        self
    }

    /// The group of cores running the work of unit `unit` (none: of the default one).
    pub(crate) fn group(&self, unit: Option<&str>) -> usize {
        unit.and_then(|u| self.of.get(u)).copied().unwrap_or(self.default)
    }

    /// Where the calls of node `node`, on unit `unit`, run; `callers`: it is of the caller's part.
    pub(crate) fn placed(&self, node: &str, unit: Option<&str>, callers: bool) -> Placed {
        let group = self.group(unit);
        let share = self.groups[group].clone();
        let calls = locked(&share.calls).entry(node.into()).or_default().clone();
        Placed { share, calls, callers: callers && group == self.default }
    }

    /// The cores its units own together, and the machine's: the operating system shares the
    /// machine's among them where they own more.
    pub(crate) fn owned(&self) -> (usize, usize) {
        let owned = self.groups.iter().skip(WHOLE + 1).map(|c| c.cores().size).sum();
        (owned, self.groups[WHOLE].cores().size)
    }

    /// What each group with a unit ran so far.
    pub(crate) fn ran_on(&self) -> Vec<RanOn> {
        let ran = |c: &Arc<Share>| {
            let calls = locked(&c.calls);
            let calls = calls.iter().map(|(n, k)| (n.clone(), k.load(Ordering::Relaxed))).filter(|c| c.1 > 0).collect();
            RanOn { units: c.units.clone(), cores: c.cores().size, at_once: c.most.load(Ordering::SeqCst), calls }
        };
        self.groups.iter().filter(|c| !c.units.is_empty()).map(ran).collect()
    }

    /// Sees that a thread is there to step `task`; why there is none otherwise.
    pub(crate) fn staffed(&self, task: &Task) -> Result<(), String> {
        let share = &self.groups[task.home];
        let mut state = share.lock();
        match self.deterministic || state.threads > 0 || share.cores().start(&mut state) {
            true => Ok(()),
            false => Err("no thread to run it could start".into()),
        }
    }

    /// Something changed for `work`: it is ready to step.
    pub(crate) fn rouse(&self, work: Arc<dyn Work>) {
        if !self.deterministic {
            self.groups[work.task().home].rouse(work);
        }
    }

    /// Whether none of `tasks` is ready or stepping, seen at one moment: they do nothing until
    /// something from outside them rouses one.
    pub(crate) fn settled<'a>(&self, mut tasks: impl Iterator<Item = &'a Task>) -> bool {
        // Nothing else holds two groups' states at once, and the one others lock so is each one's
        // first.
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

    /// Many threads and tasks giving cores up and taking them again, a core free as often as not,
    /// all end: no thread keeps handing itself a core another waits for.
    #[test]
    fn cores_given_up_and_taken_again_reach_every_thread() {
        let scheduler = on(3);
        let works: Vec<Arc<dyn Work>> = (0..6).map(|_| counted(2000, turn) as Arc<dyn Work>).collect();
        works.iter().for_each(|w| scheduler.rouse(w.clone()));
        let share = scheduler.groups[0].clone();
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| (0..2000).for_each(|_| share.hold(turn)));
            }
        });
        settle(&scheduler, &works);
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
