//! Splitting: how a value of a type divides into pieces and joins back, stated once by the type
//! ([`Split`]), and the two generic parts converting between a value and its pieces.
//!
//! **What a type states.** How its value divides into as many pieces as a work group has
//! members ([`Split::shares`], [`Split::piece`]): any division of its cells ([`Cells`]), each in one
//! share; how pieces join back ([`Split::join`]), whatever division they are of; and how far a
//! piece reads into its neighbours ([`Across`]), which says also which piece answers a query
//! crossing pieces and what happens where the answer lies in another. A type whose stored form
//! says it all, each element standing alone, states only the reach ([`Port::splits_as_stored`]).
//! A type stating none is not split, on a work group or over devices. A type may state several
//! algorithms, each of a name of its own ([`Split::NAME`]): a `split` a program states divides by
//! the one it names ([`crate::structure::Node::by`]), else by the type's first; any division
//! joins, so what is joined does not depend on the one named.
//!
//! **The split type.** What a piece is is a type of its own ([`Split::Piece`]): the members'
//! nodes take it and write it, and splitting gives a bundle of its values. A type whose pieces
//! are values of its own form (some of a field's cells are a field) says so by naming its own value
//! as its piece, and pays nothing for it: no piece of it is made where the members read the
//! whole. Of another type, each member is given its own piece, made by [`Split::piece`]. A node
//! given a whole where it takes a piece, or a piece where it takes a whole, is refused saying
//! which it is given and which it takes.
//!
//! **The join a bundle carries.** A bundle is joined by the opposite of the function that split
//! it: the bundle a work group's nodes write of the piece type of a split upstream of it (whose
//! pieces reach the bundle through nodes on work groups, no join between; the nearest) carries
//! that split's join (its type's [`Split::join`]), and a `join` uses what the bundle
//! carries, looking nothing up by the type it reads. A bundle of a type that is its own piece
//! (whatever split went in) carries its own type's join, as the bundle of a type another split
//! went in carries that type's. So the join carried is the split's exactly where the members
//! write the split's piece type; else the written type's own, and a bundle of a piece type no
//! split upstream of it made has no join: refused. So stages split in series over the same
//! units (one work group, or several of the same members) each join by their own split; a part
//! whose type is made of what it gives, a circle of splits and joins, is refused by the edge
//! closing the circle. A program may override the join on
//! the joining part ([`Joins`], [`joining`]), checked to take that piece type and give that
//! whole; nothing is stated or paid without one. A bundle of a type of no split of its own is
//! read by a join, or by a node on a work group of the same members, each member given the piece
//! its own member wrote: nothing joins it or divides it anew. Read on a group of other members it
//! would be, and is refused.
//!
//! **What a program states.** A work group is a unit ([`crate::UnitSpec::members`]): units standing
//! in the place of one, a node on it run by each of them. What such a node reads at its own index
//! it reads in pieces, one per member: a node `split` ([`GENERIC`]) makes them of a value, and
//! what the node writes is in pieces too, until a node `join` makes one value of them. Both are
//! generic: made for the type bound to them ([`typed`]), whatever it is, by what it states, a
//! split for the algorithm named too. What a node reads at its own index of several splits is
//! divided by one algorithm: refused otherwise, naming both.
//! A grid it scatters into is the exception: each member writes it whole, and the members' grids
//! join by the scatter's own combine through the stored form, as the rounds join theirs, so it
//! leaves the group one value; a combine depending on the order values land in is refused, and
//! so is a grid whose extent is read in pieces (each member sizes the same grid).
//! A node over a grid reading nothing in pieces (rays starting at each cell of a view) is given
//! its pieces by its own grid's size, as each output's type divides it, the same rule; one
//! writing a type stating no split is refused, naming it.
//!
//! **What runs.** The members share the machine's memory, so a split hands its value on and no
//! piece of a grid is copied: a function over a grid covers its member's share of the cells, as
//! the split it reads the pieces of divides them, and reads the whole value
//! ([`crate::Io::cells`]). A function over items has no other index than the items': it is given
//! the pieces themselves. The members run at once, each on its own cores, and the join puts what
//! they wrote together, on its own unit.
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::any::TypeId;
use std::marker::PhantomData;
use std::ops::Range;
use std::sync::Arc;

use crate::stream;
use crate::structure::{EdgeSpec, End, BuiltStructure, NodeSpec};
use crate::{Access, Component, Domain, DynNode, Field, FnDecl, Invalid, Io, Library, Need, Out, Port, Read, Stored, Value, Write};

/// How far a piece of a value reads into its neighbours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Across {
    /// Not at all: no query crosses pieces, so none has to be answered by another. A reader
    /// reading at any index is refused.
    Never,
    /// Any distance: the piece holding an index answers for it, and where that is another
    /// member's the reader reads it there, in the memory the members share.
    Anywhere,
}

/// Cells of a grid, counted row by row, or items of a set, counted in order: the runs of
/// consecutive ones, ascending and apart. What a share of a value holds, and what a call covers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cells(Vec<Range<u32>>);

impl Cells {
    /// The cells of `runs`, given in ascending order, none meeting a cell twice.
    pub fn new(runs: impl IntoIterator<Item = Range<u32>>) -> Cells {
        let mut all: Vec<Range<u32>> = vec![];
        for run in runs.into_iter().filter(|r| !r.is_empty()) {
            match all.last_mut() {
                Some(last) if last.end == run.start => last.end = run.end,
                last => {
                    assert!(last.is_none_or(|l| l.end < run.start), "runs of cells not in ascending order: {run:?} after {all:?}");
                    all.push(run);
                }
            }
        }
        Cells(all)
    }
    /// All of a grid of `extent`.
    pub fn whole([w, h]: [u32; 2]) -> Cells {
        Cells::from(0..w * h)
    }
    /// The cells of a grid of `extent` in `members` shares, each one run, as equal as whole cells
    /// are.
    pub fn even([w, h]: [u32; 2], members: usize) -> Vec<Cells> {
        let at = |k: usize| (w as usize * h as usize * k / members) as u32;
        (0..members).map(|k| Cells::from(at(k)..at(k + 1))).collect()
    }
    /// How many.
    pub fn len(&self) -> usize {
        self.0.iter().map(ExactSizeIterator::len).sum()
    }
    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Their runs, ascending, no two touching.
    pub fn runs(&self) -> &[Range<u32>] {
        &self.0
    }
    /// Their runs in a grid `width` wide, cut where its rows end: each a row and the columns of it.
    pub fn spans(&self, width: u32) -> impl Iterator<Item = (u32, Range<u32>)> + use<> {
        self.0.clone().into_iter().flat_map(move |run| {
            (run.start / width..=(run.end - 1) / width).map(move |y| (y, run.start.max(y * width) - y * width..(run.end - y * width).min(width)))
        })
    }
    /// The elements of `all` lying at them, `each` to a cell: one slice per run.
    pub fn of<'a, T>(&'a self, all: &'a [T], each: usize) -> impl Iterator<Item = &'a [T]> {
        self.0.iter().map(move |r| &all[r.start as usize * each..r.end as usize * each])
    }
}

impl From<Range<u32>> for Cells {
    /// One run.
    fn from(run: Range<u32>) -> Cells {
        Cells::new(std::iter::once(run))
    }
}

/// The elements of `pieces` in the order of the cells they lie at, `each` to a cell: those of the
/// value split, where the pieces hold together every cell of it once ([`Split::join`]).
pub fn joined<T>(pieces: Vec<(Cells, Vec<T>)>, each: usize) -> Vec<T> {
    let mut runs: Vec<(Range<u32>, usize)> = vec![];
    let mut all = Vec::with_capacity(pieces.iter().map(|p| p.1.len()).sum());
    let mut rest: Vec<std::vec::IntoIter<T>> = vec![];
    for (k, (cells, elements)) in pieces.into_iter().enumerate() {
        assert_eq!(elements.len(), cells.len() * each, "a piece holds one value per cell of its share");
        runs.extend(cells.0.into_iter().map(|r| (r, k)));
        rest.push(elements.into_iter());
    }
    runs.sort_unstable_by_key(|r| r.0.start);
    for (run, k) in runs {
        match run.len() * each {
            // The last of its piece, moved at once.
            n if n == rest[k].len() => all.extend(std::mem::take(&mut rest[k])),
            n => all.extend(rest[k].by_ref().take(n)),
        }
    }
    all
}

/// How values of a type divide into pieces and join back, stated once by the type.
pub trait Split: 'static {
    /// Its name, by which a program chooses it among those of the type.
    const NAME: &'static str;
    /// The value an edge of the type carries.
    type Value: Clone + Send + Sync + 'static;
    /// A piece of one, the split type: `Self::Value` where a piece is a value of the type
    /// itself.
    type Piece: Send + Sync + 'static;
    /// How far a piece reads into its neighbours.
    const REACH: Across;
    /// The number of elements of `v`.
    fn count(v: &Self::Value) -> usize;
    /// The cells of each of `members` pieces of a value over a grid of `extent` (a set of n items:
    /// `[n, 1]`), together every cell once: as equal as whole cells are, each one run, unless the
    /// type says otherwise.
    fn shares(extent: [u32; 2], members: usize) -> Vec<Cells> {
        Cells::even(extent, members)
    }
    /// The elements of `v` at `cells`, in their order, as a value of its own.
    fn piece(v: &Self::Value, cells: &Cells) -> Self::Piece;
    /// The value whose pieces are `pieces`, each with the cells it holds, together every cell once:
    /// of any division, not only those [`Split::shares`] gives; `reuse` as [`Stored::download`]
    /// takes it.
    fn join(pieces: Vec<(Cells, Self::Piece)>, reuse: Option<Self::Value>) -> Self::Value;
}

/// A join a program states in place of the one a bundle carries ([`joining`]).
pub trait Joins: 'static {
    /// The split type it takes.
    type Piece: Send + Sync + 'static;
    /// The value it gives.
    type Whole: Send + Sync + 'static;
    /// The value whose pieces are `pieces`, in the members' order; `reuse` as [`Split::join`] takes
    /// it.
    fn join(pieces: Vec<Self::Piece>, reuse: Option<Self::Whole>) -> Self::Whole;
}

/// A join a program states, over values whose type is not known: what it takes and gives.
#[derive(Clone)]
struct Rejoin {
    piece: (TypeId, &'static str),
    whole: (TypeId, &'static str),
    join: Arc<dyn Fn(Vec<Value>, Option<Value>) -> Value + Send + Sync>,
}

/// The component of a joining part joining by `J` in place of the join a bundle carries: a node
/// of it, bound to a bundle of `J::Piece` whose split gives `J::Whole`, is that bundle's `join`
/// ([`typed`]); bound otherwise, it is refused saying what it takes and gives.
pub fn joining<J: Joins>() -> Component {
    let rejoin = Rejoin {
        piece: (TypeId::of::<J::Piece>(), std::any::type_name::<J::Piece>()),
        whole: (TypeId::of::<J::Whole>(), std::any::type_name::<J::Whole>()),
        join: Arc::new(|pieces: Vec<Value>, reuse: Option<Value>| {
            let taken = |v: Value| *v.downcast::<J::Piece>().expect("a piece of the type joined");
            let reuse = reuse.map(|v| *v.downcast::<J::Whole>().expect("a value of the type joined"));
            Box::new(J::join(pieces.into_iter().map(taken).collect(), reuse)) as Value
        }),
    };
    let marked = Splitting {
        name: "stated by the program",
        reach: Across::Never,
        by: Arc::new(Unsplit),
        identity: Identity::Own(TypeId::of::<Unsplit>()),
        pieces: Some(rejoin.piece),
        rejoin: Some(rejoin),
    };
    let mut c = Component::new("Joins pieces as the program states, in place of the join they carry.", crate::node_maker(|_| Box::new(Unsplit)));
    c.inputs = vec![Port { splittings: vec![marked], ..Port::of::<J::Piece>(PIECES) }];
    c.outputs = vec![Port::of::<J::Whole>(WHOLE)];
    c
}

/// What a joining part of a program's own is before it is made for the bundle bound to it
/// ([`typed`]): nothing runs it.
struct Unsplit;

impl DynNode for Unsplit {
    fn call(&mut self, _: usize, _: &mut Io) {
        unreachable!("a joining part is made for what is bound to it before it runs")
    }
}

impl Divides for Unsplit {
    fn count(&self, _: &Value) -> usize {
        unreachable!("a joining part's own statement only joins")
    }
    fn shares(&self, _: [u32; 2], _: usize) -> Vec<Cells> {
        unreachable!("a joining part's own statement only joins")
    }
    fn piece(&self, _: &Value, _: &Cells) -> Value {
        unreachable!("a joining part's own statement only joins")
    }
    fn join(&self, _: Vec<(Cells, Value)>, _: Option<Value>) -> Value {
        unreachable!("a joining part's own statement joins by its program's join")
    }
    fn same(&self, _: &Value) -> Value {
        unreachable!("a joining part's own statement only joins")
    }
}

/// The name of the split a type's stored form gives ([`Port::splits_as_stored`]): each piece one run
/// of elements.
const AS_STORED: &str = "runs";

/// A split of a type as its ports carry it: its own [`Split`] ([`Port::splits`]), or its stored form
/// with a reach ([`Port::splits_as_stored`]).
#[derive(Clone)]
pub struct Splitting {
    name: &'static str,
    /// How far a piece reads into its neighbours.
    pub reach: Across,
    by: Arc<dyn Divides>,
    identity: Identity,
    /// The split type, where it is another than the type split.
    pieces: Option<(TypeId, &'static str)>,
    /// The join a program states in its place.
    rejoin: Option<Rejoin>,
}

/// Which split a [`Splitting`] is: what tells two stated of one type apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Identity {
    /// The type's own [`Split`], by its Rust type.
    Own(TypeId),
    /// By the type's stored form, as far as it says what it is (its functions tell nothing), and
    /// how far a piece reads.
    Stored { words: usize, held: u32, fields: &'static [Field], reach: Across },
}

impl std::fmt::Debug for Splitting {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Splitting").field("name", &self.name).field("reach", &self.reach).finish_non_exhaustive()
    }
}

impl Splitting {
    /// The split `S`.
    pub fn of<S: Split>() -> Splitting {
        let own = TypeId::of::<S::Piece>() == TypeId::of::<S::Value>();
        let pieces = (!own).then(|| (TypeId::of::<S::Piece>(), std::any::type_name::<S::Piece>()));
        Splitting { name: S::NAME, reach: S::REACH, by: Arc::new(Own::<S>(PhantomData)), identity: Identity::Own(TypeId::of::<S>()), pieces, rejoin: None }
    }
    /// The split every stored form gives, for a type whose elements stand each alone: whole
    /// elements, their words one after the other.
    pub(crate) fn as_stored(stored: Stored, reach: Across) -> Splitting {
        let identity = Identity::Stored { words: stored.words, held: stored.held, fields: stored.fields, reach };
        Splitting { name: AS_STORED, reach, by: Arc::new(stored), identity, pieces: None, rejoin: None }
    }
    /// Its name among those its type states ([`Split::NAME`]).
    pub fn name(&self) -> &'static str {
        self.name
    }
    /// Whether a piece is a value of the type split, not of a split type of its own.
    pub fn is_own(&self) -> bool {
        self.pieces.is_none()
    }
    /// Whether it states only a program's join in place of one ([`joining`]): no split.
    pub fn is_rejoin(&self) -> bool {
        self.rejoin.is_some()
    }
    /// Which split it is.
    pub(crate) fn identity(&self) -> Identity {
        self.identity
    }
    /// The split type, where it is another than the type split.
    pub fn piece_type(&self) -> Option<TypeId> {
        self.pieces.map(|p| p.0)
    }
    /// This split, joined by `rejoin` in place of its own join.
    fn rejoined(&self, rejoin: Rejoin) -> Splitting {
        Splitting { rejoin: Some(rejoin), ..self.clone() }
    }
    /// [`Split::count`].
    pub fn count(&self, v: &Value) -> usize {
        self.by.count(v)
    }
    /// [`Split::shares`]; or why they are none: not one per member, or a cell in no share or in
    /// two.
    pub fn shares(&self, extent: [u32; 2], members: usize) -> Result<Vec<Cells>, String> {
        let shares = self.by.shares(extent, members);
        let ([w, h], given) = (extent, shares.len());
        let of = |why: String| Err(format!("its type divides {w} by {h} cells among {members} members wrong: {why}"));
        if given != members {
            return of(format!("{given} shares"));
        }
        let mut runs: Vec<&Range<u32>> = shares.iter().flat_map(Cells::runs).collect();
        runs.sort_unstable_by_key(|r| r.start);
        let mut next = 0;
        for run in runs {
            if run.start != next {
                return of(format!("cell {} is in {}", run.start.min(next), if run.start < next { "two shares" } else { "none" }));
            }
            next = run.end;
        }
        match next == w * h {
            true => Ok(shares),
            false => of(format!("its shares end at cell {next}")),
        }
    }
    /// [`Split::piece`].
    pub fn piece(&self, v: &Value, cells: &Cells) -> Value {
        self.by.piece(v, cells)
    }
    /// [`Split::join`], or the join a program states in its place ([`Joins`]).
    pub fn join(&self, pieces: Vec<(Cells, Value)>, reuse: Option<Value>) -> Value {
        match &self.rejoin {
            Some(r) => (r.join)(pieces.into_iter().map(|p| p.1).collect(), reuse),
            None => self.by.join(pieces, reuse),
        }
    }
    /// The value itself, handed on (through its words where only its stored form is known).
    pub fn same(&self, v: &Value) -> Value {
        self.by.same(v)
    }
}

/// What a [`Splitting`] does, over values whose type is not known.
trait Divides: Send + Sync {
    fn count(&self, v: &Value) -> usize;
    fn shares(&self, extent: [u32; 2], members: usize) -> Vec<Cells>;
    fn piece(&self, v: &Value, cells: &Cells) -> Value;
    fn join(&self, pieces: Vec<(Cells, Value)>, reuse: Option<Value>) -> Value;
    fn same(&self, v: &Value) -> Value;
}

/// As the type's own [`Split`] says.
struct Own<S>(PhantomData<fn() -> S>);

impl<S: Split> Own<S> {
    fn held(v: &Value) -> &S::Value {
        v.downcast_ref().expect("a value of the type split")
    }
    fn taken(v: Value) -> S::Value {
        *v.downcast().expect("a value of the type split")
    }
    fn piece_taken(v: Value) -> S::Piece {
        *v.downcast().expect("a piece of the type split")
    }
}

impl<S: Split> Divides for Own<S> {
    fn count(&self, v: &Value) -> usize {
        S::count(Self::held(v))
    }
    fn shares(&self, extent: [u32; 2], members: usize) -> Vec<Cells> {
        S::shares(extent, members)
    }
    fn piece(&self, v: &Value, cells: &Cells) -> Value {
        Box::new(S::piece(Self::held(v), cells))
    }
    fn join(&self, pieces: Vec<(Cells, Value)>, reuse: Option<Value>) -> Value {
        let pieces = pieces.into_iter().map(|(cells, p)| (cells, Self::piece_taken(p)));
        Box::new(S::join(pieces.collect(), reuse.map(Self::taken)))
    }
    fn same(&self, v: &Value) -> Value {
        Box::new(Self::held(v).clone())
    }
}

/// As the words of the elements lie.
impl Divides for Stored {
    fn count(&self, v: &Value) -> usize {
        (self.upload)(v).len() / self.words
    }
    fn shares(&self, extent: [u32; 2], members: usize) -> Vec<Cells> {
        Cells::even(extent, members)
    }
    fn piece(&self, v: &Value, cells: &Cells) -> Value {
        let words = (self.upload)(v);
        (self.download)(&cells.of(&words, self.words).collect::<Vec<_>>().concat(), None, self.held)
    }
    fn join(&self, pieces: Vec<(Cells, Value)>, reuse: Option<Value>) -> Value {
        let pieces = pieces.into_iter().map(|(cells, p)| (cells, (self.upload)(&p)));
        (self.download)(&joined(pieces.collect(), self.words), reuse, self.held)
    }
    fn same(&self, v: &Value) -> Value {
        (self.download)(&(self.upload)(v), None, self.held)
    }
}

/// A generic part: which way it converts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Split,
    Join,
}

/// The generic parts, by the name a node is given as its component; a library's own component of
/// the name goes before.
pub(crate) const GENERIC: [(&str, Side); 2] = [("split", Side::Split), ("join", Side::Join)];

/// The two ports: a value, and it in pieces.
const WHOLE: &str = "whole";
const PIECES: &str = "pieces";

/// Hands its input's value on, dividing or joining by the split.
struct HandsOn(Splitting, Side);

impl DynNode for HandsOn {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v = io.value(0).expect("a value bound");
        // Its writer's holds every part some reader reads; what is handed on, those read here.
        let out = match (io.stored_in[0], io.stored_out[0]) {
            (Some(gives), Some(takes)) => gives.handed_as(takes, v),
            _ => None,
        };
        let out = out.unwrap_or_else(|| self.0.same(v));
        io.put_value(0, out);
    }
    fn hands_on(&self) -> bool {
        true
    }
    fn joins(&self) -> Option<&Splitting> {
        (self.1 == Side::Join).then_some(&self.0)
    }
    fn splits(&self) -> Option<&Splitting> {
        (self.1 == Side::Split).then_some(&self.0)
    }
}

impl Side {
    /// Its input and its output.
    fn ports(self) -> [&'static str; 2] {
        match self {
            Side::Split => [WHOLE, PIECES],
            Side::Join => [PIECES, WHOLE],
        }
    }

    /// It for values of the type of `of` by the split `by` of those the type states (none: it
    /// states none, and is refused), run by any native API of `lib`; a join joining by `rejoin`
    /// where a program states one. The pieces' port states that split alone.
    fn component(self, of: &Port, by: Option<&Splitting>, lib: &Library, rejoin: Option<Rejoin>) -> Component {
        let [takes, gives] = self.ports();
        let bare = |name| bare(of, name);
        let (doc, function) = match self {
            Side::Split => ("Divides a value into the pieces of a work group's members.", "split"),
            Side::Join => ("Joins the pieces a work group's members wrote into one value.", "join"),
        };
        // The bundle, of the split type where it is another.
        let bundle = |name| {
            let pieces = Port { splittings: by.cloned().into_iter().collect(), ..bare(name) };
            match by.and_then(|s| s.pieces) {
                Some((ty, ty_name)) => Port { ty, ty_name, stored: None, parts: None, category: None, ..pieces },
                None => pieces,
            }
        };
        let (input, output) = match self {
            Side::Split => (bare(takes), bundle(gives)),
            Side::Join => (bundle(takes), bare(gives)),
        };
        let (held, named) = (of.clone(), by.map(Splitting::name));
        Component {
            inputs: vec![input],
            outputs: vec![Port { carries: vec![takes], ..output }.handed_on()],
            functions: vec![FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::AtAny }],
                writes: vec![Write::Output { port: 0, how: Out::One }],
                apis: lib.apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
                ..FnDecl::new(function, Domain::Once)
            }],
            ..Component::new(
                doc,
                crate::node_maker(move |k| {
                    // The value's own type is that of the parts its readers read.
                    let parts = k.held_out.iter().filter(|h| h.0 == 0).map(|h| h.1);
                    let port = held.holding(held.parts.as_ref().map_or(0, |p| p.bits(parts)));
                    let by = named.and_then(|name| port.splitting_named(name)).expect("a type stating its split, whatever it holds");
                    Box::new(HandsOn(rejoin.clone().map_or_else(|| by.clone(), |r| by.rejoined(r)), self))
                }),
            )
        }
    }
}

/// A port named `name` of the type of `of`, without what `of` states of its own node.
pub(crate) fn bare(of: &Port, name: &'static str) -> Port {
    Port {
        name,
        need: Need::Always,
        asynchronous: true,
        within: vec![],
        offers: vec![],
        uses: vec![],
        only_with: vec![],
        carries: vec![],
        reads: vec![],
        gives: vec![],
        truth_of: None,
        towards: None,
        ..of.clone()
    }
}

/// A name for the generic part `word` of the type of `of` by the split `by`: one per type and
/// split.
fn name(word: &str, of: &Port, by: Option<&Splitting>) -> &'static str {
    let by = by.map_or(String::new(), |s| format!(" by {}", s.name));
    crate::wire::kept(&format!("{word} of {}{by}", of.ty_name))
}

/// A structure and the library its nodes are made from.
type Made<'g, 'l> = (Cow<'g, BuiltStructure>, Cow<'l, Library>);

/// Whether node `n` is a generic part, or a generic node writing or reading a stream, no type is
/// known for: refused where it is given its type ([`typed`]), or for what is bound to it, so by no
/// check after.
pub(crate) fn untyped(n: &NodeSpec, lib: &Library) -> bool {
    let generic = GENERIC.iter().map(|g| g.0).chain(stream::GENERIC).any(|g| g == n.component);
    generic && lib.component(&n.component).is_none()
}

/// The component node `node` of `structure` is an instance of: `lib`'s, or for a generic node the
/// one made for the type bound to it ([`typed`]), where that is known.
pub fn component_of(structure: &BuiltStructure, lib: &Library, node: &str) -> Option<Component> {
    let spec = structure.nodes.iter().find(|n| n.id == node)?;
    if !untyped(spec, lib) {
        return lib.component(&spec.component);
    }
    let (structure, _) = crate::meta::taken(structure, lib);
    let (structure, listed, _) = crate::lists::listed(structure, lib);
    let ((structure, lib), _) = typed(&structure, &listed);
    lib.component(&structure.nodes.iter().find(|n| n.id == node)?.component)
}

/// The parts of `structure` that split a value or join its pieces, generic ([`GENERIC`]) or a
/// program's own joining ([`joining`]), and the joins among them by what their component states.
fn sides<'a>(structure: &'a BuiltStructure, lib: &Library) -> (HashMap<&'a str, Side>, HashMap<&'a str, Rejoin>) {
    let side = |n: &NodeSpec| {
        let own = lib.components().iter().any(|c| c.0 == n.component);
        GENERIC.iter().find(|g| !own && g.0 == n.component).map(|g| g.1)
    };
    let rejoins: HashMap<&str, Rejoin> = structure.nodes.iter().filter(|n| side(n).is_none()).filter_map(|n| {
        let input = lib.component(&n.component)?.inputs.into_iter().next()?;
        Some((n.id.as_str(), input.splittings.into_iter().next()?.rejoin?))
    }).collect();
    let mut sides: HashMap<&str, Side> = structure.nodes.iter().filter_map(|n| Some((n.id.as_str(), side(n)?))).collect();
    sides.extend(rejoins.keys().map(|&n| (n, Side::Join)));
    (sides, rejoins)
}

/// `structure` with each generic part made for the type bound to it: a component of its own, in the
/// library returned; and what is refused, the checks after it going on. Refused: one bound to
/// nothing (it stays [`untyped`]) or to a type stating no split, one naming a split its type does
/// not state, a node naming one that is no `split`, and whatever is read in pieces
/// where a whole value is taken, or the other way round ([`Pieces::refused`]). The generic nodes
/// writing a value as a raw stream and reading it back ([`crate::stream`]) are made here too, a
/// `read` for the type the program names, refused where it names none of the library's.
pub(crate) fn typed<'g, 'l>(structure: &'g BuiltStructure, lib: &'l Library) -> (Made<'g, 'l>, Vec<Invalid>) {
    let (sides, rejoins) = sides(structure, lib);
    let no_split_by = |n: &NodeSpec| {
        let by = n.by.as_ref().filter(|_| sides.get(n.id.as_str()) != Some(&Side::Split))?;
        Some(Invalid::new(&n.id, format!("is to divide by `{by}`, and it is no `split`: only one divides a value")))
    };
    let mut errors: Vec<Invalid> = structure.nodes.iter().filter_map(no_split_by).collect();
    let streams = |n: &NodeSpec| stream::GENERIC.contains(&n.component.as_str()) && untyped(n, lib);
    for n in &structure.nodes {
        if let Some(of) = n.of.as_ref().filter(|_| !(streams(n) && n.component == stream::READ)) {
            errors.push(Invalid::new(&n.id, format!("is to read `{of}` back, and it is no `read`: only one is told its type")));
        }
    }
    if sides.is_empty() && !structure.nodes.iter().any(streams) && !structure.topology.units.iter().any(|u| u.is_group()) {
        return ((Cow::Borrowed(structure), Cow::Borrowed(lib)), errors);
    }
    let direct = crate::groups::direct(structure);
    // The splits upstream of the bundle `node` writes, nearest first: those whose pieces reach it
    // through nodes on work groups, no join between, each with the edge leaving it toward `node`.
    let upstream = |node: &str| -> Vec<(&str, &EdgeSpec)> {
        let (mut on, mut found) = (vec![node], vec![]);
        let mut at = 0;
        while let Some(&n) = on.get(at) {
            at += 1;
            for e in direct.edges.iter().filter(|e| e.to.node == n) {
                let from = e.from.node.as_str();
                match sides.get(from) {
                    Some(Side::Split) if !found.iter().any(|(s, _)| *s == from) => found.push((from, e)),
                    None if group_of(structure, from).is_some() && !on.contains(&from) => on.push(from),
                    _ => {}
                }
            }
        }
        found
    };
    let (mut g, mut l) = (structure.clone(), lib.clone());
    let made = |l: &mut Library, n: &mut NodeSpec, of: &Port| -> Result<(), Invalid> {
        let (name, made) = stream::component(&n.component, of, lib).map_err(|why| Invalid::new(&n.id, why))?;
        if l.listed(name).is_none() {
            l.components_mut().push((name, crate::component_maker(move || made.clone())));
        }
        (n.component, n.of) = (name.into(), None);
        Ok(())
    };
    // What a `read` gives waits for nothing: the program says its type.
    for n in g.nodes.iter_mut().filter(|n| streams(n) && n.component == stream::READ) {
        let of = n.of.as_ref().ok_or_else(|| "names no type to read back (`of`): bytes do not say what they are of".to_string());
        let of = of.and_then(|of| crate::input::stored_type(lib, of));
        errors.extend(of.map_err(|why| Invalid::new(&n.id, why)).and_then(|of| made(&mut l, n, &of)).err());
    }
    // Per split made, the value it splits and the split it divides by.
    let mut wholes: HashMap<&str, (Port, Option<Splitting>)> = HashMap::new();
    let mut left: Vec<usize> = (0..g.nodes.len()).filter(|&n| sides.contains_key(g.nodes[n].id.as_str()) || streams(&g.nodes[n]) && g.nodes[n].component == stream::WRITE).collect();
    // Per part waiting, the part it waits for and the edge it waits through.
    let mut waits: HashMap<&str, (&str, &EdgeSpec)> = HashMap::new();
    while !left.is_empty() {
        let waiting: HashSet<&str> = left.iter().map(|&n| structure.nodes[n].id.as_str()).collect();
        let before = left.len();
        left.retain(|&n| {
            let NodeSpec { id, component, by: named, .. } = &structure.nodes[n];
            // None: a `write`.
            let side = sides.get(id.as_str()).copied();
            let takes = side.map_or(stream::VALUE, |s| s.ports()[0]);
            let Some(e) = direct.edges.iter().find(|e| e.to.node == *id && e.to.port == takes) else {
                errors.push(Invalid::new(id, format!("nothing is bound to its input `{takes}`")));
                return false;
            };
            // A join waits for the splits upstream of its bundle.
            let splits = match side {
                Some(Side::Join) if group_of(structure, &e.from.node).is_some() => upstream(&e.from.node),
                _ => vec![],
            };
            let mut first = std::iter::once((e.from.node.as_str(), e)).chain(splits.iter().copied());
            if let Some(wait) = first.find(|(w, _)| waiting.contains(w)) {
                waits.insert(id.as_str(), wait);
                return true;
            }
            let splits: Vec<&str> = splits.into_iter().map(|(s, _)| s).collect();
            // Of no known component: refused itself, and nothing says what it gives.
            if g.nodes.iter().any(|n| n.id == e.from.node && l.component(&n.component).is_none()) {
                return false;
            }
            let port = match crate::groups::output(&g, &l, &e.from) {
                Err(why) => {
                    errors.push(Invalid::new(structure.edge_said(e), why));
                    return false;
                }
                Ok(port) => port,
            };
            let Some(side) = side else {
                errors.extend(made(&mut l, &mut g.nodes[n], &port).err());
                return false;
            };
            // What a split splits, by the one named; what a join joins into, by the join the bundle
            // carries: the type and the split of a split it reads itself, else of its own type's
            // where that is its own piece, else of the split its pieces are of.
            let first = |port: &Port| (port.clone(), port.splitting().cloned());
            let (whole, by) = match (side, wholes.get(e.from.node.as_str())) {
                (Side::Split, _) => {
                    let named = named.as_ref().filter(|_| !port.splittings.is_empty());
                    let found = named.and_then(|name| port.splitting_named(name));
                    if let Some(name) = named.filter(|_| found.is_none()) {
                        let states: Vec<String> = port.splittings.iter().map(|s| format!("`{}`", s.name)).collect();
                        let why = format!("`{}` states no split named `{name}`: it states {}", port.category_name(), states.join(", "));
                        errors.push(Invalid::new(id, why));
                    }
                    (port.clone(), found.or(port.splitting()).cloned())
                }
                (Side::Join, Some(split)) => split.clone(),
                (Side::Join, None) => match port.splittings.iter().find(|s| s.is_own()) {
                    Some(own) => (port.clone(), Some(own.clone())),
                    None => {
                        let carried = splits.iter().filter_map(|s| wholes.get(s)).find(|(_, by)| {
                            by.as_ref().and_then(Splitting::piece_type) == Some(port.typed())
                        });
                        carried.cloned().unwrap_or_else(|| first(&port))
                    }
                },
            };
            // Its type is known all the same, for the checks after this one.
            if by.is_none() {
                errors.push(Invalid::new(id, no_split(&whole)));
            }
            let rejoin = rejoins.get(id.as_str()).cloned();
            if let Some(r) = &rejoin {
                let (bundle, joined) = (port.category_name(), whole.category_name());
                if r.piece.0 != port.typed() {
                    errors.push(Invalid::new(id, format!("its join takes pieces of `{}`, and the bundle bound to it is of `{bundle}`", r.piece.1)));
                } else if r.whole.0 != whole.typed() {
                    errors.push(Invalid::new(id, format!("its join gives `{}`, and the bundle bound to it joins into `{joined}`", r.whole.1)));
                }
            }
            if side == Side::Split {
                wholes.insert(id.as_str(), (port.clone(), by.clone()));
            }
            let name = name(component, &whole, by.as_ref());
            if !l.components().iter().any(|c| c.0 == name) {
                let made = side.component(&whole, by.as_ref(), lib, rejoin);
                l.components_mut().push((name, crate::component_maker(move || made.clone())));
            }
            // The component says the split now.
            (g.nodes[n].component, g.nodes[n].by) = (name.into(), None);
            false
        });
        if left.len() == before {
            let stuck: Vec<&str> = left.iter().map(|&n| structure.nodes[n].id.as_str()).collect();
            errors.extend(circles(structure, &stuck, &waits));
            break;
        }
    }
    errors.extend(Pieces { structure: &g, lib: &l, sides: &sides }.refused());
    ((Cow::Owned(g), Cow::Owned(l)), errors)
}

/// The circles among the parts `stuck` of `structure`, each part waiting for another ([`typed`]'s
/// `waits`): per circle, the edge closing it refused: the one the part of it written first waits
/// through.
fn circles(structure: &BuiltStructure, stuck: &[&str], waits: &HashMap<&str, (&str, &EdgeSpec)>) -> Vec<Invalid> {
    let written = |n: &str| structure.nodes.iter().position(|m| m.id == n);
    let (mut seen, mut errors): (HashSet<&str>, Vec<Invalid>) = (HashSet::new(), vec![]);
    for &start in stuck {
        let mut path = vec![];
        let mut at = start;
        while !seen.contains(at) && !path.contains(&at) {
            path.push(at);
            match waits.get(at) {
                Some((next, _)) => at = next,
                None => break,
            }
        }
        let circle = path.iter().position(|&p| p == at).map(|k| path[k..].to_vec());
        seen.extend(path);
        let Some(circle) = circle else { continue };
        let first = *circle.iter().min_by_key(|&&p| written(p)).expect("a circle has parts");
        let (_, edge) = waits[first];
        let parts = circle.iter().map(|p| format!("`{p}`")).collect::<Vec<_>>().join(", ");
        errors.push(Invalid::new(
            structure.edge_said(edge),
            format!(
                "closes a circle of splits and joins ({parts}): what `{first}` is given is made of what it \
                 gives, so no type is known for it"
            ),
        ));
    }
    errors
}

/// The work group node `node` of `structure` is on.
fn group_of<'a>(structure: &'a BuiltStructure, node: &str) -> Option<&'a str> {
    let unit = structure.nodes.iter().find(|n| n.id == node)?.unit.as_deref()?;
    structure.topology.unit(unit).filter(|u| u.is_group()).map(|u| u.name.as_str())
}

/// Whether work groups `a` and `b` of `structure` divide alike: the same members in the same order,
/// so the piece member k of the one wrote is member k's of the other.
fn alike(structure: &BuiltStructure, a: &str, b: &str) -> bool {
    let members = |g: &str| structure.topology.unit(g).map(|u| &u.members);
    a == b || members(a) == members(b)
}

/// Why `gives` cannot be bound to `takes` where the one is a whole and the other a piece of it,
/// by name.
pub(crate) fn whole_or_piece(gives: &Port, takes: &Port) -> Option<String> {
    let piece_of = |whole: &Port, piece: &Port| whole.splittings.iter().any(|s| s.piece_type() == Some(piece.typed()));
    let (g, t) = (gives.category_name(), takes.category_name());
    if piece_of(gives, takes) {
        Some(format!(": it gives a whole `{g}` where a piece of it (`{t}`) is taken: put a `split` between"))
    } else if piece_of(takes, gives) {
        Some(format!(": it gives a piece (`{g}`) where a whole `{t}` is taken: put a `join` between"))
    } else {
        None
    }
}

/// Why a value of the type of `port` is not split.
pub(crate) fn no_split(port: &Port) -> String {
    format!("`{}` states no split: nothing says how a value of it divides into pieces and joins back", port.category_name())
}

/// What a value is in: one piece, the pieces of a split, those a work group's members wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum In<'a> {
    One,
    Split,
    Group(&'a str),
}

/// Where the values of a structure ([`typed`]) are in pieces.
struct Pieces<'a> {
    structure: &'a BuiltStructure,
    lib: &'a Library,
    sides: &'a HashMap<&'a str, Side>,
}

impl<'a> Pieces<'a> {
    /// The work group node `node` is on.
    fn group(&self, node: &str) -> Option<&'a str> {
        group_of(self.structure, node)
    }

    /// What output `end` (of a node or an input node) is in: a grid a work group's node scatters
    /// into is one value, its members' grids joined by the scatter's combine.
    fn is_in(&self, end: &End) -> In<'a> {
        match (self.sides.get(end.node.as_str()), self.group(&end.node)) {
            (Some(Side::Split), _) => In::Split,
            (Some(Side::Join), _) | (None, None) => In::One,
            (None, Some(_)) if self.scattered(end) => In::One,
            (None, Some(group)) => In::Group(group),
        }
    }

    /// Whether output `end` is of a node scattering into it.
    fn scattered(&self, end: &End) -> bool {
        let Some(n) = self.structure.nodes.iter().find(|n| n.id == end.node) else { return false };
        let Some(decl) = self.lib.component(&n.component) else { return false };
        let Some(port) = decl.outputs.iter().position(|p| p.name == end.port) else { return false };
        let into = |w: &Write| matches!(*w, Write::Output { port: p, how: Out::Scatter(..) } if p == port);
        decl.functions.iter().any(|f| f.writes.iter().any(into))
    }

    fn alike(&self, a: &str, b: &str) -> bool {
        alike(self.structure, a, b)
    }

    /// What reading `end` gives; a group of values with a member in pieces is in pieces.
    fn read(&self, end: &End) -> In<'a> {
        let all = self.structure.sources(end);
        all.iter().map(|s| self.is_in(s)).find(|i| *i != In::One).unwrap_or(In::One)
    }

    /// Every edge, output and node of a work group reading or giving values in other pieces than
    /// it can.
    fn refused(&self) -> Vec<Invalid> {
        let mut errors = vec![];
        let whole = "is in pieces, and only a node on their work group reads those: put a `join` between";
        for e in &self.structure.edges {
            let (at, read, to) = (self.structure.edge_said(e), self.read(&e.from), e.to.node.as_str());
            let values = self.structure.groups.iter().any(|g| g.name == e.from.node);
            let why = match (self.sides.get(to), self.group(to), read) {
                (Some(Side::Split), _, In::Split | In::Group(_)) => "is in pieces already".into(),
                (Some(Side::Join), _, In::One) => "is one value, and a `join` takes the pieces of one".into(),
                (Some(_), ..) => continue,
                (None, Some(_), In::One | In::Split) if read == In::One || !values => continue,
                (None, Some(on), In::Group(of)) if self.alike(on, of) && !values => continue,
                (None, None, In::One) => continue,
                (None, Some(on), In::Group(of)) if !self.alike(on, of) => {
                    let port = crate::groups::output(self.structure, self.lib, &e.from).ok();
                    let lacks = port.filter(|p| p.splittings.is_empty()).map(|p| format!(" ({})", no_split(&p)));
                    let lacks = lacks.unwrap_or_default();
                    format!("is in the pieces of work group `{of}`, and is read on `{on}`, of other members{lacks}: put a `join` and a `split` between")
                }
                _ => whole.into(),
            };
            errors.push(Invalid::new(at, format!("`{}` {why}", e.from)));
        }
        for (name, end) in self.structure.outputs.iter().filter(|o| self.read(&o.1) != In::One) {
            errors.push(Invalid::new(name, format!("`{end}` {whole}")));
        }
        for n in &self.structure.nodes {
            let Some(group) = self.group(&n.id) else { continue };
            if self.sides.contains_key(n.id.as_str()) {
                errors.push(Invalid::new(&n.id, format!("a `split` or `join` stands before or after a work group, not on one (`{group}`)")));
            } else if let Some(decl) = self.lib.component(&n.component) {
                errors.extend(self.on_group(n, &decl).into_iter().map(|why| Invalid::unfit(&n.id, format!("on work group `{group}`: {why}"))));
            }
        }
        errors
    }

    /// Why node `n`, declared as `decl`, cannot run in pieces, by what it reads: inputs read at its
    /// own index in the pieces of splits of different algorithms, one read so whole, one read at any
    /// index where pieces cannot answer, or one giving the extent of a grid it scatters into in
    /// pieces (by what it writes: refused as a node over several devices is, where it is placed,
    /// [`crate::Combine::join_words`] joining its scatters).
    fn on_group(&self, n: &NodeSpec, decl: &Component) -> Vec<String> {
        let bound = |port: &Port| self.structure.edges.iter().find(|e| e.to.node == n.id && e.to.port == port.name);
        let read: Vec<Option<In>> = decl.inputs.iter().map(|p| bound(p).map(|e| self.read(&e.from))).collect();
        let mut out = vec![];
        if !read.iter().flatten().any(|r| *r != In::One) {
            // Its own grid's size gives the pieces, as each output's type divides it.
            let mut written: Vec<usize> = decl.functions.iter()
                .filter(|f| matches!(f.domain, Domain::Grid(_)))
                .flat_map(|f| &f.writes)
                .filter_map(|w| match *w { Write::Output { port, how: Out::One } => Some(port), _ => None })
                .collect();
            written.sort_unstable();
            written.dedup();
            // A grid it only scatters over divides evenly.
            if !decl.functions.iter().any(|f| matches!(f.domain, Domain::Grid(_))) {
                out.push("no input of it is in pieces, and no grid of its own gives them: put a `split` before one".into());
            }
            for port in written {
                let given = &decl.outputs[port];
                if given.splittings.is_empty() {
                    out.push(format!("no input of it is in pieces, and its output `{}`: {}", given.name, no_split(given)));
                }
            }
        }
        // The splits it reads the pieces of at its own index, and their algorithms.
        let at_own = |k: usize, r: &Read| matches!(*r, Read::Input { input, how: Access::AtOwn } if input == k);
        let own = |k: usize| decl.functions.iter().flat_map(|f| &f.reads).any(|r| at_own(k, r));
        let ports = decl.inputs.iter().enumerate().filter(|(k, _)| own(*k)).filter_map(|(_, p)| bound(p));
        let ends = ports.flat_map(|e| self.structure.sources(&e.from));
        let splits: Vec<(String, &str)> = ends.filter(|end| self.is_in(end) == In::Split).filter_map(|end| {
            let port = crate::groups::output(self.structure, self.lib, &end).ok()?;
            Some((end.node.to_string(), port.splitting()?.name))
        }).collect();
        if let Some((first, by)) = splits.first()
            && let Some((other, another)) = splits.iter().find(|s| s.1 != *by)
        {
            out.push(format!(
                "what it reads at each call's own index is in the pieces of `{first}`, by `{by}`, and of `{other}`, by \
                 `{another}`: they divide by one algorithm"
            ));
        }
        // What is bound, as its writer declares it.
        let given: Vec<Option<Port>> = decl.inputs.iter().map(|p| crate::groups::output(self.structure, self.lib, &bound(p)?.from).ok()).collect();
        for f in &decl.functions {
            for w in &f.writes {
                let &Write::Output { port, how: Out::Scatter(_, extent) } = w else { continue };
                // One its own knobs size is the same in every member.
                let Some(input) = extent.input() else { continue };
                if read[input].is_some_and(|r| r != In::One) {
                    out.push(format!(
                        "`{}` gives the extent of the grid `{}` scatters into, and is in pieces: each member writes the same whole grid",
                        decl.inputs[input].name, decl.outputs[port].name
                    ));
                }
            }
            let items = matches!(f.domain, Domain::Items { .. });
            for r in &f.reads {
                let Read::Input { input, how } = *r else { continue };
                let (port, Some(read)) = (&decl.inputs[input], read[input]) else { continue };
                let reach = given[input].as_ref().and_then(Port::splitting).or(port.splitting()).map(|s| s.reach);
                match (how, read) {
                    (Access::AtOwn, In::One) => out.push(format!("`{}` is read at each call's own index, so it is taken in pieces: put a `split` before it", port.name)),
                    (Access::AtAny, In::Split | In::Group(_)) if reach == Some(Across::Never) => out.push(format!(
                        "`{}` is read at any index, and a piece of `{}` reads nothing of its neighbours",
                        port.name,
                        port.category_name()
                    )),
                    (Access::AtAny, In::Split | In::Group(_)) if items => out.push(format!(
                        "`{}` is read at any index by `{}`, which runs over the items of a piece and knows no index outside it",
                        port.name, f.name
                    )),
                    _ => {}
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{Cells, joined};

    #[test]
    fn runs_touching_are_one_and_are_cut_where_rows_end() {
        let cells = Cells::new([1..1, 2..4, 4..9, 11..12]);
        assert_eq!((cells.runs(), cells.len()), (&[2..9, 11..12][..], 8));
        assert_eq!(cells.spans(4).collect::<Vec<_>>(), [(0, 2..4), (1, 0..4), (2, 0..1), (2, 3..4)]);
        assert!(std::panic::catch_unwind(|| Cells::new([2..4, 3..5])).is_err(), "a cell twice");
        assert_eq!(Cells::even([5, 1], 7).iter().map(Cells::len).sum::<usize>(), 5);
    }

    #[test]
    fn pieces_join_where_their_cells_lie() {
        let all: Vec<u32> = (0..12).collect();
        let shares = [Cells::new([3..4, 5..6]), Cells::new([]), Cells::new([0..3, 4..5])];
        let pieces = shares.map(|c| (c.clone(), c.of(&all, 2).collect::<Vec<_>>().concat()));
        assert_eq!(joined(pieces.to_vec(), 2), all);
    }
}
