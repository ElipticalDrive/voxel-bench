//! Builds: what one costs, fused code built in the background and swapped in.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::{DynNode, Group, backend::{Backend, Bind, Built, Plan}, model::{Bound, Domain}};
use super::{Program, each_once, engines::Engine, failure::{Invalid, invalid, panic_text}, swap_checks::{Checking, Shown}};

/// The programs alive in this process, and the threads building fused forms of programs dropped.
struct Living {
    programs: usize,
    left: Vec<std::thread::JoinHandle<Apart>>,
}

static LIVING: Mutex<Living> = Mutex::new(Living { programs: 0, left: vec![] });

fn living() -> MutexGuard<'static, Living> {
    LIVING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Held by a program while it is there. A program dropped while its fused form is being built does
/// not wait for the build where another is alive, as where one takes over from it; the last one
/// dropped waits for every build so left: one running past the programs can still be using a device
/// when the process ends and the device's driver is torn down under it.
pub(super) struct Alive;

impl Alive {
    pub(super) fn new() -> Alive {
        living().programs += 1;
        Alive
    }
}

impl Drop for Alive {
    fn drop(&mut self) {
        let left = {
            let mut l = living();
            l.programs -= 1;
            if l.programs == 0 { std::mem::take(&mut l.left) } else { vec![] }
        };
        // Waited for outside the lock.
        for build in left {
            let _ = build.join();
        }
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        if let Some(p) = self.fused_build.take() {
            let mut l = living();
            l.left.retain(|build| !build.is_finished());
            l.left.push(p.thread);
        }
    }
}

crate::wire::wired! {
    /// One build made for the program (at compilation, in the background, for a knob change),
    /// and what it cost.
    #[derive(Clone, Debug, PartialEq)]
    pub struct BuildCost {
        /// `node.function`.
        pub function: String,
        /// The API it was built in.
        pub api: &'static str,
        /// When it was built.
        pub when: BuildWhen,
        /// The wall time the build took.
        pub seconds: f64,
        /// What making it took, as its back end says (compiled, found in a cache), or why it
        /// failed.
        pub how: Result<String, String>,
        /// The size of what it made, as its back end counts it, where it says.
        pub bytes: Option<u64>,
    }
}

/// When a build was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildWhen {
    /// While the structure was compiled, before its first run.
    Compile,
    /// In the background, while the dynamic form ran.
    Background,
    /// For a knob change, its code holding the knob's value.
    Knob,
}

impl std::fmt::Display for BuildCost {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let when = match self.when {
            BuildWhen::Compile => "at compilation",
            BuildWhen::Background => "in the background",
            BuildWhen::Knob => "for a knob change",
        };
        let how = match &self.how {
            Ok(how) => how.clone(),
            Err(why) => format!("failed: {}", why.lines().next().unwrap_or("")),
        };
        write!(f, "{} ({}, {when}): {:.3} s, {how}", self.function, self.api, self.seconds)
    }
}

/// Builds function `f` of node `n` on `backend` (of API `api`), timed.
pub(super) fn build_timed(
    backend: &dyn Backend,
    api: &'static str,
    plan: &Plan,
    (n, f): (usize, usize),
    when: BuildWhen,
) -> (Result<(Built, Vec<Bind>), Invalid>, BuildCost) {
    let start = std::time::Instant::now();
    let made = backend.build(plan, n, f);
    let seconds = start.elapsed().as_secs_f64();
    let how = match &made {
        Ok((built, _)) => Ok(backend.build_note(built)),
        Err(e) => Err(e.reason.clone()),
    };
    let bytes = made.as_ref().ok().and_then(|(built, _)| backend.build_size(built));
    let cost = BuildCost {
        function: plan.name(n, f),
        api,
        when,
        seconds,
        how,
        bytes,
    };
    (made, cost)
}

/// What a run does: the reads fused, the functions in order, the slots the host reads.
pub(super) struct Form {
    pub(super) inline: HashSet<(usize, usize, usize)>,
    pub(super) schedule: Vec<(usize, usize)>,
    pub(super) host_reads: HashSet<usize>,
}

/// What `form` needs built (node, function, engine): code of an API that is not native, or of
/// one that is, for a function with fused reads.
pub(super) fn to_build(plan: &Plan, exec: &[Vec<usize>], engines: &[Engine], form: &Form) -> Vec<(usize, usize, usize)> {
    let wants = |n: usize, f: usize, e: usize| {
        let fused = form.inline.iter().any(|&(m, g, _)| (m, g) == (n, f));
        (!engines[e].facts.native || fused) && plan.nodes[n].decl.functions[f].domain != Domain::Open
    };
    let keys = form.schedule.iter().flat_map(|&(n, f)| exec[n].iter().map(move |&e| (n, f, e)));
    keys.filter(|&(n, f, e)| wants(n, f, e)).collect()
}

/// Builds by the (node, function, engine) they are of, and what each cost.
type BuiltNow = (HashMap<(usize, usize, usize), (Built, Vec<Bind>)>, Vec<BuildCost>);

/// Builds `keys` before the first run.
pub(super) fn build_now(plan: &Plan, engines: &[Engine], keys: Vec<(usize, usize, usize)>) -> Result<BuiltNow, Vec<Invalid>> {
    let (mut built, mut costs, mut errors) = (HashMap::new(), vec![], vec![]);
    for (n, f, e) in keys {
        let (made, cost) = build_timed(&*engines[e].backend, engines[e].api, plan, (n, f), BuildWhen::Compile);
        costs.push(cost);
        match made {
            Ok(b) => {
                built.insert((n, f, e), b);
            }
            Err(e) => errors.push(e),
        }
    }
    if errors.is_empty() { Ok((built, costs)) } else { Err(errors) }
}

/// The nodes whose objects are not of the types the native builds in `built` take (a node made
/// by other than its component's own code: wrapped, substituted), each build asked with its
/// nodes bound alone ([`Group::probing`]).
pub(super) fn unfit<'a>(
    engines: &[Engine],
    dynamic: &mut [Box<dyn DynNode>],
    built: impl IntoIterator<Item = (&'a (usize, usize, usize), &'a (Built, Vec<Bind>))>,
) -> HashSet<usize> {
    let mut unfit = HashSet::new();
    for (&(_, _, e), (b, binds)) in built {
        if !engines[e].facts.native {
            continue;
        }
        let mut objects: Vec<Option<&mut Box<dyn DynNode>>> =
            dynamic.iter_mut().map(Some).collect();
        let bound = binds.iter().map(|b| match *b {
            Bind::State(m, _) => match objects[m].take() {
                Some(o) => Bound::Node(crate::AsAny::as_any_mut(&mut **o)),
                None => Bound::Other,
            },
            _ => Bound::Other,
        });
        let binds_now = bound.collect();
        let (extent, extents) = ([0; 2], vec![]);
        let mut group = Group { binds: binds_now, extent, extents, probe: true, unfit: vec![] };
        // What a back end does beyond its built code (a wrapped one) is no answer: a panic
        // there leaves the build as it is, its failures named when it runs.
        let probe = std::panic::AssertUnwindSafe(|| engines[e].backend.call_built(b, &mut group));
        let _ = std::panic::catch_unwind(probe);
        unfit.extend(group.unfit.iter().filter_map(|&k| match binds[k] {
            Bind::State(m, _) => Some(m),
            _ => None,
        }));
    }
    unfit
}

/// Builds made, by the (node, function, engine) they are of.
pub(super) type Made = Vec<((usize, usize, usize), (Built, Vec<Bind>))>;

/// A build that failed, by the (node, function, engine) it is of; of none where the thread making
/// builds did.
type Failed = Vec<(Option<(usize, usize, usize)>, Invalid)>;

/// The fused form and the builds it waits for, made on a thread of their own.
pub(super) struct FusedBuild {
    form: Form,
    /// Every build the form needs.
    keys: Vec<(usize, usize, usize)>,
    /// Those made or failed before the thread began, which stand: it makes the others.
    made: Made,
    failed: Failed,
    /// The nodes whose knobs changed since the thread began: what it builds holding a value of
    /// theirs is of the value before.
    pub(super) changed: Vec<usize>,
    thread: std::thread::JoinHandle<Apart>,
}

/// What a build thread gives: its builds, those that failed and why, and what each cost.
type Apart = (Made, Failed, Vec<BuildCost>);

/// Builds `keys` (node, function, engine) of `plan` on a thread of its own, with the back end
/// and API name of each engine.
fn build_apart(
    plan: Plan,
    backends: Vec<(Arc<dyn Backend>, &'static str)>,
    keys: Vec<(usize, usize, usize)>,
) -> std::thread::JoinHandle<Apart> {
    std::thread::spawn(move || {
        let (mut done, mut failed, mut costs) = (vec![], vec![], vec![]);
        for (n, f, e) in keys {
            let (backend, api) = &backends[e];
            let (made, cost) = build_timed(&**backend, api, &plan, (n, f), BuildWhen::Background);
            costs.push(cost);
            match made {
                Ok(b) => done.push(((n, f, e), b)),
                Err(err) => failed.push((Some((n, f, e)), err)),
            }
        }
        (done, failed, costs)
    })
}

impl Program {
    /// The plan of the fused form: its fused reads in place, also while its builds are made
    /// apart (as the plan, once the fused form runs).
    pub fn fused_plan(&self) -> Plan {
        match &self.fused_build {
            Some(p) => Plan { inline: p.form.inline.clone(), ..self.plan.clone() },
            None => self.plan.clone(),
        }
    }

    /// Starts building `keys` for `form` apart, with the knobs as they are now.
    pub(super) fn build_later(&mut self, form: Form, keys: Vec<(usize, usize, usize)>) {
        self.build_rest(form, keys, vec![], vec![]);
    }

    /// Starts building apart, with the knobs as they are now, those of `keys` for `form` that
    /// are neither `made` nor `failed`, which stand.
    pub(super) fn build_rest(&mut self, form: Form, keys: Vec<(usize, usize, usize)>, made: Made, failed: Failed) {
        let plan = Plan { inline: form.inline.clone(), ..self.plan.clone() };
        let backends = self.engines.iter().map(|e| (e.backend.clone(), e.api)).collect();
        let stands = |k: &(usize, usize, usize)| made.iter().any(|m| m.0 == *k) || failed.iter().any(|f| f.0 == Some(*k));
        let thread = build_apart(plan, backends, keys.iter().copied().filter(|k| !stands(k)).collect());
        self.fused_build = Some(FusedBuild { form, keys, made, failed, changed: vec![], thread });
    }

    /// Swaps in the fused form if its builds are done (or, with `wait`, once they are). Of a
    /// build begun before a knob changed, the functions whose code holds the knob's value, and
    /// they alone, are built again ([`Program::holding`]), and taken at the next call (or, with
    /// `wait`, at once): whether they are done by then does not depend on how fast they build.
    pub(super) fn take_builds(&mut self, wait: bool) {
        let mut begun_again = false;
        while let Some(p) = self.fused_build.take_if(|p| wait || (!begun_again && p.thread.is_finished())) {
            let FusedBuild { form, keys, mut made, mut failed, changed, thread } = p;
            match thread.join() {
                Ok((more, others, costs)) => {
                    made.extend(more);
                    failed.extend(others);
                    self.counted.build_costs.extend(costs);
                }
                Err(panic) => failed.push((None, invalid("the fused build", format!("panicked: {}", panic_text(&*panic))))),
            }
            if !changed.is_empty() {
                let stale = self.holding(&keys, &form.inline, &changed);
                made.retain(|(k, _)| !stale.contains(k));
                failed.retain(|(k, _)| k.is_some_and(|k| !stale.contains(&k)));
                self.build_rest(form, keys, made, failed);
                begun_again = true;
                continue;
            }
            made.sort_by_key(|(k, _)| keys.iter().position(|x| x == k));
            let made = if failed.is_empty() { Ok(made) } else { Err(failed.into_iter().map(|f| f.1).collect::<Vec<_>>()) };
            // A node whose object is not of the type its build takes keeps the dynamic form.
            let made = made.and_then(|made| {
                let unfit = unfit(&self.engines, &mut self.dynamic, made.iter().map(|(k, b)| (k, b)));
                let why = |&m: &usize| invalid(&self.plan.nodes[m].id, unfit_why());
                if unfit.is_empty() { Ok(made) } else { Err(unfit.iter().map(why).collect()) }
            });
            match made {
                Ok(made) if self.swap_checks > 0 => {
                    self.checks.clear();
                    let functions = each_once(made.iter().map(|&((n, f, _), _)| (n, f)));
                    self.checking = Some(Checking {
                        functions,
                        shown: Shown::Dynamic { form, made },
                        left: self.swap_checks,
                    });
                }
                Ok(made) => self.swap(form, made),
                Err(failed) => self.build_failures = failed,
            }
        }
    }

    /// Runs the fused form from now on.
    pub(super) fn swap(&mut self, form: Form, made: Made) {
        self.built.extend(made);
        self.unchanged.run_anew();
        self.plan.inline = form.inline;
        self.schedule = form.schedule;
        self.host_reads = form.host_reads;
    }

    /// The functions (`node.function`) whose fused form is still being built, or checked
    /// before it replaces the dynamic form (which runs meanwhile); none: no build is under way.
    pub fn building(&self) -> Vec<String> {
        let functions: Vec<(usize, usize)> = match (&self.fused_build, &self.checking) {
            (Some(p), _) => p.keys.iter().map(|&(n, f, _)| (n, f)).collect(),
            (None, Some(Checking { functions, shown: Shown::Dynamic { .. }, .. })) => functions.clone(),
            _ => vec![],
        };
        each_once(functions).into_iter().map(|(n, f)| self.plan.name(n, f)).collect()
    }

    /// Waits for the fused form's builds; it runs from the next run, or after the runs
    /// that check it (`Options::swap_checks`). Does nothing if none is being built.
    pub fn finish_builds(&mut self) {
        self.take_builds(true);
    }

    /// Why the fused form could not be built, if it could not; the dynamic form runs on.
    pub fn build_failures(&self) -> &[Invalid] {
        &self.build_failures
    }

    /// Every build made for the program so far (at compilation, in the background, for knob
    /// changes; failed ones too), in order, with what each cost. A background build shows
    /// once it is taken in, between runs or by [`Program::finish_builds`].
    pub fn builds(&self) -> &[BuildCost] {
        &self.counted.build_costs
    }
}

/// Why a node's built code is not run: its object is not of the type the code takes.
fn unfit_why() -> String {
    "its object is not of the type its component's code takes (wrapped or substituted)".into()
}
