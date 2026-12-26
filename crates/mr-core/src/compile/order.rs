//! The order functions run in.

use std::collections::{HashMap, HashSet};

use crate::backend::Plan;
use super::{Call, failure::{Invalid, invalid}, rounds::Iterated};

/// A block run in rounds: its body and the iterated edges closing it (indices into the edges
/// given to `order`).
pub(super) type Block = (HashSet<Call>, Vec<usize>);

/// The functions in the order they run (none where that is refused), and each block run in rounds.
type Ordered = (Vec<Call>, Vec<Block>);

/// Per function, others by index.
type Links = Vec<Vec<usize>>;

/// A block's functions by index, and its edges.
type Body = (HashSet<usize>, Vec<usize>);

/// `links` the other way round.
fn reversed(links: &Links) -> Links {
    let mut out = vec![vec![]; links.len()];
    for (me, deps) in links.iter().enumerate() {
        for &d in deps {
            out[d].push(me);
        }
    }
    out
}

/// What `from` leads to by `links`, itself included.
fn reach(from: &[usize], links: &Links) -> HashSet<usize> {
    let mut seen: HashSet<usize> = from.iter().copied().collect();
    let mut todo = from.to_vec();
    while let Some(i) = todo.pop() {
        for &j in &links[i] {
            if seen.insert(j) {
                todo.push(j);
            }
        }
    }
    seen
}

/// Orders every function after what it reads (see the module's documentation) and as `given_after`
/// says (the later call, the earlier), then as `sized_after` does, one after the other: where the
/// earlier waits for the later by then, it is refused as it says, or left where it says nothing.
/// Each iterated edge closes a cycle: its body (every function on a path from a reader of the input
/// it binds to the writer of its value); bodies sharing a function, directly or through others, are
/// one block, which runs after everything any of it depends on and before everything depending on
/// any of it. Returns the order and each block with its edges, and what is refused. Of the nodes
/// `unsure`, an input is not known.
pub(super) fn order(
    plan: &Plan,
    iterated: &[Iterated],
    given_after: &[(Call, Call)],
    sized_after: Vec<(Call, Call, Option<Invalid>)>,
    unsure: &HashSet<usize>,
) -> (Ordered, Vec<Invalid>) {
    let ids: Vec<Call> = plan
        .nodes
        .iter()
        .enumerate()
        .flat_map(|(n, node)| (0..node.decl.functions.len()).map(move |f| (n, f)))
        .collect();
    let index: HashMap<Call, usize> = ids.iter().enumerate().map(|(i, &c)| (c, i)).collect();
    let mut after = dependencies(plan, &index);
    for &(a, b) in given_after {
        after[index[&a]].push(index[&b]);
    }
    let (blocks, mut errors) = blocks(plan, iterated, (&ids, &index), &after, unsure);
    for (body, _) in &blocks {
        // The block runs as one: whatever any of it depends on comes before all of it, and
        // whatever depends on any of it comes after all of it.
        let outside_deps: HashSet<usize> = body
            .iter()
            .flat_map(|&b| after[b].iter().copied())
            .filter(|d| !body.contains(d))
            .collect();
        for &b in body {
            after[b].extend(outside_deps.iter().copied());
        }
        for (me, deps) in after.iter_mut().enumerate() {
            if !body.contains(&me) && deps.iter().any(|d| body.contains(d)) {
                deps.extend(body.iter().copied());
            }
        }
    }
    for (later, earlier, why) in sized_after {
        // A block runs as one: all of it after, or before.
        let with = |c: Call| {
            let i = index[&c];
            blocks.iter().find(|b| b.0.contains(&i)).map_or_else(|| HashSet::from([i]), |b| b.0.clone())
        };
        // Of one block, the two alone.
        let alone = |c: Call| HashSet::from([index[&c]]);
        let (later, earlier) = match (with(later), with(earlier)) {
            (a, b) if a == b && why.is_none() => (alone(later), alone(earlier)),
            blocks => blocks,
        };
        if reach(&earlier.iter().copied().collect::<Vec<_>>(), &after).is_disjoint(&later) {
            later.iter().for_each(|&i| after[i].extend(&earlier));
        } else {
            errors.extend(why);
        }
    }
    for deps in &mut after {
        deps.sort_unstable();
        deps.dedup();
    }
    let named = |set: &HashSet<usize>| set.iter().map(|&i| ids[i]).collect();
    let named_blocks = blocks.iter().map(|(b, es)| (named(b), es.clone())).collect();
    let mut out = match sorted(&after) {
        Ok(out) => out,
        Err(stuck) => {
            let stuck: Vec<String> = stuck.into_iter().map(|i| plan.name(ids[i].0, ids[i].1)).collect();
            errors.push(invalid(stuck.join(", "), "a cycle with no timing to break it"));
            return ((vec![], named_blocks), errors);
        }
    };
    // Make each block contiguous: what lies between its first and last function depends on
    // none of it and none of it depends on that (the constraints above), so it moves after.
    for (body, _) in &blocks {
        let first = out.iter().position(|i| body.contains(i)).expect("a body is not empty");
        let (inside, rest): (Vec<usize>, Vec<usize>) =
            out[first..].iter().partition(|i| body.contains(i));
        out.truncate(first);
        out.extend(inside);
        out.extend(rest);
    }
    ((out.into_iter().map(|i| ids[i]).collect(), named_blocks), errors)
}

/// Per function, every function it runs after by what it reads (directly or through others),
/// as [`order`] orders them.
pub(super) fn read_before(plan: &Plan) -> impl Fn(Call) -> HashSet<Call> + '_ {
    let ids: Vec<Call> = plan
        .nodes
        .iter()
        .enumerate()
        .flat_map(|(n, node)| (0..node.decl.functions.len()).map(move |f| (n, f)))
        .collect();
    let index: HashMap<Call, usize> = ids.iter().enumerate().map(|(i, &c)| (c, i)).collect();
    let after = dependencies(plan, &index);
    move |call| reach(&[index[&call]], &after).into_iter().map(|i| ids[i]).collect()
}

/// Per function, those it runs after: the writers of what it reads, and of the state it reads or
/// writes.
fn dependencies(plan: &Plan, index: &HashMap<Call, usize>) -> Links {
    let mut after: Links = vec![vec![]; index.len()];
    for (n, node) in plan.nodes.iter().enumerate() {
        for (f, decl) in node.decl.functions.iter().enumerate() {
            let me = index[&(n, f)];
            for (_, slot) in plan.slots_read(n, f) {
                // A late slot's value was written the run before: no wait for its writer (nor
                // for a copy of one).
                if !plan.late.contains_key(plan.copies.get(&slot).unwrap_or(&slot))
                    // (One of an edge refused has none.)
                    && let Some(writer) = plan.writer.get(&slot)
                {
                    after[me].push(index[writer]);
                }
            }
            if decl.reads_state() || decl.writes_state() {
                for (g, other) in node.decl.functions.iter().enumerate() {
                    // State writers run in declared order, and before the readers.
                    if g != f && other.writes_state() && (!decl.writes_state() || g < f) {
                        after[me].push(index[&(n, g)]);
                    }
                }
            }
        }
    }
    after
}

/// The blocks run in rounds, by index of function (`ids`, `index`), each with its edges; and the
/// edges refused, which close none.
fn blocks(
    plan: &Plan,
    iterated: &[Iterated],
    (ids, index): (&[Call], &HashMap<Call, usize>),
    after: &Links,
    unsure: &HashSet<usize>,
) -> (Vec<Body>, Vec<Invalid>) {
    let nodes = &plan.nodes;
    let before = reversed(after);
    let mut errors = vec![];
    let mut blocks: Vec<Body> = vec![];
    for (e, it) in iterated.iter().enumerate() {
        let (n, i) = it.input;
        let readers: Vec<usize> = (0..nodes[n].decl.functions.len())
            .filter(|&f| nodes[n].decl.functions[f].reads_input(i))
            .map(|f| index[&(n, f)])
            .collect();
        let (wn, wf) = plan.writer[&it.slot];
        let down = reach(&readers, &before);
        let up = reach(&[index[&(wn, wf)]], after);
        let mut body: HashSet<usize> = down.intersection(&up).copied().collect();
        if let Some(&r) = readers.iter().find(|r| !body.contains(r)) {
            // The cycle may close through an input not known.
            if up.iter().any(|&u| unsure.contains(&ids[u].0)) {
                continue;
            }
            errors.push(invalid(
                &it.at,
                format!(
                    "mismatched types: an iterated edge closes a cycle of the run, and `{}` reads the input without leading to `{}`, which writes the value",
                    nodes[n].decl.functions[ids[r].1].name,
                    plan.name(wn, wf)
                ),
            ));
            continue;
        }
        // Every block sharing a function with this body joins it.
        let mut edges = vec![e];
        let (shared, apart): (Vec<_>, Vec<_>) = blocks.into_iter().partition(|(b, _)| !b.is_disjoint(&body));
        blocks = apart;
        for (b, es) in shared {
            body.extend(b);
            edges.extend(es);
        }
        edges.sort_unstable();
        blocks.push((body, edges));
    }
    (blocks, errors)
}

/// The functions, each after those `after` gives for it, the first of the ready ones first; or
/// those stuck in cycles.
fn sorted(after: &Links) -> Result<Vec<usize>, Vec<usize>> {
    let mut waiting: Vec<usize> = after.iter().map(Vec::len).collect();
    let before = reversed(after);
    let mut out = vec![];
    let mut ready: Vec<usize> = (0..after.len()).filter(|&i| waiting[i] == 0).collect();
    while let Some(&i) = ready.iter().min() {
        ready.retain(|&r| r != i);
        out.push(i);
        for &b in &before[i] {
            waiting[b] -= 1;
            if waiting[b] == 0 {
                ready.push(b);
            }
        }
    }
    if out.len() < after.len() {
        return Err((0..after.len()).filter(|&i| waiting[i] > 0).collect());
    }
    Ok(out)
}
