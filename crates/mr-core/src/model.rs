//! What a part declares about itself: ports typed by the value they carry, knobs, and per
//! function the facts the system needs to drive it (domain, reads, writes, purity, APIs). The
//! system holds no list of types or components; it compares what parts declare.
use std::any::{Any, TypeId};


/// A value on an edge, as the system holds it. Its concrete type is the port's carried type.
pub type Value = Box<dyn Any + Send + Sync>;

/// An input or output of a component. Two ports match when they carry the same Rust type; each
/// edge type defines the carried type of its values (an `Arc` of a trait object for a type of
/// open functions, a stored form for a grid or a set of items). Edge types give constructors
/// that also say what code of each API needs of the type ([`Port::code`], [`Port::stored`]).
#[derive(Clone, Debug)]
pub struct Port {
    /// The port's name on its component.
    pub name: &'static str,
    /// The Rust type the port carries; ports match when these are equal.
    pub ty: TypeId,
    /// The carried type's name, for diagnostics.
    pub ty_name: &'static str,
    /// Per API, the declarations code using values of this type needs (and, for a type of
    /// open functions, the signatures a provider defines, as a comment).
    pub code: Vec<(&'static str, &'static str)>,
    /// The type's stored form, if it has one: values as words, how they cross between
    /// devices and how code of an API that holds words sees them.
    pub stored: Option<Stored>,
    /// For an input: whether the node needs it connected.
    pub need: Need,
    /// For an input: whether it takes an asynchronous edge (a value arriving at a time not
    /// known in advance; see [`crate::Program`]). An input that does not declare it refuses one.
    pub asynchronous: bool,
    /// Regions of its type's values ([`Region`]): on an input, the node accepts only values
    /// inside each region whose knob setting it is made with; on an output, it gives only
    /// values inside each region whose knob setting it is made with.
    pub within: Vec<Within>,
    /// The optional functions its type states ([`TypeFn`]), stated by the edge type.
    pub type_fns: Vec<TypeFn>,
    /// For an output: the optional functions of its type its node gives itself (the others
    /// are its type's default or adapter where a reader calls them).
    pub offers: Vec<&'static str>,
    /// For an input: the optional functions of its type its node's code depends on, and how
    /// ([`Use`]).
    pub uses: Vec<(&'static str, Use)>,
    /// For a type of open functions: its empty value, if the type states one ([`Empty`]).
    pub empty: Option<Empty>,
    /// The features it exists only with ([`Feature`]), all of them together; none: always. An
    /// input not bound, an output not written, a function writing only such outputs not built
    /// or called, where one of them is off for the node.
    pub only_with: Vec<Feature>,
    /// For an output: the inputs (by name) whose features it carries: it supports every
    /// feature the value bound to one of them supports. Of an input whose type states parts of
    /// the same names (its own type, or another), it also passes on the demand for parts
    /// ([`Parts`]): what its readers read, the input must hold.
    pub carries: Vec<&'static str>,
    /// The parts its type states that providers give on demand ([`Parts`]), stated by the
    /// edge type.
    pub parts: Option<Parts>,
    /// For an input: the parts of its type (by name) the node reads, each always or only with
    /// one of the node's own features on.
    pub reads: Vec<(&'static str, Option<Feature>)>,
}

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

/// A feature of the rendered result (lighting, transparency, ...), declared by the library: a
/// name and what it is. A port states those it exists only with ([`Port::only_with`]); which
/// features a graph's output supports is traced from such facts ([`crate::features`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feature {
    /// The feature's name: what graph files' output knobs are called ([`crate::features`]).
    pub name: &'static str,
    /// What the feature is.
    pub doc: &'static str,
}

/// The empty value of a type of open functions, as the type states it from its contract (a
/// query: every ray misses; a volume: no cell): the Rust value native code calls, and per API
/// holding words the code defining the type's functions as those of an output named `value`
/// (`$self.value.NAME`). What a late or asynchronous edge carries in a frame with no value.
#[derive(Clone, Copy, Debug)]
pub struct Empty {
    /// The value native code calls: the empty one.
    pub native: fn() -> Value,
    /// Per API holding words, the code defining the type's functions for it.
    pub code: &'static [(&'static str, &'static str)],
    /// The optional functions of the type ([`TypeFn`]) its code defines, by name; the others
    /// are the type's default.
    pub offers: &'static [&'static str],
}


/// A function of an edge type that only makes a structure faster (is this whole cube
/// empty?): optional, stated by the type with a default that is always right. A provider
/// offers it or not ([`Port::offers`]); a reader's code is chosen at compile time from what its
/// input offers ([`Use`]), never by a branch while running.
#[derive(Clone, Copy, Debug)]
pub struct TypeFn {
    /// The function's name, as providers write it and readers call it.
    pub name: &'static str,
    /// Per API whose code is text, the type's default in place of a provider's own: a
    /// function written as the provider's (`$self.PORT.NAME`, `PORT` standing for the port's
    /// name). For a native API the default is the type's own code (a trait's default method).
    pub default: &'static [(&'static str, &'static str)],
    /// Per API, the adapter: code giving the function from the type's other functions, which
    /// works for every provider but slower; given to a reader that requires the function
    /// where its provider lacks it. Text as for `default`; for a native API the entry names
    /// the type's own code (the reader's node object calls it). Empty: none, and a reader
    /// requiring it is refused with a provider lacking it.
    pub adapter: &'static [(&'static str, &'static str)],
}

/// A position an edge type's open functions may hand back and take again (a *cursor*), so a
/// walk through a hierarchy resumes where the last call left it instead of starting at the
/// top. A type states it as an optional function ([`TypeFn`], conventionally named `cursor`)
/// whose functions take it; a provider offering it chooses its value's type, private to its
/// code; a provider not offering it has the empty cursor, and a reader choosing ([`Use`])
/// builds its code without it, as if cursors did not exist. The caller keeps the value
/// between calls and never looks inside; it is no part of what a node gives (it lives within
/// one caller's code) and every value starts as all zero words.
///
/// As native code holds it: [`Cursor::WORDS`] words, fixed at compile time, of which the
/// provider's type ([`CursorValue`]) uses its own number; only the provider's code reads
/// them. Text code holds the provider's own type, named per provider by its API (in WGSL
/// `$INPUT.cursor`).
#[derive(Clone, Copy, Default)]
pub struct Cursor {
    words: [u32; Cursor::WORDS],
}

impl Cursor {
    /// The words a native cursor holds; a provider's type uses at most these.
    pub const WORDS: usize = 8;
    /// For the provider's code: the value it last put (all zero words before).
    #[inline]
    pub fn get<T: CursorValue>(&self) -> T {
        const { assert!(T::WORDS <= Cursor::WORDS, "a cursor value larger than a cursor") };
        T::load(&self.words[..T::WORDS])
    }
    /// For the provider's code: keeps `value` for the next call.
    #[inline]
    pub fn put<T: CursorValue>(&mut self, value: T) {
        const { assert!(T::WORDS <= Cursor::WORDS, "a cursor value larger than a cursor") };
        value.store(&mut self.words[..T::WORDS]);
    }
}

/// A provider's cursor value as native code keeps it in a [`Cursor`]: its words, all zero for
/// the value a walk starts from.
pub trait CursorValue: Copy {
    /// The words of its stored form; at most [`Cursor::WORDS`].
    const WORDS: usize;
    /// The value from `WORDS` words.
    fn load(words: &[u32]) -> Self;
    /// Writes the value into `WORDS` words.
    fn store(self, words: &mut [u32]);
}

/// How a reader uses an optional function of its input's type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// It has code with the function and code without; the one built is chosen at compile
    /// time from whether the input offers it (text code: lines `$if INPUT.NAME`, `$else`,
    /// `$end`, see [`chosen_code`]; a native node object: [`Knobs::offered`]).
    Chooses,
    /// It needs the function: the provider's own where offered, else the type's adapter
    /// ([`TypeFn::adapter`]), chosen at compile time.
    Requires,
}

/// `src` with each choice resolved: a line `$if INPUT.NAME` keeps the lines up to the matching
/// `$else` (or `$end`) when `offered(INPUT, NAME)` and those after `$else` up to `$end`
/// otherwise (choices nest); the marking lines and the code not chosen are left out. A line
/// `$with FEATURE` chooses alike by whether the node is made with that feature: every feature
/// here (see [`chosen`] for a node's).
pub fn chosen_code(src: &str, offered: impl Fn(&str, &str) -> bool) -> Result<String, String> {
    chosen(src, offered, |_| true, |_, _| false)
}

/// [`chosen_code`], a line `$with FEATURE` choosing by `with(FEATURE)`: whether the node is
/// made with it ([`Knobs::with`]); a line `$holds PORT.PART` by `holds(PORT, PART)`: whether
/// the value on its input or output `PORT` holds the part `PART` of its type
/// ([`Knobs::input_holds`], [`Knobs::output_holds`]).
pub fn chosen(
    src: &str,
    offered: impl Fn(&str, &str) -> bool,
    with: impl Fn(&str) -> bool,
    holds: impl Fn(&str, &str) -> bool,
) -> Result<String, String> {
    let mut out = String::with_capacity(src.len());
    // Per open choice: whether its condition held, whether in its `$else` part.
    let mut open: Vec<(bool, bool)> = vec![];
    for line in src.lines() {
        let t = line.trim();
        if let Some(cond) = t.strip_prefix("$if ") {
            let (input, name) = cond.trim().split_once('.').ok_or(format!("`{t}` is not `$if INPUT.NAME`"))?;
            open.push((offered(input, name), false));
        } else if let Some(feature) = t.strip_prefix("$with ") {
            open.push((with(feature.trim()), false));
        } else if let Some(cond) = t.strip_prefix("$holds ") {
            let (port, part) = cond.trim().split_once('.').ok_or(format!("`{t}` is not `$holds PORT.PART`"))?;
            open.push((holds(port, part), false));
        } else if t == "$else" {
            let last = open.last_mut().ok_or("`$else` without `$if`")?;
            if last.1 {
                return Err("two `$else` in one choice".into());
            }
            last.1 = true;
        } else if t == "$end" {
            open.pop().ok_or("`$end` without `$if`")?;
        } else if open.iter().all(|&(held, other)| held != other) {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !open.is_empty() {
        return Err("`$if` without `$end`".into());
    }
    Ok(out)
}

/// A region of the values of one edge type, stated by the edge type: a name for reports and a
/// test of a value. A technique states the regions of inputs it
/// accepts ([`Port::within`]); a generator states the regions it can be asked to stay inside,
/// and how. A region may take a number (a tolerance) from a knob of the node stating it
/// ([`Takes::Knob`]): the test and the generator staying inside are given the knob's value.
#[derive(Clone, Copy, Debug)]
pub struct Region {
    /// The region's name, for reports.
    pub name: &'static str,
    /// The carried type of the values it is a region of.
    pub ty: fn() -> TypeId,
    /// The number it takes, if any.
    pub takes: Takes,
    /// Whether a value lies inside, given the number (0 when it takes none).
    pub test: fn(&Value, f64) -> bool,
}

/// The number a [`Region`] takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Takes {
    /// None.
    Nothing,
    /// The value of this knob of the node stating the region.
    Knob(&'static str),
    /// This number.
    Number(f64),
}

impl Region {
    /// The region of a node whose knobs have the values `knob` gives.
    pub fn at(self, knob: impl Fn(&str) -> f64) -> Region {
        match self.takes {
            Takes::Knob(k) => Region { takes: Takes::Number(knob(k)), ..self },
            _ => self,
        }
    }
    /// Whether `v` lies inside; panics while its number is a knob's whose value is not given
    /// ([`Region::at`]).
    pub fn contains(&self, v: &Value) -> bool {
        match self.takes {
            Takes::Nothing => (self.test)(v, 0.0),
            Takes::Number(n) => (self.test)(v, n),
            Takes::Knob(k) => panic!("region `{}` takes the value of knob `{k}`, which is not given", self.name),
        }
    }
}

/// The same region of the same type, whatever its number.
impl PartialEq for Region {
    fn eq(&self, other: &Region) -> bool {
        self.name == other.name && (self.ty)() == (other.ty)()
    }
}

/// A port's region and the knob setting of its node it holds under (each knob at the value
/// given; empty: always).
#[derive(Clone, Copy, Debug)]
pub struct Within {
    /// The region.
    pub region: Region,
    /// The (knob, value) settings of the node under which it holds; all must match.
    pub when: &'static [(&'static str, f64)],
}

impl Within {
    /// Whether it holds for a node made with `knobs`, `default` giving the value of each knob
    /// not in them.
    pub fn holds(&self, knobs: &[(&str, f64)], default: impl Fn(&str) -> f64) -> bool {
        self.when.iter().all(|(k, v)| knobs.iter().find(|(n, _)| n == k).map_or_else(|| default(k), |(_, x)| *x) == *v)
    }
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
    /// A port named `name` carrying values of type `T`: no code, no stored form, needed always,
    /// not asynchronous, with no regions, optional functions or parts. The edge types' constructors
    /// build on it.
    pub fn of<T: Any + Send + Sync>(name: &'static str) -> Port {
        Port {
            name,
            ty: TypeId::of::<T>(),
            ty_name: std::any::type_name::<T>(),
            code: vec![],
            stored: None,
            need: Need::Always,
            asynchronous: false,
            within: vec![],
            type_fns: vec![],
            offers: vec![],
            uses: vec![],
            empty: None,
            only_with: vec![],
            carries: vec![],
            parts: None,
            reads: vec![],
        }
    }
    /// A port of a type whose providers give `parts` on demand ([`Parts`]; for the edge
    /// type's constructor).
    pub fn parts(mut self, parts: Parts) -> Port {
        self.parts = Some(parts);
        self
    }
    /// An input whose node reads the part `part` of its type.
    pub fn reads(self, part: &'static str) -> Port {
        self.reads_part(part, None)
    }
    /// An input whose node reads the part `part` of its type only with its feature `feature`, one
    /// a port of it exists only with ([`Port::only_with`](field@Port::only_with)): another is
    /// refused ([`crate::meta::refused`]).
    pub fn reads_with(self, part: &'static str, feature: Feature) -> Port {
        self.reads_part(part, Some(feature))
    }
    fn reads_part(mut self, part: &'static str, feature: Option<Feature>) -> Port {
        let parts = self.parts.as_ref().unwrap_or_else(|| panic!("{} states no parts", self.ty_name));
        assert!(parts.parts.iter().any(|p| p.name == part), "{} states no part `{part}`", self.ty_name);
        self.reads.push((part, feature));
        self
    }
    /// Why `value`, put on this output, is none: its Rust type is not the one the port carries.
    pub(crate) fn refuses(&self, value: &Value) -> Option<String> {
        // The value's own type, not the box's.
        ((**value).type_id() != self.ty).then(|| format!("put a value of another type on output `{}`, which carries {}", self.name, self.ty_name))
    }
    /// This port as the variant of its type holding `held` ([`Parts::variant`]): its type's
    /// Rust type, stored form, declarations and functions, the node's facts kept.
    pub fn holding(&self, held: u32) -> Port {
        let Some(parts) = &self.parts else { return self.clone() };
        let v = (parts.variant)(held);
        Port {
            name: self.name,
            ty: v.ty,
            ty_name: v.ty_name,
            code: v.code,
            stored: v.stored,
            type_fns: v.type_fns,
            empty: v.empty,
            ..self.clone()
        }
    }
    /// A port that exists only with `feature`, and with every other it says so of
    /// ([`Port::only_with`](field@Port::only_with)).
    pub fn only_with(mut self, feature: Feature) -> Port {
        self.only_with.push(feature);
        self
    }
    /// Whether it exists where a node is made with the features `on` says (by name).
    pub fn exists(&self, on: impl Fn(&'static str) -> bool) -> bool {
        self.only_with.iter().all(|f| on(f.name))
    }
    /// An output carrying the features of the input named `input`, and the demand for the parts
    /// of its own type that input states by name ([`crate::parts`])
    /// ([`Port::carries`](field@Port::carries)).
    pub fn carries(mut self, input: &'static str) -> Port {
        self.carries.push(input);
        self
    }
    /// States an optional function of the port's type (for the edge type's constructor).
    pub fn type_fn(mut self, f: TypeFn) -> Port {
        self.type_fns.push(f);
        self
    }
    /// The optional function of its type named `name`, if it states one.
    pub fn type_fn_named(&self, name: &str) -> Option<&TypeFn> {
        self.type_fns.iter().find(|f| f.name == name)
    }
    /// An output whose node gives the optional function `name` of its type itself.
    pub fn offers(mut self, name: &'static str) -> Port {
        assert!(self.type_fn_named(name).is_some(), "{} states no optional function `{name}`", self.ty_name);
        self.offers.push(name);
        self
    }
    /// An input whose node has code with the optional function `name` and code without
    /// ([`Use::Chooses`]).
    pub fn chooses(mut self, name: &'static str) -> Port {
        assert!(self.type_fn_named(name).is_some(), "{} states no optional function `{name}`", self.ty_name);
        self.uses.push((name, Use::Chooses));
        self
    }
    /// An input whose node needs the optional function `name` ([`Use::Requires`]).
    pub fn requires(mut self, name: &'static str) -> Port {
        assert!(self.type_fn_named(name).is_some(), "{} states no optional function `{name}`", self.ty_name);
        self.uses.push((name, Use::Requires));
        self
    }
    /// Values inside `region` only, when the node's knobs are set as `when` says (see
    /// [`Port::within`](field@Port::within)); the region must be of the port's type.
    pub fn within(mut self, region: Region, when: &'static [(&'static str, f64)]) -> Port {
        assert!((region.ty)() == self.ty, "region `{}` is not of {}", region.name, self.ty_name);
        self.within.push(Within { region, when });
        self
    }
    /// An input that takes an asynchronous edge as well as an edge in the frame: each frame it
    /// holds the next value its producer finished, or the empty value of its type.
    pub fn asynchronous(mut self) -> Port {
        self.asynchronous = true;
        self
    }
    /// A type of open functions with an empty value ([`Empty`]).
    pub fn empty(mut self, empty: Empty) -> Port {
        self.empty = Some(empty);
        self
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
    /// What code of `api` needs of the type.
    pub fn code(mut self, api: &'static str, decls: &'static str) -> Port {
        self.code.push((api, decls));
        self
    }
    /// States the stored form of the type's values ([`Stored`]), for a port whose values cross
    /// between devices or sit in buffers.
    pub fn stored(mut self, stored: Stored) -> Port {
        self.stored = Some(stored);
        self
    }
    /// Every declaration code of `api` using this port needs.
    pub fn decls(&self, api: &'static str) -> Vec<&'static str> {
        let stored = self
            .stored
            .iter()
            .filter_map(|s| s.element(api))
            .map(|t| t.decls);
        let code = self.code.iter().filter(|(a, _)| *a == api).map(|(_, d)| *d);
        stored.chain(code).collect()
    }
}

/// How code of one API sees an element of a stored form: its type's name there and the
/// declarations it needs (empty for a built-in type).
#[derive(Clone, Copy, Debug)]
pub struct ApiType {
    /// The API the declarations are for.
    pub api: &'static str,
    /// The type's name in code of that API.
    pub name: &'static str,
    /// The declarations that code of it needs of the type (empty: built in).
    pub decls: &'static str,
}

/// A value type with a fixed layout of `WORDS` 32-bit words, and how code of each API that
/// holds words names it.
pub trait Element: Sized + Send + Sync + 'static {
    /// The words of one element.
    const WORDS: usize;
    /// How code of each API that holds words names the type.
    const TYPES: &'static [ApiType];
    /// For a value type of the core (shared by everything): the name under which every API
    /// part holding words declares it itself.
    const SHARED: Option<&'static str> = None;
    /// Called once per element: mark it `#[inline]` in an impl of another crate than its
    /// callers', or every element costs a call (Rust inlines across crates only so).
    fn write(&self, out: &mut Vec<u32>);
    /// As [`Element::write`]: `#[inline]`.
    fn read(words: &[u32]) -> Self;
    /// The type's own measure of how two of its elements differ (see [`Difference`]), stated
    /// with the type; `None`: compared for equality only.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = None;
    /// The numbers the element is given by (named, each one word of its `WORDS`), declared
    /// once with the type: the stored form of every container of it carries them.
    const FIELDS: &'static [Field] = &[];
}

/// One way two elements of a type differ, in the type's own measure: a kind the type names
/// (a wrong cell, a component of a vector) and, for a kind counted in steps (rounding steps of a
/// float, see [`crate::math::rounding_steps`]), how many apart. No threshold goes with it:
/// the check reports how many differ in each kind and how far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Difference {
    /// The kind the type names (a wrong cell, a component of a vector).
    pub kind: &'static str,
    /// For a kind counted in steps, how many rounding steps apart; `None` for other kinds.
    pub steps: Option<u64>,
}

/// A stored type's measure over two elements' words: their differences, empty when equal.
pub type Measure = fn(&[u32], &[u32]) -> Vec<Difference>;

/// The [`Measure`] of an [`Element`] type that states one, for its stored form.
pub fn measure_of<T: Element>() -> Option<Measure> {
    fn words<T: Element>(a: &[u32], b: &[u32]) -> Vec<Difference> {
        T::MEASURE.map_or(vec![], |m| m(&T::read(a), &T::read(b)))
    }
    T::MEASURE.map(|_| words::<T> as Measure)
}

/// A stored type: values as an array of one element of `words` words per index, written once
/// per type (a generic type writes it once for all its parameters). Values cross between
/// devices in this form.
#[derive(Clone, Copy, Debug)]
pub struct Stored {
    /// The words of one element.
    pub words: usize,
    /// The element's type in code of each API that holds words.
    pub types: &'static [ApiType],
    /// For a value type of the core: its name, declared by every API part holding words.
    pub shared: Option<&'static str>,
    /// The words of a value, one element per index, in the stored form.
    pub upload: fn(&Value) -> Vec<u32>,
    /// The value from its stored form; `reuse`, when given, is an earlier value of the same
    /// port that nothing else holds, whose memory it may fill instead of allocating.
    pub download: fn(words: &[u32], reuse: Option<Value>) -> Value,
    /// The type's own measure of difference between two elements; `None`: compared for
    /// equality only.
    pub measure: Option<Measure>,
    /// The numbers one element holds, each one word of it ([`Field`]; for an element type, its
    /// [`Element::FIELDS`]): what a value of one element is given by in text, and what the
    /// program outside names in a value; empty: none (given only whole, as words).
    pub fields: &'static [Field],
}

/// One number of a stored type's element, named for text (an input node's value given in the
/// graph or by its caller): the word it is, and how the number is written there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    /// The number's name in text.
    pub name: &'static str,
    /// Which word of the element holds it.
    pub word: usize,
    /// How it is written in text.
    pub number: Number,
}

/// How a number given in text is written as one word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Number {
    /// The bits of an `f32`.
    F32,
    /// A whole number from 0.
    U32,
    /// A whole number, two's complement.
    I32,
}

impl Field {
    /// `value` as this field's word, or why it cannot be one.
    pub fn word_of(&self, value: f64) -> Result<u32, String> {
        let whole = |lo: f64, hi: f64| {
            if value.fract() == 0.0 && (lo..=hi).contains(&value) {
                Ok(())
            } else {
                Err(format!("field `{}`: {value} is not a whole number in {lo}..={hi}", self.name))
            }
        };
        match self.number {
            Number::F32 => Ok((value as f32).to_bits()),
            Number::U32 => whole(0.0, u32::MAX as f64).map(|_| value as u32),
            Number::I32 => whole(i32::MIN as f64, i32::MAX as f64).map(|_| value as i32 as u32),
        }
    }
}

impl Stored {
    /// How code of `api` sees an element.
    pub fn element(&self, api: &'static str) -> Option<ApiType> {
        let shared = self.shared.map(|name| ApiType {
            api,
            name,
            decls: "",
        });
        self.types.iter().find(|t| t.api == api).copied().or(shared)
    }
}

/// A knob of a component: a number set in the graph, with its default.
#[derive(Clone, Debug)]
pub struct KnobDecl {
    /// The knob's name in the graph.
    pub name: &'static str,
    /// The value it has when the graph does not set it.
    pub default: f64,
    /// What it does and what its values mean.
    pub doc: &'static str,
    /// Its distinct modes, if it has any (each a value that picks a different way of working,
    /// as opposed to a magnitude): the checks of components try every one. Empty: tried at
    /// its default only.
    pub modes: &'static [Mode],
}

/// The value `word` gives knob `knob` of `decls`: a number, or the name of one of the modes it
/// declares. A knob `decls` does not declare is given numbers only.
pub fn knob_value(decls: &[KnobDecl], knob: &str, word: &str) -> Result<f64, String> {
    if let Ok(v) = word.parse() {
        return Ok(v);
    }
    let modes = decls.iter().find(|k| k.name == knob).map_or(&[][..], |k| k.modes);
    match modes.iter().find(|m| m.name == word) {
        Some(m) => Ok(m.value),
        None if modes.is_empty() => Err(format!("knob `{knob}`: `{word}` is not a number")),
        None => {
            let all: Vec<String> = modes.iter().map(|m| format!("{} = {}", m.name, m.value)).collect();
            Err(format!("knob `{knob}`: `{word}` is neither a number nor one of its modes ({})", all.join(", ")))
        }
    }
}

/// One distinct mode of a knob: the value that picks it and its name, for reports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mode {
    /// The value that picks the mode.
    pub value: f64,
    /// The mode's name, which graph files may write in place of the value.
    pub name: &'static str,
}

/// The knob values a node was made with, in the component's declared order.
#[derive(Clone, Debug, Default)]
pub struct Knobs {
    /// Each knob's name and value, in the component's declared order.
    pub values: Vec<(&'static str, f64)>,
    /// What else it is made with: per input (index), the optional functions of its type the
    /// node bound to it offers ([`Port::offers`]), known once the graph is bound.
    pub offered: Vec<(usize, &'static str)>,
    /// The features (by name) it is made without, as traced from the graph's outputs
    /// ([`crate::features`]); every other is with it. A node object chooses its code by them
    /// when it is made, never while running.
    pub without: Vec<&'static str>,
    /// The parts of their types ([`Parts`]) its inputs' values hold (per input index) and its
    /// outputs' values hold (per output index), as traced from the graph ([`crate::parts`]).
    /// A node object chooses its code by them when it is made, never while running.
    pub held_in: Vec<(usize, &'static str)>,
    /// The parts held by the value on each output (output index, part's name).
    pub held_out: Vec<(usize, &'static str)>,
}

impl Knobs {
    /// Whether the value on input `input` holds the part `part` of its type.
    pub fn input_holds(&self, input: usize, part: &str) -> bool {
        self.held_in.contains(&(input, part))
    }
    /// Whether the value written on output `output` holds the part `part` of its type.
    pub fn output_holds(&self, output: usize, part: &str) -> bool {
        self.held_out.contains(&(output, part))
    }
    /// Whether the node is made with the feature named `feature`.
    pub fn with(&self, feature: &str) -> bool {
        !self.without.contains(&feature)
    }
    /// Whether the node bound to input `input` offers the optional function `name`: a node
    /// object chooses its code by it when it is made, never while running.
    pub fn offered(&self, input: usize, name: &str) -> bool {
        self.offered.iter().any(|&(i, n)| i == input && n == name)
    }
    /// The value of knob `name`; panics if the component declares none so.
    pub fn get(&self, name: &str) -> f64 {
        self.values
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| *v)
            .unwrap_or_else(|| panic!("knob `{name}` not declared"))
    }
}

/// The extent of a grid, stated from a value: input `input` of the function's node, whose
/// stored words `shape` turns into the grid's width and height (its indices run row by row,
/// `width * height` of them). The value's edge type states the shapes it gives. Two grids
/// stated from the same value by the same shape are the same grid. The system reads the
/// value before the function runs, as it reads any input the function reads.
#[derive(Clone, Copy, Debug)]
pub struct Extent {
    /// The input (index among the node's inputs) whose value states the extent.
    pub input: usize,
    /// The width and height from the words of that input's stored value.
    pub shape: fn(&[u32]) -> [u32; 2],
}

impl PartialEq for Extent {
    fn eq(&self, other: &Extent) -> bool {
        self.input == other.input && std::ptr::fn_addr_eq(self.shape, other.shape)
    }
}

impl Eq for Extent {}

/// What one call of a function covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Domain {
    /// Once per frame.
    Once,
    /// Once per item of the set an input carries (its index).
    /// Once per item of the set carried by input `input`, in that input's order.
    Items {
        /// The input (index among the node's inputs) carrying the set.
        input: usize,
    },
    /// Once per index of a grid whose extent a value states. Calls are told their index (column
    /// and row) and the grid's width and height.
    Grid(Extent),
    /// Called with any argument by whoever reads the output (a ray, a cell). In the dynamic
    /// form the node hands over, once per frame, a value whose functions readers call.
    Open,
}

/// How a function reads one of its inputs or the node's own state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// At the call's own index (pointwise). A once-a-frame function has no index and states
    /// none.
    AtOwn,
    /// At any index (gather).
    AtAny,
    /// By calling the input's open functions.
    Calls,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// What a function reads: one of its inputs, or the node's state.
pub enum Read {
    /// One of its inputs, read the way `how` says.
    Input {
        /// The input, by index among the node's inputs.
        input: usize,
        /// At which index it is read.
        how: Access,
    },
    /// The node's own state.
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
    /// Values written at any indices of the output, a grid of the extent stated, any number per
    /// call, several landing on one index combined as stated. The domain need not be the
    /// output's: a function over items may scatter into a grid.
    Scatter(Combine, Extent),
}

/// How a scatter combines the values landing on one index. The list grows when a technique
/// needs more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combine {
    /// Each value comes with a distance; the nearest wins (ties: any of them). An index
    /// nothing lands on holds what the function states as empty. Where the system asks
    /// ([`Io::wants_keys`], [`Group::wants_keys`]: the scatter is read after rounds it joins),
    /// the function also hands it the distance that won at each index ([`Io::put_keys`]), as
    /// the built code of every API does ([`crate::Bind::Keys`]).
    Nearest,
    /// Each index is written at most once (by one call, once); an index nothing lands on holds
    /// the empty value.
    Unique,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// What a function writes: the node's state, or one of its outputs.
pub enum Write {
    /// The node's own state.
    State,
    /// The output `port` (index among the node's outputs), written the way `how` says.
    Output {
        /// The output, by index among the node's outputs.
        port: usize,
        /// What the function writes into it.
        how: Out,
    },
}

/// One function of a component and the facts it states. The list of facts may grow when a
/// technique needs more.
#[derive(Clone, Debug)]
pub struct FnDecl {
    /// The function's name, as the component's code and native objects know it.
    pub name: &'static str,
    /// What one call covers.
    pub domain: Domain,
    /// What it reads.
    pub reads: Vec<Read>,
    /// What it writes.
    pub writes: Vec<Write>,
    /// No effect beyond what `writes` declares.
    pub pure: bool,
    /// The APIs it has code for.
    pub apis: Vec<&'static str>,
}

impl FnDecl {
    /// Whether it writes the node's state.
    pub fn writes_state(&self) -> bool {
        self.writes.contains(&Write::State)
    }
    /// Whether it reads the node's state.
    pub fn reads_state(&self) -> bool {
        self.reads.contains(&Read::State)
    }
    /// Whether it reads input `input`: by a read it states, or as the value its grid's extent
    /// or a scatter's grid's extent is stated from.
    pub fn reads_input(&self, input: usize) -> bool {
        self.reads.iter().any(|r| matches!(r, Read::Input { input: i, .. } if *i == input))
            || self.extents().any(|e| e.input == input)
    }
    /// The extents it states: its own grid's, then each scatter's, in write order.
    pub fn extents(&self) -> impl Iterator<Item = Extent> + '_ {
        let own = match self.domain {
            Domain::Grid(e) => Some(e),
            _ => None,
        };
        own.into_iter().chain(self.writes.iter().filter_map(|w| match w {
            Write::Output { how: Out::Scatter(_, e), .. } => Some(*e),
            _ => None,
        }))
    }
    /// The extent of the grid a call knows ([`Io::extent`]): its own grid's, else the grid of
    /// its first scatter.
    pub fn known_extent(&self) -> Option<Extent> {
        self.extents().next()
    }
    /// Whether it writes output `port` (index).
    pub fn writes_output(&self, port: usize) -> bool {
        self.writes
            .iter()
            .any(|w| matches!(w, Write::Output { port: p, .. } if *p == port))
    }
}

/// A component as it declares itself: everything the system knows of it. Its name is its
/// directory's, given by the library.
#[derive(Clone)]
pub struct Component {
    /// What the component is and does.
    pub doc: &'static str,
    /// Its inputs, in order.
    pub inputs: Vec<Port>,
    /// Its outputs, in order.
    pub outputs: Vec<Port>,
    /// Its knobs, in order.
    pub knobs: Vec<KnobDecl>,
    /// Its functions, in order (a function is named by its index here).
    pub functions: Vec<FnDecl>,
    /// Makes a node in the dynamic form: its state, and its code for a native API.
    pub new: MakeNode,
    /// Per API whose code is text, the code of the functions whose `apis` name it, in the form
    /// that API's part describes.
    pub code: Vec<(&'static str, &'static str)>,
    /// What it is within its node type: its value of the metadata whose form the type
    /// declares ([`NodeType::form`]), as (field, value) pairs, one per field of the form. The
    /// checks read what it is from here ([`crate::meta`]), never from its name.
    pub meta: &'static [(&'static str, &'static str)],
    /// Hand-checked cases with known answers ([`crate::known`]): a reference is trusted
    /// through them; others give [`crate::known::none`].
    pub known: MakeKnown,
    /// Its corner cases ([`Cases`]): on a reference, the ones it decides; on a technique, the
    /// mode it keeps of each.
    pub cases: Cases,
}

/// Corner cases (= edge cases): inputs on which several answers are each right by some policy
/// (a ray starting on a face two cells share, two hits of equal distance). A technique decides
/// its own policy and states it; a reference of its type decides every policy stated, and the
/// checks set it to the technique's ([`crate::check`]).
#[derive(Clone, Debug, Default)]
pub struct Cases {
    /// On a reference: each case it can decide, a knob of its own whose modes are the
    /// policies; the checks do not try them as ordinary modes.
    pub decides: Vec<Case>,
    /// On a reference with a case that has a free mode: which of the allowed answers it gives
    /// where cases are free.
    pub rank: Option<Rank>,
    /// On a technique: the mode it keeps of each case it states, by the case's name.
    pub keeps: Vec<Keeps>,
}

/// A reference's rank: with the cases left free set to their free modes ([`Case::any`]), it
/// gives of each element the answer of this rank among the distinct answers those cases allow
/// (the last of them where there are fewer); with no case free the rank changes nothing.
#[derive(Clone, Copy, Debug)]
pub struct Rank {
    /// The knob of the reference taking the rank: 0, 1, 2, ...
    pub knob: &'static str,
    /// The most distinct answers it gives of one element: at this rank none is new.
    pub most: usize,
}

/// A corner case a reference decides: knob `knob`, its modes the policies.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    /// The knob of the reference deciding the case; its modes are the policies.
    pub knob: &'static str,
    /// Its free mode, if it has one: any of the answers the case allows. A value of the knob
    /// beside its modes (each of which decides the case): the reference gives them by rank
    /// ([`Cases::rank`]); an element equal to one of them is equal.
    pub any: Option<Mode>,
    /// Regions of values that exercise it, each of the type of a value the check makes (an
    /// input of the node, what a probe asks of an open output, or what an input is made from):
    /// the check also samples inside them, by providers and probes stating they can stay inside ([`Port::within`]).
    pub made: &'static [Region],
}

/// The mode a technique keeps of a case: the reference's knob `case` set to its mode `mode`
/// when the technique runs on one of `apis` (empty: every API).
#[derive(Clone, Copy, Debug)]
pub struct Keeps {
    /// The case, by the name of the reference's knob.
    pub case: &'static str,
    /// The mode of that case the technique keeps.
    pub mode: &'static str,
    /// The APIs it keeps that mode on; empty: every API.
    pub apis: &'static [&'static str],
}

/// What a node is to the checks of components ([`crate::check`]): the four meanings the checks
/// know. A component's type is the edge types of its inputs and outputs (port names aside);
/// the checks compare each node with a reference of its type, on inputs generators make, open
/// outputs turned into stored values by probes. A node type's metadata form says which of its
/// values carry which meaning ([`MetaValue::meaning`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meaning {
    /// A reference of its type: written for clarity, trusted through its known answers
    /// ([`Component::known`]) before anything is scored against it; it may also stand in for
    /// its outputs' types as an input of another check. A source (no inputs) has nothing to be
    /// compared with: its type's references are those of the node types its type declares
    /// ([`NodeType::checked_by`]), taking its outputs, which only probe that a value keeps its edge type's contract (the contract's
    /// test lives with the edge type), each element of their output zero words where kept,
    /// else a breach in its type's measure.
    Reference,
    /// One compared with a reference of its type.
    Compared,
    /// Makes sampled values of its outputs' types for the checks: no input it needs; a knob
    /// `seed`, if declared, chooses the sample, and every frame may give new values.
    Generator,
    /// Turns the value on its one input (a type of open functions) into stored values by
    /// calling it at sampled points, the same points for the same knobs and frame size (a
    /// knob `seed`, if declared, chooses them). Placed with the component it probes, so it
    /// has code in every API it is offered for.
    Probe,
}

/// A value a field of a node type's metadata form allows, and the meaning to the checks it
/// carries, if any.
#[derive(Clone, Copy, Debug)]
pub struct MetaValue {
    /// The value's name, as a node states it.
    pub name: &'static str,
    /// What it means to the checks, if anything.
    pub meaning: Option<Meaning>,
}

/// A field of a node type's metadata form: every node of the type states one of its values.
#[derive(Clone, Copy, Debug)]
pub struct MetaField {
    /// The field's name.
    pub name: &'static str,
    /// What the field says of a node.
    pub doc: &'static str,
    /// The values it allows.
    pub values: &'static [MetaValue],
}

/// An edge type as a node type names it: its Rust type and that type's name.
#[derive(Clone, Copy, Debug)]
pub struct EdgeOf {
    /// The edge type's Rust type.
    pub ty: TypeId,
    /// Its name, for diagnostics.
    pub ty_name: &'static str,
}

impl EdgeOf {
    /// The edge type of Rust type `T`.
    pub fn of<T: Any>() -> EdgeOf {
        EdgeOf { ty: TypeId::of::<T>(), ty_name: std::any::type_name::<T>() }
    }
}

/// A node type, declared once as a part of the library: what its nodes take and give (edge
/// types, port names and order aside) and the form of the metadata every node of it states
/// ([`Component::meta`]). A component's type is found from its ports ([`crate::meta`]).
#[derive(Clone, Debug)]
pub struct NodeType {
    /// What the node type is.
    pub doc: &'static str,
    /// The edge types its nodes take, in no order of ports.
    pub inputs: Vec<EdgeOf>,
    /// The edge types its nodes give.
    pub outputs: Vec<EdgeOf>,
    /// On a source's type (no inputs): the node types whose references check that its outputs
    /// keep their contract; empty where none does, and on every other type.
    pub checked_by: Vec<CheckedBy>,
    /// The form of the metadata every node of the type states.
    pub form: &'static [MetaField],
}

/// A node type whose references check the contract of a source, named by what a node type is:
/// the edge types it takes (the source's outputs) and gives.
#[derive(Clone, Debug)]
pub struct CheckedBy {
    /// The edge types it takes, in no order of ports.
    pub inputs: Vec<EdgeOf>,
    /// The edge types it gives.
    pub outputs: Vec<EdgeOf>,
}

/// Gives a node type's declaration.
pub type MakeNodeType = fn() -> NodeType;

impl Component {
    /// The code the component gives for API `api`, if any.
    pub fn code(&self, api: &str) -> Option<&'static str> {
        self.code.iter().find(|(a, _)| *a == api).map(|(_, c)| *c)
    }
}

/// A node's Rust object as [`Any`], for code that knows its concrete type (a native API's
/// built code calling the component's own functions with it). Every type has it.
pub trait AsAny {
    /// The object as [`Any`].
    fn as_any(&self) -> &dyn Any;
    /// The object as [`Any`], mutable.
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<T: Any> AsAny for T {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// A node in the dynamic form: its inputs read through the system and every output stored. It
/// has no control of its own: the system calls its functions, by index into
/// [`Component::functions`], when and as often as it decides.
pub trait DynNode: Send + AsAny {
    /// Runs function `function` (index into [`Component::functions`]) once for the call's index,
    /// reading and writing through `io`.
    fn call(&mut self, function: usize, io: &mut Io);
    /// Per output, the grid the value it wrote last was written over, where it hands on a
    /// value written elsewhere and knows it (the system's own nodes do); empty: none known.
    fn extents(&self) -> Vec<Option<[u32; 2]>> {
        vec![]
    }
    /// For the node's code in an API holding words: a number that changes whenever
    /// [`DynNode::words`] would.
    fn words_version(&self) -> u64 {
        0
    }
    /// For the node's code in an API holding words: the contents of its bindings, from the
    /// node's state where it lives (its layout is the component's own business).
    fn words(&self) -> Vec<Vec<u32>> {
        vec![]
    }
    /// For a node whose state lives in an API that cannot allocate while it runs (its
    /// functions writing state run there): called after the calls that ran there as one unit
    /// (see [`crate::Program`]), with `read(K)` giving its binding `K` as they left it. If its
    /// code asked for more room than its bindings have (in words of its own, read here), it
    /// returns the new contents of every binding, the old contents moved across; the system
    /// then replaces them and runs the unit again. `None`: nothing to grow.
    fn grow(&mut self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<Vec<Vec<u32>>> {
        let _ = read;
        None
    }
    /// The bindings [`DynNode::grow`] reads to decide whether it grows: the system reads them
    /// with the unit's other checks, in one wait; any other binding it reads costs a wait of
    /// its own.
    fn grow_reads(&self) -> Vec<usize> {
        vec![]
    }
    /// For a node whose code runs in an API holding words and may refuse an input outside what
    /// it accepts (code cannot stop there): the bindings its code marks a refusal in. The
    /// system reads them with the unit's other checks, in the same wait. Native code refuses
    /// by [`crate::refuse`] instead, where it meets the input; both read alike.
    fn refusal_reads(&self) -> Vec<usize> {
        vec![]
    }
    /// Given the bindings [`DynNode::refusal_reads`] names as the unit left them (`read(K)`):
    /// why the node refused, if its code marked a refusal. The frame then fails, naming the
    /// node and `refused: REASON` (the text [`crate::refuse`] gives native code), and the
    /// program stays failed.
    fn refused(&self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<String> {
        let _ = read;
        None
    }
    /// Whether [`DynNode::take_words`] is implemented: a node whose state lives in an API
    /// holding words can then have its open functions called natively elsewhere.
    fn takes_words(&self) -> bool {
        false
    }
    /// Makes the node's state what `words` (the contents of its bindings, as its code in the
    /// owning API left them) say; the inverse of [`DynNode::words`]. Called before a native
    /// call of one of its open functions when the owner's copy changed since.
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        let _ = words;
        unreachable!("take_words called on a node that does not take words")
    }
}

/// What a call sees: the values bound to its inputs, places for its outputs, the extent of the
/// grid it knows and, for a function over a grid, the rows of it it covers.
pub struct Io<'a> {
    pub(crate) inputs: Vec<Option<&'a Value>>,
    pub(crate) outputs: Vec<Option<Value>>,
    /// Width and height of the grid the call knows ([`FnDecl::known_extent`]): a function over
    /// a grid its own; any other the grid it scatters into first; `[0, 0]` for none.
    pub extent: [u32; 2],
    /// The rows of its grid a function over a grid covers, first and one past the last: all of
    /// them unless its node is split across devices. It writes one value per index of these
    /// rows, row by row, and the system joins the shares through the output's stored form.
    /// Inputs read at its own index hold the whole grid (one element per index: an index past
    /// a value's end holds the empty element).
    pub rows: [u32; 2],
    /// Per output, whether the system asks for its nearest-wins scatter's keys.
    pub(crate) keys_wanted: Vec<bool>,
    /// Per output, the keys handed.
    pub(crate) keys: Vec<Option<Vec<u32>>>,
    /// The program's count of calls through open values' dynamic forms.
    pub(crate) open_calls: std::sync::Arc<crate::OpenCalls>,
}

impl Io<'_> {
    /// Where the values this call makes count their calls through dynamic forms.
    pub fn open_calls(&self) -> &std::sync::Arc<crate::OpenCalls> {
        &self.open_calls
    }
    /// The value on input `i` as the system holds it, if connected.
    pub fn value(&self, i: usize) -> Option<&Value> {
        self.inputs[i]
    }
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
    /// The value output `i` holds so far in this call, if one was stored.
    pub fn output(&self, i: usize) -> Option<&Value> {
        self.outputs[i].as_ref()
    }
    /// Stores output `i` from a value as the system holds it (of the output's carried type).
    pub fn put_value(&mut self, i: usize, value: Value) {
        self.outputs[i] = Some(value);
    }
    /// Whether the system asks for the keys of output `i`, a nearest-wins scatter: then the
    /// call must hand them ([`Io::put_keys`]), or it fails.
    pub fn wants_keys(&self, i: usize) -> bool {
        self.keys_wanted.get(i).copied().unwrap_or(false)
    }
    /// Hands the distance that won at each index of output `i`'s grid (`None` where nothing
    /// landed; indices past the end none), when [`Io::wants_keys`].
    pub fn put_keys(&mut self, i: usize, nearest: &[Option<f32>]) {
        self.keys[i] = Some(keys_of(nearest));
    }
}

/// The keys ([`crate::nearest_key`], 0 for none) of the distances that won.
fn keys_of(nearest: &[Option<f32>]) -> Vec<u32> {
    nearest.iter().map(|d| d.map_or(0, crate::nearest_key)).collect()
}

/// What code a native API built sees when it runs: what its bindings are bound to (by the
/// [`crate::Bind`]s its build returned, in order), places for the outputs it writes, and the
/// grid it covers.
pub struct Group<'a> {
    pub(crate) binds: Vec<Bound<'a>>,
    /// As [`Io::extent`].
    pub extent: [u32; 2],
    /// Width and height of every grid the function states ([`FnDecl::extents`]), in order.
    pub extents: Vec<[u32; 2]>,
    /// As [`Io::rows`].
    pub rows: [u32; 2],
    /// Whether the build is only asked whether its nodes' objects are of the types its code
    /// takes ([`Group::probing`]).
    pub(crate) probe: bool,
    /// While probing: the bindings whose node object is not of the type the code takes.
    pub(crate) unfit: Vec<usize>,
}

/// A node's Rust object as built code takes it ([`Group::node`]): the object itself, absent
/// only while probing, when the code returns before using it.
pub struct NodeRef<'a, T>(Option<&'a mut T>);

impl<T> std::ops::Deref for NodeRef<'_, T> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        self.0.as_deref().expect("a node object, not used while probing")
    }
}

impl<T> std::ops::DerefMut for NodeRef<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        self.0.as_deref_mut().expect("a node object, not used while probing")
    }
}

pub(crate) enum Bound<'a> {
    Node(&'a mut dyn Any),
    Input(Option<&'a Value>),
    Output(Option<Value>),
    /// [`crate::Bind::Keys`]: whether asked for, and the keys handed.
    Keys(bool, Option<Vec<u32>>),
    Other,
}

impl<'a> Group<'a> {
    /// The Rust object of the node bound at `k` ([`crate::Bind::State`]), taken once. Built
    /// code takes its nodes first, then returns if [`Group::probing`].
    pub fn node<T: Any>(&mut self, k: usize) -> NodeRef<'a, T> {
        self.node_mut(k)
    }
    /// The Rust object of the node bound at `k`, to write its state; taken once.
    pub fn node_mut<T: Any>(&mut self, k: usize) -> NodeRef<'a, T> {
        match std::mem::replace(&mut self.binds[k], Bound::Other) {
            Bound::Node(n) => match n.downcast_mut() {
                Some(n) => NodeRef(Some(n)),
                None if self.probe => {
                    self.unfit.push(k);
                    NodeRef(None)
                }
                None => panic!("binding {k} is not a {}", std::any::type_name::<T>()),
            },
            _ => panic!("binding {k} is not a node, or was taken"),
        }
    }
    /// Whether the code is only asked whether its nodes' objects are of the types it takes: it
    /// takes them ([`Group::node`]) and returns, using nothing else.
    pub fn probing(&self) -> bool {
        self.probe
    }
    /// The value bound at `k` ([`crate::Bind::Input`]).
    pub fn input<T: Any>(&self, k: usize) -> &'a T {
        self.input_if(k)
            .unwrap_or_else(|| panic!("binding {k} has no value this frame"))
    }
    /// The value bound at `k` if its input is connected.
    pub fn input_if<T: Any>(&self, k: usize) -> Option<&'a T> {
        match self.binds[k] {
            Bound::Input(v) => v.map(|v| {
                v.downcast_ref().unwrap_or_else(|| {
                    panic!("binding {k} is not a {}", std::any::type_name::<T>())
                })
            }),
            _ => panic!("binding {k} is not an input"),
        }
    }
    /// Stores the output bound at `k` ([`crate::Bind::Output`]).
    pub fn put<T: Any + Send + Sync>(&mut self, k: usize, value: T) {
        match &mut self.binds[k] {
            Bound::Output(v) => *v = Some(Box::new(value)),
            // While probing nothing is bound but nodes, and nothing written is kept.
            _ if self.probe => {}
            _ => panic!("binding {k} is not an output"),
        }
    }
    /// Whether the system asks for the keys bound at `k` ([`crate::Bind::Keys`]).
    pub fn wants_keys(&self, k: usize) -> bool {
        matches!(self.binds[k], Bound::Keys(true, _))
    }
    /// Hands the keys bound at `k`, as [`Io::put_keys`].
    pub fn put_keys(&mut self, k: usize, nearest: &[Option<f32>]) {
        match &mut self.binds[k] {
            Bound::Keys(_, v) => *v = Some(keys_of(nearest)),
            _ => panic!("binding {k} is not keys"),
        }
    }
}

/// Gives a component's declaration.
pub type MakeComponent = std::sync::Arc<dyn Fn() -> Component + Send + Sync>;

/// `f` held as a [`MakeComponent`].
pub fn component_maker(f: impl Fn() -> Component + Send + Sync + 'static) -> MakeComponent {
    std::sync::Arc::new(f)
}

/// Gives a component's hand-checked cases ([`Component::known`]).
pub type MakeKnown = std::sync::Arc<dyn Fn() -> Vec<crate::known::Known> + Send + Sync>;

/// `f` held as a [`MakeKnown`].
pub fn known_maker(f: impl Fn() -> Vec<crate::known::Known> + Send + Sync + 'static) -> MakeKnown {
    std::sync::Arc::new(f)
}

/// Makes a node in the dynamic form from its knobs ([`Component::new`]).
pub type MakeNode = std::sync::Arc<dyn Fn(&Knobs) -> Box<dyn DynNode> + Send + Sync>;

/// `f` held as a [`MakeNode`].
pub fn node_maker(f: impl Fn(&Knobs) -> Box<dyn DynNode> + Send + Sync + 'static) -> MakeNode {
    std::sync::Arc::new(f)
}

/// The parts the system may use: components, node types and APIs by name.
pub struct Library {
    /// The components by name; each makes its declaration.
    pub components: Vec<(&'static str, MakeComponent)>,
    /// The node types by name ([`NodeType`]).
    pub types: Vec<(&'static str, MakeNodeType)>,
    /// The APIs by name, as their parts declare them.
    pub apis: Vec<(&'static str, crate::ApiDecl)>,
    /// Every declaration made once, kept while the lists above are what they were made from
    /// ([`Library::made`]).
    pub(crate) made: std::sync::Mutex<Option<std::sync::Arc<crate::meta::Made>>>,
    /// Each component's declaration as made, with the function it was made by: handed out
    /// while the library lists that function under that name ([`Library::component`]).
    pub(crate) declared: std::sync::Mutex<Vec<(&'static str, MakeComponent, Component)>>,
    /// How many declarations this library has made so far ([`Library::components_made`]).
    pub(crate) made_count: std::sync::atomic::AtomicUsize,
}

/// A copy makes its declarations anew when asked: what a component's function gives may have
/// changed since (a test planting one).
impl Clone for Library {
    fn clone(&self) -> Library {
        Library::new(self.components.clone(), self.types.clone(), self.apis.clone())
    }
}

impl Library {
    /// The library of these parts.
    pub fn new(components: Vec<(&'static str, MakeComponent)>, types: Vec<(&'static str, MakeNodeType)>, apis: Vec<(&'static str, crate::ApiDecl)>) -> Library {
        Library { components, types, apis, made: Default::default(), declared: Default::default(), made_count: Default::default() }
    }

    /// How many component declarations this library has made so far (a copy starts at zero).
    pub fn components_made(&self) -> usize {
        self.made_count.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The declaration of component `name`, if the library has it: made once, kept while the
    /// library lists the same function under that name, made anew when it lists another.
    pub fn component(&self, name: &str) -> Option<Component> {
        self.components
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(n, f)| self.declaration(n, f))
    }

    /// The declaration `f` makes, listed as `name`: made once while it is listed so. The kept
    /// entry holds `f` itself, so no other function can come to share its address.
    pub(crate) fn declaration(&self, name: &'static str, f: &MakeComponent) -> Component {
        let lock = || self.declared.lock().unwrap_or_else(|e| e.into_inner());
        let kept = lock().iter().find(|(n, g, _)| *n == name && std::sync::Arc::ptr_eq(g, f)).map(|e| e.2.clone());
        if let Some(c) = kept {
            return c;
        }
        // Made outside the lock: a maker may ask the library itself.
        self.made_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let c = f();
        let mut declared = lock();
        declared.retain(|(n, _, _)| *n != name);
        declared.push((name, f.clone(), c.clone()));
        c
    }

    /// Whether `decl` has code in API `api` for every function it runs itself.
    pub fn has_code(&self, decl: &Component, api: &str) -> bool {
        let Some((name, api)) = self.apis.iter().find(|(n, _)| *n == api) else { return false };
        let mut called = decl.functions.iter().filter(|f| f.domain != Domain::Open);
        called.all(|f| f.apis.contains(name)) && (api.facts.native || decl.code(name).is_some())
    }
}
