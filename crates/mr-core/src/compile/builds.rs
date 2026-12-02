//! Builds: what one costs, fused code built in the background and swapped in.

use std::collections::HashSet;
use std::sync::Arc;

use crate::backend::{Backend, Bind, Built, Plan};
use super::{Program, checks::{Checking, Shown}, failure::{Invalid, invalid, panic_text}};

/// A program dropped while its fused form is being built waits for the build: a build left
/// running past the program can still be using a device when the process ends and the
/// device's driver is torn down under it.
impl Drop for Program {
    fn drop(&mut self) {
        if let Some(p) = self.pending.take() {
            let _ = p.thread.join();
        }
    }
}

/// One build made for the program (at compilation, in the background, for a knob change),
/// and what it cost.
#[derive(Clone, Debug, PartialEq)]
pub struct BuildCost {
    /// `node.function`.
    pub function: String,
    /// The API it was built in.
    pub api: &'static str,
    pub when: BuildWhen,
    /// The wall time the build took.
    pub seconds: f64,
    /// What making it took, as its back end says (compiled, found in a cache), or why it
    /// failed.
    pub how: Result<String, String>,
    /// The size of what it made, as its back end counts it, where it says.
    pub bytes: Option<u64>,
}

/// When a build was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildWhen {
    /// While the graph was compiled, before its first frame.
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

/// What a frame runs: the reads fused, the functions in order, the slots the host reads.
pub(super) struct Form {
    pub(super) inline: HashSet<(usize, usize, usize)>,
    pub(super) schedule: Vec<(usize, usize)>,
    pub(super) host_reads: HashSet<usize>,
}

pub(super) type Made = Vec<((usize, usize, usize), (Built, Vec<Bind>))>;

/// The fused form and the builds it waits for, made on a thread of their own.
pub(super) struct Pending {
    pub(super) form: Form,
    pub(super) keys: Vec<(usize, usize, usize)>,
    pub(super) knob_changes: u64,
    pub(super) thread: std::thread::JoinHandle<Apart>,
}

/// What a build thread gives: its builds, or why some failed, and what each cost.
type Apart = (Result<Made, Vec<Invalid>>, Vec<BuildCost>);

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
                Err(err) => failed.push(err),
            }
        }
        (if failed.is_empty() { Ok(done) } else { Err(failed) }, costs)
    })
}

impl Program {
    /// Starts building `keys` for `form` apart, with the knobs as they are now.
    pub(super) fn build_later(&mut self, form: Form, keys: Vec<(usize, usize, usize)>) {
        let plan = Plan {
            nodes: self.plan.nodes.clone(),
            writer: self.plan.writer.clone(),
            late: self.plan.late.clone(),
            copies: self.plan.copies.clone(),
            ports: self.plan.ports.clone(),
            shadow: self.plan.shadow.clone(),
            empty: self.plan.empty.clone(),
            inline: form.inline.clone(),
            for_machine: self.plan.for_machine,
            caches: self.plan.caches.clone(),
        };
        let backends = self.engines.iter().map(|e| (e.backend.clone(), e.api)).collect();
        let thread = build_apart(plan, backends, keys.clone());
        self.pending = Some(Pending {
            form,
            keys,
            knob_changes: self.knob_changes,
            thread,
        });
    }

    /// Swaps in the fused form if its builds are done (or, with `wait`, once they are). A
    /// build begun before a knob changed is begun again.
    pub(super) fn take_builds(&mut self, wait: bool) {
        while let Some(p) = self.pending.take_if(|p| wait || p.thread.is_finished()) {
            let (made, costs) = p.thread.join().unwrap_or_else(|panic| {
                let why = format!("panicked: {}", panic_text(&*panic));
                (Err(vec![invalid("the fused build", why)]), vec![])
            });
            self.build_costs.extend(costs);
            if p.knob_changes != self.knob_changes {
                self.build_later(p.form, p.keys);
                continue;
            }
            match made {
                Ok(made) if self.swap_checks > 0 => {
                    self.checks.clear();
                    let mut functions: Vec<(usize, usize)> = made.iter().map(|&((n, f, _), _)| (n, f)).collect();
                    functions.sort();
                    functions.dedup();
                    self.checking = Some(Checking {
                        functions,
                        shown: Shown::Dynamic { form: p.form, made },
                        left: self.swap_checks,
                    });
                }
                Ok(made) => self.swap(p.form, made),
                Err(failed) => self.build_failures = failed,
            }
        }
    }

    /// Runs the fused form from now on.
    pub(super) fn swap(&mut self, form: Form, made: Made) {
        self.built.extend(made);
        self.plan.inline = form.inline;
        self.schedule = form.schedule;
        self.host_reads = form.host_reads;
    }

    /// The functions (`node.function`) whose fused form is still being built, or checked
    /// before it replaces the dynamic form (which runs meanwhile); none: no build is under way.
    pub fn building(&self) -> Vec<String> {
        let mut functions: Vec<(usize, usize)> = match (&self.pending, &self.checking) {
            (Some(p), _) => p.keys.iter().map(|&(n, f, _)| (n, f)).collect(),
            (None, Some(Checking { functions, shown: Shown::Dynamic { .. }, .. })) => functions.clone(),
            _ => vec![],
        };
        functions.sort();
        functions.dedup();
        functions.into_iter().map(|(n, f)| self.plan.name(n, f)).collect()
    }

    /// Waits for the fused form's builds; it runs from the next frame, or after the frames
    /// that check it ([`Options::swap_checks`]). Does nothing if none is being built.
    pub fn finish_builds(&mut self) {
        self.take_builds(true);
    }

    /// Why the fused form could not be built, if it could not; the dynamic form runs on.
    pub fn build_failures(&self) -> &[Invalid] {
        &self.build_failures
    }

    /// Every build made for the program so far (at compilation, in the background, for knob
    /// changes; failed ones too), in order, with what each cost. A background build shows
    /// once it is taken in, between frames or by [`Program::finish_builds`].
    pub fn builds(&self) -> &[BuildCost] {
        &self.build_costs
    }
}
