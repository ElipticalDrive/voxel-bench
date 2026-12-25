//! A set of faces: unit squares on the cell grid, each one side of a cell, facing out of it,
//! with that cell's material. A producer gives at least every face through which the solid
//! world can be seen (faces hidden behind others may be included); a face appears at most once.
use mr_core::{ApiType, Category, Difference, Element, Field, Number, Port, math::rounding_steps};

use crate::list;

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
    pub(crate) fn axis(&self) -> usize {
        self.normal.iter().position(|&n| n != 0).expect("a face has a normal")
    }
}

/// Where the ray from `o` along `d` meets `f` from its front, if it does
/// ([`crate::probe::meet`], the exact test shared by the references and probes of faces).
pub(crate) fn meet(f: &Face, o: [f32; 3], d: [f32; 3]) -> Option<f32> {
    crate::probe::meet(f.cell, f.normal, o, d)
}

/// Orders faces of equal t for references and probes: by cell (z, y, x), then normal.
pub(crate) fn tie_key(f: &Face) -> ([i32; 3], [i8; 3]) {
    crate::probe::tie_key(f.cell, f.normal)
}

/// What a faces edge carries: this frame's set.
pub type Value = list::Value<Face>;

/// What WGSL code sees of a face.
const WGSL: &str = "struct Face { cx: i32, cy: i32, cz: i32, nx: i32, ny: i32, nz: i32, material: u32 }\n";

impl Element for Face {
    const CATEGORY: Category = Category::new(
        "faces",
        "Unit squares on the cell grid, each one side of a cell, with its material.",
    );
    const WORDS: usize = 7;
    /// A face: the `cx cy cz` cell, the `nx ny nz` normal and the `material`.
    const FIELDS: &'static [Field] = &[
        Field { name: "cx", word: 0, number: Number::I32 },
        Field { name: "cy", word: 1, number: Number::I32 },
        Field { name: "cz", word: 2, number: Number::I32 },
        Field { name: "nx", word: 3, number: Number::I32 },
        Field { name: "ny", word: 4, number: Number::I32 },
        Field { name: "nz", word: 5, number: Number::I32 },
        Field { name: "material", word: 6, number: Number::U32 },
    ];
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "Face", decls: WGSL }];
    const GENERATORS: &'static [&'static str] = &["every_face"];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        let [x, y, z] = self.cell.map(|c| c as u32);
        let [a, b, c] = self.normal.map(|n| n as i32 as u32);
        out.extend([x, y, z, a, b, c, self.material as u32]);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Face {
            cell: [w[0] as i32, w[1] as i32, w[2] as i32],
            normal: [w[3] as i32 as i8, w[4] as i32 as i8, w[5] as i32 as i8],
            material: w[6] as u16,
        }
    }
}

/// A port carrying faces: a [`list`] of them.
pub fn port(name: &'static str) -> Port {
    list::port::<Face>(name).code("scalar", list::CODE)
}

/// What a probe of faces finds along one ray: the nearest face turned towards it (t as bits,
/// the face, 0 for none) and how many times the set holds that face (1 by the contract).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub t: f32,
    pub cell: [i32; 3],
    pub normal: [i8; 3],
    pub material: u32,
    pub copies: u32,
}

impl From<crate::probe::Met> for Sample {
    fn from(m: crate::probe::Met) -> Self {
        let crate::probe::Met { t, seen } = m;
        Sample { t, cell: seen.cell, normal: seen.normal, material: seen.material as u32, copies: seen.copies }
    }
}

const SAMPLE_WGSL: &str = "struct FaceSample { t: f32, cx: i32, cy: i32, cz: i32, nx: i32, ny: i32, nz: i32, material: u32, copies: u32 }\n";

impl Element for Sample {
    const CATEGORY: Category =
        Category::new("face samples", "One face of a set and how many times the set holds it.");
    const WORDS: usize = 9;
    const FIELDS: &'static [Field] = &[
        Field { name: "t", word: 0, number: Number::F32 },
        Field { name: "cx", word: 1, number: Number::I32 },
        Field { name: "cy", word: 2, number: Number::I32 },
        Field { name: "cz", word: 3, number: Number::I32 },
        Field { name: "nx", word: 4, number: Number::I32 },
        Field { name: "ny", word: 5, number: Number::I32 },
        Field { name: "nz", word: 6, number: Number::I32 },
        Field { name: "material", word: 7, number: Number::U32 },
        Field { name: "copies", word: 8, number: Number::U32 },
    ];
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "FaceSample", decls: SAMPLE_WGSL }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        let [x, y, z] = self.cell.map(|c| c as u32);
        let [a, b, c] = self.normal.map(|n| n as i32 as u32);
        out.extend([self.t.to_bits(), x, y, z, a, b, c, self.material, self.copies]);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Sample {
            t: f32::from_bits(w[0]),
            cell: [w[1] as i32, w[2] as i32, w[3] as i32],
            normal: [w[4] as i32 as i8, w[5] as i32 as i8, w[6] as i32 as i8],
            material: w[7],
            copies: w[8],
        }
    }
    /// A wrong face (another face or material, or one found for none), else t in rounding
    /// steps; and the copies held.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        let mut out = vec![];
        if (a.cell, a.normal, a.material) != (b.cell, b.normal, b.material) {
            out.push(Difference { kind: "wrong face", steps: None });
        } else if a.t.to_bits() != b.t.to_bits() {
            out.push(Difference { kind: "t", steps: Some(rounding_steps(a.t, b.t)) });
        }
        if a.copies != b.copies {
            out.push(Difference { kind: "copies", steps: None });
        }
        out
    });
}


/// For known answers: the set expected, in any order, each face once.
pub fn answers(mut want: Vec<Face>) -> mr_core::known::Expect {
    want.sort_by_key(tie_key);
    mr_core::known::Expect::asked(move |set: &Value| {
        let mut got = set.to_vec();
        got.sort_by_key(tie_key);
        if got == want { vec![] } else { vec![format!("{got:?}, expected {want:?}")] }
    })
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating structures), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/faces.rs"));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ray along the diagonal x = z enters the cell [6, 16, 6] through the edge x = z = 6
    /// between its -x and -z faces (direction and origin of a pixel of a frame): both are met.
    #[test]
    fn a_ray_through_an_edge_meets_the_faces_sharing_it() {
        let (o, d) = ([-10.0, 20.0, -10.0], [0.700_441_96, -0.136_975_62, 0.700_441_96]);
        for normal in [[-1, 0, 0], [0, 0, -1]] {
            let t = meet(&Face { cell: [6, 16, 6], normal, material: 1 }, o, d);
            assert_eq!(t, Some(16.0 / 0.700_441_96), "{normal:?}");
        }
    }
}
