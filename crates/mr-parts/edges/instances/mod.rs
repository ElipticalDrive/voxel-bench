//! A list of instances: placements of copies of a mesh, each an affine map of world coordinates
//! (every number finite). An instance names no mesh: it places the triangles it is paired with.
use std::sync::Arc;

use mr_core::{ApiType, Category, Difference, Element, Field, Number, Port, Stored, math::rounding_steps, measure_of};

/// One placement: the point p goes to `m[r][0..3]·p + m[r][3]` along axis r = 0..2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    pub m: [[f32; 4]; 3],
}

impl Instance {
    /// Every point where it is.
    pub const IDENTITY: Instance = Instance { m: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]] };
}

/// What an instances edge carries: this frame's list.
pub type Value = Arc<Vec<Instance>>;

/// What WGSL code sees of an instance.
const WGSL: &str = "struct Instance { m00: f32, m01: f32, m02: f32, m03: f32, m10: f32, m11: f32, m12: f32, m13: f32, m20: f32, m21: f32, m22: f32, m23: f32 }\n";

impl Element for Instance {
    const CATEGORY: Category = Category::new(
        "instances",
        "Placements of copies of a mesh, each an affine map of world coordinates; every number finite. An instance names no mesh: it places the triangles it is paired with.",
    );
    const WORDS: usize = 12;
    /// `m00` to `m23`: row, then column.
    const FIELDS: &'static [Field] = &[
        Field { name: "m00", word: 0, number: Number::F32 },
        Field { name: "m01", word: 1, number: Number::F32 },
        Field { name: "m02", word: 2, number: Number::F32 },
        Field { name: "m03", word: 3, number: Number::F32 },
        Field { name: "m10", word: 4, number: Number::F32 },
        Field { name: "m11", word: 5, number: Number::F32 },
        Field { name: "m12", word: 6, number: Number::F32 },
        Field { name: "m13", word: 7, number: Number::F32 },
        Field { name: "m20", word: 8, number: Number::F32 },
        Field { name: "m21", word: 9, number: Number::F32 },
        Field { name: "m22", word: 10, number: Number::F32 },
        Field { name: "m23", word: 11, number: Number::F32 },
    ];
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "Instance", decls: WGSL }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.extend(self.m.iter().flatten().map(|v| v.to_bits()));
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Instance { m: std::array::from_fn(|r| std::array::from_fn(|c| f32::from_bits(w[4 * r + c]))) }
    }
    /// Each number differing, in rounding steps.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        a.m.iter()
            .flatten()
            .zip(b.m.iter().flatten())
            .filter(|(x, y)| x.to_bits() != y.to_bits())
            .map(|(x, y)| Difference { kind: "number", steps: Some(rounding_steps(*x, *y)) })
            .collect()
    });
}

/// A port carrying instances; stored, one `Instance` per item. Scalar code built together reads
/// it with [`at`] and [`len`].
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name)
        .category(Instance::CATEGORY)
        .code("scalar", concat!(module_path!(), "::{at, len}"))
        .stored(Stored { types: Instance::TYPES, fields: Instance::FIELDS, measure: measure_of::<Instance>(), ..Stored::new(Instance::WORDS, upload, download) })
        .generators(&["random_instances"])
}

/// The instance at index `i`.
#[inline]
pub fn at(v: &Value, i: usize) -> &Instance {
    &v[i]
}

/// Its number of instances.
#[inline]
pub fn len(v: &Value) -> usize {
    v.len()
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    let mut out = vec![];
    for i in v.downcast_ref::<Value>().expect("instances").iter() {
        i.write(&mut out);
    }
    out
}

fn download(words: &[u32], _: Option<mr_core::Value>, _: u32) -> mr_core::Value {
    let list = words.as_chunks::<{ Instance::WORDS }>().0.iter().map(|w| Instance::read(w)).collect();
    Box::new(Arc::new(list) as Value)
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating graphs), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/instances.rs"));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words of a list give the list back, `m` row by row.
    #[test]
    fn instances_come_back_from_their_words() {
        let one = Instance { m: std::array::from_fn(|r| std::array::from_fn(|c| (10 * r + c) as f32)) };
        let v: Value = Arc::new(vec![Instance::IDENTITY, one]);
        let words = upload(&(Box::new(v.clone()) as mr_core::Value));
        assert_eq!(words.len(), 24);
        assert_eq!(f32::from_bits(words[12 + 6]), 12.0);
        assert_eq!(download(&words, None, 0).downcast_ref::<Value>(), Some(&v));
    }
}
