//! Ports by name, the inputs a node needs, who writes a slot.

use std::collections::HashMap;

use crate::{graph::End, model::{Need, Out, Write}};
use super::{Node, failure::{Invalid, invalid}};

/// The node and port index of `e`, among outputs or inputs.
pub(super) fn find(nodes: &[Node], e: &End, outputs: bool) -> Result<(usize, usize), Invalid> {
    let n = nodes
        .iter()
        .position(|n| n.id == e.node)
        .ok_or(invalid(e, format!("no node `{}`", e.node)))?;
    let ports = if outputs {
        &nodes[n].decl.outputs
    } else {
        &nodes[n].decl.inputs
    };
    let p = ports.iter().position(|p| p.name == e.port).ok_or_else(|| {
        let names: Vec<_> = ports.iter().map(|p| p.name).collect();
        invalid(
            e,
            format!(
                "no {} `{}` (it has: {})",
                if outputs { "output" } else { "input" },
                e.port,
                names.join(", ")
            ),
        )
    })?;
    Ok((n, p))
}

/// Why `n` lacks inputs it needs: each one it always needs, and each group of alternatives
/// with none connected.
pub(super) fn missing_inputs(n: &Node) -> Vec<Invalid> {
    let mut errors = vec![];
    let mut groups: Vec<&str> = vec![];
    for (i, port) in n.decl.inputs.iter().enumerate() {
        match port.need {
            Need::Always if n.bound[i].is_none() => errors.push(invalid(
                &n.id,
                format!("needs input `{}`, which is not connected", port.name),
            )),
            Need::OneOf(g) if !groups.contains(&g) => groups.push(g),
            _ => {}
        }
    }
    for g in groups {
        let group = (0..n.bound.len()).filter(|&i| n.decl.inputs[i].need == Need::OneOf(g));
        if group.clone().all(|i| n.bound[i].is_none()) {
            let names: Vec<_> = group
                .map(|i| format!("`{}`", n.decl.inputs[i].name))
                .collect();
            errors.push(invalid(
                &n.id,
                format!(
                    "needs one of its inputs {} connected ({g})",
                    names.join(", ")
                ),
            ));
        }
    }
    errors
}

/// Per slot, the (node, function) writing it.
pub(super) fn writers(nodes: &[Node]) -> HashMap<usize, (usize, usize)> {
    // A shadow's outputs other than its open functions' are written by none.
    nodes
        .iter()
        .enumerate()
        .flat_map(|(n, node)| {
            node.slots.iter().enumerate().filter_map(move |(p, &s)| {
                let f = node.decl.functions.iter().position(|f| f.writes_output(p))?;
                Some((s, (n, f)))
            })
        })
        .collect()
}

/// The node and output whose slot `slot` is, among `nodes`.
pub(super) fn output_of(nodes: &[Node], slot: usize) -> Option<(usize, usize)> {
    nodes
        .iter()
        .enumerate()
        .find_map(|(n, node)| Some((n, node.slots.iter().position(|&s| s == slot)?)))
}

/// The slots function `f` of `node` writes.
pub(super) fn written(node: &Node, f: usize) -> Vec<usize> {
    (0..node.slots.len()).filter(|&p| node.decl.functions[f].writes_output(p)).map(|p| node.slots[p]).collect()
}

/// The open function of `node` output `port` gives the callable value of, if it gives one.
pub(super) fn open_function(node: &Node, port: usize) -> Option<usize> {
    let callable = Write::Output { port, how: Out::Callable };
    node.decl.functions.iter().position(|f| f.writes.contains(&callable))
}
