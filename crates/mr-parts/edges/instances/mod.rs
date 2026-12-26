//! A list of instances: placements of copies of a mesh, each an affine map of world coordinates
//! (every number finite). An instance names no mesh: it places the triangles it is paired with.
use mr_core::{ApiType, Category, Difference, Element, Field, Number, Port, math::rounding_steps};

use crate::{box_tree, double, list};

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

/// The box `lo` .. `hi` where `instance` places it: the least box around it, widened by the
/// margin of a tree's boxes ([`box_tree::margin`]) at the size of the sum's terms, so far above
/// the rounding here and in [`placed`]: it holds every point of the box placed.
#[inline]
pub(crate) fn placed_box(instance: &Instance, lo: [f32; 3], hi: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let mut out = (lo, hi);
    for (r, m) in instance.m.iter().enumerate() {
        let (mut low, mut high, mut size) = (m[3], m[3], m[3].abs());
        for c in 0..3 {
            let (a, b) = (m[c] * lo[c], m[c] * hi[c]);
            low += a.min(b);
            high += a.max(b);
            size += a.abs().max(b.abs());
        }
        (out.0[r], out.1[r]) = (low - box_tree::margin(size), high + box_tree::margin(size));
    }
    out
}

/// The WGSL of [`placed`] and [`placed_box`] over the instances a component keeps in its storage
/// `$self.copies` (twelve words each, their stored form): `fn $self.placed(i, p) -> vec3<f32>`,
/// where instance `i` places `p`, and `fn $self.placed_box(i, lo, hi) -> array<vec3<f32>, 2>`.
macro_rules! placing_wgsl {
    () => {
        concat!(
            crate::double::double_wgsl!(),
            "
fn $self.placing(w: u32) -> f32 {
    return bitcast<f32>($self.copies[w]);
}
fn $self.placed(i: u32, p: vec3<f32>) -> vec3<f32> {
    var at: vec3<f32>;
    for (var r = 0u; r < 3u; r++) {
        let w = 12u * i + 4u * r;
        let two = $self.df_add($self.df_product($self.placing(w), p.x), $self.df_product($self.placing(w + 1u), p.y));
        let turned = $self.df_add(two, $self.df_product($self.placing(w + 2u), p.z));
        at[r] = $self.df_narrow($self.df_add_f32(turned, $self.placing(w + 3u)));
    }
    return at;
}
fn $self.placed_box(i: u32, lo: vec3<f32>, hi: vec3<f32>) -> array<vec3<f32>, 2> {
    var out: array<vec3<f32>, 2>;
    for (var r = 0u; r < 3u; r++) {
        let w = 12u * i + 4u * r;
        let m = vec3<f32>($self.placing(w), $self.placing(w + 1u), $self.placing(w + 2u));
        let shift = $self.placing(w + 3u);
        let low = min(m * lo, m * hi);
        let high = max(m * lo, m * hi);
        let size = max(abs(low), abs(high));
        let margin = (size.x + size.y + size.z + abs(shift)) * (1.0 / 262144.0) + 1.0 / 262144.0;
        out[0][r] = low.x + low.y + low.z + shift - margin;
        out[1][r] = high.x + high.y + high.z + shift + margin;
    }
    return out;
}
"
        )
    };
}
pub(crate) use placing_wgsl;

/// Whether the lists place alike, number by number (-0 is not 0): at once where they are one list.
pub(crate) fn same(a: &Value, b: &Value) -> bool {
    let bits = |i: &Instance| i.m.map(|row| row.map(f32::to_bits));
    std::sync::Arc::ptr_eq(a, b) || a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| bits(a) == bits(b))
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

/// Instances placing cells on cells: the axes in any order, each turned round or not, shifted by
/// whole cells. What touches on the cell grid touches so placed.
pub(crate) const WHOLE: mr_core::Region = mr_core::Region {
    name: "whole",
    ty: std::any::TypeId::of::<Value>,
    takes: mr_core::Takes::Nothing,
    test: |v, _| {
        let unit = |v: [f32; 3]| v.iter().filter(|x| x.abs() == 1.0).count() == 1 && v.iter().filter(|x| **x == 0.0).count() == 2;
        let on = |i: &Instance| (0..3).all(|a| unit([i.m[a][0], i.m[a][1], i.m[a][2]]) && unit([0, 1, 2].map(|r| i.m[r][a])) && i.m[a][3] == i.m[a][3].floor());
        v.downcast_ref::<Value>().is_some_and(|l| l.iter().all(on))
    },
};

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
    const GENERATORS: &'static [&'static str] = &["picked_instances", "random_instances"];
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
