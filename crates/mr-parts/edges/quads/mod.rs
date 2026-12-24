//! A set of quads: rectangles of unit faces on the cell grid, all in one plane, all one side of
//! their cells (facing out of them), all of one material. A quad is the faces of the cells from
//! `cell` along the two axes after its normal's (`b` = the next axis, `c` = the one after, in
//! the cycle x, y, z), `extent[0]` of them along `b` and `extent[1]` along `c`. What a set shows is
//! the faces its quads cover; two sets covering the same faces show the same, however they cut
//! them into quads. A producer gives at least every face through which the solid world can be
//! seen; a face is covered at most once.
use std::sync::Arc;

use mr_core::{ApiType, Category, Field, Number, Port, Stored};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quad {
    /// The cell whose side its first face is (the least along `b` and `c`).
    pub cell: [i32; 3],
    /// The outward normal: one axis, plus or minus one.
    pub normal: [i8; 3],
    /// How many faces it holds along `b` and along `c`, never 0.
    pub extent: [u32; 2],
    /// The cells' material, never 0.
    pub material: u16,
}

impl Quad {
    /// The faces it covers as (cell, normal, material), `c` outermost, `b` innermost.
    pub(crate) fn covers(&self) -> impl Iterator<Item = ([i32; 3], [i8; 3], u16)> + '_ {
        let a = self.normal.iter().position(|&n| n != 0).expect("a quad has a normal");
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        (0..self.extent[1]).flat_map(move |j| {
            (0..self.extent[0]).map(move |i| {
                let mut cell = self.cell;
                cell[b] += i as i32;
                cell[c] += j as i32;
                (cell, self.normal, self.material)
            })
        })
    }
}

/// What a quads edge carries: this frame's set.
pub type Value = Arc<Vec<Quad>>;

/// What WGSL code sees of a quad.
const WGSL: &str = "struct Quad { cx: i32, cy: i32, cz: i32, nx: i32, ny: i32, nz: i32, eb: u32, ec: u32, material: u32 }\n";

/// A quad: the `cx cy cz` first cell, the `nx ny nz` normal, the extents `eb ec` along the two
/// axes after the normal's and the `material`.
const FIELDS: &[Field] = &[
    Field { name: "cx", word: 0, number: Number::I32 },
    Field { name: "cy", word: 1, number: Number::I32 },
    Field { name: "cz", word: 2, number: Number::I32 },
    Field { name: "nx", word: 3, number: Number::I32 },
    Field { name: "ny", word: 4, number: Number::I32 },
    Field { name: "nz", word: 5, number: Number::I32 },
    Field { name: "eb", word: 6, number: Number::U32 },
    Field { name: "ec", word: 7, number: Number::U32 },
    Field { name: "material", word: 8, number: Number::U32 },
];

/// A port carrying quads; stored, one `Quad` per item. Scalar code built together reads it with
/// [`at`] and [`len`].
pub fn port(name: &'static str) -> Port {
    const TYPES: &[ApiType] = &[ApiType { api: "wgsl", name: "Quad", decls: WGSL }];
    Port::of::<Value>(name).category(Category::new(
        "quads",
        "Rectangles of unit faces in one plane, all of one material.",
    )).code("scalar", concat!(module_path!(), "::{at, len}")).stored(Stored { types: TYPES, fields: FIELDS, ..Stored::new(9, upload, download) }).generators(&["cell_quads"])
}

/// The quad at index `i`.
#[inline]
pub fn at(v: &Value, i: usize) -> &Quad {
    &v[i]
}

/// Its number of quads.
#[inline]
pub fn len(v: &Value) -> usize {
    v.len()
}

/// A face covered: its cell, normal and material.
pub(crate) type Covered = ([i32; 3], [i8; 3], u16);

/// The order faces are listed in to compare sets: by cell (z, y, x), then normal.
fn key(f: &Covered) -> ([i32; 3], [i8; 3]) {
    ([f.0[2], f.0[1], f.0[0]], f.1)
}

/// Every face the quads cover, in the order of [`key`].
pub(crate) fn covered(v: &[Quad]) -> Vec<Covered> {
    let mut all: Vec<Covered> = v.iter().flat_map(Quad::covers).collect();
    all.sort_by_key(key);
    all
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    let quads = v.downcast_ref::<Value>().expect("quads");
    quads
        .iter()
        .flat_map(|q| {
            let [x, y, z] = q.cell.map(|c| c as u32);
            let [a, b, c] = q.normal.map(|n| n as i32 as u32);
            [x, y, z, a, b, c, q.extent[0], q.extent[1], q.material as u32]
        })
        .collect()
}

fn download(words: &[u32], _: Option<mr_core::Value>, _: u32) -> mr_core::Value {
    let quads = words
        .as_chunks::<9>()
        .0
        .iter()
        .map(|w| Quad {
            cell: [w[0] as i32, w[1] as i32, w[2] as i32],
            normal: [w[3] as i32 as i8, w[4] as i32 as i8, w[5] as i32 as i8],
            extent: [w[6], w[7]],
            material: w[8] as u16,
        })
        .collect();
    Box::new(Arc::new(quads) as Value)
}

/// For known answers: the faces the set must cover, each once, in any cut and order.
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
    include!(concat!(env!("OUT_DIR"), "/generators/quads.rs"));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quad of the +y side (b = z, c = x) covers its faces, 2 along z and 3 along x.
    #[test]
    fn a_quad_covers_its_extent_along_the_axes_after_its_normal() {
        let q = Quad { cell: [1, 0, 5], normal: [0, 1, 0], extent: [2, 3], material: 4 };
        let cells: Vec<[i32; 3]> = q.covers().map(|f| f.0).collect();
        assert_eq!(cells, [[1, 0, 5], [1, 0, 6], [2, 0, 5], [2, 0, 6], [3, 0, 5], [3, 0, 6]]);
    }
}
