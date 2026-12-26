//! Ports: what a component's inputs and outputs carry, what a node needs of them and the features
//! they exist only with.
use super::*;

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
    /// open functions, the signatures a provider defines, as a comment): its type's own, stated
    /// before the type's parts ([`Port::parts`](fn@Port::parts)).
    pub code: Vec<(&'static str, &'static str)>,
    /// Per API, the declarations this port states beyond its type's, a type with parts: stated
    /// after them, kept whatever parts it holds ([`Port::holding`]).
    pub own_code: Vec<(&'static str, &'static str)>,
    /// The type's stored form, if it has one: values as words, how they cross between
    /// devices and how code of an API that holds words sees them. Of a component's port as
    /// declared, ask [`Port::stored_form`]: a port standing as one member has none of its own.
    /// This field is the form of a port of a plan, whose members are ports of their own.
    pub stored: Option<Stored>,
    /// The ways its type states for values of it to divide into pieces and join back
    /// ([`crate::Split`], or by its stored form), each of a name of its own; a program names one
    /// where it splits ([`crate::structure::Node::by`]), and the first is the type's default.
    /// None: a value of it is not split.
    pub splittings: Vec<crate::Splitting>,
    /// The ways its type states of its own for a value to become a raw stream and be read back
    /// ([`crate::Way`]); with the one its stored form gives, [`Port::ways`].
    pub streamings: Vec<crate::Streaming>,
    /// For a type of open functions answering with elements of a stored type (a ray query's
    /// hits): the stored form of a container of them, so code names the element as a stored
    /// port's (its declarations are the port's).
    pub element: Option<Stored>,
    /// For an input: whether the node needs it connected.
    pub need: Need,
    /// For an input: whether it takes an asynchronous edge (a value arriving at a time not
    /// known in advance; see [`crate::Program`]). An input that does not declare it refuses one.
    pub asynchronous: bool,
    /// For an input: the input (by name) whose value of the same run it holds where no value came
    /// before, over a late edge or an iterated one ([`Port::starts_as`](fn@Port::starts_as));
    /// none: over a late edge the empty value of its type, and no iterated edge feeds it.
    pub starts_as: Option<&'static str>,
    /// For an input: whether it is a list ([`Port::list`](fn@Port::list)).
    pub list: bool,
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
    /// The parts of its type it holds, as bits, as [`Port::holding`] made it; 0: none, the type
    /// as declared.
    pub held: u32,
    /// For an input: the parts of its type (by name) the node reads, each always or only with
    /// one of the node's own features on.
    pub reads: Vec<(&'static str, Option<Feature>)>,
    /// For an output: the parts of its type (by name) its node gives on demand, beside those
    /// it carries ([`Port::carries`](field@Port::carries)); a part held and not given is its
    /// type's value of none, and a reader reading it is refused ([`crate::parts`]).
    pub gives: Vec<&'static str>,
    /// The category of information its type carries, as its edge type declares it
    /// ([`Category`]); none: not declared.
    pub category: Option<Category>,
    /// For an output of a reference: the output (by name) of the same type whose truth it
    /// gives: what that output's contract approximates, worked without the contract's rounding.
    /// It is no part of the node's type; a component compared with the reference is held to
    /// the contract and scored against the truth beside it ([`crate::check::TRUTH`]). For an
    /// output of a generator: the output whose value approximates it, so a check knows the truth of
    /// what it feeds ([`Port::towards`](field@Port::towards)).
    pub truth_of: Option<&'static str>,
    /// For an output: the input (by name) of its type whose truth it is made to come nearer to
    /// than that input is. A check then feeds that input by the generators giving the truth of
    /// what they give too ([`Port::truth_of`](field@Port::truth_of)), which feed no other input, and
    /// measures how far the output and the input each are from it ([`crate::check::Towards`]):
    /// a measurement beside the comparison with the reference, failing nothing.
    pub towards: Option<&'static str>,
    /// Where its type's values are changes ([`Port::changes`](fn@Port::changes)), how they
    /// join: a part reading it less often than they are made receives every one, in order, none
    /// twice.
    pub changes: Option<ChangesJoin>,
    /// The field of its type's stored form holding which frame a value is of
    /// ([`Port::numbered`](fn@Port::numbered)).
    pub numbered: Option<&'static str>,
    /// The generators its type supplies, by name (components meaning
    /// [`crate::Meaning::Generator`]), stated by the edge type and nowhere else: all that a
    /// check feeds an input of the type, so a part added to the library feeds nobody until a
    /// type lists it. Of those giving what the input reads, the first is its reference
    /// generator, feeding it in every run, each other tried in a run of its own
    /// ([`crate::check`]). One may be made from other generators' values (the hits of a query
    /// along a camera's rays).
    pub generators: &'static [&'static str],
    /// For a type with parts: those it gives itself of a value whose provider does not give
    /// them, and how ([`Follows`]), stated by the edge type.
    pub follows: Option<Follows>,
    /// For an output: whether its node only hands on a value written before
    /// (an input node, a gate, an arrival): the system's own say so, no component of a library.
    pub handed_on: bool,
}

/// The category of information an edge type carries, as the user sees it (not its Rust type):
/// a name and one sentence saying what it is, declared once by the edge type with its port
/// ([`Port::category`](field@Port::category)). A container type's category is of its
/// element's ([`Category::of`]): its name is the container's, "of", and the element's. It
/// declares, knowing no node, the kinds of information its values carry ([`Kind`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Category {
    /// The category's own name (for a container, without its element's).
    pub name: &'static str,
    /// What the category is, in one sentence.
    pub doc: &'static str,
    /// For a container type: its element's category.
    pub of: Option<&'static Category>,
    /// The kinds of information its values carry (a container's: these and its element's).
    pub kinds: &'static [Kind],
}

/// A kind of information values of a type carry, declared by the library: a name and what it
/// is. An edge type's category declares the kinds its values carry ([`Category::carrying`]), a
/// feature the kinds it concerns ([`Feature::concerns`](field@Feature::concerns)); an output is
/// asked a feature only by a reader whose type carries a kind it concerns ([`crate::features`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    /// The kind's name.
    pub name: &'static str,
    /// What the kind is.
    pub doc: &'static str,
}

impl Category {
    /// A category named `name` saying `doc`, carrying no kind of information.
    pub const fn new(name: &'static str, doc: &'static str) -> Category {
        Category { name, doc, of: None, kinds: &[] }
    }
    /// This category, its values carrying the kinds of information `kinds`.
    pub const fn carrying(self, kinds: &'static [Kind]) -> Category {
        Category { kinds, ..self }
    }
    /// Whether its values carry kind `kind`: its own kinds or, for a container, its element's.
    pub fn carries(&self, kind: &Kind) -> bool {
        self.kinds.contains(kind) || self.of.is_some_and(|e| e.carries(kind))
    }
    /// This container category holding elements of category `element`.
    pub const fn of(self, element: &'static Category) -> Category {
        Category { of: Some(element), ..self }
    }
    /// The whole name: the container's, "of", and its element's whole name.
    pub fn named(&self) -> String {
        match self.of {
            Some(e) => format!("{} of {}", self.name, e.named()),
            None => self.name.to_string(),
        }
    }
    /// What a value of the category is, in one sentence: its own for an element; for a
    /// container "A NAME OF ELEMENT: " its own, then "each value:" and its element's.
    pub fn sentence(&self) -> String {
        match self.of {
            Some(e) => format!(
                "A {}: {}; each value: {}",
                self.named(),
                lowered(self.doc.trim_end_matches('.')),
                lowered(&e.sentence())
            ),
            None => self.doc.to_string(),
        }
    }
}

/// `s` with its first letter in lower case.
fn lowered(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_lowercase().chain(c).collect())
}

/// A feature of the rendered result (lighting, transparency, ...), declared by the library: a
/// name and what it is. A port states those it exists only with ([`Port::only_with`]); which
/// features a structure's output supports is traced from such facts ([`crate::features`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feature {
    /// The feature's name: what a structure's outputs say they support ([`crate::features`]).
    pub name: &'static str,
    /// What the feature is.
    pub doc: &'static str,
    /// The kinds of information it concerns ([`Kind`]): a reader is asked to have it supported
    /// only where its type carries one of them.
    pub concerns: &'static [Kind],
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

/// How a type whose values are changes ([`Port::changes`](fn@Port::changes)) joins values made
/// one after another into one: the join of the earlier and the later, given as `values` in
/// their stored form, oldest first, so that any number made since a reader's last run join at
/// once, written into `into` (empty when called). Grouping them otherwise gives the same (the
/// join of three is that of the first two's join and the third), and it costs about the sum of
/// their sizes.
pub type ChangesJoin = fn(values: &[&[u32]], into: &mut Vec<u32>);

/// The words values of changes piled up waiting may hold before they are joined: at least, a
/// pile is joined once it holds twice this many and twice what it held when last joined.
pub const PILE_FLOOR: usize = 4096;

/// The join of changes applied one after another, in order: their elements end to end.
pub fn end_to_end(values: &[&[u32]], into: &mut Vec<u32>) {
    into.extend(values.iter().flat_map(|v| v.iter()));
}

/// `values` joined by `join` ([`ChangesJoin`]).
pub(crate) fn joined(join: ChangesJoin, values: &[&[u32]]) -> std::sync::Arc<[u32]> {
    let mut into = Vec::with_capacity(values.iter().map(|v| v.len()).sum());
    join(values, &mut into);
    into.into()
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
            own_code: vec![],
            stored: None,
            splittings: vec![],
            streamings: vec![],
            element: None,
            need: Need::Always,
            asynchronous: false,
            starts_as: None,
            list: false,
            within: vec![],
            type_fns: vec![],
            offers: vec![],
            uses: vec![],
            empty: None,
            only_with: vec![],
            carries: vec![],
            parts: None,
            held: 0,
            reads: vec![],
            gives: vec![],
            category: None,
            truth_of: None,
            towards: None,
            changes: None,
            numbered: None,
            generators: &[],
            follows: None,
            handed_on: false,
        }
    }
    /// The name the user sees for its type: its category's whole name ([`Category::named`]); a
    /// type declaring none (only tests' own types) by its Rust type's name, paths cut.
    pub fn category_name(&self) -> String {
        match &self.category {
            Some(c) => c.named(),
            None => crate::input::shortened(self.ty_name),
        }
    }
    /// A port of a type of category `category` (for the edge type's constructor).
    pub fn category(mut self, category: Category) -> Port {
        self.category = Some(category);
        self
    }
    /// A port of a type supplying the generators `names`, its reference generator first (for the
    /// edge type's constructor; [`Port::generators`](field@Port::generators)).
    pub fn generators(mut self, names: &'static [&'static str]) -> Port {
        self.generators = names;
        self
    }
    /// A port of a type whose values divide into pieces as `S` states, beside the ways stated
    /// before (for the edge type's constructor). Panics where one of its name is.
    pub fn splits<S: crate::Split>(self) -> Port {
        self.split_so(crate::Splitting::of::<S>())
    }
    /// A port of a type whose values divide into pieces as its stored form, stated before
    /// ([`Port::stored`]), gives them: runs of whole elements, each standing alone, a piece
    /// reading as far as `reach` into its neighbours (for the edge type's constructor).
    pub fn splits_as_stored(self, reach: crate::Across) -> Port {
        let stored = self.stored.expect("a stored form, stated before the split by it");
        self.split_so(crate::Splitting::as_stored(stored, reach))
    }
    fn split_so(mut self, by: crate::Splitting) -> Port {
        assert!(self.splitting_named(by.name()).is_none(), "{} states two splits named `{}`", self.category_name(), by.name());
        self.splittings.push(by);
        self
    }
    /// How values of its type divide where no program says: the first way stated.
    pub fn splitting(&self) -> Option<&crate::Splitting> {
        self.splittings.first()
    }
    /// The way of dividing its type states by the name `name`.
    pub fn splitting_named(&self, name: &str) -> Option<&crate::Splitting> {
        self.splittings.iter().find(|s| s.name() == name)
    }
    /// A port of a type whose values become a raw stream and are read back as `W` states, beside
    /// the ways stated before and the one its stored form, stated before, gives (for the edge
    /// type's constructor).
    pub fn streams<W: crate::Way>(mut self) -> Port {
        assert!(self.stored.is_some(), "{} states a way into a raw stream and no stored form to compare values by", self.category_name());
        assert!(!self.ways().iter().any(|w| w.name() == W::NAME), "{} states two ways named `{}`", self.category_name(), W::NAME);
        self.streamings.push(crate::Streaming::of::<W>());
        self
    }
    /// Every way a value of its type becomes a raw stream and is read back: the one its stored form
    /// gives, first, and its own. None: a value of it is not serialized.
    pub fn ways(&self) -> Vec<crate::Streaming> {
        self.stored.map(crate::Streaming::as_stored).into_iter().chain(self.streamings.iter().cloned()).collect()
    }
    /// A port of a type whose providers give `parts` on demand ([`Parts`]; for the edge
    /// type's constructor, after the type's code). Panics past [`Parts::MOST`] of them.
    pub fn parts(mut self, parts: Parts) -> Port {
        let n = parts.parts.len();
        assert!(n <= Parts::MOST, "{} states {n} parts: a set of them is held as the bits of one word, {} at most", self.category_name(), Parts::MOST);
        self.parts = Some(parts);
        self
    }
    /// An input whose node reads the part `part` of its type.
    pub fn reads(self, part: &'static str) -> Port {
        self.reads_part(part, None)
    }
    /// An input whose node reads the part `part` of its type only with its feature `feature`. A
    /// part its providers give on demand so read declares the feature ([`Port::features`]); a
    /// part its input nodes state, only with a feature a port of it exists only with
    /// ([`Port::only_with`](field@Port::only_with)): another is refused
    /// ([`crate::meta::refused`]).
    pub fn reads_with(self, part: &'static str, feature: Feature) -> Port {
        self.reads_part(part, Some(feature))
    }
    fn reads_part(mut self, part: &'static str, feature: Option<Feature>) -> Port {
        self.stating(part);
        // A part held in a member existing only with a feature is read only with it.
        let feature = feature.or_else(|| self.members_with(part).first().copied());
        self.reads.push((part, feature));
        self
    }
    /// An output of a reference, or of a generator, giving the truth of its output `output`
    /// ([`Port::truth_of`](field@Port::truth_of)).
    pub fn truth_of(mut self, output: &'static str) -> Port {
        self.truth_of = Some(output);
        self
    }
    /// An output made to come nearer to the truth of input `input` than that is
    /// ([`Port::towards`](field@Port::towards)).
    pub fn towards(mut self, input: &'static str) -> Port {
        self.towards = Some(input);
        self
    }
    /// An output whose node gives the part `part` of its type on demand.
    pub fn gives(mut self, part: &'static str) -> Port {
        self.stating(part);
        self.gives.push(part);
        self
    }
    /// The features the members on the way to `part` (`PART.SUB`: the member `PART`, then its
    /// member `SUB`, to any depth) exist only with, as their type states them; none for a part
    /// that is no member.
    pub(crate) fn members_with(&self, part: &str) -> Vec<Feature> {
        let Some(parts) = self.parts.as_ref().filter(|p| p.members) else { return vec![] };
        let (head, sub) = part.split_once('.').map_or((part, None), |(h, s)| (h, Some(s)));
        let Some(k) = parts.parts.iter().position(|p| p.name == head) else { return vec![] };
        let m = self.member(k);
        let mut out: Vec<Feature> = m.only_with.iter().filter(|f| !self.only_with.contains(f)).copied().collect();
        out.extend(sub.map_or(vec![], |s| m.members_with(s)));
        out
    }
    /// The features it exists only with ([`Port::only_with`](field@Port::only_with)), those
    /// the members it reads exist only with ([`Port::members_with`]) and those it reads a part
    /// given on demand only with ([`Port::read_with`]): each declares its feature.
    pub fn features(&self) -> Vec<Feature> {
        let mut out = self.exists_with();
        for f in self.read_with() {
            if !out.contains(&f) {
                out.push(f);
            }
        }
        out
    }
    /// The features it exists only with ([`Port::only_with`](field@Port::only_with)) and those
    /// the members it reads exist only with ([`Port::members_with`]): an input so declaring a
    /// feature must be fed for its node to support it ([`crate::features::supported_by`]).
    pub fn exists_with(&self) -> Vec<Feature> {
        let mut out = self.only_with.clone();
        for f in self.reads.iter().flat_map(|(p, _)| self.members_with(p)) {
            if !out.contains(&f) {
                out.push(f);
            }
        }
        out
    }
    /// The features it reads a part only with, of the parts its providers give on demand (not
    /// those its input nodes state, [`Parts::stated`](field@Parts::stated)).
    pub fn read_with(&self) -> Vec<Feature> {
        let stated = self.parts.as_ref().map_or(&[][..], |p| p.stated);
        let on_demand = |part: &str| !stated.contains(&part.split('.').next().unwrap_or(part));
        self.reads.iter().filter(|(p, _)| on_demand(p)).filter_map(|(_, f)| *f).collect()
    }
    /// Every feature it or a member of it, to any depth, declares ([`Port::features`]).
    pub(crate) fn all_features(&self) -> Vec<Feature> {
        let mut out = self.features();
        let n = self.parts.as_ref().filter(|p| p.members).map_or(0, |p| p.parts.len());
        for f in (0..n).flat_map(|k| self.member(k).all_features()) {
            if !out.contains(&f) {
                out.push(f);
            }
        }
        out
    }
    /// Checks that its type states `part`; `PART.SUB`: that `PART` is a member whose type
    /// states `SUB`, to any depth.
    fn stating(&self, part: &str) {
        let parts = self.parts.as_ref().unwrap_or_else(|| panic!("{} states no parts", self.category_name()));
        let (head, sub) = part.split_once('.').map_or((part, None), |(h, s)| (h, Some(s)));
        let k = parts.parts.iter().position(|p| p.name == head);
        let k = k.unwrap_or_else(|| panic!("{} states no part `{head}`", self.category_name()));
        if let Some(sub) = sub {
            assert!(parts.members, "{}: `{part}` names a part of a part, and its parts are no members", self.category_name());
            self.member(k).stating(sub);
        }
    }
    /// Why `value`, put on this output, is none: its Rust type is not the one the port carries
    /// (that of the member it stands as, [`Port::typed`]).
    pub(crate) fn refuses(&self, value: &Value) -> Option<String> {
        // The value's own type, not the box's.
        ((**value).type_id() != self.typed()).then(|| format!("put a value of another type on output `{}`, which carries {}", self.name, self.category_name()))
    }
    /// This port as the variant of its type holding `held` ([`Parts::variant`]; bits past its
    /// parts ignored): its type's Rust type, stored form, declarations and functions, the
    /// node's facts and the port's own code kept. It and its stored form say what it holds
    /// ([`Port::held`], [`Stored::held`]).
    pub fn holding(&self, held: u32) -> Port {
        let Some(parts) = &self.parts else { return self.clone() };
        let held = held & parts.all();
        let v = (parts.variant)(held);
        Port {
            name: self.name,
            ty: v.ty,
            ty_name: v.ty_name,
            code: v.code,
            held,
            stored: v.stored.map(|s| Stored { held, ..s }),
            splittings: v.splittings,
            streamings: v.streamings,
            element: v.element,
            type_fns: v.type_fns,
            empty: v.empty,
            ..self.clone()
        }
    }
    /// The member of this port's type holding its part `part` alone ([`Parts::members`]):
    /// named `PORT.PART`, of the type's variant holding that part, the node's facts kept. The
    /// member's type may state parts of its own (on demand, or members again): the port's
    /// parts `PART.SUB` read or given are the member's `SUB`, and an output carrying an input
    /// carries that input's member of the same part.
    pub fn member(&self, part: usize) -> Port {
        let parts = self.parts.as_ref().expect("a type of members");
        let v = (parts.variant)(1 << part);
        let own = parts.parts[part].name;
        let sub = |p: &'static str| p.split_once('.').filter(|(h, _)| *h == own).map(|(_, s)| s);
        Port {
            parts: v.parts,
            reads: self.reads.iter().filter_map(|&(p, f)| Some((sub(p)?, f))).collect(),
            gives: self.gives.iter().filter_map(|&p| sub(p)).collect(),
            carries: self.carries.iter().map(|c| crate::members::name(c, own)).collect(),
            starts_as: self.starts_as.map(|s| crate::members::name(s, own)),
            name: crate::members::name(self.name, parts.parts[part].name),
            ty: v.ty,
            ty_name: v.ty_name,
            code: v.code,
            own_code: vec![],
            held: 0,
            stored: v.stored,
            splittings: v.splittings,
            streamings: v.streamings,
            element: v.element,
            type_fns: v.type_fns,
            empty: v.empty,
            category: v.category,
            changes: v.changes,
            numbered: v.numbered,
            offers: vec![],
            uses: vec![],
            only_with: self.only_with.iter().chain(v.only_with.iter().filter(|f| !self.only_with.contains(f))).copied().collect(),
            ..self.clone()
        }
    }
    /// The member it stands as: for a port of members whose node reads, or gives, one member
    /// alone (`PART`, `PART.SUB`, to any depth), that member; none for any other port. Such a
    /// port is of that member's type wherever ports are told apart by type (node types,
    /// providers, references, probes), and its node reads or writes it as that member.
    pub fn standing(&self) -> Option<Port> {
        let mut paths = self.reads.iter().map(|r| r.0).chain(self.gives.iter().copied());
        let first = paths.next()?;
        if !self.has_members() || paths.any(|p| p != first) {
            return None;
        }
        let mut m = self.clone();
        for part in first.split('.') {
            let parts = m.parts.as_ref().filter(|p| p.members)?;
            let k = parts.parts.iter().position(|p| p.name == part)?;
            m = m.member(k);
        }
        Some(m)
    }
    /// Its stored form: that of the member it stands as ([`Port::standing`]), else its own.
    pub fn stored_form(&self) -> Option<Stored> {
        self.standing().map_or(self.stored, |m| m.stored)
    }
    /// This port as the output of a node that only hands on a value another wrote, or its caller
    /// gave: every node the system makes to carry one (input nodes, gates, far runs, arrivals,
    /// splits and joins). The value is as it was given: the form its type states ([`Form`]) is
    /// asked of the node writing it alone, whose knobs say it, and not again here, where they
    /// need not reach.
    pub(crate) fn handed_on(self) -> Port {
        Port { handed_on: true, ..self }
    }
    /// The form its node puts what it writes here in ([`Stored::form`]), if any: none of a value
    /// only handed on.
    pub(crate) fn form_asked(&self) -> Option<Form> {
        self.stored.filter(|_| !self.handed_on)?.form
    }
    /// Its type as ports are told apart by: the type of the member it stands as
    /// ([`Port::standing`]), else its own.
    pub fn typed(&self) -> TypeId {
        self.standing().map_or(self.ty, |m| m.ty)
    }
    /// Whether its type's parts are members ([`Parts::members`]).
    pub fn has_members(&self) -> bool {
        self.parts.as_ref().is_some_and(|p| p.members)
    }
    /// This port as the variant of its type holding the parts named `parts`, in the order of its
    /// parts (none: when its type states no such parts).
    pub fn holding_parts(&self, parts: &[String]) -> Option<Port> {
        let Some(p) = &self.parts else { return parts.is_empty().then(|| self.clone()) };
        let held = p.bits(parts.iter().map(String::as_str));
        (p.names(held) == parts).then(|| self.holding(held))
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
    /// States the parts of the port's type that follow from what every value holds, given by
    /// the type where a provider does not give them ([`Follows`]; for the edge type's
    /// constructor).
    pub fn follows(mut self, follows: Follows) -> Port {
        self.follows = Some(follows);
        self
    }
    /// The bits of the parts its value holds that its type gives itself ([`Follows`]): of an
    /// output holding `held`, those that follow which it neither gives nor carries.
    pub fn given_bits(&self, held: u32) -> u32 {
        let (Some(parts), Some(follows)) = (&self.parts, &self.follows) else { return 0 };
        if !self.carries.is_empty() {
            return 0;
        }
        held & parts.bits(follows.parts.iter().copied()) & !parts.bits(self.gives.iter().copied())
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
        assert!(self.type_fn_named(name).is_some(), "{} states no optional function `{name}`", self.category_name());
        self.offers.push(name);
        self
    }
    /// An input whose node has code with the optional function `name` and code without
    /// ([`Use::Chooses`]).
    pub fn chooses(mut self, name: &'static str) -> Port {
        assert!(self.type_fn_named(name).is_some(), "{} states no optional function `{name}`", self.category_name());
        self.uses.push((name, Use::Chooses));
        self
    }
    /// An input whose node needs the optional function `name` ([`Use::Requires`]).
    pub fn requires(mut self, name: &'static str) -> Port {
        assert!(self.type_fn_named(name).is_some(), "{} states no optional function `{name}`", self.category_name());
        self.uses.push((name, Use::Requires));
        self
    }
    /// Values inside `region` only, when the node's knobs are set as `when` says (see
    /// [`Port::within`](field@Port::within)); the region must be of the port's type.
    pub fn within(mut self, region: Region, when: &'static [(&'static str, f64)]) -> Port {
        assert!((region.ty)() == self.typed(), "region `{}` is not of {}", region.name, self.category_name());
        self.within.push(Within { region, when });
        self
    }
    /// An input that takes an asynchronous edge as well as an edge in the run: each run it
    /// holds the next value its producer finished, or the empty value of its type.
    pub fn asynchronous(mut self) -> Port {
        self.asynchronous = true;
        self
    }
    /// An input that, where no value came before, holds this run's value of the input `input`, of
    /// the same type: over a late edge in the first run and the first after its state started over
    /// or its grid changed size (the empty value where that one is not connected), over an
    /// iterated edge in the first round (refused where that one is not connected). A function
    /// reading such an input reads the value it starts as, and need not say so. What such an input
    /// may name is checked ([`crate::meta::refused`]).
    pub fn starts_as(mut self, input: &'static str) -> Port {
        self.starts_as = Some(input);
        self
    }
    /// An input taking several edges, each a member of its own (`PORT.0`, `PORT.1`, ...) with its
    /// own timing, all of this port's type and as this port states ([`crate::lists`]). Its need
    /// is of the list as a whole, connected where it has a member. What its node does with the
    /// members is its code's to decide.
    pub fn list(mut self) -> Port {
        self.list = true;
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
    /// What code of `api` needs of the type; stated of a type whose parts are stated, this
    /// port's own ([`Port::own_code`](field@Port::own_code)).
    pub fn code(mut self, api: &'static str, decls: &'static str) -> Port {
        match self.parts {
            Some(_) => self.own_code.push((api, decls)),
            None => self.code.push((api, decls)),
        }
        self
    }
    /// Its type's code and then its own ([`Port::code`](field@Port::code),
    /// [`Port::own_code`](field@Port::own_code)), each with its API.
    pub fn all_code(&self) -> impl Iterator<Item = &(&'static str, &'static str)> {
        self.code.iter().chain(&self.own_code)
    }
    /// States the stored form of the type's values ([`Stored`]), for a port whose values cross
    /// between devices or sit in buffers.
    pub fn stored(mut self, stored: Stored) -> Port {
        self.stored = Some(stored);
        self
    }
    /// A port of a type whose values are changes, joined by `join`, its stored form stated
    /// before (for the edge type's constructor): a value is a set of changes, none an empty one.
    /// Where a part reads such an edge less often than it is written (an asynchronous edge, an
    /// input node the caller sets between a producer's runs, a full queue whose writer is never
    /// held back), the run takes every value made since its last, joined by `join` into one;
    /// where nothing new arrived it takes the empty value, never one twice. Any other type gives
    /// a run one value as before. An input node of such a type in a producer's part, set nothing
    /// since a run began, takes the empty value in the next. Where values pile up for a reader
    /// that does not run (its writer never held back), they are joined as they pile, so what
    /// waits is within twice the join of all of them ([`PILE_FLOOR`]): a join keeping each
    /// element's last change stays at what was changed, but [`end_to_end`], the join of changes
    /// applied one after another, grows with every value made.
    pub fn changes(mut self, join: ChangesJoin) -> Port {
        assert!(self.stored.is_some(), "`{}`: a type whose values are changes states its stored form first", self.ty_name);
        self.changes = Some(join);
        self
    }
    /// States the field of the type's stored form (for the edge type's constructor) holding which
    /// frame a value is of, where the value holds it: it goes on from frame to frame though all
    /// else of the value stands still ([`crate::structure::Kept::Still`]).
    pub fn numbered(mut self, field: &'static str) -> Port {
        self.numbered = Some(field);
        self
    }
    /// States the stored form of the elements the type's open functions answer with
    /// ([`Port::element`](field@Port::element)).
    pub fn element(mut self, stored: Stored) -> Port {
        self.element = Some(stored);
        self
    }
    /// Every declaration code of `api` using this port needs.
    pub fn decls(&self, api: &'static str) -> Vec<&'static str> {
        let stored = self
            .stored
            .iter()
            .chain(&self.element)
            .filter_map(|s| s.element(api))
            .map(|t| t.decls);
        let code = self.all_code().filter(|(a, _)| *a == api).map(|(_, d)| *d);
        stored.chain(code).collect()
    }
}
