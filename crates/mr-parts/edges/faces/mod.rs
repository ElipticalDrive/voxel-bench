//! A set of faces: unit squares on the cell grid, each one side of a cell, facing out of it,
//! with that cell's material. A producer gives at least every face through which the solid
//! world can be seen (faces hidden behind others may be included); a face appears at most once.
use std::sync::Arc;

use mr_core::{ApiType, Port, Screen, Stored};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Face {
    /// The cell whose side it is.
    pub cell: [i32; 3],
    /// Its outward normal: one axis, plus or minus one.
    pub normal: [i8; 3],
    /// The cell's material, never 0.
    pub material: u16,
}

impl Face {
    /// The axis of its normal.
    pub fn axis(&self) -> usize {
        self.normal.iter().position(|&n| n != 0).expect("a face has a normal")
    }
}

/// What a faces edge carries: this frame's set.
pub type Value = Arc<Vec<Face>>;

/// What WGSL code sees of a face.
const WGSL: &str = "struct Face { cx: i32, cy: i32, cz: i32, nx: i32, ny: i32, nz: i32, material: u32 }\n";

/// A port carrying faces; stored, one `Face` per item.
pub fn port(name: &'static str) -> Port {
    const TYPES: &[ApiType] = &[ApiType { api: "wgsl", name: "Face", decls: WGSL }];
    Port::of::<Value>(name).stored(Stored { words: 7, types: TYPES, shared: None, upload, download, grid: None })
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    let faces = v.downcast_ref::<Value>().expect("faces");
    faces
        .iter()
        .flat_map(|f| {
            let [x, y, z] = f.cell.map(|c| c as u32);
            let [a, b, c] = f.normal.map(|n| n as i32 as u32);
            [x, y, z, a, b, c, f.material as u32]
        })
        .collect()
}

fn download(words: &[u32], _: Screen, _: Option<mr_core::Value>) -> mr_core::Value {
    let faces = words
        .as_chunks::<7>()
        .0
        .iter()
        .map(|w| Face {
            cell: [w[0] as i32, w[1] as i32, w[2] as i32],
            normal: [w[3] as i32 as i8, w[4] as i32 as i8, w[5] as i32 as i8],
            material: w[6] as u16,
        })
        .collect();
    Box::new(Arc::new(faces) as Value)
}

pub fn observers() -> Vec<mr_core::Observer> {
    vec![]
}
