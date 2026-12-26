//! A conversion a program defines and places as a Rust value: its node type
//! ([`conversion!`](crate::conversion)) and what it does ([`Conversion`]); its component is made
//! of the two. The parent module's documentation shows one.
use super::{Definition, Part, Placed};
use crate::{Access, Component, Domain, DynNode, FnDecl, Io, Library, MetaField, MetaValue, NodeType, Out, Port, Read, Write};

/// A conversion a program defines: a struct whose fields are its settings, placed by
/// [`Structure::add`](super::Structure::add), each value placed a component of its own. Its code
/// runs once a run, in the native APIs of the library it is compiled with. An output of the type
/// of an input carries that input's features ([`Port::carries`](field@Port::carries)).
pub trait Conversion: Clone + Send + Sync + 'static {
    /// Its component's name (a number follows it for each value placed after the first).
    const NAME: &'static str;
    /// What it is and does.
    const DOC: &'static str;
    /// A node of it: its node type's ([`conversion!`](crate::conversion)).
    type Is<'s>: Converted<'s>;
    /// What it gives for what it takes. What it changes of itself is there the next run.
    fn run(&mut self, takes: TakesOf<'_, Self>) -> GivesOf<Self>;
}

/// The values a run of the conversion `C` takes.
pub type TakesOf<'a, C> = <<C as Conversion>::Is<'static> as Converted<'static>>::Takes<'a>;

/// The values a run of the conversion `C` gives.
pub type GivesOf<C> = <<C as Conversion>::Is<'static> as Converted<'static>>::Gives;

/// A placed node of a conversion's type ([`conversion!`](crate::conversion) makes them).
pub trait Converted<'s>: Placed<'s> {
    /// The type's name.
    const NAME: &'static str;
    /// A reference to the value on each input, by name.
    type Takes<'a>;
    /// The value for each output, by name.
    type Gives;
    /// The type's declaration.
    fn declared() -> NodeType;
    /// What a call takes.
    fn taken<'a>(io: &'a Io) -> Self::Takes<'a>;
    /// Stores what a call gives.
    fn give(gives: Self::Gives, io: &mut Io);
}

/// The form of the metadata of a conversion's type: unchecked where its component states
/// nothing, as every conversion's does.
pub const CONVERSION_FORM: &[MetaField] = &[MetaField {
    name: "is",
    doc: "Unchecked, a reference of the type, or a technique compared with one.",
    values: &[MetaValue { name: "unchecked", meaning: None }, MetaValue::REFERENCE, MetaValue::TECHNIQUE],
    default: Some("unchecked"),
    subtype: false,
}];

/// A node of a conversion.
struct Running<C>(C);

impl<C: Conversion> DynNode for Running<C> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let gives = self.0.run(C::Is::taken(io));
        C::Is::give(gives, io);
    }
}

impl<C: Conversion> Part for C {
    const NAME: &'static str = C::NAME;
    type Is<'s> = C::Is<'s>;
    fn defines(self) -> Option<Definition> {
        let ty = Some((<C::Is<'static> as Converted>::NAME, <C::Is<'static> as Converted>::declared as crate::MakeNodeType));
        Some(Definition { make: Box::new(move |lib| component(&self, lib)), ty })
    }
}

/// The component of the conversion `c`, for `lib`: its type's ports, one function.
fn component<C: Conversion>(c: &C, lib: &Library) -> Component {
    let ty = <C::Is<'static> as Converted>::declared();
    let made = lib.made();
    let ports = |given: bool| made.parts.iter().flat_map(move |p| if given { &p.component.outputs } else { &p.component.inputs });
    // Taken or given as the library's components take or give a value of the type; one none of
    // them has is a plain value of the process.
    let port = |name: &'static str, e: crate::EdgeOf, given: bool| {
        let like = ports(given).chain(ports(!given)).find(|p| p.typed() == e.ty && p.truth_of.is_none());
        let plain = || Port { ty: e.ty, ty_name: e.ty_name, ..Port::of::<()>(name) };
        like.map_or_else(plain, |p| of_its_type(p, name))
    };
    let inputs: Vec<Port> = ty.inputs.iter().map(|i| port(i.name, i.edge, false)).collect();
    // A value given of a type taken is that one changed: it carries its features.
    let output = |o: &crate::OutputOf| {
        let carries = ty.inputs.iter().filter(|i| i.edge.ty == o.edge.ty).map(|i| i.name).collect();
        Port { carries, ..port(o.name, o.edge, true) }
    };
    let how = |p: &Port| if p.stored_form().is_some() { Access::AtAny } else { Access::Calls };
    let function = FnDecl {
        reads: inputs.iter().enumerate().map(|(input, p)| Read::Input { input, how: how(p) }).collect(),
        writes: (0..ty.outputs.len()).map(|port| Write::Output { port, how: Out::One }).collect(),
        // Its code may keep state it does not declare.
        pure: false,
        apis: lib.apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
        ..FnDecl::new("run", Domain::Once)
    };
    let c = c.clone();
    Component {
        is: ty.is,
        outputs: ty.outputs.iter().map(output).collect(),
        inputs,
        functions: vec![function],
        ..Component::new(C::DOC, crate::node_maker(move |_| Box::new(Running(c.clone()))))
    }
}

/// A port named `name` of the type of `like`, without what `like` states of its own component:
/// of the parts it reads or gives, only the member it stands as ([`Port::standing`]).
fn of_its_type(like: &Port, name: &'static str) -> Port {
    let (reads, gives) = if like.standing().is_some() { (like.reads.clone(), like.gives.clone()) } else { Default::default() };
    Port {
        name,
        reads,
        gives,
        need: crate::Need::Always,
        asynchronous: false,
        within: vec![],
        offers: vec![],
        uses: vec![],
        only_with: vec![],
        carries: vec![],
        ..like.clone()
    }
}

/// Declares the node type of a program's own conversions ([`Conversion`]), as
/// [`node_type!`](crate::node_type) declares a library's, and what a run of one takes and gives:
/// `Takes`, a reference per input, and `Gives`, a value per output, by their names; `of` states
/// what each output's data comes from, as there. One to a module.
#[macro_export]
macro_rules! conversion {
    (
        $name:ident: $doc:literal;
        takes { $($input:ident: $takes:ty),+ $(,)? }
        gives { $($output:ident: $gives:ty),+ $(,)? }
        $(of { $($of:tt)* })?
    ) => {
        $crate::node_type! {
            $name: $doc;
            takes { $($input: $takes),+ }
            gives { $($output: $gives),+ }
            $(of { $($of)* })?
            form: $crate::structure::CONVERSION_FORM,
        }

        /// What a run takes.
        pub struct Takes<'a> {
            $(
                #[doc = concat!("The value on its input `", stringify!($input), "`.")]
                pub $input: &'a $takes,
            )+
        }

        /// What a run gives.
        pub struct Gives {
            $(
                #[doc = concat!("The value for its output `", stringify!($output), "`.")]
                pub $output: $gives,
            )+
        }

        impl<'s> $crate::structure::Converted<'s> for $name<'s> {
            const NAME: &'static str = stringify!($name);
            type Takes<'a> = Takes<'a>;
            type Gives = Gives;
            fn declared() -> $crate::NodeType {
                node_type()
            }
            fn taken<'a>(io: &'a $crate::Io) -> Takes<'a> {
                let mut inputs = 0..;
                Takes { $($input: io.input::<$takes>(inputs.next().unwrap()),)+ }
            }
            fn give(gives: Gives, io: &mut $crate::Io) {
                let mut outputs = 0..;
                $(io.put(outputs.next().unwrap(), gives.$output);)+
            }
        }
    };
}
