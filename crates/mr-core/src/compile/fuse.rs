//! The fusion rule.

use std::collections::{HashMap, HashSet};

use crate::{backend::Plan, model::{Access, Domain, Out, Read, Write}};
use super::{Call, bind::written, engines::Engine};

/// Whether functions `a` and `b` (node, function) run over the same grid: both over a grid
/// stated by the same shape from the same value.
fn same_grid(plan: &Plan, a: (usize, usize), b: (usize, usize)) -> bool {
    let grid = |(n, f): (usize, usize)| match plan.nodes[n].decl.functions[f].domain {
        Domain::Grid(e) => Some((e.shape, plan.nodes[n].bound[e.input])),
        _ => None,
    };
    match (grid(a), grid(b)) {
        (Some((x, s)), Some((y, t))) => std::ptr::fn_addr_eq(x, y) && s == t && s.is_some(),
        _ => false,
    }
}

/// Why read (node, input) is not fused, for a read at its own index the rule refuses.
pub(super) type Refusals = HashMap<(usize, usize), String>;

/// The general fusion rule (module doc): every read (node, function, input) computed in place,
/// and why each other read at its own index of a bound input is not. `marks` are the graph's
/// `fuse` (true) and `apart` (false) per input bound; with `on` false nothing is fused.
pub(super) fn fusions(
    plan: &Plan,
    engines: &[Engine],
    exec: &[Vec<usize>],
    marks: &HashMap<(usize, usize), bool>,
    on: bool,
) -> (HashSet<(usize, usize, usize)>, Refusals) {
    let mut out = HashSet::new();
    let mut why = Refusals::new();
    for (n, node) in plan.nodes.iter().enumerate() {
        for (f, decl) in node.decl.functions.iter().enumerate() {
            for r in &decl.reads {
                let Read::Input {
                    input,
                    how: Access::AtOwn,
                } = *r
                else {
                    continue;
                };
                let Some(slot) = node.bound[input] else {
                    continue;
                };
                let (p, g) = plan.writer[&slot];
                let w = &plan.nodes[p].decl.functions[g];
                let pointwise = w.reads.iter().all(|r| {
                    matches!(
                        r,
                        Read::Input {
                            how: Access::AtOwn | Access::Calls,
                            ..
                        }
                    )
                });
                let refused = if plan.late.contains_key(&slot) {
                    Some("late: its value is the previous frame's".to_string())
                } else if plan.copies.contains_key(&slot) {
                    Some("fed by an iterated edge: its first value is a copy".to_string())
                } else if !on {
                    Some("fusion is off".to_string())
                } else if marks.get(&(n, input)) == Some(&false) {
                    Some("marked `apart`".to_string())
                } else if !matches!(decl.domain, Domain::Grid(_)) {
                    Some(format!("`{}` is not a function over a grid", plan.name(n, f)))
                } else if exec[n].len() != 1 || exec[p] != exec[n] {
                    Some("reader and writer do not run on the same one back end".to_string())
                } else if !engines[exec[n][0]].facts.fuses {
                    Some(format!(
                        "API `{}` cannot compile code together",
                        engines[exec[n][0]].api
                    ))
                } else if !same_grid(plan, (n, f), (p, g)) {
                    Some(format!(
                        "the writer `{}` is not over the same grid",
                        plan.name(p, g)
                    ))
                } else if !w.pure {
                    Some(format!("the writer `{}` is not pure", plan.name(p, g)))
                } else if !pointwise {
                    Some(format!(
                        "the writer `{}` reads other than at its own index",
                        plan.name(p, g)
                    ))
                } else if w.writes
                    != [Write::Output {
                        port: plan.writer_port(slot),
                        how: Out::One,
                    }]
                {
                    Some(format!(
                        "the writer `{}` writes more than that one value",
                        plan.name(p, g)
                    ))
                } else {
                    engines[exec[n][0]]
                        .backend
                        .can_fuse(plan, (n, f), (p, g))
                        .err()
                };
                match refused {
                    None => {
                        out.insert((n, f, input));
                    }
                    Some(reason) => {
                        why.entry((n, input)).or_insert(reason);
                    }
                }
            }
        }
    }
    (out, why)
}

/// The slots some reader reads stored (not fused) or that are the system's outputs.
fn needed(plan: &Plan, outputs: impl Iterator<Item = usize>) -> HashSet<usize> {
    let mut needed: HashSet<usize> = outputs.collect();
    for (n, node) in plan.nodes.iter().enumerate() {
        for (f, decl) in node.decl.functions.iter().enumerate() {
            for (i, slot) in node.bound.iter().enumerate() {
                if let Some(slot) = slot
                    && decl.reads_input(i)
                    && !plan.inline.contains(&(n, f, i))
                {
                    needed.insert(*slot);
                }
            }
        }
    }
    needed
}

/// The functions of `full` that run with the reads `inline` fused: a writer whose every read was
/// fused is not run (the rule made it pure, writing that one output).
pub(super) fn fused_schedule(
    plan: &mut Plan,
    inline: &HashSet<(usize, usize, usize)>,
    full: &[Call],
    outputs: &[(String, usize)],
) -> Vec<Call> {
    plan.inline = inline.clone();
    let needed = needed(plan, outputs.iter().map(|o| o.1));
    plan.inline = HashSet::new();
    let fused: HashSet<usize> = inline
        .iter()
        .map(|&(n, _, i)| plan.nodes[n].bound[i].expect("a fused read is bound"))
        .collect();
    let runs = |&(n, f): &Call| {
        let slots = written(&plan.nodes[n], f);
        !(slots.iter().any(|s| fused.contains(s)) && slots.iter().all(|s| !needed.contains(s)))
    };
    full.iter().copied().filter(runs).collect()
}
