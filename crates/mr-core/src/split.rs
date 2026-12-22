//! Splitting: how a value of a type divides into pieces and joins back, stated once by the type
//! ([`Split`]), and the two generic parts converting between a value and its pieces.
//!
//! **What a type states.** How its value divides into as many pieces as a work group has
//! members ([`Split::shares`], [`Split::piece`]), how pieces join back ([`Split::join`]), and how
//! far a piece reads into its neighbours ([`Across`]), which says also which piece answers a query
//! crossing pieces and what happens where the answer lies in another. A type whose stored form
//! says it all, each element standing alone, states only the reach ([`Port::splits_as_stored`]).
//! A type stating none is not split, on a work group or over devices.
//!
//! **What a program states.** A work group is a unit ([`crate::UnitSpec::members`]): units standing
//! in the place of one, a node on it run by each of them. What such a node reads at its own index
//! it reads in pieces, one per member: a node `split` ([`GENERIC`]) makes them of a value, and
//! what the node writes is in pieces too, until a node `join` makes one value of them. Both are
//! generic: made for the type bound to them ([`typed`]), whatever it is, by what it states.
//!
//! **What runs.** The members share the machine's memory, so a split hands its value on and no
//! piece of a grid is copied: a function over a grid covers its member's share of the lines and
//! reads the whole value ([`crate::Io::rows`]). A function over items has no other index than the
//! items': it is given the pieces themselves. The members run at once, each on its own cores,
//! and the join puts what they wrote together, on its own unit.
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, PoisonError};

use crate::graph::{End, Graph, NodeSpec};
use crate::{Access, Component, Domain, DynNode, FnDecl, Invalid, Io, Library, Need, Out, Port, Read, Stored, Value, Write};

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

/// How values of a type divide into pieces and join back, stated once by the type.
pub trait Split: 'static {
    /// The value an edge of the type carries (also a piece of one).
    type Value: Clone + Send + Sync + 'static;
    /// How far a piece reads into its neighbours.
    const REACH: Across;
    /// The number of elements of `v`.
    fn count(v: &Self::Value) -> usize;
    /// The lines (first, one past the last) of each of `members` pieces of a value of `lines`
    /// lines (a grid's rows, a set's items), in order, together all of them: as equal as whole
    /// lines are, unless the type says otherwise.
    fn shares(lines: u32, members: usize) -> Vec<[u32; 2]> {
        equal(lines, members)
    }
    /// The elements `share` (first, one past the last) of `v`, as a value of its own.
    fn piece(v: &Self::Value, share: [u32; 2]) -> Self::Value;
    /// The value whose pieces are `pieces`, in order; `reuse` as [`Stored::download`] takes it.
    fn join(pieces: Vec<Self::Value>, reuse: Option<Self::Value>) -> Self::Value;
}

/// Shares as equal as whole lines are.
fn equal(lines: u32, members: usize) -> Vec<[u32; 2]> {
    let at = |k: usize| (lines as usize * k / members) as u32;
    (0..members).map(|k| [at(k), at(k + 1)]).collect()
}

/// A type's split as its ports carry it: its own [`Split`] ([`Port::splits`]), or its stored form
/// with a reach ([`Port::splits_as_stored`]).
#[derive(Clone)]
pub struct Splitting {
    /// How far a piece reads into its neighbours.
    pub reach: Across,
    by: Arc<dyn Divides>,
}

impl std::fmt::Debug for Splitting {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Splitting").field("reach", &self.reach).finish_non_exhaustive()
    }
}

impl Splitting {
    /// The split `S`.
    pub fn of<S: Split>() -> Splitting {
        Splitting { reach: S::REACH, by: Arc::new(Own::<S>(PhantomData)) }
    }
    /// The split every stored form gives, for a type whose elements stand each alone: runs of
    /// whole elements, their words one after the other.
    pub(crate) fn as_stored(stored: Stored, reach: Across) -> Splitting {
        Splitting { reach, by: Arc::new(stored) }
    }
    /// [`Split::count`].
    pub fn count(&self, v: &Value) -> usize {
        self.by.count(v)
    }
    /// [`Split::shares`].
    pub fn shares(&self, lines: u32, members: usize) -> Vec<[u32; 2]> {
        self.by.shares(lines, members)
    }
    /// [`Split::piece`].
    pub fn piece(&self, v: &Value, share: [u32; 2]) -> Value {
        self.by.piece(v, share)
    }
    /// [`Split::join`].
    pub fn join(&self, pieces: Vec<Value>, reuse: Option<Value>) -> Value {
        self.by.join(pieces, reuse)
    }
    /// The value itself, handed on (through its words where only its stored form is known).
    pub fn same(&self, v: &Value) -> Value {
        self.by.same(v)
    }
}

/// What a [`Splitting`] does, over values whose type is not known.
trait Divides: Send + Sync {
    fn count(&self, v: &Value) -> usize;
    fn shares(&self, lines: u32, members: usize) -> Vec<[u32; 2]>;
    fn piece(&self, v: &Value, share: [u32; 2]) -> Value;
    fn join(&self, pieces: Vec<Value>, reuse: Option<Value>) -> Value;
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
}

impl<S: Split> Divides for Own<S> {
    fn count(&self, v: &Value) -> usize {
        S::count(Self::held(v))
    }
    fn shares(&self, lines: u32, members: usize) -> Vec<[u32; 2]> {
        S::shares(lines, members)
    }
    fn piece(&self, v: &Value, share: [u32; 2]) -> Value {
        Box::new(S::piece(Self::held(v), share))
    }
    fn join(&self, pieces: Vec<Value>, reuse: Option<Value>) -> Value {
        Box::new(S::join(pieces.into_iter().map(Self::taken).collect(), reuse.map(Self::taken)))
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
    fn shares(&self, lines: u32, members: usize) -> Vec<[u32; 2]> {
        equal(lines, members)
    }
    fn piece(&self, v: &Value, share: [u32; 2]) -> Value {
        let [first, end] = share.map(|i| i as usize * self.words);
        (self.download)(&(self.upload)(v)[first..end], None)
    }
    fn join(&self, pieces: Vec<Value>, reuse: Option<Value>) -> Value {
        (self.download)(&pieces.iter().flat_map(self.upload).collect::<Vec<u32>>(), reuse)
    }
    fn same(&self, v: &Value) -> Value {
        (self.download)(&(self.upload)(v), None)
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

/// Hands its input's value on.
struct HandsOn(Splitting);

impl DynNode for HandsOn {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v = self.0.same(io.value(0).expect("a value bound"));
        io.put_value(0, v);
    }
    fn hands_on(&self) -> bool {
        true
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

    /// It for values of the type of `of`, run by any native API of `lib`.
    fn component(self, of: &Port, lib: &Library) -> Component {
        let [takes, gives] = self.ports();
        let bare = |name| Port {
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
            ..of.clone()
        };
        let (doc, function) = match self {
            Side::Split => ("Divides a value into the pieces of a work group's members.", "split"),
            Side::Join => ("Joins the pieces a work group's members wrote into one value.", "join"),
        };
        let held = of.clone();
        Component {
            inputs: vec![bare(takes)],
            outputs: vec![Port { carries: vec![takes], ..bare(gives) }],
            functions: vec![FnDecl {
                reads: vec![Read::Input { input: 0, how: Access::AtAny }],
                writes: vec![Write::Output { port: 0, how: Out::One }],
                pure: true,
                apis: lib.apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
                ..FnDecl::new(function, Domain::Once)
            }],
            ..Component::new(
                doc,
                crate::node_maker(move |k| {
                    // The value's own type is that of the parts its readers read.
                    let parts = k.held_out.iter().filter(|h| h.0 == 0).map(|h| h.1);
                    let port = held.holding(held.parts.as_ref().map_or(0, |p| p.bits(parts)));
                    Box::new(HandsOn(port.splitting.expect("a type stating its split, whatever it holds")))
                }),
            )
        }
    }
}

/// A name for the generic part `word` of the type of `of`: one per type.
fn name(word: &str, of: &Port) -> &'static str {
    static NAMES: Mutex<BTreeMap<String, &'static str>> = Mutex::new(BTreeMap::new());
    let name = format!("{word} of {}", of.ty_name);
    let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    names.entry(name.clone()).or_insert_with(|| Box::leak(name.into_boxed_str()))
}

/// A graph and the library its nodes are made from.
type Made<'a> = (Cow<'a, Graph>, Cow<'a, Library>);

/// Whether node `n` is a generic part no type is known for: refused where it is given its type
/// ([`typed`]), or for what is bound to it, so by no check after.
pub(crate) fn untyped(n: &NodeSpec, lib: &Library) -> bool {
    GENERIC.iter().any(|g| g.0 == n.component) && lib.component(&n.component).is_none()
}

/// `graph` with each generic part made for the type bound to it: a component of its own, in the
/// library returned; and what is refused, the checks after it going on. Refused: one bound to
/// nothing (it stays [`untyped`]) or to a type stating no split, and whatever is read in pieces
/// where a whole value is taken, or the other way round ([`Pieces::refused`]).
pub(crate) fn typed<'a>(graph: &'a Graph, lib: &'a Library) -> (Made<'a>, Vec<Invalid>) {
    let side = |n: &NodeSpec| {
        let own = lib.components().iter().any(|c| c.0 == n.component);
        GENERIC.iter().find(|g| !own && g.0 == n.component).map(|g| g.1)
    };
    let sides: HashMap<&str, Side> = graph.nodes.iter().filter_map(|n| Some((n.id.as_str(), side(n)?))).collect();
    if sides.is_empty() && !graph.topology.units.iter().any(|u| u.is_group()) {
        return ((Cow::Borrowed(graph), Cow::Borrowed(lib)), vec![]);
    }
    let direct = crate::groups::direct(graph);
    let (mut g, mut l) = (graph.clone(), lib.clone());
    let mut errors = vec![];
    let mut left: Vec<usize> = (0..g.nodes.len()).filter(|&n| sides.contains_key(g.nodes[n].id.as_str())).collect();
    while !left.is_empty() {
        let waiting: HashSet<&str> = left.iter().map(|&n| graph.nodes[n].id.as_str()).collect();
        let before = left.len();
        left.retain(|&n| {
            let NodeSpec { id, component, .. } = &graph.nodes[n];
            let side = sides[id.as_str()];
            let [takes, _] = side.ports();
            let Some(e) = direct.edges.iter().find(|e| e.to.node == *id && e.to.port == takes) else {
                errors.push(Invalid::new(id, format!("nothing is bound to its input `{takes}`")));
                return false;
            };
            if waiting.contains(e.from.node.as_str()) {
                return true;
            }
            // Of no known component: refused itself, and nothing says what it gives.
            if g.nodes.iter().any(|n| n.id == e.from.node && l.component(&n.component).is_none()) {
                return false;
            }
            match crate::groups::output(&g, &l, &e.from) {
                Err(why) => errors.push(Invalid::new(graph.edge_said(e), why)),
                Ok(port) => {
                    // Its type is known all the same, for the checks after this one.
                    if port.splitting.is_none() {
                        errors.push(Invalid::new(id, no_split(&port)));
                    }
                    let name = name(component, &port);
                    if !l.components().iter().any(|c| c.0 == name) {
                        let made = side.component(&port, lib);
                        l.components_mut().push((name, crate::component_maker(move || made.clone())));
                    }
                    g.nodes[n].component = name.into();
                }
            }
            false
        });
        if left.len() == before {
            errors.extend(left.iter().map(|&n| Invalid::new(&graph.nodes[n].id, "what is bound to it comes back to it: it has no type")));
            break;
        }
    }
    errors.extend(Pieces { graph: &g, lib: &l, sides: &sides }.refused());
    ((Cow::Owned(g), Cow::Owned(l)), errors)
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

/// Where the values of a graph ([`typed`]) are in pieces.
struct Pieces<'a> {
    graph: &'a Graph,
    lib: &'a Library,
    sides: &'a HashMap<&'a str, Side>,
}

impl<'a> Pieces<'a> {
    /// The work group node `node` is on.
    fn group(&self, node: &str) -> Option<&'a str> {
        let unit = self.graph.nodes.iter().find(|n| n.id == node)?.unit.as_deref()?;
        self.graph.topology.unit(unit).filter(|u| u.is_group()).map(|u| u.name.as_str())
    }

    /// What output `end` (of a node or an input node) is in.
    fn is_in(&self, end: &End) -> In<'a> {
        match (self.sides.get(end.node.as_str()), self.group(&end.node)) {
            (Some(Side::Split), _) => In::Split,
            (Some(Side::Join), _) | (None, None) => In::One,
            (None, Some(group)) => In::Group(group),
        }
    }

    /// What reading `end` gives; a group of values with a member in pieces is in pieces.
    fn read(&self, end: &End) -> In<'a> {
        let all = self.graph.sources(end);
        all.iter().map(|s| self.is_in(s)).find(|i| *i != In::One).unwrap_or(In::One)
    }

    /// Every edge, output and node of a work group reading or giving values in other pieces than
    /// it can.
    fn refused(&self) -> Vec<Invalid> {
        let mut errors = vec![];
        let whole = "is in pieces, and only a node on their work group reads those: put a `join` between";
        for e in &self.graph.edges {
            let (at, read, to) = (self.graph.edge_said(e), self.read(&e.from), e.to.node.as_str());
            let values = self.graph.groups.iter().any(|g| g.name == e.from.node);
            let why = match (self.sides.get(to), self.group(to), read) {
                (Some(Side::Split), _, In::Split | In::Group(_)) => "is in pieces already".into(),
                (Some(Side::Join), _, In::One) => "is one value, and a `join` takes the pieces of one".into(),
                (Some(_), ..) => continue,
                (None, Some(_), In::One | In::Split) if read == In::One || !values => continue,
                (None, Some(on), In::Group(of)) if on == of && !values => continue,
                (None, None, In::One) => continue,
                (None, Some(on), In::Group(of)) if on != of => {
                    format!("is in the pieces of work group `{of}`, and is read on `{on}`: put a `join` and a `split` between")
                }
                _ => whole.into(),
            };
            errors.push(Invalid::new(at, format!("`{}` {why}", e.from)));
        }
        for (name, end) in self.graph.outputs.iter().filter(|o| self.read(&o.1) != In::One) {
            errors.push(Invalid::new(name, format!("`{end}` {whole}")));
        }
        for n in &self.graph.nodes {
            let Some(group) = self.group(&n.id) else { continue };
            if self.sides.contains_key(n.id.as_str()) {
                errors.push(Invalid::new(&n.id, format!("a `split` or `join` stands before or after a work group, not on one (`{group}`)")));
            } else if let Some(decl) = self.lib.component(&n.component) {
                errors.extend(self.on_group(n, &decl).into_iter().map(|why| Invalid::unfit(&n.id, format!("on work group `{group}`: {why}"))));
            }
        }
        errors
    }

    /// Why node `n`, declared as `decl`, cannot run in pieces, by what it reads (by what it
    /// writes: refused as a node over several devices is, where it is placed).
    fn on_group(&self, n: &NodeSpec, decl: &Component) -> Vec<String> {
        let bound = |port: &Port| self.graph.edges.iter().find(|e| e.to.node == n.id && e.to.port == port.name);
        let read: Vec<Option<In>> = decl.inputs.iter().map(|p| bound(p).map(|e| self.read(&e.from))).collect();
        let mut out = vec![];
        if !read.iter().flatten().any(|r| *r != In::One) {
            out.push("no input of it is in pieces: put a `split` before one".into());
        }
        for f in &decl.functions {
            let items = matches!(f.domain, Domain::Items { .. });
            for r in &f.reads {
                let Read::Input { input, how } = *r else { continue };
                let (port, Some(read)) = (&decl.inputs[input], read[input]) else { continue };
                let reach = port.splitting.as_ref().map(|s| s.reach);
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
