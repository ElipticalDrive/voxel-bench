//! The dynamic form of a function the system makes from its element code and its facts
//! ([`FnDecl`]), by the rules a native API's built code is made by: one call of the element
//! function per index of its domain, each input it reads given as the element function takes
//! it, what it returns collected into the output it writes one value of per index. Its
//! component writes no loop over its domain, no reading of its inputs and no writing of its
//! outputs; the form of the written value's type is applied after, where every written value
//! is put in its form.
//!
//! The element function takes, in order: its node's Rust object (`&Node`, or `&mut Node` where
//! it writes state); its index by its domain (over a grid `px: [u32; 2], extent: [u32; 2]`, the
//! index and the grid's width and height; over items `i: u32, count: u32, area: [u32; 2]`, the
//! item's index, the number of items and the grid the call knows, `[0, 0]` for none; once a
//! run none); one argument per input it reads, in input order, each an [`Arg`]; and it
//! returns the value of its write of one value per index (`()` where it writes none).
//! [`derived!`] names it once and gives its [`Runner`].
use std::any::Any;

use crate::{Access, Domain, DynNode, FnDecl, Io, Out, Read, Stored, Value, Write};

/// A function's dynamic form made by the system ([`derived!`]): runs it for the call `io` on
/// the node, if the node is of the type its element function takes (`false`: it is not, as a
/// node wrapping another, and the node's own `call` runs instead).
pub type Runner = fn(&mut dyn DynNode, &mut Io<'_>) -> bool;

/// The elements of a value, one per index, for code of the host reading them one by one: a
/// `Vec` of the element type (as [`Any`]), and how many.
pub(crate) type Elements = fn(&Value) -> (&dyn Any, usize);

/// A value from its elements, one per index in order (a boxed `Vec` of the element type), written
/// over rows `[first, end]` of a grid `[w, h]` (items: `[n, 1]` and `[0, 1]`; once a run:
/// `[1, 1]` and `[0, 1]`).
pub(crate) type Collect = fn(grid: [u32; 2], rows: [u32; 2], elements: Box<dyn Any>) -> Value;

/// What a made dynamic form reads besides its node and values: the function's facts, the inputs
/// it reads in argument order, and the stored form of each input's and output's value.
pub(crate) struct Facts<'a> {
    pub(crate) decl: &'a FnDecl,
    /// Per argument: the input (index into [`Io`]'s) and how it is read.
    pub(crate) args: Vec<(usize, Access)>,
    /// Per output it writes: which (index into [`Io`]'s) and how.
    pub(crate) written: Vec<(usize, Out)>,
    pub(crate) inputs: Vec<Option<&'a Stored>>,
    pub(crate) outputs: Vec<Option<&'a Stored>>,
}

/// The inputs `decl` reads as arguments, in input order, each with how it is read; a port of
/// members holding one member (`members` as [`crate::Knobs::members_in`] lists them) is read at
/// its place as that member, which, and the members between, have no place of their own.
pub(crate) fn arguments(decl: &FnDecl, inputs: usize, members: &[(usize, &'static str, usize)]) -> Vec<(usize, Access)> {
    let standing = crate::members::standing(members);
    (0..inputs)
        .filter(|&i| !within(&standing, members, i))
        .map(|i| standing.iter().find(|s| s.0 == i).map_or(i, |s| s.1))
        .filter_map(|i| {
            decl.reads.iter().find_map(|r| match *r {
                Read::Input { input, how } if input == i => Some((i, how)),
                _ => None,
            })
        })
        .collect()
}

/// Whether port `p` is the member a port of members stands as, or a member between them.
fn within(standing: &[(usize, usize)], members: &[(usize, &'static str, usize)], p: usize) -> bool {
    standing.iter().any(|s| s.1 == p || (s.0 == p && members.iter().any(|m| m.2 == p)))
}

/// The outputs `decl` writes, each with how it is written; a port of members holding one
/// member (`members` as [`crate::Knobs::members_out`] lists them) is written at its own place
/// as that member, which, and the members between, have no place of their own.
pub(crate) fn written(decl: &FnDecl, members: &[(usize, &'static str, usize)]) -> Vec<(usize, Out)> {
    let standing = crate::members::standing(members);
    let outputs = decl.writes.iter().filter_map(|w| match *w {
        Write::Output { port, how } => Some((port, how)),
        Write::State => None,
    });
    outputs.filter(|&(p, _)| !within(&standing, members, p)).collect()
}

/// An argument of an element function, read from the value on an input: once per call
/// ([`Arg::hold`]), then once per index ([`Arg::at`]). The core reads `&T` (the value as its
/// carried type `T`, or at a read at its own index its element, by its stored form's
/// [`Stored::elements`]) and `Option` of any argument (an input that need not be connected); a
/// value read as another (a value of open functions as its trait object) states its reading
/// with its edge type.
pub trait Arg<'v>: Sized {
    /// What is read of the value once per call.
    type Held;
    /// Reads `value` (`None`: not connected), read the way `how` says, of the stored form
    /// `stored`.
    fn hold(value: Option<&'v Value>, how: Access, stored: Option<&'v Stored>) -> Self::Held;
    /// The argument at index `i` of the domain.
    fn at(held: &Self::Held, i: usize) -> Self;
}

/// A value read once per call as `&T`: whole, or its elements read at the call's index.
pub enum Held<'v, T> {
    /// The value whole, the same at every index.
    Whole(&'v T),
    /// Its elements, one per index.
    Each(&'v [T]),
}

impl<'v, T: Any> Arg<'v> for &'v T {
    type Held = Held<'v, T>;
    fn hold(value: Option<&'v Value>, how: Access, stored: Option<&'v Stored>) -> Held<'v, T> {
        let ty = std::any::type_name::<T>;
        let v = value.unwrap_or_else(|| panic!("an input read as `{}` has no value this run", ty()));
        match how {
            Access::AtOwn => {
                let elements = stored.and_then(|s| s.elements);
                let elements = elements.unwrap_or_else(|| panic!("the type read as `{}` states no elements", ty()));
                let all = elements(v).0.downcast_ref::<Vec<T>>();
                Held::Each(all.unwrap_or_else(|| panic!("an input's elements are not `{}`", ty())))
            }
            Access::AtAny | Access::Calls => {
                Held::Whole(v.downcast_ref().unwrap_or_else(|| panic!("an input is not a `{}`", ty())))
            }
        }
    }
    #[inline(always)]
    fn at(held: &Held<'v, T>, i: usize) -> &'v T {
        match *held {
            Held::Whole(v) => v,
            Held::Each(all) => &all[i],
        }
    }
}

impl<'v, A: Arg<'v>> Arg<'v> for Option<A> {
    type Held = Option<A::Held>;
    fn hold(value: Option<&'v Value>, how: Access, stored: Option<&'v Stored>) -> Option<A::Held> {
        value.map(|v| A::hold(Some(v), how, stored))
    }
    #[inline(always)]
    fn at(held: &Option<A::Held>, i: usize) -> Option<A> {
        held.as_ref().map(|h| A::at(h, i))
    }
}

/// An element function whose dynamic form the system makes, by the shape of its signature `M`
/// (its index, how it takes its node, its node, what it returns and its arguments). Implemented
/// for every function of the shapes [`self`] names, up to eight arguments.
pub trait Derived<'v, M> {
    /// Runs it for the call `io` on `node`, if `node` is of the type it takes.
    fn run(&self, node: &mut dyn DynNode, io: &mut Io<'v>) -> bool;
}

/// The made dynamic form of element function `f` for the call `io` on `node` ([`derived!`]).
#[inline]
pub fn run<'v, M, F: Derived<'v, M>>(f: &F, node: &mut dyn DynNode, io: &mut Io<'v>) -> bool {
    f.run(node, io)
}

/// Gives the [`Runner`] of element function `f`, a path to it (`derived!(Node::toned)`): its
/// dynamic form, made by the system from it and its facts.
#[macro_export]
macro_rules! derived {
    ($f:path) => {{
        fn run(node: &mut dyn $crate::DynNode, io: &mut $crate::Io<'_>) -> bool {
            $crate::derive::run(&$f, node, io)
        }
        run as $crate::derive::Runner
    }};
}

/// The shapes of an element function's signature: its index, and how it takes its node.
pub mod shapes {
    /// Over a grid: `px: [u32; 2], extent: [u32; 2]`.
    pub struct Grid;
    /// Over items: `i: u32, count: u32, area: [u32; 2]`.
    pub struct Items;
    /// Once a run: no index.
    pub struct Once;
    /// `&Node`.
    pub struct Shared;
    /// `&mut Node`.
    pub struct Mutable;
}

/// The index of one call.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct At {
    pub px: [u32; 2],
    pub extent: [u32; 2],
    pub i: usize,
    pub count: u32,
}

#[doc(hidden)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Index {
    Grid,
    Items,
    Once,
}

/// Per argument of the call, its value, how it is read and its stored form; `arity` of them.
#[doc(hidden)]
pub fn reads<'v>(io: &Io<'v>, arity: usize) -> Vec<(Option<&'v Value>, Access, Option<&'v Stored>)> {
    let facts = &io.facts;
    assert_eq!(
        facts.args.len(),
        arity,
        "`{}` reads {} inputs; its element function takes {arity}",
        facts.decl.name,
        facts.args.len()
    );
    facts.args.iter().map(|&(i, how)| (io.inputs[i], how, facts.inputs[i])).collect()
}

/// Calls `each` once per index of the function's domain, which its element function takes as
/// `index` says, and stores what it returns as the output it writes one value per index of,
/// collected by the output's stored form.
#[doc(hidden)]
pub fn drive<R: Any>(io: &mut Io, index: Index, mut each: impl FnMut(At) -> R) {
    let decl = io.facts.decl;
    let name = decl.name;
    let port = match io.facts.written[..] {
        [] => None,
        [(p, Out::One)] => Some(p),
        _ => panic!("`{name}`: a made dynamic form writes one value per index of one output at most"),
    };
    let (extent, rows) = (io.extent, io.rows);
    let count = match (decl.domain, index) {
        (Domain::Grid(_), Index::Grid) | (Domain::Once, Index::Once) => 0,
        (Domain::Items { input }, Index::Items) => {
            let v = io.inputs[input].unwrap_or_else(|| panic!("`{name}` runs over no items"));
            let elements = io.facts.inputs[input].and_then(|s| s.elements);
            let elements = elements.unwrap_or_else(|| panic!("`{name}`: the type of its items states no elements"));
            elements(v).1 as u32
        }
        (d, _) => panic!("`{name}` is over {d:?}; its element function takes another index ({index:?})"),
    };
    let mut out = Vec::new();
    let (grid, range) = match index {
        Index::Grid => {
            out.reserve(extent[0] as usize * rows[1].saturating_sub(rows[0]) as usize);
            for y in rows[0]..rows[1] {
                for x in 0..extent[0] {
                    let i = y as usize * extent[0] as usize + x as usize;
                    out.push(each(At { px: [x, y], extent, i, count }));
                }
            }
            (extent, rows)
        }
        Index::Items => {
            out.reserve(count as usize);
            for i in 0..count {
                out.push(each(At { px: [0, 0], extent, i: i as usize, count }));
            }
            ([count, 1], [0, 1])
        }
        Index::Once => {
            out.push(each(At { px: [0, 0], extent, i: 0, count }));
            ([1, 1], [0, 1])
        }
    };
    if let Some(p) = port {
        let collect = io.facts.outputs[p].and_then(|s| s.collect);
        let collect = collect.unwrap_or_else(|| panic!("`{name}`: the type of output {p} states no collect"));
        io.outputs[p] = Some(collect(grid, range, Box::new(out)));
    }
}

/// One shape's impl of [`Derived`]: index `$dom`, node taken as `$m` (`$($node)*`), the index
/// parameters `$ix` given as `$ie` of the [`At`] `$at`, arguments `$t` held in `$v`.
macro_rules! shape {
    ($dom:ident, $m:ident, ($($node:tt)*), ($($ix:ty),*), $at:ident => ($($ie:expr),*), [$($t:ident $v:ident),*]) => {
        impl<'v, F, N: Any, R: Any $(, $t: Arg<'v>)*> Derived<'v, (shapes::$dom, shapes::$m, N, R, ($($t,)*))> for F
        where
            F: Fn($($node)* N $(, $ix)* $(, $t)*) -> R,
        {
            #[allow(unused_mut, unused_variables)]
            fn run(&self, node: &mut dyn DynNode, io: &mut Io<'v>) -> bool {
                let Some(node) = node.as_any_mut().downcast_mut::<N>() else { return false };
                let mut held = reads(io, <[&str]>::len(&[$(stringify!($t)),*])).into_iter();
                $(let $v = {
                    let (value, how, stored) = held.next().expect("counted");
                    <$t as Arg<'v>>::hold(value, how, stored)
                };)*
                drive(io, Index::$dom, |$at| self($($node)* *node $(, $ie)* $(, <$t as Arg<'v>>::at(&$v, $at.i))*));
                true
            }
        }
    };
}

/// Every shape's impl for the arguments `$t` (held in `$v`).
macro_rules! arity {
    ($($t:ident $v:ident),*) => {
        shape!(Grid, Shared, (&), ([u32; 2], [u32; 2]), at => (at.px, at.extent), [$($t $v),*]);
        shape!(Grid, Mutable, (&mut), ([u32; 2], [u32; 2]), at => (at.px, at.extent), [$($t $v),*]);
        shape!(Items, Shared, (&), (u32, u32, [u32; 2]), at => (at.i as u32, at.count, at.extent), [$($t $v),*]);
        shape!(Items, Mutable, (&mut), (u32, u32, [u32; 2]), at => (at.i as u32, at.count, at.extent), [$($t $v),*]);
        shape!(Once, Shared, (&), (), at => (), [$($t $v),*]);
        shape!(Once, Mutable, (&mut), (), at => (), [$($t $v),*]);
    };
}

arity!();
arity!(A a);
arity!(A a, B b);
arity!(A a, B b, C c);
arity!(A a, B b, C c, D d);
arity!(A a, B b, C c, D d, E e);
arity!(A a, B b, C c, D d, E e, G g);
arity!(A a, B b, C c, D d, E e, G g, H h);
arity!(A a, B b, C c, D d, E e, G g, H h, J j);
