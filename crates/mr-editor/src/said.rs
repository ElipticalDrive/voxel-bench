//! What happens, as the log says it: of which kind, where and what.

macro_rules! kinds {
    ($($(#[$doc:meta])* $kind:ident $name:literal,)*) => {
        /// What a line of the log is of.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Kind {
            $($(#[$doc])* $kind,)*
        }

        impl Kind {
            pub const ALL: &[Kind] = &[$(Kind::$kind),*];

            pub fn name(self) -> &'static str {
                match self {
                    $(Kind::$kind => $name,)*
                }
            }
        }
    };
}

kinds! {
    /// A program made anew.
    Compiled "compiled",
    /// Why a graph does not compile.
    Reason "reasons",
    /// A knob or an input's value refused.
    Refused "refused",
    Failure "failures",
    Restart "restarts",
    /// A build finished or failed, kept builds removed.
    Build "builds",
    Swap "swaps",
    Check "checks",
    /// A file written or not.
    File "files",
    /// A command that could not be made.
    Command "commands",
    Other "other",
}

impl Kind {
    pub fn named(name: &str) -> Option<Kind> {
        Kind::ALL.iter().copied().find(|k| k.name() == name)
    }
}

/// Something that happened.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub kind: Kind,
    /// Where in its graph, as the compiler and a program write places; empty: nowhere.
    pub at: String,
    pub text: String,
}

impl Said {
    pub fn new(kind: Kind, at: impl Into<String>, text: impl Into<String>) -> Said {
        Said { kind, at: at.into(), text: text.into() }
    }
}
