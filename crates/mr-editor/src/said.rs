//! What happens, as the log says it: of which kind, where and what.

macro_rules! kinds {
    ($($(#[doc = $doc:literal])* $kind:ident $name:literal $about:literal,)*) => {
        /// What a line of the log is of.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Kind {
            $($(#[doc = $doc])* $kind,)*
        }

        impl Kind {
            pub const ALL: &[Kind] = &[$(Kind::$kind),*];

            pub fn name(self) -> &'static str {
                match self {
                    $(Kind::$kind => $name,)*
                }
            }

            /// What its lines say, in a line.
            pub fn doc(self) -> &'static str {
                match self {
                    $(Kind::$kind => $about,)*
                }
            }
        }
    };
}

kinds! {
    Compiled "compiled" "a program made anew",
    Reason "reasons" "why a graph does not compile",
    Refused "refused" "a knob or an input's value refused",
    Failure "failures" "a program that failed while running",
    Restart "restarts" "a renderer started again",
    Build "builds" "a build finished or failed, kept builds removed",
    Swap "swaps" "a program swapped in for the one running",
    Check "checks" "the check of a frame against the reference",
    File "files" "a file written or not",
    Command "commands" "a command that could not be made",
    Other "other" "anything else",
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
