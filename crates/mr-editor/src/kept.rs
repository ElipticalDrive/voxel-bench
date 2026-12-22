//! What is asked of the library's APIs on a thread of its own: the builds they keep on disk,
//! and the names of the devices they reach.
use std::{
    sync::mpsc::{Receiver, TryRecvError, channel},
    time::{Duration, Instant},
};

use mr_core::{Cache, Library, kept_limit};

use crate::session::Leaving;

/// Something asked, answered by a thread.
pub struct Asked<T> {
    answer: Option<Receiver<T>>,
    now: Option<T>,
    looked: Option<Instant>,
}

impl<T> Default for Asked<T> {
    fn default() -> Asked<T> {
        Asked { answer: None, now: None, looked: None }
    }
}

impl<T: Send + 'static> Asked<T> {
    /// Asks, unless an answer is under way or the last is not older than `every` (`None`: any
    /// answer will do).
    pub fn ask(&mut self, every: Option<Duration>, leaving: &Leaving, work: impl FnOnce() -> T + Send + 'static) {
        let fresh = self.looked.is_some_and(|t| every.is_none_or(|e| t.elapsed() < e));
        if self.answer.is_none() && !fresh {
            self.looked = Some(Instant::now());
            let (tell, answer) = channel();
            leaving.spawn(move || drop(tell.send(work())));
            self.answer = Some(answer);
        }
    }

    /// The last answer, the one that has come since taken.
    pub fn take(&mut self) -> Option<&T> {
        match self.answer.as_ref().map(|a| a.try_recv()) {
            None | Some(Err(TryRecvError::Empty)) => {}
            Some(Ok(now)) => (self.now, self.answer) = (Some(now), None),
            Some(Err(TryRecvError::Disconnected)) => self.answer = None,
        }
        self.now.as_ref()
    }

    /// The answer, once.
    pub(crate) fn once(&mut self) -> Option<T> {
        self.take();
        self.now.take()
    }

    /// The last answer taken.
    pub fn now(&self) -> Option<&T> {
        self.now.as_ref()
    }

    /// The last answer is out of date.
    pub(crate) fn stale(&mut self) {
        self.looked = None;
    }
}

/// What one API keeps on disk.
#[derive(Clone, Debug, PartialEq)]
pub enum Keeps {
    /// It keeps none; why.
    None(&'static str),
    Builds { builds: usize, bytes: u64, at: String },
    /// Why it could not be looked at.
    Unknown(String),
}

/// What every API keeps on disk, and the most all may take together, in bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    pub limit: Result<u64, String>,
    pub apis: Vec<(&'static str, Keeps)>,
}

impl Disk {
    pub fn of(lib: &Library) -> Disk {
        let keeps = |cache: &Cache| match cache {
            Cache::None(why) => Keeps::None(why),
            Cache::Kept { list, .. } => match list() {
                Ok(k) => Keeps::Builds { builds: k.builds.len(), bytes: k.bytes(), at: k.at.display().to_string() },
                Err(e) => Keeps::Unknown(e),
            },
        };
        Disk { limit: kept_limit(), apis: lib.apis().iter().map(|(n, d)| (*n, keeps(&d.cache))).collect() }
    }

    /// All of them together.
    pub fn bytes(&self) -> u64 {
        let of = |k: &Keeps| if let Keeps::Builds { bytes, .. } = k { *bytes } else { 0 };
        self.apis.iter().map(|a| of(&a.1)).sum()
    }
}

/// Removes every build kept on disk; what is said of each API that keeps some.
pub fn clear(lib: &Library) -> Vec<String> {
    let removed = |(api, decl): &(&'static str, mr_core::ApiDecl)| match decl.cache {
        Cache::None(_) => None,
        Cache::Kept { clear, .. } => Some(match clear() {
            Ok(k) => format!("{api}: removed {} kept builds, {}", k.builds.len(), size(k.bytes())),
            Err(e) => format!("{api}: the kept builds are not removed: {e}"),
        }),
    };
    lib.apis().iter().filter_map(removed).collect()
}

/// Per device slot an API reaches here, the device's own name (empty: it has none) or why its
/// back end does not open.
pub(crate) type Names = Vec<(&'static str, &'static str, Result<String, String>)>;

pub fn names(lib: &Library) -> Names {
    let of = |(api, decl): &(&'static str, mr_core::ApiDecl)| {
        let named = |device| (decl.open)(device).map(|b| b.device_name());
        let each = (decl.reaches)().into_iter().map(|r| (*api, r.device, named(r.device)));
        each.collect::<Vec<_>>()
    };
    lib.apis().iter().flat_map(of).collect()
}

/// A number of bytes, in words.
pub fn size(bytes: u64) -> String {
    let units = [("GB", 1e9), ("MB", 1e6), ("kB", 1e3)];
    match units.iter().find(|u| bytes as f64 >= u.1) {
        Some((unit, n)) => format!("{:.1} {unit}", bytes as f64 / n),
        None => format!("{bytes} B"),
    }
}
