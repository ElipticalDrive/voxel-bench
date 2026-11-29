//! What a part declares about itself: ports typed by the value they carry, knobs, and per
//! function the facts the system needs to drive it (domain, reads, writes, purity, APIs). The
//! system holds no list of types or components; it compares what parts declare.
use std::any::{Any, TypeId};

use crate::{Screen, image::Image};

/// A value on an edge, as the system holds it. Its concrete type is the port's carried type.
pub type Value = Box<dyn Any + Send + Sync>;

/// An input or output of a component. Two ports match when they carry the same Rust type; each
/// edge type defines the carried type of its values (an `Arc` of a trait object for a type of
/// open functions, a stored form for a grid or a set of items). Edge types give constructors
/// that also say what WGSL code needs of the type ([`Port::wgsl`], [`Port::stored`]).
#[derive(Clone, Debug)]
pub struct Port {
    pub name: &'static str,
    pub ty: TypeId,
    /// The carried type's name, for diagnostics.
    pub ty_name: &'static str,
    /// WGSL declarations (structs) code using values of this type needs.
    pub wgsl: &'static str,
    /// The type's stored form on a GPU, if it has one: how values cross between devices.
    pub stored: Option<Stored>,
    /// For an input: whether the node needs it connected.
    pub need: Need,
}

/// What a node needs of one of its inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// It must be connected.
    Always,
    /// It may be left unconnected.
    Optional,
    /// One of a group of alternative interfaces: at least one input of the group named so must
    /// be connected.
    OneOf(&'static str),
}

impl Port {
    pub fn of<T: Any + Send + Sync>(name: &'static str) -> Port {
        Port {
            name,
            ty: TypeId::of::<T>(),
            ty_name: std::any::type_name::<T>(),
            wgsl: "",
            stored: None,
            need: Need::Always,
        }
    }
    /// An input the node can do without.
    pub fn optional(mut self) -> Port {
        self.need = Need::Optional;
        self
    }
    /// An input that is one of the alternatives in `group`.
    pub fn one_of(mut self, group: &'static str) -> Port {
        self.need = Need::OneOf(group);
        self
    }
    pub fn wgsl(mut self, decls: &'static str) -> Port {
        self.wgsl = decls;
        self
    }
    pub fn stored(mut self, stored: Stored) -> Port {
        self.wgsl = stored.decls;
        self.stored = Some(stored);
        self
    }
}

/// A value type with a fixed layout on a GPU: a WGSL type of `WORDS` 32-bit words.
pub trait GpuElement: Sized + Send + Sync + 'static {
    /// Its WGSL type's name.
    const WGSL_TYPE: &'static str;
    /// The WGSL declarations its type needs (empty for a built-in type).
    const WGSL_DECLS: &'static str;
    const WORDS: usize;
    fn write(&self, out: &mut Vec<u32>);
    fn read(words: &[u32]) -> Self;
}

/// How values of a stored type cross between devices: an array of one WGSL element per index,
/// written once per type (a generic type writes it once for all its parameters).
#[derive(Clone, Copy, Debug)]
pub struct Stored {
    /// The element's WGSL type.
    pub element: &'static str,
    pub decls: &'static str,
    pub words: usize,
    pub upload: fn(&Value) -> Vec<u32>,
    pub download: fn(&[u32], Screen) -> Value,
}

/// A knob of a component: a number set in the graph, with its default.
#[derive(Clone, Debug)]
pub struct KnobDecl {
    pub name: &'static str,
    pub default: f64,
    pub doc: &'static str,
}

/// The knob values a node was made with, in the component's declared order.
#[derive(Clone, Debug, Default)]
pub struct Knobs {
    pub values: Vec<(&'static str, f64)>,
}

impl Knobs {
    pub fn get(&self, name: &str) -> f64 {
        self.values
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| *v)
            .unwrap_or_else(|| panic!("knob `{name}` not declared"))
    }
}

/// What one call of a function covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Domain {
    /// Once per frame.
    Once,
    /// Once per pixel of the frame.
    Screen,
    /// Once per item of the set an input carries (its index).
    Items { input: usize },
    /// Called with any argument by whoever reads the output (a ray, a cell). In the dynamic
    /// form the node hands over, once per frame, a value whose functions readers call.
    Open,
}

/// How a function reads one of its inputs or the node's own state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// At the call's own index (pointwise).
    AtOwn,
    /// At any index (gather).
    AtAny,
    /// By calling the input's open functions.
    Calls,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    Input { input: usize, how: Access },
    State,
}

/// How a function writes an output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    /// One value at its own index (for `Once`, the frame's one value).
    One,
    /// Zero or more items into a set.
    Emit,
    /// A value of open functions that readers call.
    Callable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Write {
    State,
    Output { port: usize, how: Out },
}

/// One function of a component and the facts it states. The list of facts may grow when a
/// technique needs more.
#[derive(Clone, Debug)]
pub struct FnDecl {
    pub name: &'static str,
    pub domain: Domain,
    pub reads: Vec<Read>,
    pub writes: Vec<Write>,
    /// No effect beyond what `writes` declares.
    pub pure: bool,
    /// The APIs it has code for (on the devices of its kernel).
    pub apis: Vec<&'static str>,
}

impl FnDecl {
    pub fn writes_state(&self) -> bool {
        self.writes.contains(&Write::State)
    }
    pub fn reads_state(&self) -> bool {
        self.reads.contains(&Read::State)
    }
    pub fn reads_input(&self, input: usize) -> bool {
        self.reads
            .iter()
            .any(|r| matches!(r, Read::Input { input: i, .. } if *i == input))
    }
    pub fn writes_output(&self, port: usize) -> bool {
        self.writes
            .iter()
            .any(|w| matches!(w, Write::Output { port: p, .. } if *p == port))
    }
}

/// A component as it declares itself: everything the system knows of it. Its name is its
/// directory's, given by the library.
pub struct Component {
    pub doc: &'static str,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
    pub knobs: Vec<KnobDecl>,
    pub functions: Vec<FnDecl>,
    /// Makes a node in the dynamic form.
    pub new: fn(&Knobs) -> Box<dyn DynNode>,
    /// The WGSL code of the functions whose `apis` hold `"wgsl"`, in the form
    /// [`crate::gpu`] describes.
    pub wgsl: Option<&'static str>,
}

/// A node in the dynamic form: its inputs read through the system and every output stored. It
/// has no control of its own: the system calls its functions, by index into
/// [`Component::functions`], when and as often as it decides.
pub trait DynNode: Send {
    fn call(&mut self, function: usize, io: &mut Io);
    /// For the node's WGSL code: a number that changes whenever [`DynNode::gpu_words`] would.
    fn gpu_version(&self) -> u64 {
        0
    }
    /// For the node's WGSL code: the contents of its bindings `$bind.0`, `$bind.1`, ..., from
    /// the node's state where it lives (its layout is the component's own business).
    fn gpu_words(&self) -> Vec<Vec<u32>> {
        vec![]
    }
    /// For a node whose state lives on the GPU (its functions writing state run there): called
    /// after each such call, with `read(K)` reading back its binding `$bind.K` (a wait for the
    /// GPU). If its code asked for more room than its bindings have (in words of its own, read
    /// here), it returns the new contents of every binding, the old contents moved across; the
    /// system then replaces them and runs the call again. `None`: nothing to grow.
    fn gpu_grow(&mut self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<Vec<Vec<u32>>> {
        let _ = read;
        None
    }
}

/// What a call sees: the values bound to its inputs, places for its outputs, the frame size.
pub struct Io<'a> {
    pub(crate) inputs: Vec<Option<&'a Value>>,
    pub(crate) outputs: Vec<Option<Value>>,
    pub screen: Screen,
}

impl Io<'_> {
    /// The value on input `i`, of the type the input declares.
    pub fn input<T: Any>(&self, i: usize) -> &T {
        self.input_if::<T>(i)
            .unwrap_or_else(|| panic!("input {i} has no value this frame"))
    }
    /// The value on input `i` if it is connected (an optional or alternative input).
    pub fn input_if<T: Any>(&self, i: usize) -> Option<&T> {
        self.inputs[i].map(|v| {
            v.downcast_ref()
                .unwrap_or_else(|| panic!("input {i} is not a {}", std::any::type_name::<T>()))
        })
    }
    /// Stores output `i`.
    pub fn put<T: Any + Send + Sync>(&mut self, i: usize, value: T) {
        self.outputs[i] = Some(Box::new(value));
    }
}

/// A way to show values of one carried type as an image; edge types offer them.
pub struct Observer {
    pub ty: TypeId,
    pub image: fn(&Value) -> Image,
}

/// Makes an [`Observer`] for values of type `$t` from a `fn(&$t) -> Image`.
#[macro_export]
macro_rules! observer {
    ($t:ty, $f:expr) => {
        $crate::Observer {
            ty: ::std::any::TypeId::of::<$t>(),
            image: |v: &$crate::Value| {
                ($f)(
                    v.downcast_ref::<$t>()
                        .expect("observer applied to its own type"),
                )
            },
        }
    };
}

/// Gives a component's declaration.
pub type MakeComponent = fn() -> Component;

/// The parts the system may use: components by name and the observers edge types offer.
pub struct Library {
    pub components: Vec<(&'static str, MakeComponent)>,
    pub observers: Vec<Observer>,
}

impl Library {
    pub fn component(&self, name: &str) -> Option<Component> {
        self.components
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, f)| f())
    }
}
