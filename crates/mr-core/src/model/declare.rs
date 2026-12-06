//! A component's ports and functions declared once, as the named fields of a struct of its
//! own: [`Declare`] takes each port or function in turn and hands back its handle ([`InPort`],
//! [`OutPort`], [`Func`]), the field the component's facts ([`Read`], [`Write`], [`Domain`],
//! [`Extent`]) and code ([`Io::read`], [`Io::write`], a call's function) name it by. The lists
//! the core reads ([`Component::inputs`], [`Component::outputs`], [`Component::functions`]) are
//! derived from it, in the order declared, so no position is written by hand: a port named
//! wrongly is a compile error, and moving one moves every use of it.
use super::*;

/// An input of a component, by its handle from [`Declare::input`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InPort(usize);

/// An output of a component, by its handle from [`Declare::output`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutPort(usize);

/// A function of a component, by its handle from [`Declare::function`]: what a node's
/// [`DynNode::call`] is called with equals it (`f == p.update`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Func(usize);

impl InPort {
    /// Its index among the component's inputs, for what still takes one.
    pub fn index(self) -> usize {
        self.0
    }
    /// A function's read of it, the way `how` says.
    pub fn read(self, how: Access) -> Read {
        Read::Input { input: self.0, how }
    }
    /// The extent of a grid stated from its value by `shape` ([`Extent`]).
    pub fn extent(self, shape: fn(&[u32]) -> [u32; 2]) -> Extent {
        Extent { input: self.0, shape }
    }
    /// A function's domain over the items of the set it carries ([`Domain::Items`]).
    pub fn items(self) -> Domain {
        Domain::Items { input: self.0 }
    }
}

impl OutPort {
    /// Its index among the component's outputs, for what still takes one.
    pub fn index(self) -> usize {
        self.0
    }
    /// A function's write of it, the way `how` says.
    pub fn write(self, how: Out) -> Write {
        Write::Output { port: self.0, how }
    }
}

impl Func {
    /// Its index among the component's functions.
    pub fn index(self) -> usize {
        self.0
    }
}

impl PartialEq<Func> for usize {
    fn eq(&self, f: &Func) -> bool {
        *self == f.0
    }
}

/// What a component's ports and functions are, gathered in the order declared; each call hands
/// back the handle its struct keeps as a field.
#[derive(Default)]
pub struct Declare {
    /// Its inputs, in the order declared.
    pub inputs: Vec<Port>,
    /// Its outputs, in the order declared.
    pub outputs: Vec<Port>,
    /// Its functions, in the order declared.
    pub functions: Vec<FnDecl>,
}

impl Declare {
    /// The input `port`.
    pub fn input(&mut self, port: Port) -> InPort {
        self.inputs.push(port);
        InPort(self.inputs.len() - 1)
    }
    /// The output `port`.
    pub fn output(&mut self, port: Port) -> OutPort {
        self.outputs.push(port);
        OutPort(self.outputs.len() - 1)
    }
    /// The function `function`.
    pub fn function(&mut self, function: FnDecl) -> Func {
        self.functions.push(function);
        Func(self.functions.len() - 1)
    }
}

impl Component {
    /// A component described by `doc` whose ports and functions `declare` states, as a struct
    /// of their handles `P`; each node is made by `new` from its knobs and those handles, which
    /// its code names them by. Stating nothing else, as [`Component::new`]: a declaration
    /// states what differs (`..Component::declared(doc, Ports::declare, new)`).
    pub fn declared<P: Copy + Send + Sync + 'static>(
        doc: &'static str,
        declare: fn(&mut Declare) -> P,
        new: impl Fn(&Knobs, P) -> Box<dyn DynNode> + Send + Sync + 'static,
    ) -> Component {
        let mut d = Declare::default();
        let p = declare(&mut d);
        Component {
            inputs: d.inputs,
            outputs: d.outputs,
            functions: d.functions,
            ..Component::new(doc, node_maker(move |k| new(k, p)))
        }
    }
}

impl Io<'_> {
    /// The value on input `input`, of the type the input declares.
    pub fn read<T: Any>(&self, input: InPort) -> &T {
        self.input(input.0)
    }
    /// The value on input `input` if it is connected (an optional or alternative input).
    pub fn read_if<T: Any>(&self, input: InPort) -> Option<&T> {
        self.input_if(input.0)
    }
    /// Stores output `output`.
    pub fn write<T: Any + Send + Sync>(&mut self, output: OutPort, value: T) {
        self.put(output.0, value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Plain;

    impl DynNode for Plain {
        fn call(&mut self, _: usize, _: &mut Io) {}
    }

    #[derive(Clone, Copy)]
    struct Ports {
        a: InPort,
        b: InPort,
        out: OutPort,
        first: Func,
        second: Func,
    }

    impl Ports {
        fn declare(d: &mut Declare) -> Ports {
            let (a, b) = (d.input(Port::of::<u32>("a")), d.input(Port::of::<f32>("b").optional()));
            let out = d.output(Port::of::<u32>("out"));
            Ports {
                a,
                b,
                out,
                first: d.function(FnDecl {
                    reads: vec![b.read(Access::AtAny), Read::State],
                    writes: vec![Write::State],
                    ..FnDecl::new("first", Domain::Once)
                }),
                second: d.function(FnDecl {
                    reads: vec![a.read(Access::AtOwn)],
                    writes: vec![out.write(Out::One)],
                    ..FnDecl::new("second", a.items())
                }),
            }
        }
    }

    /// The lists the core reads are the handles' in the order declared, and the facts name
    /// what the handles name.
    #[test]
    fn the_declaration_is_derived_from_the_handles_in_order() {
        let c = Component::declared("", Ports::declare, |_, _| Box::new(Plain));
        let names = |ports: &[Port]| ports.iter().map(|p| p.name).collect::<Vec<_>>();
        assert_eq!((names(&c.inputs), names(&c.outputs)), (vec!["a", "b"], vec!["out"]));
        assert_eq!(c.inputs[1].need, Need::Optional);
        let p = Ports::declare(&mut Declare::default());
        assert_eq!((p.a.index(), p.b.index(), p.out.index()), (0, 1, 0));
        assert!(0 == p.first && 1 == p.second && 1 != p.first);
        let f = |n: &str| c.functions.iter().find(|f| f.name == n).unwrap();
        assert!(f("first").reads_input(1) && !f("first").reads_input(0) && f("first").writes_state());
        assert!(f("second").writes_output(0) && f("second").domain == Domain::Items { input: 0 });
    }
}
