//! Devices kept open across programs. What a program opens closes with it (a device's driver
//! may work on threads of its own, and one at work when the process runs its exit handlers
//! crashes it), but opening a device can cost a tenth of a second or more. Whoever makes many
//! programs one after another holds a [`Keep`] for that span: every back end opened while one
//! lives is held until the last is dropped, so the programs of the span find their devices
//! open. Dropped before the process ends, it leaves nothing open.
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use crate::backend::Backend;

/// The keeps alive and, while there are any, one back end per device and API opened.
struct Holding {
    keeps: usize,
    backends: BTreeMap<(&'static str, &'static str), Arc<dyn Backend>>,
}

static HOLDING: Mutex<Holding> = Mutex::new(Holding { keeps: 0, backends: BTreeMap::new() });

fn holding() -> MutexGuard<'static, Holding> {
    HOLDING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// While any lives, the devices programs open stay open after them (module doc). Keeps may
/// overlap, on any threads; the devices close with the last of them (or the last program
/// holding them, if later).
#[must_use = "devices are kept only while it lives"]
pub struct Keep(());

impl Keep {
    /// A keep, alive until dropped.
    pub fn new() -> Keep {
        holding().keeps += 1;
        Keep(())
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
            if k.keeps == 0 { std::mem::take(&mut k.backends) } else { BTreeMap::new() }
        };
        // Closed outside the lock: closing a device may wait for its driver.
        drop(gone);
    }
}

/// `backend`, just opened on `device` for `api`: held while any keep lives.
pub(super) fn opened(device: &'static str, api: &'static str, backend: &Arc<dyn Backend>) {
    let mut k = holding();
    if k.keeps > 0 {
        k.backends.entry((device, api)).or_insert_with(|| backend.clone());
    }
}
