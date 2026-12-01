//! A set of triangles: a mesh in world coordinates (a cell is one unit), each triangle with a
//! material, never 0. Seen from both sides; a ray in a triangle's plane meets it nowhere (it has
//! no thickness). Where two triangles are met at the same distance, the one listed first counts.
use std::sync::Arc;

use mr_core::{ApiType, Difference, Element, Field, Number, Port, Stored, math::rounding_steps, measure_of};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triangle {
    /// Its corners a, b, c.
    pub corners: [[f32; 3]; 3],
    pub material: u16,
}

impl Triangle {
    /// The cell holding its first corner: the cell a hit on it names (a triangle lies in no one
    /// cell; this tells which triangle was hit, the same in every API).
    pub fn cell(&self) -> [i32; 3] {
        self.corners[0].map(|c| c.floor() as i32)
    }
}

/// The axis-aligned normal a hit on a triangle reports: the axis of the largest component of its
/// geometric normal `n` (of equal ones the first), signed towards the side the ray came from
/// (`facing`: the ray met the side `n` points to).
pub fn hit_normal(n: [f64; 3], facing: bool) -> [i8; 3] {
    let mut axis = 0;
    for a in 1..3 {
        if n[a].abs() > n[axis].abs() {
            axis = a;
        }
    }
    let mut out = [0i8; 3];
    out[axis] = if (n[axis] > 0.0) == facing { 1 } else { -1 };
    out
}

/// What WGSL code sees of a triangle.
const WGSL: &str = "struct Triangle { ax: f32, ay: f32, az: f32, bx: f32, by: f32, bz: f32, cx: f32, cy: f32, cz: f32, material: u32 }\n";

impl Element for Triangle {
    const WORDS: usize = 10;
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

/// One triangle given in text: corners `ax ay az`, `bx by bz`, `cx cy cz`, and its `material`.
const FIELDS: &[Field] = &[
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

/// A port carrying triangles; stored, one `Triangle` per item.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name).stored(Stored {
        words: Triangle::WORDS,
        types: Triangle::TYPES,
        shared: None,
        upload,
        download,
        measure: measure_of::<Triangle>(),
        fields: FIELDS,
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
