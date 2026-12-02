//! The order functions run in.

use std::collections::{HashMap, HashSet};

use crate::backend::Plan;
use super::{Call, failure::{Invalid, invalid}, rounds::Iterated};

/// A block run in rounds: its body and the iterated edges closing it (indices into the edges
/// given to `order`).
pub(super) type Block = (HashSet<Call>, Vec<usize>);

/// The functions in the order they run, and each block run in rounds.
type Ordered = (Vec<Call>, Vec<Block>);

/// Orders every function after what it reads (see the module's documentation). Each iterated
/// edge closes a cycle: its body (every function on a path from a reader of the input it binds
/// to the writer of its value); bodies sharing a function, directly or through others, are one
/// block, which runs after everything any of it depends on and before everything depending on
/// any of it. Returns the order and each block with its edges.
pub(super) fn order(plan: &Plan, iterated: &[Iterated], given_after: &[(Call, Call)]) -> Result<Ordered, Vec<Invalid>> {
    let (nodes, writer_of_slot) = (&plan.nodes, &plan.writer);
    let mut ids = vec![];
    let mut index = HashMap::new();
    for (n, node) in nodes.iter().enumerate() {
        for f in 0..node.decl.functions.len() {
            index.insert((n, f), ids.len());
            ids.push((n, f));
        }
    }
    let mut after: Vec<Vec<usize>> = vec![vec![]; ids.len()];
    for (n, node) in nodes.iter().enumerate() {
        for (f, decl) in node.decl.functions.iter().enumerate() {
            let me = index[&(n, f)];
            for (i, slot) in node.bound.iter().enumerate() {
                // A late slot's value was written the frame before: no wait for its writer (nor
                // for a copy of one).
                if let Some(slot) = slot
                    && decl.reads_input(i)
                    && !plan.late.contains_key(plan.copies.get(slot).unwrap_or(slot))
                {
                    after[me].push(index[&writer_of_slot[slot]]);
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
    for &(a, b) in given_after {
        after[index[&a]].push(index[&b]);
    }
    let reach = |from: &[usize], links: &[Vec<usize>]| {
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
    };
    let mut errors = vec![];
    let mut before: Vec<Vec<usize>> = vec![vec![]; ids.len()];
    for (me, deps) in after.iter().enumerate() {
        for &d in deps {
            before[d].push(me);
        }
    }
    let mut blocks: Vec<(HashSet<usize>, Vec<usize>)> = vec![];
    for (e, it) in iterated.iter().enumerate() {
        let (n, i) = it.input;
        let readers: Vec<usize> = (0..nodes[n].decl.functions.len())
            .filter(|&f| nodes[n].decl.functions[f].reads_input(i))
            .map(|f| index[&(n, f)])
            .collect();
        let writer = index[&writer_of_slot[&it.slot]];
        let down = reach(&readers, &before);
        let up = reach(&[writer], &after);
        let body: HashSet<usize> = down.intersection(&up).copied().collect();
        if let Some(&r) = readers.iter().find(|r| !body.contains(r)) {
            errors.push(invalid(
                &it.at,
                format!(
                    "it closes no cycle: `{}` reads the input and does not lead to `{}.{}`, which writes the value",
                    nodes[n].decl.functions[ids[r].1].name,
                    nodes[ids[writer].0].id,
                    nodes[ids[writer].0].decl.functions[ids[writer].1].name
                ),
            ));
            continue;
        }
        // Every block sharing a function with this body joins it.
        let (mut body, mut edges) = (body, vec![e]);
        let (shared, apart): (Vec<_>, Vec<_>) = blocks.into_iter().partition(|(b, _)| !b.is_disjoint(&body));
        blocks = apart;
        for (b, es) in shared {
            body.extend(b);
            edges.extend(es);
        }
        edges.sort_unstable();
        blocks.push((body, edges));
    }
    if !errors.is_empty() {
        return Err(errors);
    }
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
    for deps in &mut after {
        deps.sort_unstable();
        deps.dedup();
    }
    let mut waiting: Vec<usize> = after.iter().map(Vec::len).collect();
    let mut before: Vec<Vec<usize>> = vec![vec![]; ids.len()];
    for (me, deps) in after.iter().enumerate() {
        for &d in deps {
            before[d].push(me);
        }
    }
    let mut out = vec![];
    let mut ready: Vec<usize> = (0..ids.len()).filter(|&i| waiting[i] == 0).collect();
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
    if out.len() < ids.len() {
        let stuck: Vec<String> = (0..ids.len())
            .filter(|&i| waiting[i] > 0)
            .map(|i| {
                format!(
                    "{}.{}",
                    nodes[ids[i].0].id, nodes[ids[i].0].decl.functions[ids[i].1].name
                )
            })
            .collect();
        return Err(vec![invalid(
            stuck.join(", "),
            "a cycle with no timing to break it",
        )]);
    }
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
    let named = |set: &HashSet<usize>| set.iter().map(|&i| ids[i]).collect();
    Ok((out.into_iter().map(|i| ids[i]).collect(), blocks.iter().map(|(b, es)| (named(b), es.clone())).collect()))
}
