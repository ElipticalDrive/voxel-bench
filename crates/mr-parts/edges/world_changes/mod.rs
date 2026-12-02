//! Changes to the world this frame: a set of items, each one cell set to a material (0 =
//! empty). The initial world arrives as changes from an empty one. A cell appears at most once
//! in one frame's set, so the items may be applied in any order, or all at once.
use std::sync::Arc;

use mr_core::{ApiType, Field, Number, Port, Stored};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub cell: [i32; 3],
    pub material: u16,
}

/// What a world-changes edge carries: this frame's items, each cell at most once.
pub type Value = Arc<Vec<Change>>;

/// What WGSL code sees of a change.
const WGSL: &str = "struct Change { cx: i32, cy: i32, cz: i32, material: u32 }\n";

/// A change: the `cx cy cz` cell and the `material` it is set to.
const FIELDS: &[Field] = &[
    Field { name: "cx", word: 0, number: Number::I32 },
    Field { name: "cy", word: 1, number: Number::I32 },
    Field { name: "cz", word: 2, number: Number::I32 },
    Field { name: "material", word: 3, number: Number::U32 },
];

/// A port carrying world changes; stored, one `Change` per item.
pub fn port(name: &'static str) -> Port {
    const TYPES: &[ApiType] = &[ApiType { api: "wgsl", name: "Change", decls: WGSL }];
    Port::of::<Value>(name).stored(Stored { words: 4, types: TYPES, shared: None, upload, download, measure: None, fields: FIELDS })
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    let changes = v.downcast_ref::<Value>().expect("world changes");
    changes.iter().flat_map(|c| [c.cell[0] as u32, c.cell[1] as u32, c.cell[2] as u32, c.material as u32]).collect()
}

fn download(words: &[u32], _: Option<mr_core::Value>) -> mr_core::Value {
    let changes = words
        .as_chunks::<4>()
        .0
        .iter()
        .map(|w| Change { cell: [w[0] as i32, w[1] as i32, w[2] as i32], material: w[3] as u16 })
        .collect();
    Box::new(Arc::new(changes) as Value)
}


/// The contract's test: per item of one frame's changes, 0, or 1 when its cell appeared
/// earlier in the set (a cell appears at most once).
pub fn breaches(changes: &[Change]) -> Vec<u32> {
    let mut seen = std::collections::HashSet::new();
    changes.iter().map(|c| u32::from(!seen.insert(c.cell))).collect()
}

