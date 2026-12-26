//! What the system itself reads while a program runs: features of its own, requested by views,
//! and knobs every node may have ([`crate::model::NODE_KNOBS`]).
//!
//! A feature of the system is what it does of its own accord, whatever the values it moves. Such
//! a feature concerns no kind of information ([`crate::Kind`]), so no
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
//!
//! A knob of the system's at a node is held here too, of the nodes of this machine: no code holds
//! it, so setting it remakes no node and builds nothing, and no part is compiled anew for it. One
//! of a node on a far machine is set there, as any knob of it.
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError, atomic::{AtomicBool, Ordering::SeqCst}};
use std::time::Duration;

use crate::{BuiltStructure, Library, compile::Invalid, model::TIME_LIMIT};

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

/// How long a call may take by the value `value` of [`TIME_LIMIT`], `None` without end; or why
/// it is no such value of node `node`.
fn time_limit(node: &str, value: f64) -> Result<Option<Duration>, String> {
    if !(value.is_finite() && value >= 0.0) {
        return Err(format!("knob `{}` of `{node}` is a number of milliseconds, 0 for no limit, not {value}", TIME_LIMIT.name));
    }
    let ms = TIME_LIMIT.rounded(value);
    Ok((ms > 0.0).then(|| Duration::from_millis(ms as u64)))
}

/// What a program is asked of the system: the features its views request and the system's knobs
/// at its nodes, shared by its parts.
#[derive(Debug)]
pub(crate) struct Requests {
    /// Per view, whether it requests each of [`OF_SYSTEM`].
    views: Mutex<Vec<(String, Vec<bool>)>>,
    /// Whether each of [`OF_SYSTEM`] is requested.
    asked: Vec<AtomicBool>,
    /// Per node of this machine having [`TIME_LIMIT`], how long a call of it may take.
    limits: Mutex<HashMap<String, Option<Duration>>>,
}

impl Default for Requests {
    /// Those of a structure with no view.
    fn default() -> Requests {
        Requests { views: Mutex::default(), asked: OF_SYSTEM.iter().map(|f| AtomicBool::new(f.default)).collect(), limits: Mutex::default() }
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
        for n in &structure.nodes {
            let has = |c| lib.node_knobs(&c).iter().any(|k| k.name == TIME_LIMIT.name);
            if !lib.component(&n.component).is_some_and(has) {
                continue;
            }
            let said = n.knobs.iter().rev().find(|k| k.0 == TIME_LIMIT.name).map_or(TIME_LIMIT.default_value(), |k| k.1);
            let limit = time_limit(&n.id, said).unwrap_or_else(|e| {
                refused.push(Invalid::new(&n.id, e));
                None
            });
            if crate::far::machine_of(structure, &n.id).far().is_none() {
                out.limits().insert(n.id.clone(), limit);
            }
        }
        (out, refused)
    }

    fn views(&self) -> MutexGuard<'_, Vec<(String, Vec<bool>)>> {
        self.views.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn limits(&self) -> MutexGuard<'_, HashMap<String, Option<Duration>>> {
        self.limits.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How long a call of node `node` may take, `None` without end.
    pub(crate) fn time_limit(&self, node: &str) -> Option<Duration> {
        let default = || Some(Duration::from_millis(TIME_LIMIT.default_value() as u64));
        self.limits().get(node).copied().unwrap_or_else(default)
    }

    /// The nodes whose knobs of the system are held here.
    pub(crate) fn nodes(&self) -> HashSet<String> {
        self.limits().keys().cloned().collect()
    }

    /// From each part's next run on, what `other` holds.
    pub(crate) fn follow(&self, other: Requests) {
        *self.limits() = std::mem::take(&mut *other.limits());
        *self.views() = std::mem::take(&mut *other.views());
        self.join();
    }

    /// The nodes of `other` held here too, those not yet, with what `knobs` sets at them.
    pub(crate) fn hold_too(&self, other: Requests, knobs: &[crate::Knob]) {
        for (node, knob, value) in knobs.iter().filter(|k| k.1 == TIME_LIMIT.name) {
            // One of another node is not its.
            let _ = other.set(node, knob, *value);
        }
        let mut limits = self.limits();
        for (node, limit) in std::mem::take(&mut *other.limits()) {
            limits.entry(node).or_insert(limit);
        }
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

    /// Knob `name` of the view or node `view` set to `value`, from each part's next run on; `None`
    /// where `view` is neither, or a node of a far machine, or `name` no feature or knob of the
    /// system.
    pub(crate) fn set(&self, view: &str, name: &str, value: f64) -> Option<Result<(), String>> {
        if name == TIME_LIMIT.name {
            let mut limits = self.limits();
            let limit = limits.get_mut(view)?;
            return Some(time_limit(view, value).map(|l| *limit = l));
        }
        let k = OF_SYSTEM.iter().position(|f| f.name == name)?;
        self.views().iter().find(|v| v.0 == view)?;
        if value != 0.0 && value != 1.0 {
            return Some(Err(format!("knob `{name}` requests a feature, 1 (requested) or 0, not {value}")));
        }
        self.views().iter_mut().filter(|v| v.0 == view).for_each(|v| v.1[k] = value == 1.0);
        self.join();
        Some(Ok(()))
    }
}
