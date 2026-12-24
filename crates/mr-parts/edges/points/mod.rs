//! A set of points: each the centre of a cell of the grid, with the cell's material and a size
//! (the side of the square or cube it stands for, in cells; one for what a world's producers
//! give). What a set shows is the cells its points stand in; two sets of the same cells show the
//! same, in any order. A producer gives at least every solid cell through which the world can
//! be seen; a cell holds at most one point.
use std::sync::Arc;

use mr_core::{ApiType, Category, Field, Number, Port, Stored};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// The centre: that of a cell, its least corner plus a half along each axis.
    pub centre: [f32; 3],
    /// The side, in cells; 1 is a cell.
    pub size: f32,
    /// The cell's material, never 0.
    pub material: u16,
}

impl Point {
    /// The cell the centre is in.
    pub fn cell(&self) -> [i32; 3] {
        self.centre.map(|c| c.floor() as i32)
    }
}

/// What a points edge carries: this frame's set.
pub type Value = Arc<Vec<Point>>;

/// What WGSL code sees of a point.
const WGSL: &str = "struct Point { cx: f32, cy: f32, cz: f32, size: f32, material: u32 }\n";

/// A point: the `cx cy cz` centre, the `size` and the `material`.
const FIELDS: &[Field] = &[
    Field { name: "cx", word: 0, number: Number::F32 },
    Field { name: "cy", word: 1, number: Number::F32 },
    Field { name: "cz", word: 2, number: Number::F32 },
    Field { name: "size", word: 3, number: Number::F32 },
    Field { name: "material", word: 4, number: Number::U32 },
];

/// A port carrying points; stored, one `Point` per item. Scalar code built together reads it with
/// [`at`] and [`len`].
pub fn port(name: &'static str) -> Port {
    const TYPES: &[ApiType] = &[ApiType { api: "wgsl", name: "Point", decls: WGSL }];
    Port::of::<Value>(name).category(Category::new(
        "points",
        "Centres of cells of the grid, each with the cell's material and a size.",
    )).code("scalar", concat!(module_path!(), "::{at, len}")).stored(Stored { types: TYPES, fields: FIELDS, ..Stored::new(5, upload, download) }).generators(&["cell_points"])
}

/// The point at index `i`.
#[inline]
pub fn at(v: &Value, i: usize) -> &Point {
    &v[i]
}

/// Its number of points.
#[inline]
pub fn len(v: &Value) -> usize {
    v.len()
}

/// A cell stood in: the cell and its material.
pub(crate) type Covered = ([i32; 3], u16);

/// The order cells are listed in to compare sets: by (z, y, x).
fn key(c: &Covered) -> [i32; 3] {
    [c.0[2], c.0[1], c.0[0]]
}

/// Every cell the points stand in (with repeats), in the order of [`key`].
pub(crate) fn covered(v: &[Point]) -> Vec<Covered> {
    let mut all: Vec<Covered> = v.iter().map(|p| (p.cell(), p.material)).collect();
    all.sort_by_key(key);
    all
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    let points = v.downcast_ref::<Value>().expect("points");
    points
        .iter()
        .flat_map(|p| {
            let [x, y, z] = p.centre.map(f32::to_bits);
            [x, y, z, p.size.to_bits(), p.material as u32]
        })
        .collect()
}

fn download(words: &[u32], _: Option<mr_core::Value>, _: u32) -> mr_core::Value {
    let points = words
        .as_chunks::<5>()
        .0
        .iter()
        .map(|w| Point { centre: [w[0], w[1], w[2]].map(f32::from_bits), size: f32::from_bits(w[3]), material: w[4] as u16 })
        .collect();
    Box::new(Arc::new(points) as Value)
}

/// Where the ray from `o` along `d` covers `p`, if it does: the distance of the closest
/// approach and the normal of the face the main axis of the ray runs against.
pub(crate) fn cover(p: &Point, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, [i8; 3])> {
    let dd: f32 = d.iter().map(|v| v * v).sum();
    if dd == 0.0 {
        return None;
    }
    let t = (0..3).map(|a| (p.centre[a] - o[a]) * d[a]).sum::<f32>() / dd;
    if !(0.0..=tmax).contains(&t) {
        return None;
    }
    if (0..3).any(|a| (o[a] + t * d[a] - p.centre[a]).abs() > p.size / 2.0) {
        return None;
    }
    let a = (0..3).fold(0, |m, a| if d[a].abs() > d[m].abs() { a } else { m });
    let mut normal = [0i8; 3];
    normal[a] = if d[a] > 0.0 { -1 } else { 1 };
    Some((t, normal))
}

/// For known answers: the cells the set must stand in, each once, in any order.
pub fn answers(mut want: Vec<Covered>) -> mr_core::known::Expect {
    want.sort_by_key(key);
    mr_core::known::Expect::asked(move |set: &Value| {
        let got = covered(set);
        if got == want { vec![] } else { vec![format!("stands in {got:?}, expected {want:?}")] }
    })
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating graphs), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/points.rs"));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A point's cell is the one its centre is in, negative ones included.
    #[test]
    fn a_points_cell_holds_its_centre() {
        let p = Point { centre: [1.5, -0.5, -2.5], size: 1.0, material: 2 };
        assert_eq!(p.cell(), [1, -1, -3]);
    }
}
