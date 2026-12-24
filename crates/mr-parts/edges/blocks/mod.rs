//! A set of blocks: axis-aligned boxes of whole cells of the grid, each of one material. A block
//! is the cells from `cell` (its least corner) on, `extent[a]` of them along axis `a`. What a
//! set shows is the cells its blocks cover; two sets covering the same cells show the same,
//! however they cut them into blocks. A producer gives at least every solid cell through which
//! the world can be seen; a cell is covered at most once.
use std::sync::Arc;

use mr_core::{ApiType, Category, Field, Number, Port, Stored};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    /// The least cell.
    pub cell: [i32; 3],
    /// How many cells it holds along x, y and z, never 0.
    pub extent: [u32; 3],
    /// The cells' material, never 0.
    pub material: u16,
}

impl Block {
    /// Where the ray from `o` along `d` enters it from outside, within `tmax`: the distance and
    /// the face entered as a face of the cell of the box it belongs to: that cell and the
    /// face's normal (of faces entered at once, the least by cell (z, y, x), then normal).
    pub(crate) fn enter(&self, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, [i32; 3], [i8; 3])> {
        let lo = self.cell.map(|c| c as f32);
        let hi: [f32; 3] = [0, 1, 2].map(|a| lo[a] + self.extent[a] as f32);
        let (mut near, mut far) = (f32::NEG_INFINITY, f32::INFINITY);
        let mut entries = [f32::NEG_INFINITY; 3];
        for a in 0..3 {
            if d[a] == 0.0 {
                if o[a] < lo[a] || o[a] > hi[a] {
                    return None;
                }
                continue;
            }
            let (t1, t2) = ((lo[a] - o[a]) / d[a], (hi[a] - o[a]) / d[a]);
            entries[a] = t1.min(t2);
            near = near.max(entries[a]);
            far = far.min(t1.max(t2));
        }
        if near > far || !(0.0..=tmax).contains(&near) {
            return None;
        }
        // Of the axes entered at the nearest t (an edge or corner), the face of least order.
        (0..3)
            .filter(|&a| entries[a] == near)
            .map(|a| {
                let mut cell = self.cell;
                let mut normal = [0i8; 3];
                if d[a] > 0.0 {
                    normal[a] = -1;
                } else {
                    normal[a] = 1;
                    cell[a] += self.extent[a] as i32 - 1;
                }
                for c in (0..3).filter(|&c| c != a) {
                    let v = if d[c] == 0.0 { o[c] } else { o[c] + near * d[c] };
                    let mut i = v.floor() as i32;
                    if v == i as f32 {
                        i -= 1;
                    }
                    cell[c] = i.clamp(self.cell[c], self.cell[c] + self.extent[c] as i32 - 1);
                }
                (near, cell, normal)
            })
            .min_by_key(|&(_, cell, normal)| ([cell[2], cell[1], cell[0]], normal))
    }

    /// The cells it covers as (cell, material), x innermost, z outermost.
    pub(crate) fn covers(&self) -> impl Iterator<Item = ([i32; 3], u16)> + '_ {
        (0..self.extent[2]).flat_map(move |k| {
            (0..self.extent[1]).flat_map(move |j| {
                (0..self.extent[0]).map(move |i| {
                    ([self.cell[0] + i as i32, self.cell[1] + j as i32, self.cell[2] + k as i32], self.material)
                })
            })
        })
    }
}

/// What a boxes edge carries: this frame's set.
pub type Value = Arc<Vec<Block>>;

/// What WGSL code sees of a block.
const WGSL: &str = "struct Block { cx: i32, cy: i32, cz: i32, ex: u32, ey: u32, ez: u32, material: u32 }\n";

/// A block: the `cx cy cz` least cell, the `ex ey ez` extents and the `material`.
const FIELDS: &[Field] = &[
    Field { name: "cx", word: 0, number: Number::I32 },
    Field { name: "cy", word: 1, number: Number::I32 },
    Field { name: "cz", word: 2, number: Number::I32 },
    Field { name: "ex", word: 3, number: Number::U32 },
    Field { name: "ey", word: 4, number: Number::U32 },
    Field { name: "ez", word: 5, number: Number::U32 },
    Field { name: "material", word: 6, number: Number::U32 },
];

/// A port carrying blocks; stored, one `Block` per item. Scalar code built together reads it with
/// [`at`] and [`len`].
pub fn port(name: &'static str) -> Port {
    const TYPES: &[ApiType] = &[ApiType { api: "wgsl", name: "Block", decls: WGSL }];
    Port::of::<Value>(name).category(Category::new(
        "blocks",
        "Boxes of whole cells of the grid, each of one material.",
    )).code("scalar", concat!(module_path!(), "::{at, len}")).stored(Stored { types: TYPES, fields: FIELDS, ..Stored::new(7, upload, download) }).generators(&["cell_blocks"])
}

/// The block at index `i`.
#[inline]
pub fn at(v: &Value, i: usize) -> &Block {
    &v[i]
}

/// Its number of blocks.
#[inline]
pub fn len(v: &Value) -> usize {
    v.len()
}

/// A cell covered: the cell and its material.
pub(crate) type Covered = ([i32; 3], u16);

/// The order cells are listed in to compare sets: by (z, y, x).
fn key(c: &Covered) -> [i32; 3] {
    [c.0[2], c.0[1], c.0[0]]
}

/// Every cell the blocks cover, in the order of [`key`].
pub(crate) fn covered(v: &[Block]) -> Vec<Covered> {
    let mut all: Vec<Covered> = v.iter().flat_map(Block::covers).collect();
    all.sort_by_key(key);
    all
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    let blocks = v.downcast_ref::<Value>().expect("blocks");
    blocks
        .iter()
        .flat_map(|b| {
            let [x, y, z] = b.cell.map(|c| c as u32);
            [x, y, z, b.extent[0], b.extent[1], b.extent[2], b.material as u32]
        })
        .collect()
}

fn download(words: &[u32], _: Option<mr_core::Value>, _: u32) -> mr_core::Value {
    let blocks = words
        .as_chunks::<7>()
        .0
        .iter()
        .map(|w| Block { cell: [w[0] as i32, w[1] as i32, w[2] as i32], extent: [w[3], w[4], w[5]], material: w[6] as u16 })
        .collect();
    Box::new(Arc::new(blocks) as Value)
}

/// For known answers: the cells the set must cover, each once, in any cut and order.
pub fn answers(mut want: Vec<Covered>) -> mr_core::known::Expect {
    want.sort_by_key(key);
    mr_core::known::Expect::asked(move |set: &Value| {
        let got = covered(set);
        if got == want { vec![] } else { vec![format!("covers {got:?}, expected {want:?}")] }
    })
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating graphs), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/blocks.rs"));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block covers its extent, x innermost.
    #[test]
    fn a_block_covers_its_extent() {
        let b = Block { cell: [1, 0, 5], extent: [2, 1, 2], material: 4 };
        let cells: Vec<[i32; 3]> = b.covers().map(|c| c.0).collect();
        assert_eq!(cells, [[1, 0, 5], [2, 0, 5], [1, 0, 6], [2, 0, 6]]);
    }
}
