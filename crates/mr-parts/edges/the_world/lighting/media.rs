//! A world's media, as the world ideally looks, once a frame: a list of any number of media,
//! each a box of space (`lo` to `hi`, each axis; a side of either infinite reaching as far as
//! the world) filled evenly with matter of `density` per unit of distance, which of the light
//! it takes away scatters the share `colour` (per colour component; 1: all of it) towards the
//! eye. The description is data of the world; whether a frame shows it is the feature
//! [`MEDIA`] requested with the view, and a medium node reads it.
use std::sync::Arc;

use mr_core::{ApiType, Category, Difference, Element, Field, Number, Port, Stored, Vec3, measure_of};

pub use crate::featured::MEDIA;

/// One medium: the box it fills, its density and its colour.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Medium {
    /// The box's least corner and its greatest, each axis.
    pub lo: Vec3,
    pub hi: Vec3,
    /// How much of the light it takes away per unit of distance (0: none).
    pub density: f32,
    /// The share of what it takes away it scatters towards the eye, per colour component.
    pub colour: Vec3,
}

impl Medium {
    /// A medium filling all of space.
    pub const fn everywhere(density: f32, colour: Vec3) -> Medium {
        Medium { lo: [f32::NEG_INFINITY; 3], hi: [f32::INFINITY; 3], density, colour }
    }
}

/// What a media edge carries.
pub type Value = Arc<Vec<Medium>>;

/// What WGSL code sees of a medium.
const DECL: &str = "struct Medium { lx: f32, ly: f32, lz: f32, hx: f32, hy: f32, hz: f32, density: f32, r: f32, g: f32, b: f32 }\n";

impl Element for Medium {
    const CATEGORY: Category = Category::new("media list", "One medium: the box it fills, its density and its colour.");
    const WORDS: usize = 10;
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "Medium", decls: DECL }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        let fs = self.lo.iter().chain(&self.hi).chain([&self.density]).chain(&self.colour);
        out.extend(fs.map(|f| f.to_bits()));
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        let f = |i: usize| f32::from_bits(w[i]);
        let v = |i: usize| [f(i), f(i + 1), f(i + 2)];
        Medium { lo: v(0), hi: v(3), density: f(6), colour: v(7) }
    }
    const FIELDS: &'static [Field] = &[
        Field { name: "lx", word: 0, number: Number::F32 },
        Field { name: "ly", word: 1, number: Number::F32 },
        Field { name: "lz", word: 2, number: Number::F32 },
        Field { name: "hx", word: 3, number: Number::F32 },
        Field { name: "hy", word: 4, number: Number::F32 },
        Field { name: "hz", word: 5, number: Number::F32 },
        Field { name: "density", word: 6, number: Number::F32 },
        Field { name: "r", word: 7, number: Number::F32 },
        Field { name: "g", word: 8, number: Number::F32 },
        Field { name: "b", word: 9, number: Number::F32 },
    ];
    /// Per word, its rounding steps (kinds: the box, the density, the colour).
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        let (mut x, mut y) = (vec![], vec![]);
        a.write(&mut x);
        b.write(&mut y);
        (0..Self::WORDS)
            .filter(|&i| x[i] != y[i])
            .map(|i| {
                let kind = match i {
                    0..=5 => "box",
                    6 => "density",
                    _ => "colour",
                };
                Difference { kind, steps: Some(mr_core::math::rounding_steps(f32::from_bits(x[i]), f32::from_bits(y[i]))) }
            })
            .collect()
    });
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    let mut out = vec![];
    v.downcast_ref::<Value>().expect("media").iter().for_each(|m| m.write(&mut out));
    out
}

fn download(words: &[u32], _: Option<mr_core::Value>) -> mr_core::Value {
    let list = words.as_chunks::<{ Medium::WORDS }>().0.iter().map(|w| Medium::read(w)).collect();
    Box::new(Arc::new(list) as Value)
}

/// What a media edge is called and is.
pub const CATEGORY: Category = Category::new("media list", "A world's media: boxes of space filled evenly with matter taking light away and scattering it.");

/// A port carrying media; stored, one `Medium` per item.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name)
        .category(CATEGORY)
        .stored(Stored { types: Medium::TYPES, measure: measure_of::<Medium>(), fields: Medium::FIELDS, ..Stored::new(Medium::WORDS, upload, download) })
}

/// A port reading the world's media (`lighting.media`).
pub fn reading(name: &'static str) -> Port {
    crate::edges::the_world::port(name).reads("lighting.media")
}

/// The media a world stating `W` of its own describes ([`crate::edges::the_world::Own::MEDIA`]),
/// each value.
pub fn feed<W: crate::edges::the_world::Own>(_: &[f64]) -> crate::Feed {
    let mut words = vec![];
    W::MEDIA.iter().for_each(|m| m.write(&mut words));
    Box::new(move || words.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_medium_is_read_back_from_its_stored_form() {
        let m = Medium { lo: [1.0, f32::NEG_INFINITY, 3.0], hi: [4.0, 5.0, f32::INFINITY], density: 0.25, colour: [1.0, 0.5, 0.0] };
        let mut w = vec![];
        m.write(&mut w);
        assert_eq!((w.len(), Medium::read(&w)), (Medium::WORDS, m));
    }
}
