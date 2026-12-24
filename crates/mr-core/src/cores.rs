//! The machine's cores as tokens shared by every process of the user: a thread holds one while
//! it does a piece of work, so the work done at once by all the threads of all the processes
//! asking (several tests of a binary, several binaries, several checkouts checking) stays
//! within the cores, the rest waiting without spinning. Within the process the threads are those
//! of one group of cores ([`crate::scheduler`]), the pool's: a program's units stating no cores
//! run on the machine's.
//!
//! Turns are shared among processes, not threads: of each process one thread at a time looks for
//! a token come free, its others wait behind it.
//!
//! A thread waiting for a token holds no core of the group, and one waiting for a core may hold a
//! token: always in this order, so neither waits for the other.
//!
//! A token is a lock on one of the files `0.lock`.. of a directory (`mr-cores` in the runtime
//! directory, else the temporary one), one file per core. Where the directory cannot be made
//! nothing is shared: every token is given at once.

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::scheduler::{Group, waiting};

/// How long a thread waits for a core token before it says what it waits for, once.
const WAITED: Duration = Duration::from_secs(30);

/// How long the waiting thread of a process sleeps between looking for a free token.
const PAUSE: Duration = Duration::from_millis(1);

/// How long after a thread got its token by waiting it takes one again at once, others of its
/// process waiting or not; after that it waits behind them.
const SLICE: Duration = Duration::from_millis(25);

/// The waiting thread looks whether another process waits at its first look for a token and then
/// at every so many.
const OTHERS: u32 = 4;

/// A pool of tokens: the files of a directory, one per token; and the group of as many cores
/// whose threads do the work.
#[derive(Debug)]
pub struct Pool {
    dir: Option<PathBuf>,
    size: usize,
    next: AtomicUsize,
    /// Held by the one thread of those waiting that looks for a free token.
    queue: Mutex<()>,
    /// The threads waiting.
    waiters: AtomicUsize,
    /// Whether the thread looking last saw no other process waiting.
    alone: AtomicBool,
    group: Arc<Group>,
}

/// A token taken from a [`Pool`], given back when dropped.
#[derive(Debug)]
pub struct Token {
    /// The locked file (none where the pool shares nothing).
    _file: Option<File>,
    pool: Arc<Pool>,
}

thread_local! {
    /// The token the thread holds while it does a piece of work for [`Pool::run`].
    static HELD: RefCell<Option<Token>> = const { RefCell::new(None) };
    /// When the thread last got a token by waiting.
    static TURN: Cell<Option<Instant>> = const { Cell::new(None) };
}

impl Pool {
    /// The pool of the machine's cores, shared by every process of the user: as many tokens as
    /// the machine runs threads at once, or `MR_CORES` (0: a pool of so many sharing nothing,
    /// every token given at once).
    pub fn machine() -> Arc<Pool> {
        static MACHINE: OnceLock<Arc<Pool>> = OnceLock::new();
        MACHINE
            .get_or_init(|| {
                let at = std::env::var_os("XDG_RUNTIME_DIR");
                let at = at.map_or_else(std::env::temp_dir, PathBuf::from);
                let cores = std::thread::available_parallelism().map_or(1, usize::from);
                match std::env::var("MR_CORES").ok().and_then(|n| n.parse().ok()) {
                    Some(0) => Arc::new(Pool::of(None, cores, "mr-cores")),
                    n => Arc::new(Pool::at(&at.join("mr-cores"), n.unwrap_or(cores))),
                }
            })
            .clone()
    }

    /// A pool of `size` tokens in the directory `dir` (made if missing; where it cannot be,
    /// one sharing nothing).
    pub fn at(dir: &Path, size: usize) -> Pool {
        let name = dir.file_name().map_or("".into(), |n| n.to_string_lossy());
        Pool::of(std::fs::create_dir_all(dir).ok().map(|()| dir.to_path_buf()), size.max(1), &name)
    }

    /// A pool of `size` tokens in `dir`, its threads called `name`.
    fn of(dir: Option<PathBuf>, size: usize, name: &str) -> Pool {
        let (next, waiters) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let (queue, alone) = (Mutex::new(()), AtomicBool::new(false));
        Pool { dir, size, next, queue, waiters, alone, group: Group::new(name, size) }
    }

    /// The group of its cores.
    pub(crate) fn group(&self) -> &Arc<Group> {
        &self.group
    }

    /// The number of tokens.
    pub fn size(&self) -> usize {
        self.size
    }

    /// A token: the first free one, else, waiting, one come free. The threads waiting queue on a
    /// lock of the pool's own, and the first of them looks for a free token every millisecond. So
    /// each process asks as one, however many of its threads wait. A thread giving back a token
    /// would take it again before any waiting thread looks, leaving the other processes none, and
    /// a token left free until one looks is idle meanwhile. So while threads of the pool wait, a
    /// thread takes one at once only where no other process waits, or for 25 ms after it got one
    /// by waiting; then it queues behind them. A process waiting holds a shared lock on the file
    /// `waiting` of the directory, by which the others know of it. A thread waiting gives up the
    /// core it holds.
    pub fn take(self: &Arc<Self>) -> Token {
        let token = |file| Token { _file: file, pool: self.clone() };
        let Some(dir) = &self.dir else { return token(None) };
        let open = |name: &str| {
            File::options().create(true).truncate(false).write(true).open(dir.join(name))
        };
        let slots: Result<Vec<File>, _> =
            (0..self.size).map(|k| open(&format!("{k}.lock"))).collect();
        let Ok(mut slots) = slots else { return token(None) };
        let first = self.next.fetch_add(1, Ordering::Relaxed);
        let n = slots.len();
        let free =
            |slots: &[File]| (0..n).map(|k| (first + k) % n).find(|&k| slots[k].try_lock().is_ok());
        let wait = || {
            let began = Instant::now();
            let mut said = false;
            self.waiters.fetch_add(1, Ordering::SeqCst);
            let _waiter = Waiter(&self.waiters);
            // A panic of a waiter before leaves nothing to repair.
            let _queue = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
            let mark = open("waiting");
            let mut look = 0u32;
            loop {
                // Every waiting process holds the mark shared: exclusive, it is this one's alone.
                if let Ok(m) = &mark
                    && look.is_multiple_of(OTHERS)
                {
                    let _ = m.unlock();
                    self.alone.store(m.try_lock().is_ok(), Ordering::SeqCst);
                    let _ = m.unlock();
                    let _ = m.lock_shared();
                }
                if let Some(k) = free(&slots) {
                    return k;
                }
                if !said && began.elapsed() >= WAITED {
                    said = true;
                    eprintln!(
                        "cores: process {} waits for one of the {} core tokens in {} (held by \
                         checks of other worktrees or sessions), for {} s so far",
                        std::process::id(),
                        n,
                        dir.display(),
                        WAITED.as_secs()
                    );
                }
                look = look.wrapping_add(1);
                std::thread::sleep(PAUSE);
            }
        };
        let may = self.waiters.load(Ordering::SeqCst) == 0
            || self.alone.load(Ordering::SeqCst)
            || TURN.get().is_some_and(|t| t.elapsed() < SLICE);
        let found = may.then(|| free(&slots)).flatten().unwrap_or_else(|| {
            let k = waiting(wait);
            TURN.set(Some(Instant::now()));
            k
        });
        token(Some(slots.swap_remove(found)))
    }

    /// `f()` holding a token of this pool. A thread already holding one (doing a piece of work
    /// of [`Pool::run`] or [`crate::check::each_at_once`]) runs `f` in it.
    pub fn run<R>(self: &Arc<Self>, f: impl FnOnce() -> R) -> R {
        if HELD.with_borrow(Option::is_some) {
            return f();
        }
        HELD.set(Some(self.take()));
        let _give_back = GiveBack;
        f()
    }

    /// `f()` holding no token: the one the thread holds, if any, given back meanwhile and taken
    /// again after, so a thread waiting for others' work leaves them its core.
    pub fn waiting<R>(f: impl FnOnce() -> R) -> R {
        let pool = HELD.take().map(|t| t.pool.clone());
        let r = f();
        if let Some(pool) = pool {
            HELD.set(Some(pool.take()));
        }
        r
    }
}

/// Counts its thread out of the waiting ones when dropped (also on a panic).
struct Waiter<'a>(&'a AtomicUsize);

impl Drop for Waiter<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Gives back the token the thread holds when dropped (also on a panic).
struct GiveBack;

impl Drop for GiveBack {
    fn drop(&mut self) {
        HELD.take();
    }
}
