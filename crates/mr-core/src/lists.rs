//! List inputs ([`Port::list`](fn@Port::list)): an input taking any number of edges, each as a
//! member of the list: an input of its own named `PORT.K` (K = 0, 1, ...), taking one edge with
//! its own timing. The structure names the member an edge enters (`node.read("in.0", a)`, or
//! [`crate::structure::Node::read_each`], which numbers them); the numbers need not follow one
//! another, and members stand in the order of their numbers.
//!
//! A node with a list is of a component made for its members ([`with`]): its component with
//! one port per member after those declared, each as the list's port states, and each function
//! reading the list reading its members instead, none where there is none. So everything after
//! ([`listed`] is one of the compiler's first stages) knows inputs alone, whatever their number.
//! The port itself stays, unconnected and unread: without a member its need, as declared, decides
//! whether the node can be. A node's code finds the members by [`crate::Knobs::list_in`], code in
//! text by a block repeated per member ([`crate::chosen`]).
use std::borrow::Cow;
use std::ops::Range;

use crate::{Component, Invalid, Library, Need, Port, Read, structure::{BuiltStructure, End}};

/// The list and the number `port` names a member of, where it is named as one (`PORT.K`).
pub fn member(port: &str) -> Option<(&str, usize)> {
    let (list, number) = port.rsplit_once('.')?;
    let k: usize = number.parse().ok()?;
    (k.to_string() == number).then_some((list, k))
}

/// Whether an edge into the port named `end` enters the input `port`: it is that one, or a member
/// of it, a list.
pub fn enters(port: &Port, end: &str) -> bool {
    port.name == end || port.list && member(end).is_some_and(|(list, _)| list == port.name)
}

/// The inputs among `inputs` that are members of the list `list`, as [`with`] put them.
fn members(inputs: &[Port], list: &str) -> Range<usize> {
    let of = |p: &Port| member(p.name).is_some_and(|m| m.0 == list);
    let first = inputs.iter().position(of).unwrap_or(0);
    first..first + inputs.iter().filter(|p| of(p)).count()
}

/// The numbers of the members of the list `list` among `inputs`, in order.
pub fn numbers(inputs: &[Port], list: &str) -> Vec<usize> {
    inputs[members(inputs, list)].iter().filter_map(|p| Some(member(p.name)?.1)).collect()
}

/// Per list among `inputs` with members, its index and theirs.
pub(crate) fn ranges(inputs: &[Port]) -> Vec<(usize, Range<usize>)> {
    let lists = inputs.iter().enumerate().filter(|(_, p)| p.list);
    lists.map(|(i, p)| (i, members(inputs, p.name))).filter(|(_, m)| !m.is_empty()).collect()
}

/// `c` with the members `numbered` gives each of its lists, by the list's name: as they stand (see
/// the module's text). A list given none is needed as declared, and read by no function; one with
/// members already keeps those.
pub fn with(c: &Component, numbered: impl Fn(&str) -> Vec<usize>) -> Component {
    let mut c = c.clone();
    for i in 0..c.inputs.len() {
        let list = c.inputs[i].clone();
        let mut numbers = numbered(list.name);
        numbers.sort_unstable();
        numbers.dedup();
        if !list.list || !members(&c.inputs, list.name).is_empty() {
            continue;
        }
        let at = c.inputs.len()..c.inputs.len() + numbers.len();
        let named = |k: usize| crate::members::name(list.name, &k.to_string());
        c.inputs.extend(numbers.iter().map(|&k| Port { name: named(k), list: false, ..list.clone() }));
        if !numbers.is_empty() {
            c.inputs[i].need = Need::Optional;
        }
        for f in &mut c.functions {
            let each = |r: Read| match r {
                Read::Input { input, how } if input == i => at.clone().map(|input| Read::Input { input, how }).collect(),
                r => vec![r],
            };
            f.reads = std::mem::take(&mut f.reads).into_iter().flat_map(each).collect();
        }
        for o in c.outputs.iter_mut().filter(|o| o.carries.contains(&list.name)) {
            o.carries.extend(numbers.iter().map(|&k| named(k)));
        }
    }
    c
}

/// `c` as a check and a sample feed it: with two members in each of its lists.
pub(crate) fn fed(c: &Component) -> Cow<'_, Component> {
    match c.inputs.iter().any(|p| p.list) {
        true => Cow::Owned(with(c, |_| vec![0, 1])),
        false => Cow::Borrowed(c),
    }
}

/// `structure` with each node with a list made of the component with its members ([`with`]), in
/// the library returned under a name of its own; and what is refused: an edge into a list naming
/// no member of it.
pub(crate) fn listed<'a>(structure: Cow<'a, BuiltStructure>, lib: &'a Library) -> (Cow<'a, BuiltStructure>, Cow<'a, Library>, Vec<Invalid>) {
    let (mut structure, mut made_with, mut refused) = (structure, Cow::Borrowed(lib), vec![]);
    for n in 0..structure.nodes.len() {
        let node = &structure.nodes[n];
        let Some(c) = lib.component(&node.component).filter(|c| c.inputs.iter().any(|p| p.list)) else { continue };
        let into: Vec<&str> = structure.edges.iter().filter(|e| e.to.node == node.id).map(|e| e.to.port.as_str()).collect();
        let of = |list: &str| into.iter().filter_map(|p| member(p).filter(|m| m.0 == list)).map(|m| m.1).collect();
        let reads = |c: &Component| c.functions.iter().map(|f| f.reads.len()).sum::<usize>();
        let (declared, read, c) = (c.inputs.len(), reads(&c), with(&c, of));
        let whole: Vec<End> = c.inputs.iter().filter(|p| p.list && into.contains(&p.name)).map(|p| End { node: node.id.clone(), port: p.name.into() }).collect();
        for e in structure.edges.iter().filter(|e| whole.contains(&e.to)) {
            let why = format!("`{}` is a list input: an edge enters it as one of its members (`{1}.0`, `{1}.1`)", e.to, e.to.port);
            refused.push(Invalid::new(structure.edge_said(e), why));
        }
        // Of one made for its members already, nothing is made again.
        if c.inputs.len() > declared || reads(&c) != read {
            let added: Vec<&str> = c.inputs[declared..].iter().map(|p| p.name).collect();
            let name = crate::wire::kept(&format!("{} with members {}", node.component, added.join(", ")));
            if made_with.listed(name).is_none() {
                made_with.to_mut().components_mut().push((name, crate::component_maker(move || c.clone())));
            }
            structure.to_mut().nodes[n].component = name.into();
        }
        if !whole.is_empty() {
            structure.to_mut().refused.extend(whole);
        }
    }
    (structure, made_with, refused)
}

/// Why component `c` declares a list wrongly, if so: a function runs over one value, so none
/// runs over a list or over a grid it states, nor writes one it states the size of; and a list has
/// no one value to start as another's, nor to be started as.
pub(crate) fn misfit(c: &Component) -> Option<String> {
    let list = |i: usize| c.inputs.get(i).filter(|p| p.list).map(|p| p.name);
    let over = |f: &crate::FnDecl| match f.domain {
        crate::Domain::Items { input } => list(input),
        crate::Domain::Grid(size) => size.input().and_then(list),
        _ => None,
    };
    let runs = c.functions.iter().find_map(|f| Some(format!("`{}` runs over its input `{}`, a list, which has several values and no one size", f.name, over(f)?)));
    let sized = || c.functions.iter().find_map(|f| {
        let of = f.extents().find_map(|size| list(size.input()?))?;
        Some(format!("`{}` states the size of a grid from its input `{of}`, a list, which has several values and no one size", f.name))
    });
    runs.or_else(sized).or_else(|| {
        let named = |p: &Port| p.starts_as.and_then(|s| list(c.inputs.iter().position(|q| q.name == s)?));
        c.inputs.iter().find_map(|p| match (p.list && p.starts_as.is_some(), named(p)) {
            (true, _) => Some(format!("its input `{}` is a list and states what it starts as: a member is empty where no value came before", p.name)),
            (_, Some(list)) => Some(format!("its input `{}` starts as `{list}`, a list", p.name)),
            _ => None,
        })
    })
}
