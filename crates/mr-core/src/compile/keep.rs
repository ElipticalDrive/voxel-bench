//! Devices kept open across programs. What a program opens closes with it (a device's driver
//! may work on threads of its own, and one at work when the process runs its exit handlers
//! crashes it), but opening a device can cost a tenth of a second or more. Whoever makes many
//! programs one after another holds a [`Keep`] for that span: every back end opened while one
//! lives is held until the last is dropped, so the programs of the span find their devices
//! open. Dropped before the process ends, it leaves nothing open.
//!
//! Where `MR_OPENS` names a file, each back end of a device that is not native opened by a
//! thread holding no keep, while no other back end that thread opened of that device and API is
//! alive (an opening of the device, were the thread alone), appends a line to it: the thread's
//! name (a test's, under the test harness), a tab, its id, a tab, the device and the API.
//! Counted per thread, other threads' keeps and programs, which hold the device only by chance,
//! hide none. `scripts/check.py` counts them per test and reports a test opening devices many
//! times: one that should hold a keep.
use std::{
    cell::RefCell,
    collections::BTreeMap,
    io::Write,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    thread::ThreadId,
};

use crate::backend::Backend;

/// A device and an API.
type Key = (&'static str, &'static str);

/// The keeps alive, also per thread that took them, and, while there are any, one back end per
/// device and API opened.
struct Holding {
    keeps: usize,
    taken: Vec<(ThreadId, usize)>,
    backends: BTreeMap<Key, Arc<dyn Backend>>,
}

static HOLDING: Mutex<Holding> =
    Mutex::new(Holding { keeps: 0, taken: Vec::new(), backends: BTreeMap::new() });

fn holding() -> MutexGuard<'static, Holding> {
    HOLDING.lock().unwrap_or_else(PoisonError::into_inner)
}

thread_local! {
    /// The back ends this thread opened that may be alive, per device and API.
    static MINE: RefCell<BTreeMap<Key, Vec<Weak<dyn Backend>>>> = const { RefCell::new(BTreeMap::new()) };
}

/// While any lives, the devices programs open stay open after them (module doc). Keeps may
/// overlap, on any threads; the devices close with the last of them (or the last program
/// holding them, if later).
#[must_use = "devices are kept only while it lives"]
pub struct Keep(ThreadId);

impl Keep {
    /// A keep, alive until dropped.
    pub fn new() -> Keep {
        let id = std::thread::current().id();
        let mut k = holding();
        k.keeps += 1;
        match k.taken.iter_mut().find(|t| t.0 == id) {
            Some(t) => t.1 += 1,
            None => k.taken.push((id, 1)),
        }
        Keep(id)
    }
}

impl Keep {
    /// Lets go of the devices held for the keeps alive: programs still working hold theirs until
    /// they end, programs made later open devices anew, and the keeps go on. A driver's host
    /// memory per device (a software one's) is freed once the last program on it ends, though
    /// keeps live on.
    pub(crate) fn recycle() {
        let gone = std::mem::take(&mut holding().backends);
        // Closed outside the lock: closing a device may wait for its driver.
        drop(gone);
    }
}

impl Default for Keep {
    fn default() -> Keep {
        Keep::new()
    }
}

impl Drop for Keep {
    fn drop(&mut self) {
        let gone = {
            let mut k = holding();
            k.keeps -= 1;
            if let Some(t) = k.taken.iter_mut().find(|t| t.0 == self.0) {
                t.1 -= 1;
            }
            k.taken.retain(|t| t.1 > 0);
            if k.keeps == 0 { std::mem::take(&mut k.backends) } else { BTreeMap::new() }
        };
        // Closed outside the lock: closing a device may wait for its driver.
        drop(gone);
    }
}

/// `backend`, just opened on `device` for `api` (`native`: an API of the host's): held while
/// any keep lives; written down where `MR_OPENS` asks, if it counts (module doc).
pub(super) fn opened(
    device: &'static str,
    api: &'static str,
    native: bool,
    backend: &Arc<dyn Backend>,
) {
    let mut k = holding();
    if k.keeps > 0 {
        k.backends.entry((device, api)).or_insert_with(|| backend.clone());
    }
    let thread = std::thread::current();
    let kept = k.taken.iter().any(|t| t.0 == thread.id());
    let anew = MINE.with_borrow_mut(|mine| {
        let alive = mine.entry((device, api)).or_default();
        alive.retain(|b| b.strong_count() > 0);
        let anew = alive.is_empty();
        alive.push(Arc::downgrade(backend));
        anew
    });
    if anew && !kept && !native && let Some(path) = std::env::var_os("MR_OPENS") {
        // Written under the lock, so lines of several threads do not mix.
        let (name, id) = (thread.name().unwrap_or(""), thread.id());
        let file = std::fs::OpenOptions::new().create(true).append(true).open(path);
        let _ = file.and_then(|mut f| writeln!(f, "{name}\t{id:?}\t{device} {api}"));
    }
}
