//! What the last measured frame of a program cost, as rows: each function the frame ran with its
//! node's sum, each part of the frame outside the functions measured by the program or by its
//! driver, and what is left of the frame's time, unaccounted. What the Cost pane shows.
use std::time::Duration;

use mr_core::BuiltStructure;

use crate::{
    doc::Item,
    report::{Cell, Column},
    session::Cost,
};

/// One row: a function (`node.function`) or a part of the frame, and what it took.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub what: String,
    /// Its node, a function's.
    pub node: Option<String>,
    /// Its wall time; none: run on a device, not measured.
    pub took: Option<Duration>,
    /// How many times the frame ran it, a function's.
    pub runs: Option<usize>,
}

/// The rows of `cost`, largest time first, the functions not measured last; `unaccounted`
/// (the frame's time less every row's) among them. The rows' times sum to `cost.whole`.
pub fn rows(cost: &Cost) -> Vec<Row> {
    let s = &cost.status;
    let mut out: Vec<Row> = s
        .times
        .iter()
        .map(|(f, took)| Row {
            what: f.clone(),
            node: Some(f.rsplit_once('.').map_or(f.as_str(), |(n, _)| n).to_string()),
            took: *took,
            runs: Some(s.ran.iter().filter(|r| *r == f).count()),
        })
        .collect();
    let parts = s.parts.iter().map(|(n, t)| (n.clone(), *t));
    let parts = parts.chain(cost.parts.iter().map(|(n, t)| (n.to_string(), *t)));
    out.extend(parts.map(|(what, t)| Row { what, node: None, took: Some(t), runs: None }));
    let sum: Duration = out.iter().filter_map(|r| r.took).sum();
    out.push(Row { what: UNACCOUNTED.into(), node: None, took: Some(cost.whole.saturating_sub(sum)), runs: None });
    out.sort_by_key(|r| std::cmp::Reverse(r.took));
    out
}

/// The row of what no other row holds of the frame's time.
pub const UNACCOUNTED: &str = "unaccounted";

/// The share of `cost.whole` its rows other than `unaccounted` hold.
pub(crate) fn measured_share(cost: &Cost) -> f64 {
    let left = rows(cost).iter().find(|r| r.what == UNACCOUNTED).and_then(|r| r.took).unwrap_or_default();
    if cost.whole.is_zero() { 0.0 } else { 1.0 - left.as_secs_f64() / cost.whole.as_secs_f64() }
}

pub(crate) const COLUMNS: &[Column] = &[("what", false), ("ms", true), ("share", false), ("runs", true), ("node ms", true)];

/// How many characters a share of the whole is as a bar.
const BAR: usize = 20;

/// The rows as cells under [`COLUMNS`]: a function names its node where `graph` has it (a click
/// selects it), its share a bar.
pub fn cells(cost: &Cost, graph: &BuiltStructure) -> Vec<Vec<Cell>> {
    let rows = rows(cost);
    let whole = cost.whole.as_secs_f64().max(f64::MIN_POSITIVE);
    let node_sum = |node: &str| -> Duration {
        rows.iter().filter(|r| r.node.as_deref() == Some(node)).filter_map(|r| r.took).sum()
    };
    rows.iter()
        .map(|r| {
            let what = match &r.node {
                Some(n) => Cell { item: Some(Item::Node(n.clone())).filter(|i| i.is_in(graph)), ..Cell::new(&r.what) },
                None if r.what == UNACCOUNTED => Cell {
                    tip: "the frame's time no other row holds: scheduling, waits for devices, \
                          what is not measured"
                        .into(),
                    ..Cell::weak(UNACCOUNTED)
                },
                None => Cell::weak(&r.what),
            };
            let (ms, share) = match r.took {
                Some(t) => {
                    let share = t.as_secs_f64() / whole;
                    let bar = "█".repeat((share * BAR as f64).round() as usize);
                    (Cell::new(format!("{:.3}", 1e3 * t.as_secs_f64())), Cell::new(format!("{bar} {:.1} %", 100.0 * share)))
                }
                None => (
                    Cell { tip: "run on a device: its time is the device's, not measured here".into(), ..Cell::weak("not measured") },
                    Cell::weak(""),
                ),
            };
            let runs = r.runs.map_or(Cell::weak(""), |n| Cell::new(n.to_string()));
            let node = r.node.as_deref().map_or(Cell::weak(""), |n| Cell::new(format!("{:.3}", 1e3 * node_sum(n).as_secs_f64())));
            vec![what, ms, share, runs, node]
        })
        .collect()
}
