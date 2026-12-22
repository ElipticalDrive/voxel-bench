//! Folding: a back end removes from the code it makes what the values known when it is made
//! decide (a branch on a constant, a loop of no trips, an operation whose result is one of its
//! operands), and what is left unreached or unused, before the code reaches its device. A fold
//! never changes a result bit: forms exact only for some values of a type (a float's `x + 0.0`,
//! `x * 0.0`, `x * 1.0`: negative zero, NaN, infinity, flushed subnormals) are left as made.
//!
//! On by default; [`set`] turns it off for the whole process (to compare results with and
//! without it). What it removed is summed in [`tally`].
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static OFF: AtomicBool = AtomicBool::new(false);
static TALLY: Mutex<Removed> = Mutex::new(Removed::NONE);

/// Turns folding on or off for code made from now on.
pub fn set(on: bool) {
    OFF.store(!on, Ordering::Relaxed);
}

/// Whether code made now is folded.
pub fn on() -> bool {
    !OFF.load(Ordering::Relaxed)
}

/// What folding removed from the code of one build, or summed over builds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Removed {
    /// Branches decided by a constant condition (the taken one kept in place).
    pub branches: usize,
    /// Loops whose condition fails before their first trip.
    pub loops: usize,
    /// Operations whose result is one of their operands or a constant (integer and boolean
    /// arithmetic, a choice on a constant).
    pub operations: usize,
    /// Statements fewer in all (those removed by the folds above and those left unreached).
    pub statements: usize,
    /// Expressions fewer in all.
    pub expressions: usize,
    /// Functions no longer called.
    pub functions: usize,
    /// Module-wide declarations no longer used (variables, constants, types).
    pub declarations: usize,
}

impl Removed {
    pub const NONE: Removed =
        Removed { branches: 0, loops: 0, operations: 0, statements: 0, expressions: 0, functions: 0, declarations: 0 };

    /// The two summed.
    pub(crate) fn plus(self, o: Removed) -> Removed {
        Removed {
            branches: self.branches + o.branches,
            loops: self.loops + o.loops,
            operations: self.operations + o.operations,
            statements: self.statements + o.statements,
            expressions: self.expressions + o.expressions,
            functions: self.functions + o.functions,
            declarations: self.declarations + o.declarations,
        }
    }
}

/// Adds what one build's folding removed to the process's sum.
pub fn add(r: Removed) {
    let mut t = TALLY.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    *t = t.plus(r);
}

/// What folding has removed since the process started.
pub fn tally() -> Removed {
    *TALLY.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
