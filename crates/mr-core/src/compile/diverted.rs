//! Running on without a far machine that is lost.
//!
//! A machine may name a fallback, a unit of this machine ([`crate::Fallback`]). Where it does not
//! answer as the program is compiled, what stood on it is compiled for that unit instead
//! ([`crate::far::diverted`]), with a warning ([`Program::diverted`]). That it can run there was
//! judged before, as at every compile, the machine answering or not.
//!
//! A program runs without the machine from then on, and so does every one compiled anew from it (a
//! switch, a structure handed, an observation): it never goes back by itself, as the machine's state
//! is gone, and going back would start its nodes over once more, unasked. Compiled again from the
//! structure as given (a restart), the machine is tried first.
use super::Program;

impl Program {
    /// Per far machine that is lost and that it runs without, a warning naming it, why, the unit
    /// its nodes run on instead, and what brings it back (module doc).
    pub fn diverted(&self) -> Vec<String> {
        self.diverted.iter().map(crate::far::Lost::warning).collect()
    }
}
