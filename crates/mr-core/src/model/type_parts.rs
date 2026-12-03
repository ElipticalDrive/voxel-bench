//! The parts of a type its providers give on demand, and the families of element types
//! holding them.
use super::*;

/// A part of a type that providers give on demand ([`Parts`]): something they must do extra
/// work to give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypePart {
    /// The part's name, which nodes' `parts` and `reads` use.
    pub name: &'static str,
    /// What the part is and what it costs a provider to give.
    pub doc: &'static str,
}

/// The parts a type states its providers give on demand, and the type holding each set of
/// them. An edge's value holds the parts its readers read, traced back through the nodes that
/// carry them ([`crate::parts`]); nothing else holds or computes them. Each set of parts held is
/// a type of its own: its Rust type, its stored form and its declarations per API, so an edge
/// whose readers read none holds the narrow element and no code of a part is built.
#[derive(Clone)]
pub struct Parts {
    /// The parts the type states, in the order of their bits.
    pub parts: &'static [TypePart],
    /// The port of the type holding the parts whose bits are set in `held` (bit k:
    /// `parts[k]`); 0: none, the type as declared. Its name and the facts of the node's port
    /// are taken from the port it replaces.
    pub variant: Variant,
}

/// Gives a type's port holding the parts whose bits are set ([`Parts::variant`]).
pub type Variant = std::sync::Arc<dyn Fn(u32) -> Port + Send + Sync>;

/// `f` held as a [`Variant`].
pub fn variant(f: impl Fn(u32) -> Port + Send + Sync + 'static) -> Variant {
    std::sync::Arc::new(f)
}

impl std::fmt::Debug for Parts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Parts").field("parts", &self.parts).finish_non_exhaustive()
    }
}

impl Parts {
    /// The bits of the parts named in `names` (other names ignored).
    pub fn bits<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> u32 {
        names.into_iter().filter_map(|n| self.parts.iter().position(|p| p.name == n)).fold(0, |m, k| m | 1 << k)
    }
    /// The names of the parts whose bits are set in `held`.
    pub fn names(&self, held: u32) -> Vec<&'static str> {
        self.parts.iter().enumerate().filter(|(k, _)| held >> k & 1 == 1).map(|(_, p)| p.name).collect()
    }
}

/// A family of element types stating parts given on demand ([`Parts`]): per set of parts held,
/// the element holding them, put into any container of elements ([`Container`]). So a generic
/// container type (a field of elements) states the parts of the elements it holds without
/// naming them, and they without naming it.
pub trait Family: 'static {
    /// The parts, in the order of their bits.
    const PARTS: &'static [TypePart];
    /// The port of container `C` of the element holding the parts whose bits are set in `held`.
    fn port<C: Container>(held: u32) -> Port;
}

/// A container type generic over its element ([`Family`]).
pub trait Container {
    /// Its port (unnamed) holding elements `T`.
    fn port<T: Element>() -> Port;
}
