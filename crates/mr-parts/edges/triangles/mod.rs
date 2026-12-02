//! A set of triangles: a mesh in world coordinates (a cell is one unit), each triangle with a
//! material, never 0. Seen from both sides; a ray in a triangle's plane meets it nowhere (it has
//! no thickness). Where two triangles are met at the same distance, the one listed first counts, unless
//! a technique states otherwise (the corner case `overlap` of its reference).
use std::sync::Arc;

use mr_core::{ApiType, Difference, Element, Field, Number, Port, Stored, math::rounding_steps, measure_of};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triangle {
    /// Its corners a, b, c.
    pub corners: [[f32; 3]; 3],
    pub material: u16,
}

/// The orientation a hit on a triangle reports: its geometric normal `n` (corners b - a cross
/// c - a) as a unit vector, turned towards the side the ray came from (`facing`: the ray met the
/// side `n` points to).
pub fn orientation(n: [f64; 3], facing: bool) -> [f32; 3] {
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let s = if facing { l } else { -l };
    n.map(|c| (c / s) as f32)
}

/// [`orientation`] in `f32`, as code in `f32` computes it (the same in WGSL: `n / sqrt(dot(n,
/// n))`, negated where not facing).
#[inline]
pub fn orientation32(n: [f32; 3], facing: bool) -> [f32; 3] {
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let s = if facing { l } else { -l };
    n.map(|c| c / s)
}

/// What WGSL code sees of a triangle.
const WGSL: &str = "struct Triangle { ax: f32, ay: f32, az: f32, bx: f32, by: f32, bz: f32, cx: f32, cy: f32, cz: f32, material: u32 }\n";

impl Element for Triangle {
    const WORDS: usize = 10;
    /// Corners `ax ay az`, `bx by bz`, `cx cy cz`, and the `material`.
    const FIELDS: &'static [Field] = &[
        Field { name: "ax", word: 0, number: Number::F32 },
        Field { name: "ay", word: 1, number: Number::F32 },
        Field { name: "az", word: 2, number: Number::F32 },
        Field { name: "bx", word: 3, number: Number::F32 },
        Field { name: "by", word: 4, number: Number::F32 },
        Field { name: "bz", word: 5, number: Number::F32 },
        Field { name: "cx", word: 6, number: Number::F32 },
        Field { name: "cy", word: 7, number: Number::F32 },
        Field { name: "cz", word: 8, number: Number::F32 },
        Field { name: "material", word: 9, number: Number::U32 },
    ];
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "Triangle", decls: WGSL }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.extend(self.corners.iter().flatten().map(|c| c.to_bits()));
        out.push(self.material as u32);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        let f = |i: usize| f32::from_bits(w[i]);
        Triangle { corners: [[f(0), f(1), f(2)], [f(3), f(4), f(5)], [f(6), f(7), f(8)]], material: w[9] as u16 }
    }
    /// Another material; else each corner coordinate differing, in rounding steps.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        if a.material != b.material {
            return vec![Difference { kind: "material", steps: None }];
        }
        a.corners
            .iter()
            .flatten()
            .zip(b.corners.iter().flatten())
            .filter(|(x, y)| x.to_bits() != y.to_bits())
            .map(|(x, y)| Difference { kind: "corner", steps: Some(rounding_steps(*x, *y)) })
            .collect()
    });
}

/// What a triangles edge carries: this frame's mesh.
pub type Value = Arc<Vec<Triangle>>;

/// Meshes that exercise how a ray meets triangles where they touch: right triangles in axis
/// planes with their corners on the cell grid, in pairs sharing an edge and folded at edges, some
/// listed twice (so rays asked through cells' edges and corners and along their faces, a query's
/// `contacts`, pass through triangles' edges and corners and run in their planes).
pub const TOUCHING: mr_core::Region = mr_core::Region {
    name: "touching",
    ty: std::any::TypeId::of::<Value>,
    takes: mr_core::Takes::Nothing,
    test: |v, _| {
        let whole = |t: &Triangle| t.corners.iter().flatten().all(|c| *c == c.floor());
        let flat = |t: &Triangle| (0..3).any(|a| t.corners.iter().all(|c| c[a] == t.corners[0][a]));
        v.downcast_ref::<Value>().is_some_and(|m| m.iter().all(|t| whole(t) && flat(t)))
    },
};

/// Touching meshes ([`TOUCHING`]) within 6 cells of the origin on every axis, each triangle's
/// legs 1, 2 or 4 cells long: so few planes and places that any two of them lie on each other in
/// some, and a ray's distance to the same plane rounds alike for both (divided by a power of two).
/// Triangles of two meshes are met at one distance.
pub const CROWDED: mr_core::Region = mr_core::Region {
    name: "crowded",
    ty: std::any::TypeId::of::<Value>,
    takes: mr_core::Takes::Nothing,
    test: |v, _| {
        let near = |t: &Triangle| t.corners.iter().flatten().all(|c| c.abs() <= 6.0);
        let legs = |t: &Triangle| t.corners[1..].iter().flatten().zip(t.corners[0].iter().cycle()).all(|(p, a)| [0.0, 1.0, 2.0, 4.0].contains(&(p - a).abs()));
        TOUCHING.contains(v) && v.downcast_ref::<Value>().is_some_and(|m| m.iter().all(|t| near(t) && legs(t)))
    },
};

/// A port carrying triangles; stored, one `Triangle` per item.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name).stored(Stored {
        words: Triangle::WORDS,
        types: Triangle::TYPES,
        shared: None,
        upload,
        download,
        measure: measure_of::<Triangle>(),
        fields: Triangle::FIELDS,
    })
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    let mut out = vec![];
    for t in v.downcast_ref::<Value>().expect("triangles").iter() {
        t.write(&mut out);
    }
    out
}

fn download(words: &[u32], _: Option<mr_core::Value>) -> mr_core::Value {
    let tris = words.as_chunks::<10>().0.iter().map(|w| Triangle::read(w)).collect();
    Box::new(Arc::new(tris) as Value)
}
