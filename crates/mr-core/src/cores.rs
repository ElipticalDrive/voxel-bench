//! The machine's cores as tokens shared by every process of the user: a thread holds one while
//! it does a piece of work, so the work done at once by all the threads of all the processes
//! asking (several tests of a binary, several binaries, several checkouts checking) stays
//! within the cores, the rest waiting without spinning. Within the process the threads are those
//! of one group of cores ([`crate::scheduler`]), the pool's: a program's units stating no cores
//! run on the machine's.
//!
//! A thread waiting for a token holds no core of the group, and one waiting for a core may hold a
//! token: always in this order, so neither waits for the other.
//!
//! A token is a lock on one of the files `0.lock`.. of a directory (`mr-cores` in the runtime
//! directory, else the temporary one), one file per core. Where the directory cannot be made
//! nothing is shared: every token is given at once.

use std::cell::RefCell;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use crate::scheduler::{Group, waiting};

/// How long a thread waits for a core token before it says what it waits for, once.
const WAITED: std::time::Duration = std::time::Duration::from_secs(30);

/// A pool of tokens: the files of a directory, one per token; and the group of as many cores
/// whose threads do the work.
#[derive(Debug)]
pub struct Pool {
    dir: Option<PathBuf>,
    size: usize,
    next: AtomicUsize,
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
        Pool { dir, size, next: AtomicUsize::new(0), group: Group::new(name, size) }
    }

    /// The group of its cores.
    pub(crate) fn group(&self) -> &Arc<Group> {
        &self.group
    }

    /// The number of tokens.
    pub fn size(&self) -> usize {
        self.size
    }

    /// A token: the first free one, else, waiting, the first to come free. The threads waiting,
    /// of every process, queue on one more file (`wait.lock`), blocked in the system; the first
    /// of them looks for a free token every millisecond, so a token given back anywhere is taken
    /// at once and no other thread spins. A thread waiting gives up the core it holds.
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
            let began = std::time::Instant::now();
            let mut said = false;
            let _queue = open("wait.lock").ok().filter(|q| q.lock().is_ok());
            loop {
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
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        };
        let found = free(&slots).unwrap_or_else(|| waiting(wait));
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

/// Gives back the token the thread holds when dropped (also on a panic).
struct GiveBack;

impl Drop for GiveBack {
    fn drop(&mut self) {
        HELD.take();
    }
}
