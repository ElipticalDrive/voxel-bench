//! A list of instances: placements of copies of a mesh, each an affine map of world coordinates
//! (every number finite). An instance names no mesh: it places the triangles it is paired with.
use mr_core::{ApiType, Category, Difference, Element, Field, Number, Port, math::rounding_steps};

use crate::{double, list};

/// One placement: the point p goes to `m[r][0..3]·p + m[r][3]` along axis r = 0..2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    pub m: [[f32; 4]; 3],
}

impl Instance {
    /// Every point where it is.
    pub const IDENTITY: Instance = Instance { m: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]] };
}

/// Where `instance` places the point `p`: per axis the three products and the shift summed in
/// double-f32 arithmetic ([`crate::double`]), rounded to `f32` last; its sums and products give the
/// same words in every API, so whatever places a point places it there.
#[inline]
pub fn placed(instance: &Instance, p: [f32; 3]) -> [f32; 3] {
    instance.m.map(|[a, b, c, shift]| {
        let turned = double::add(double::add(double::product(a, p[0]), double::product(b, p[1])), double::product(c, p[2]));
        double::narrow(double::add_f32(turned, shift))
    })
}

/// The items (a mesh's triangles) of the copies `copies` places, copy by copy: item k of n under
/// copy c is the item c·n + k, for whatever lists them or tries each; made by `at` as it is
/// reached. Without `copies` the items themselves, in place.
pub fn each<'a, T: Copy>(items: &'a [T], copies: Option<&'a [Instance]>, at: impl Fn(&Instance, &T) -> T + Copy + 'a) -> impl Iterator<Item = T> + Clone + 'a {
    let in_place = copies.is_none().then_some(None);
    let placings = in_place.into_iter().chain(copies.into_iter().flatten().map(Some));
    placings.flat_map(move |by| items.iter().map(move |t| by.map_or(*t, |i| at(i, t))))
}

/// Why `copies` copies of `items` items are more than ids below `end` name (an item's id is its
/// index plus one), if they are.
pub fn unnamed(copies: usize, items: usize, end: u64) -> Option<String> {
    let all = copies as u128 * items as u128;
    (all + 1 > u128::from(end)).then(|| format!("{copies} instances of a mesh of {items}: more than ids below {end} name"))
}

/// What an instances edge carries: this frame's list.
pub type Value = list::Value<Instance>;

/// What WGSL code sees of an instance.
const WGSL: &str = "struct Instance { m00: f32, m01: f32, m02: f32, m03: f32, m10: f32, m11: f32, m12: f32, m13: f32, m20: f32, m21: f32, m22: f32, m23: f32 }\n";

impl Element for Instance {
    const CATEGORY: Category = Category::new(
        "instances",
        "Placements of copies of a mesh, each an affine map of world coordinates; every number finite, placing the triangles it is paired with (an instance names no mesh).",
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
    const GENERATORS: &'static [&'static str] = &["random_instances"];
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

/// A port carrying instances: a [`list`] of them.
pub fn port(name: &'static str) -> Port {
    list::port::<Instance>(name).code("scalar", list::CODE)
}

/// The generators this type supplies: components making its values for the checks of its
/// readers (and for tests stating structures), one directory each under `generators/`, found and
/// listed in the library by the build as the components are.
pub mod generators {
    include!(concat!(env!("OUT_DIR"), "/generators/instances.rs"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_items_than_ids_name_are_said() {
        // 65536 copies of 65535 items have the ids 1 to 2^32 - 2^16; of one item more, 2^32.
        assert_eq!(unnamed(1 << 16, (1 << 16) - 1, 1 << 32), None);
        let why = unnamed(1 << 16, 1 << 16, 1 << 32).expect("one id too many");
        assert!(why.starts_with("65536 instances of a mesh of 65536"), "{why}");
        assert_eq!(unnamed(0, 1 << 16, 1 << 32), None);
    }

    /// The words of a list give the list back, `m` row by row.
    #[test]
    fn instances_come_back_from_their_words() {
        let one = Instance { m: std::array::from_fn(|r| std::array::from_fn(|c| (10 * r + c) as f32)) };
        let v: Value = list::collect(vec![Instance::IDENTITY, one]);
        let stored = list::stored::<Instance>();
        let words = (stored.upload)(&(Box::new(v.clone()) as mr_core::Value));
        assert_eq!(words.len(), 24);
        assert_eq!(f32::from_bits(words[12 + 6]), 12.0);
        assert_eq!((stored.download)(&words, None, 0).downcast_ref::<Value>(), Some(&v));
    }
}
