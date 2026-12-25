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
    /// The parts of the same value it is computed from, by name: asking it asks them too, on
    /// every edge that holds it ([`Parts::closed`]).
    pub needs: &'static [&'static str],
}

/// The parts of a type that follow from what every value of it holds (a hit's far side, from
/// its cell and the ray), stated once by the type: a provider that does not give one has it
/// given by the type, only where a reader asks for it ([`Port::follows`](field@Port::follows)). A
/// provider with a better answer gives the part itself, as any part.
#[derive(Clone, Copy, Debug)]
pub struct Follows {
    /// The parts (by name) that follow.
    pub parts: &'static [&'static str],
    /// The value `v` giving the parts whose bits are set, natively (the value a provider's
    /// object put).
    pub native: fn(&Value, u32) -> Value,
    /// Per API whose code is text, the code around a provider's function giving the parts:
    /// `$self.PORT.given_NAME`, of the signature of the provider's `$self.PORT.NAME` and calling
    /// it, compiled in as the function a reader calls; in it lines `$holds PORT.PART` choose by
    /// whether the part is one given so. The scalar code names `given(value, bits)` beside
    /// the type's other functions, alike.
    pub code: &'static [(&'static str, &'static str)],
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
    /// The parts (by name) its input nodes state by their knobs (`input NAME : TYPE PART=1`),
    /// features requested where the value enters the structure, not given on demand: an edge holds
    /// those its input node states, carried forward through the nodes that pass the value on;
    /// a reader reading one only reads it where it is held ([`crate::parts`]).
    pub stated: &'static [&'static str],
    /// Each part is a member: a value of its own, its stored form the variant holding that part
    /// alone ([`crate::members`]). A node reading a part is given only that member, and a member
    /// no node reads is neither fed, stored nor bound.
    pub members: bool,
    /// The knobs an input node of the type holds besides its value, each acting on the member
    /// its path names ([`crate::InputKnob::member`]); a type of members states them here, having
    /// no stored form. Empty: none.
    pub input_knobs: &'static [crate::InputKnob],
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
    /// The most parts a type may state: a set of them is the bits of a `u32`, and the set of all
    /// is worked as one bit past the last, less one.
    pub const MOST: usize = 31;
    /// The bits of all its parts.
    pub fn all(&self) -> u32 {
        (1 << self.parts.len()) - 1
    }
    /// The sets of its parts a check of the type goes over, each once: none, each part alone and
    /// all, so its work grows with the parts, not with the sets of them.
    pub fn sets_checked(&self) -> Vec<u32> {
        let mut sets = vec![0];
        sets.extend((0..self.parts.len()).map(|k| 1 << k));
        if self.parts.len() > 1 {
            sets.push(self.all());
        }
        sets
    }
    /// The bits of the parts named in `names` (other names ignored); a name `PART.SUB` (a
    /// part of a member, [`Parts::members`]) names its part `PART`.
    pub fn bits<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> u32 {
        let head = |n: &'a str| n.split_once('.').map_or(n, |(h, _)| h);
        names.into_iter().filter_map(|n| self.parts.iter().position(|p| p.name == head(n))).fold(0, |m, k| m | 1 << k)
    }
    /// `bits` with the bits of the parts each part set needs ([`TypePart::needs`]), and those
    /// they need, to the end: what asking the parts of `bits` asks.
    pub fn closed(&self, mut bits: u32) -> u32 {
        loop {
            let needed = self.names(bits).into_iter().filter_map(|n| self.parts.iter().find(|p| p.name == n)).fold(bits, |m, p| m | self.bits(p.needs.iter().copied()));
            if needed == bits {
                return bits;
            }
            bits = needed;
        }
    }
    /// The bits of the parts its input nodes state ([`Parts::stated`](field@Parts::stated)).
    pub fn stated_bits(&self) -> u32 {
        self.bits(self.stated.iter().copied())
    }
    /// The names of the parts whose bits are set in `held`.
    pub fn names(&self, held: u32) -> Vec<&'static str> {
        self.parts.iter().enumerate().filter(|(k, _)| held >> k & 1 == 1).map(|(_, p)| p.name).collect()
    }
}

/// A family of element types stating parts given on demand ([`Parts`]): its container of
/// elements (a field of them) holding any set of its parts is one type, the set known at run
/// time, laid out as code naming the set lays out its elements. So a generic container port
/// states the parts of the elements it holds without naming them, and they without naming it.
pub trait Family: 'static {
    /// The parts, in the order of their bits.
    const PARTS: &'static [TypePart];
    /// The set of all its parts: the shape its sets of parts are sets of.
    type Shape: Set;
    /// The category of its elements; the container states its own around it.
    const CATEGORY: Category;
    /// The port of its container of elements holding the parts whose bits are set in `held`,
    /// stating no category (the container's: [`Family::CATEGORY`] its element's).
    fn port(held: u32) -> Port;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const fn part(name: &'static str) -> TypePart {
        TypePart { name, doc: "", needs: &[] }
    }

    fn parts(parts: &'static [TypePart], of: impl Fn(u32) -> Port + Send + Sync + 'static) -> Parts {
        Parts { parts, variant: variant(of), stated: &[], members: false, input_knobs: &[] }
    }

    /// A port of a type of three parts is made holding a set of them by one call of the type's
    /// variant, not one per set: it and its stored form say the set, the type's code is that of
    /// the variant and the port's own stays; so by the parts' names, in their order alone.
    #[test]
    fn a_port_holding_parts_is_made_by_one_variant() {
        const THREE: &[TypePart] = &[part("a"), part("b"), part("c")];
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        fn of(held: u32) -> Port {
            CALLS.fetch_add(1, Ordering::Relaxed);
            const CODE: [&str; 8] = ["0", "1", "2", "3", "4", "5", "6", "7"];
            Port::of::<u32>("").code("text", CODE[held as usize]).stored(Stored::new(1, |_| vec![], |_, _, _| Box::new(())))
        }
        let port = of(0).parts(parts(THREE, of)).code("text", "own");
        let calls = |of: &dyn Fn() -> Port| {
            let before = CALLS.load(Ordering::Relaxed);
            (of(), CALLS.load(Ordering::Relaxed) - before)
        };
        let (held, n) = calls(&|| port.holding(0b101));
        assert_eq!((n, held.held, held.stored.unwrap().held), (1, 0b101, 0b101));
        assert_eq!(held.decls("text"), ["5", "own"]);
        assert_eq!(held.holding(0b1010).decls("text"), ["2", "own"], "bits past the parts are ignored");
        let named = |names: &[&str]| port.holding_parts(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        let (held, n) = calls(&|| named(&["b", "c"]).expect("its parts"));
        assert_eq!((n, held.held), (1, 0b110));
        assert!(named(&["c", "b"]).is_none() && named(&["b", "d"]).is_none());
        assert_eq!(port.parts.unwrap().sets_checked(), [0, 1, 2, 4, 7]);
    }

    /// A type of more parts than a set of them has bits for is refused, saying how many it may
    /// state; one of as many as that holds them all.
    #[test]
    fn a_type_of_too_many_parts_is_refused() {
        const MANY: &[TypePart] = &[part("p"); Parts::MOST + 1];
        let of = |_| Port::of::<u32>("");
        let port = of(0).parts(parts(&MANY[1..], of));
        assert_eq!(port.holding(!0).held.count_ones() as usize, Parts::MOST);
        let refused = std::panic::catch_unwind(|| of(0).parts(parts(MANY, of))).expect_err("refused");
        let why = refused.downcast_ref::<String>().expect("said");
        assert!(why.contains("states 32 parts") && why.contains("31 at most"), "{why}");
    }
}
