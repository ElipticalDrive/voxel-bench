//! What is asked of the library's APIs on a thread of its own: the builds they keep on disk
//! (with them the data nodes keep), and the names of the devices they reach.
use std::{
    sync::mpsc::{Receiver, TryRecvError, channel},
    time::{Duration, Instant},
};

use mr_core::{BUILDS_LIMIT, Cache, DATA_LIMIT, Library, kept_limit, on_disk::DATA};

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

/// What one API, or the system of nodes' data, keeps on disk.
#[derive(Clone, Debug, PartialEq)]
pub enum Keeps {
    /// It keeps none; why.
    None(&'static str),
    Files { files: usize, bytes: u64, at: String },
    /// Why it could not be looked at.
    Unknown(String),
}

impl Keeps {
    fn of(cache: &Cache) -> Keeps {
        match cache {
            Cache::None(why) => Keeps::None(why),
            Cache::Kept { list, .. } => match list() {
                Ok(k) => Keeps::Files { files: k.files.len(), bytes: k.bytes(), at: k.at.display().to_string() },
                Err(e) => Keeps::Unknown(e),
            },
        }
    }

    pub fn bytes(&self) -> u64 {
        if let Keeps::Files { bytes, .. } = self { *bytes } else { 0 }
    }
}

/// What every API keeps on disk of its builds, and nodes of their data, each with the most all of
/// it may take together, in bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    pub limit: Result<u64, String>,
    pub apis: Vec<(&'static str, Keeps)>,
    pub data_limit: Result<u64, String>,
    pub data: Keeps,
}

impl Disk {
    pub fn of(lib: &Library) -> Disk {
        Disk {
            limit: kept_limit(BUILDS_LIMIT),
            apis: lib.apis().iter().map(|(n, d)| (*n, Keeps::of(&d.cache))).collect(),
            data_limit: kept_limit(DATA_LIMIT),
            data: Keeps::of(&DATA),
        }
    }

    /// All builds together.
    pub fn bytes(&self) -> u64 {
        self.apis.iter().map(|a| a.1.bytes()).sum()
    }
}

/// Removes every build kept on disk; what is said of each API that keeps some.
pub fn clear(lib: &Library) -> Vec<String> {
    lib.apis().iter().filter_map(|(api, decl)| cleared(api, "builds", &decl.cache)).collect()
}

/// Removes all data nodes keep on disk; what is said of it.
pub fn clear_data() -> Vec<String> {
    cleared("data", "files", &DATA).into_iter().collect()
}

/// Removes all `cache` keeps, `what` of `name`; what is said of it, if it keeps any.
fn cleared(name: &str, what: &str, cache: &Cache) -> Option<String> {
    let Cache::Kept { clear, .. } = cache else { return None };
    Some(match clear() {
        Ok(k) => format!("{name}: removed {} kept {what}, {}", k.files.len(), size(k.bytes())),
        Err(e) => format!("{name}: the kept {what} are not removed: {e}"),
    })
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
