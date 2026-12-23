//! Why a graph cannot run and why a run failed; crashes contained.

use super::Program;

crate::wire::wired! {
    /// Why a graph cannot run, attached to the node or edge at fault.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Invalid {
        /// The node, edge, unit or device at fault, as the graph names it.
        pub at: String,
        /// What is wrong there.
        pub reason: String,
        /// Whether it only cannot be reached here: the device cannot be opened on this machine, or
        /// lacks a capability the code declares (such as hardware ray queries). Any other refusal
        /// says the graph or a node's code is wrong.
        pub unreachable: bool,
        /// Whether the way the graph places or wires a node does not fit what the node's component
        /// offers: no code for the API it is placed in, a value with no stored form to cross or be
        /// written there, a state its component has no code to rebuild where it is asked, a split
        /// it cannot run as. Neither a fault of the code nor of this device: another way may fit.
        pub unfit: bool,
        /// Whether it is the part rule refusing a provider that does not give the parts its readers
        /// read or carry (always also [`Invalid::unfit`]).
        pub parts_not_given: bool,
    }
}

impl Invalid {
    /// A refusal saying the graph or a node's code is wrong.
    pub fn new(at: impl ToString, reason: impl ToString) -> Invalid {
        Invalid { at: at.to_string(), reason: reason.to_string(), unreachable: false, unfit: false, parts_not_given: false }
    }

    /// A refusal saying only that what is at `at` cannot be reached here ([`Invalid::unreachable`]).
    pub fn unreachable(at: impl ToString, reason: impl ToString) -> Invalid {
        Invalid { unreachable: true, ..Invalid::new(at, reason) }
    }

    /// A refusal saying only that the way at `at` does not fit ([`Invalid::unfit`]).
    pub(crate) fn unfit(at: impl ToString, reason: impl ToString) -> Invalid {
        Invalid { unfit: true, ..Invalid::new(at, reason) }
    }

    /// A refusal of the part rule: a provider does not give the parts a reader reads or carries
    /// ([`Invalid::parts_not_given`]); also unfit.
    pub(crate) fn parts_not_given(at: impl ToString, reason: impl ToString) -> Invalid {
        Invalid { parts_not_given: true, ..Invalid::unfit(at, reason) }
    }
}

/// The refusals of a graph, gathered before any code of it is made: each check adds its own and
/// hands on what it made beside what it refused, so none hides another; what is refused is marked
/// where it stands ([`crate::graph::Graph::refused`]), and what follows from it is said by no check
/// after.
#[derive(Default)]
pub(crate) struct Refusals(Vec<Invalid>);

impl Refusals {
    /// Adds `refused`; the checks after it go on.
    pub(crate) fn add(&mut self, refused: impl IntoIterator<Item = Invalid>) {
        self.0.extend(refused);
    }

    /// What a check made beside what it refused, for the checks after it, its refusals added.
    pub(crate) fn of<T>(&mut self, (made, refused): (T, Vec<Invalid>)) -> T {
        self.add(refused);
        made
    }

    /// Every refusal found, if one was.
    pub(crate) fn done(self) -> Result<(), Vec<Invalid>> {
        if self.0.is_empty() { Ok(()) } else { Err(self.0) }
    }
}

/// What a check made, or its refusals if it has any: for who asks one check alone.
pub(crate) fn unrefused<T>((made, refused): (T, Vec<Invalid>)) -> Result<T, Vec<Invalid>> {
    if refused.is_empty() { Ok(made) } else { Err(refused) }
}

/// Set to 1 (as CI does where it installs a GPU), a device that cannot be opened is a fault, not
/// what cannot be reached here: the checks on it fail instead of staying unchecked. A capability
/// a device lacks stays unreachable.
pub const REQUIRE_GPU: &str = "MR_REQUIRE_GPU";

/// The refusal of `device`, which could not be opened for API `api` with error `err`: what
/// cannot be reached here, or a fault where [`REQUIRE_GPU`] is 1.
pub fn not_opened(device: &str, api: &str, err: impl std::fmt::Display) -> Invalid {
    let why = format!("cannot be opened for `{api}`: {err}");
    match std::env::var(REQUIRE_GPU).is_ok_and(|v| v == "1") {
        true => Invalid::new(device, format!("{why} ({REQUIRE_GPU}=1: every device is to be opened)")),
        false => Invalid::unreachable(device, why),
    }
}

/// Whether a graph refused with `errors` was refused only for what cannot be reached here: at
/// least one error, and every one [`Invalid::unreachable`].
pub fn unreachable(errors: &[Invalid]) -> bool {
    !errors.is_empty() && errors.iter().all(|e| e.unreachable)
}

/// The reasons `errors` as one text: each as `place: reason`, joined by "; ".
pub fn said(errors: &[Invalid]) -> String {
    errors.iter().map(Invalid::to_string).collect::<Vec<_>>().join("; ")
}

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}: {}", self.at, self.reason)
    }
}

crate::wire::wired! {
    /// A run that failed (a crash in a node's call or in the system itself): where, and why.
    /// Defined behaviour: the program lives on and keeps giving this failure for every later
    /// run, since its state may be half-written; compiling the graph again starts it anew (a
    /// held renderer restarts: [`crate::Isolated::restart`]).
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Failure {
        /// Where it failed: the node the system was calling into, the calls running
        /// (`node.function`), or "the system".
        pub at: String,
        /// `panicked: ...` or `refused: ...`, with the text given.
        pub reason: String,
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} failed: {}", self.at, self.reason)
    }
}

/// A node's refusal of an input, carried out of the run as a contained crash is (by
/// [`refuse`]), read there as `refused: REASON`.
struct Refusal(String);

/// For a node's native code (any form it runs in: the node's own calls, unfused, or fused into
/// a generated build): refuses an input outside what the node accepts, with `reason`, and
/// never returns. The run fails as a crash does, naming the node the system was calling into
/// (or the calls running), with the reason `refused: REASON`, the very text a refusal marked
/// by code in an API holding words gives ([`crate::DynNode::refused`]); the program stays
/// failed. Nothing is printed: the panic hook is not run. A plain panic stays `panicked: ...`.
pub fn refuse(reason: impl Into<String>) -> ! {
    std::panic::resume_unwind(Box::new(Refusal(reason.into())))
}

/// The message a panic carried.
pub(crate) fn panic_text(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_default()
}

/// An [`Invalid`] of its two texts.
pub(super) fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid::new(at, reason)
}

impl Program {
    /// Why a run failed, if one did: every later run gives the same failure.
    pub fn failure(&self) -> Option<&Failure> {
        self.failed.as_ref()
    }

    /// Runs `run` with a crash in it contained: it becomes this program's failure, naming
    /// the calls running then (or the system), and the program lives on, failed.
    pub(super) fn contained<T>(&mut self, work: impl FnOnce(&mut Self) -> T) -> Result<T, Failure> {
        if let Some(f) = &self.failed {
            return Err(f.clone());
        }
        self.running.clear();
        self.inside = None;
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&mut *self)));
        out.map_err(|panic| {
            let running = self
                .running
                .iter()
                .map(|&(n, f)| {
                    let node = &self.plan.nodes[n];
                    format!("{}.{}", node.id, node.decl.functions[f].name)
                })
                .collect::<Vec<_>>()
                .join(", ");
            let at = match (self.inside, running.is_empty()) {
                (Some(m), true) => self.plan.nodes[m].id.clone(),
                (Some(m), false) => format!("{} (during {running})", self.plan.nodes[m].id),
                (None, false) => running,
                (None, true) => "the system".to_string(),
            };
            let reason = match panic.downcast_ref::<Refusal>() {
                Some(Refusal(why)) => format!("refused: {why}"),
                None => format!("panicked: {}", panic_text(&*panic)),
            };
            let failure = Failure { at, reason };
            self.failed = Some(failure.clone());
            failure
        })
    }
}
