//! Features of the system itself: what it does of its own accord while a program runs, whatever
//! the values it moves. Such a feature concerns no kind of information ([`crate::Kind`]), so no
//! edge asks for it, no component supports it and no type holds a part for it: the system
//! declares it once ([`OF_SYSTEM`]), and every input node whose type states features
//! ([`crate::Parts::stated`]: a view) requests it by a knob of its name, as it requests those
//! (`input view : T NAME=0`), read by nothing or not.
//!
//! The request is of the whole program, the caller's part and its producers alike: requested
//! while any view requests it, and as it is where nothing is said ([`SystemFeature::default`])
//! where the structure has no view. The parts share one [`Requests`], read as each run begins, so
//! setting the knob ([`crate::Program::set_knob`]) compiles nothing and what runs goes on. A far
//! machine's program is told with the shots asked of it ([`crate::far`]).
use std::sync::{Mutex, MutexGuard, PoisonError, atomic::{AtomicBool, Ordering::SeqCst}};

use crate::{BuiltStructure, Library, compile::Invalid, renderer::Knob};

/// A feature of the system itself (see the module's text).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemFeature {
    /// The feature's name: its knob's at a view.
    pub name: &'static str,
    /// What the feature is.
    pub doc: &'static str,
    /// Whether a view saying nothing of it requests it.
    pub default: bool,
}

/// Every feature of the system.
pub const OF_SYSTEM: &[SystemFeature] = &[crate::compile::SKIP_UNCHANGED];

/// The feature of the system named `name`.
pub fn of_system(name: &str) -> Option<&'static SystemFeature> {
    OF_SYSTEM.iter().find(|f| f.name == name)
}

/// The features of the system the views of a program request, shared by its parts.
#[derive(Debug)]
pub(crate) struct Requests {
    /// Per view, whether it requests each of [`OF_SYSTEM`].
    views: Mutex<Vec<(String, Vec<bool>)>>,
    /// Whether each of [`OF_SYSTEM`] is requested.
    asked: Vec<AtomicBool>,
}

impl Default for Requests {
    /// Those of a structure with no view.
    fn default() -> Requests {
        Requests { views: Mutex::default(), asked: OF_SYSTEM.iter().map(|f| AtomicBool::new(f.default)).collect() }
    }
}

impl Requests {
    /// What `structure` requests, and what is refused of it.
    pub(crate) fn of(structure: &BuiltStructure, lib: &Library) -> (Requests, Vec<Invalid>) {
        let (out, mut refused) = (Requests::default(), vec![]);
        let views = structure.inputs.iter().filter(|i| !crate::features::stated_by(lib, &i.ty).is_empty());
        let given = views.map(|i| (i.name.clone(), &i.fields));
        // A generator's output states what the input node it feeds would.
        for (view, fields) in given.chain(structure.stated.iter().map(|(end, fields)| (end.to_string(), fields))) {
            out.views().push((view.clone(), OF_SYSTEM.iter().map(|f| f.default).collect()));
            for (name, value) in fields {
                refused.extend(out.set(&view, name, *value).and_then(Result::err).map(|e| Invalid::new(&view, e)));
            }
        }
        out.join();
        (out, refused)
    }

    fn views(&self) -> MutexGuard<'_, Vec<(String, Vec<bool>)>> {
        self.views.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Requested is what any view requests.
    fn join(&self) {
        let views = self.views();
        for (k, f) in OF_SYSTEM.iter().enumerate() {
            let asked = if views.is_empty() { f.default } else { views.iter().any(|v| v.1[k]) };
            self.asked[k].store(asked, SeqCst);
        }
    }

    /// Whether `feature` is requested now.
    pub(crate) fn ask(&self, feature: &SystemFeature) -> bool {
        OF_SYSTEM.iter().position(|f| f == feature).is_some_and(|k| self.asked[k].load(SeqCst))
    }

    /// Knob `name` of view `view` set to `value`, from each part's next run on; `None` where
    /// `view` is no view or `name` no feature of the system.
    pub(crate) fn set(&self, view: &str, name: &str, value: f64) -> Option<Result<(), String>> {
        let k = OF_SYSTEM.iter().position(|f| f.name == name)?;
        self.views().iter().find(|v| v.0 == view)?;
        if value != 0.0 && value != 1.0 {
            return Some(Err(format!("knob `{name}` requests a feature, 1 (requested) or 0, not {value}")));
        }
        self.views().iter_mut().filter(|v| v.0 == view).for_each(|v| v.1[k] = value == 1.0);
        self.join();
        Some(Ok(()))
    }

    /// Every view's knobs as they are now.
    pub(crate) fn knobs(&self) -> Vec<Knob> {
        let views = self.views();
        let of = |(view, on): &(String, Vec<bool>)| -> Vec<Knob> {
            OF_SYSTEM.iter().zip(on).map(|(f, &on)| (view.clone(), f.name.into(), f64::from(u8::from(on)))).collect()
        };
        views.iter().flat_map(of).collect()
    }
}
