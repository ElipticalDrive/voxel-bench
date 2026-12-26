//! Nodes placed as Rust values: a node type's inputs as methods, its outputs as fields, over the
//! calls the structure records ([`Structure`]); the parent module's documentation shows them.
use std::marker::PhantomData;

use super::{Definition, Gate, Group, How, Input, Mark, Node, Output, Place, Setting, Structure, says_how};
use crate::source::Call;

/// A type whose value, read as it stands, gives one of type `T`: each type its own, and a type
/// of members (stated beside it) each member's.
#[diagnostic::on_unimplemented(
    message = "an input taking `{T}` is given `{Self}`",
    label = "this gives `{Self}`",
    note = "an input is handed a value of its own edge type, or of a type of members holding it"
)]
pub trait Holds<T> {}

impl<T> Holds<T> for T {}

/// What an input taking a `T` may be handed: a value giving one, marked or not. A value of a
/// node or an input placed by name states no type here: the structure's compiling checks it.
#[diagnostic::on_unimplemented(
    message = "an input taking `{T}` is handed `{Self}`, no value of a structure",
    label = "not a value a node gives"
)]
pub trait Reads<'s, T> {
    /// It, as an edge records it.
    fn read(self) -> Read<'s>;
}

/// A value handed to an input, and how it is read.
pub struct Read<'s> {
    pub(super) from: Output<'s>,
    pub(super) how: How,
}

/// What an object gives, a value of type `T`.
pub struct Given<'s, T> {
    from: From<'s>,
    ty: PhantomData<fn() -> T>,
}

#[derive(Clone, Copy)]
enum From<'s> {
    Input(Input<'s>),
    Node(Node<'s>, &'static str),
}

impl<T> Clone for Given<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Given<'_, T> {}

impl<'s, T> std::convert::From<Given<'s, T>> for Output<'s> {
    fn from(given: Given<'s, T>) -> Output<'s> {
        match given.from {
            From::Input(input) => input.into(),
            From::Node(node, port) => node.out(port),
        }
    }
}

/// The value `value`, and how it is read.
#[derive(Clone)]
pub struct Marked<V> {
    value: V,
    how: How,
}

impl<V> Marked<V> {
    /// `set` made on it by the method `call`, saying what it names `of`.
    #[track_caller]
    fn said(mut self, call: Call, of: &str, set: impl FnOnce(&mut How)) -> Self {
        self.how.places.say(call, of, Place::of_caller());
        set(&mut self.how);
        self
    }

    says_how!(Self);
}

/// The methods marking a value.
macro_rules! marked {
    () => {
        /// It, `set` made on how it is read ([`Marked`]).
        #[track_caller]
        fn said(self, call: Call, of: &str, set: impl FnOnce(&mut How)) -> Marked<Self> {
            Marked { value: self, how: How::default() }.said(call, of, set)
        }

        says_how!(Marked<Self>);
    };
}

impl<T> Given<'_, T> {
    marked!();
}

impl Output<'_> {
    marked!();
}

impl Input<'_> {
    marked!();
}

impl Group<'_> {
    marked!();
}

impl<'s, T, G: Holds<T>> Reads<'s, T> for Given<'s, G> {
    fn read(self) -> Read<'s> {
        Read { from: self.into(), how: How::default() }
    }
}

impl<'s, T> Reads<'s, T> for Output<'s> {
    fn read(self) -> Read<'s> {
        Read { from: self, how: How::default() }
    }
}

impl<'s, T> Reads<'s, T> for Input<'s> {
    fn read(self) -> Read<'s> {
        Read { from: self.into(), how: How::default() }
    }
}

impl<'s, T> Reads<'s, T> for Group<'s> {
    fn read(self) -> Read<'s> {
        Read { from: self.into(), how: How::default() }
    }
}

impl<'s, T, V: Reads<'s, T>> Reads<'s, T> for Marked<V> {
    fn read(self) -> Read<'s> {
        Read { how: self.how, ..self.value.read() }
    }
}

/// A placed node of one node type ([`node_type!`](crate::node_type) makes them).
pub trait Placed<'s>: Copy {
    /// The node `node`, of this type.
    fn over(node: Node<'s>) -> Self;
}

/// A component as a Rust value: what [`Structure::add`] places.
pub trait Part {
    /// Its name in the library.
    const NAME: &'static str;
    /// A node of it: its node type's.
    type Is<'s>: Placed<'s>;
    /// The component this value is, where the program defines it
    /// ([`Conversion`](super::Conversion)); none: the library's of that name.
    fn defines(self) -> Option<Definition>
    where
        Self: Sized,
    {
        None
    }
}

impl Structure {
    /// A node: an instance of `part`, with its node type's inputs as methods and outputs as
    /// fields. One the program defines is defined by it: each value a component of its own.
    #[track_caller]
    pub fn add<P: Part>(&self, part: P) -> P::Is<'_> {
        let name = part.defines().map_or(P::NAME, |own| self.define(P::NAME, own));
        P::Is::over(self.node(name))
    }
}

impl<'s> Input<'s> {
    /// Its value stated to be a `T`, so that it is handed only to inputs a `T` gives a value
    /// to; that its type is that one the structure's compiling checks.
    pub fn holding<T>(self) -> Given<'s, T> {
        Given { from: From::Input(self), ty: PhantomData }
    }
}

impl<'s> Node<'s> {
    /// What its output port `port` gives, a `T` as its node type says.
    pub fn gives<T>(self, port: &'static str) -> Given<'s, T> {
        Given { from: From::Node(self, port), ty: PhantomData }
    }
}

/// Declares a node type, once: `node_type()` (its [`NodeType`](crate::NodeType)) and a struct, a
/// placed node of the type, which is the type's identity, with a method per input and a field per
/// output, by their names, beside a node's own (`named`, `knob`, `within`, `api`, `on`, `read`; a
/// port of such a name is refused by the compiler). It names every input a component of the type can
/// have, by its kind ([`InputOf`](crate::InputOf)): `takes` those every component has and needs,
/// `takes_if_given` those every component has and some need, `may_need` those some components have
/// and all of these need, `may_take` those some components have and some of these need; and every
/// output, `gives` those every component gives, `may_give` those some give. `lists` names the
/// inputs that are lists ([`Port::list`](fn@crate::Port::list)): the method of one hands it a
/// member more each time it is called. `same` lists the groups of inputs expected to be of the
/// same data ([`NodeType::same`](crate::NodeType::same)), `before` each input that is another's
/// value of the run before, as `input: that other`
/// ([`NodeType::before`](crate::NodeType::before)), `of` per output the inputs its data comes
/// from, as `output: [inputs]` ([`NodeType::of`](field@crate::NodeType::of)),
/// `checked_by` the node types checking a source's
/// contract ([`CheckedBy`](crate::CheckedBy)), each as `(what it takes) -> (what it gives)`,
/// `cases` its corner cases ([`Case`](crate::Case)).
#[macro_export]
macro_rules! node_type {
    (
        $name:ident: $doc:literal;
        takes { $($input:ident: $takes:ty),* $(,)? }
        $(takes_if_given { $($spared:ident: $spares:ty),* $(,)? })?
        $(may_need { $($asked:ident: $asks:ty),* $(,)? })?
        $(may_take { $($more:ident: $may:ty),* $(,)? })?
        $(lists { $($list:ident),* $(,)? })?
        $(same { $([$($of:ident),* $(,)?]),* $(,)? })?
        $(before { $($then:ident: $now:ident),* $(,)? })?
        gives { $($output:ident: $gives:ty),* $(,)? }
        $(may_give { $($extra:ident: $given:ty),* $(,)? })?
        $(of { $($made:ident: [$($source:ident),* $(,)?]),* $(,)? })?
        $(checked_by { $(($($checks:ty),*) -> ($($finds:ty),*)),* $(,)? })?
        $(cases { $($case:expr),* $(,)? })?
        form: $form:expr $(,)?
    ) => {
        #[doc = $doc]
        pub fn node_type() -> $crate::NodeType {
            $crate::NodeType {
                doc: $doc,
                is: Some(std::any::TypeId::of::<$name<'static>>()),
                inputs: vec![
                    $($crate::InputOf::new(stringify!($input), $crate::EdgeOf::of::<$takes>()),)*
                    $($($crate::InputOf::new(stringify!($spared), $crate::EdgeOf::of::<$spares>()).needed_by_some(),)*)?
                    $($($crate::InputOf::new(stringify!($asked), $crate::EdgeOf::of::<$asks>()).had_by_some(),)*)?
                    $($($crate::InputOf::new(stringify!($more), $crate::EdgeOf::of::<$may>()).had_by_some().needed_by_some(),)*)?
                ].into_iter().map(|i: $crate::InputOf| if $name::LISTS.contains(&i.name) { i.list() } else { i }).collect(),
                same: vec![$($(vec![$(stringify!($of)),*]),*)?],
                of: vec![$($((stringify!($made), vec![$(stringify!($source)),*])),*)?],
                before: vec![$($((stringify!($then), stringify!($now))),*)?],
                outputs: vec![
                    $($crate::OutputOf::new(stringify!($output), $crate::EdgeOf::of::<$gives>()),)*
                    $($($crate::OutputOf::new(stringify!($extra), $crate::EdgeOf::of::<$given>()).given_by_some(),)*)?
                ],
                checked_by: vec![$($($crate::CheckedBy {
                    inputs: vec![$($crate::EdgeOf::of::<$checks>()),*],
                    outputs: vec![$($crate::EdgeOf::of::<$finds>()),*],
                }),*)?],
                cases: vec![$($($case),*)?],
                form: $form,
            }
        }

        #[doc = concat!("A placed node: ", $doc)]
        #[derive(Clone, Copy)]
        pub struct $name<'s> {
            node: $crate::structure::Node<'s>,
            $(
                #[doc = concat!("What its output `", stringify!($output), "` gives.")]
                pub $output: $crate::structure::Given<'s, $gives>,
            )*
            $($(
                #[doc = concat!("What its output `", stringify!($extra), "` gives, where its component has it.")]
                pub $extra: $crate::structure::Given<'s, $given>,
            )*)?
        }

        impl<'s> $crate::structure::Placed<'s> for $name<'s> {
            fn over(node: $crate::structure::Node<'s>) -> Self {
                $name { node, $($output: node.gives(stringify!($output)),)* $($($extra: node.gives(stringify!($extra)),)*)? }
            }
        }

        impl<'s> $name<'s> {
            /// Its inputs that are lists.
            const LISTS: &'static [&'static str] = &[$($(stringify!($list)),*)?];

            $crate::node_type!(@inputs $($input: $takes,)* $($($spared: $spares,)*)? $($($asked: $asks,)*)? $($($more: $may,)*)?);

            /// Hands its input named `port` the value `from`: the edge between them.
            #[track_caller]
            pub fn read(self, port: &str, from: impl Into<$crate::structure::Output<'s>>) -> $crate::structure::Edge<'s> {
                self.node.read(port, from)
            }

            /// What its output named `port` gives.
            #[track_caller]
            pub fn out(self, port: &str) -> $crate::structure::Output<'s> {
                self.node.out(port)
            }

            /// Names it.
            #[track_caller]
            pub fn named(self, name: &str) -> Self {
                self.node.named(name);
                self
            }

            /// Sets its knob `name`.
            #[track_caller]
            pub fn knob(self, name: &str, value: impl Into<$crate::structure::Setting>) -> Self {
                self.node.knob(name, value);
                self
            }

            /// Puts it on the unit `unit` (else it is on the default one).
            #[track_caller]
            pub fn within(self, unit: $crate::structure::Unit<'s>) -> Self {
                self.node.within(unit);
                self
            }

            /// States the API it runs in.
            #[track_caller]
            pub fn api(self, name: &str) -> Self {
                self.node.api(name);
                self
            }

            /// States its devices, among its unit's; several split it.
            #[track_caller]
            pub fn on(self, devices: &[&str]) -> Self {
                self.node.on(devices);
                self
            }
        }
    };
    (@inputs $($input:ident: $takes:ty,)*) => {
        $(
            #[doc = concat!("Hands its input `", stringify!($input), "` the value `from`.")]
            #[track_caller]
            pub fn $input(self, from: impl $crate::structure::Reads<'s, $takes>) -> Self {
                self.node.take_among(Self::LISTS, stringify!($input), from.read());
                self
            }
        )*
    };
}
