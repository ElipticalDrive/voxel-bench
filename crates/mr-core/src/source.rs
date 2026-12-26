//! Where a program says what it builds: the source place of each call that created or changed
//! something of its [`Structure`](crate::Structure), recorded by those calls and carried by the
//! [`BuiltStructure`](crate::BuiltStructure) they build.
//!
//! A place is that of the call as Rust gives it (`#[track_caller]`): a function of the program
//! creating objects has its own lines shown, one that is `#[track_caller]` its caller's.
//!
//! Places are said of a structure and are no part of what it is: two structures differing in
//! nothing else are equal, so nothing made from a structure depends on them.

use std::{cmp::Ordering, fmt, panic::Location};

#[cfg(doc)]
use crate::structure::{Edge, Group, Input, Node, Structure, Unit};

/// A place in a program's source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// The file, as the compiler was given it.
    pub file: &'static str,
    /// The line, from 1.
    pub line: u32,
    /// The column, from 1.
    pub column: u32,
}

impl Place {
    /// That of the call of the function asking (which is `#[track_caller]`, else this one's own).
    #[track_caller]
    pub(crate) fn of_caller() -> Place {
        let at = Location::caller();
        Place { file: at.file(), line: at.line(), column: at.column() }
    }
}

/// `FILE:LINE`.
impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}", self.file, self.line)
    }
}

/// A method of the API saying something of an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// `named`, of any object.
    Named,
    /// [`Unit::cores`].
    Cores,
    /// [`Unit::driven_by`].
    DrivenBy,
    /// [`Input::field`].
    Field,
    /// [`Group::member`].
    Member,
    /// `knob`, of a node, an edge or a gate.
    Knob,
    /// [`Node::within`].
    Within,
    /// [`Node::api`].
    Api,
    /// [`Node::on`].
    On,
    /// [`Node::by`].
    By,
    /// [`Node::of`].
    Of,
    /// [`Edge::fuse`].
    Fuse,
    /// [`Edge::apart`].
    Apart,
    /// [`Edge::iterated`].
    Iterated,
    /// [`Edge::late`].
    Late,
    /// [`Edge::asynchronous`].
    Asynchronous,
    /// [`Edge::observe`].
    Observe,
    /// [`Edge::gate`].
    Gate,
    /// [`Structure::output`].
    Output,
    /// [`Structure::default_unit`].
    DefaultUnit,
    /// [`Unit::on_machine`].
    Machine,
    /// [`Structure::fallback`].
    Fallback,
}

impl Call {
    /// Every call, each at its number (as a worker reports them).
    pub(crate) const ALL: [Call; 22] = [
        Call::Named,
        Call::Cores,
        Call::DrivenBy,
        Call::Field,
        Call::Member,
        Call::Knob,
        Call::Within,
        Call::Api,
        Call::On,
        Call::By,
        Call::Of,
        Call::Fuse,
        Call::Apart,
        Call::Iterated,
        Call::Late,
        Call::Asynchronous,
        Call::Observe,
        Call::Gate,
        Call::Output,
        Call::DefaultUnit,
        Call::Machine,
        Call::Fallback,
    ];
}

/// A call that said something of an object.
#[derive(Clone, Debug)]
struct Said {
    call: Call,
    of: String,
    at: Place,
}

/// The places of the calls that said an object: the one that created it, and each that changed
/// it. Any two are equal (see the module's documentation).
#[derive(Clone, Debug, Default)]
pub struct Places {
    /// Where it was created; `None`: by no program (the editor, the system).
    pub made: Option<Place>,
    said: Vec<Said>,
}

impl Places {
    /// Those of an object created at `at`.
    pub(crate) fn made_at(at: Place) -> Places {
        Places { made: Some(at), said: vec![] }
    }

    /// Notes the call `call` at `at`, of what it names `of` (a knob, a field, a member; else
    /// empty).
    pub(crate) fn say(&mut self, call: Call, of: &str, at: Place) {
        self.said.push(Said { call, of: of.into(), at });
    }

    /// Every call noted ([`Places::say`]), in order: the call, what it names, its place.
    pub(crate) fn calls(&self) -> impl Iterator<Item = (Call, &str, Place)> {
        self.said.iter().map(|s| (s.call, s.of.as_str(), s.at))
    }

    /// Where the method `call` said what it names `of` (`(Call::Knob, "tilt")`; empty where it
    /// names nothing: `(Call::Within, "")`), the last time.
    pub fn said(&self, call: Call, of: &str) -> Option<Place> {
        self.said.iter().rev().find(|s| s.call == call && s.of == of).map(|s| s.at)
    }
}

/// What follows "made": `at FILE:LINE`, or `by no program`.
impl fmt::Display for Places {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.made {
            Some(at) => write!(f, "at {at}"),
            None => write!(f, "by no program"),
        }
    }
}

impl PartialEq for Places {
    fn eq(&self, _: &Places) -> bool {
        true
    }
}

impl Eq for Places {}

impl PartialOrd for Places {
    fn partial_cmp(&self, other: &Places) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Places {
    fn cmp(&self, _: &Places) -> Ordering {
        Ordering::Equal
    }
}
