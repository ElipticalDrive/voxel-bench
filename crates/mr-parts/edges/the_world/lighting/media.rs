//! A world's media, as the world ideally looks, once a frame: a list of any number of media,
//! each a participating medium fully described: a box of space (`lo` to `hi`, each axis; a side
//! of either infinite reaching as far as the world), what it takes away of the light per unit
//! of distance per colour channel (`extinction`, thinning with height where `halving` is not 0),
//! which share of that it scatters (`scattering`), with which phase (`anisotropy`), the light it
//! gives of its own (`emission`) and its index of refraction (`ior`). Each field has a value
//! meaning nothing ([`Medium::everywhere`] holds them), so a technique reads only what it uses.
//! The description is data of the world; whether a frame shows it is the feature [`MEDIA`]
//! requested with the view, and a medium node reads it.
use std::sync::Arc;

use mr_core::{ApiType, Category, Difference, Element, Field, Number, Port, Stored, Vec3, measure_of};

pub use crate::featured::MEDIA;

/// A field's value as words: a number, or one per axis or colour channel.
trait Words: Sized {
    fn put(&self, out: &mut Vec<u32>);
    fn get(w: &[u32], at: &mut usize) -> Self;
}

impl Words for f32 {
    fn put(&self, out: &mut Vec<u32>) {
        out.push(self.to_bits());
    }
    fn get(w: &[u32], at: &mut usize) -> Self {
        *at += 1;
        f32::from_bits(w[*at - 1])
    }
}

impl Words for Vec3 {
    fn put(&self, out: &mut Vec<u32>) {
        self.iter().for_each(|f| f.put(out));
    }
    fn get(w: &[u32], at: &mut usize) -> Self {
        [0; 3].map(|_| f32::get(w, at))
    }
}

/// States the fields of [`Medium`] once: each its doc, name, type, value meaning nothing and
/// its words' names; the struct, its WGSL declaration, its word layout and the fields shown are
/// made from it.
macro_rules! medium {
    ($($(#[doc = $doc:literal])* $field:ident: $ty:ty = $none:expr, [$($word:ident),+];)*) => {
        /// One participating medium (the fields: [`medium!`]'s call).
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Medium {
            $($(#[doc = $doc])* pub $field: $ty,)*
        }

        impl Medium {
            /// A medium filling all of space, taking away `extinction` of the light per unit
            /// of distance in each channel and scattering all of it, evenly; nothing else.
            pub const fn everywhere(extinction: f32) -> Medium {
                Medium { $($field: $none,)* }.with_extinction(extinction)
            }
        }

        /// Per word, its name and the field holding it.
        const NAMES: &[(&str, &str)] = &[$($((stringify!($word), stringify!($field)),)+)*];

        /// What WGSL code sees of a medium.
        const DECL: &str = concat!("struct Medium { ", $($(stringify!($word), ": f32, ",)+)* "}\n");

        fn put(m: &Medium, out: &mut Vec<u32>) {
            $(Words::put(&m.$field, out);)*
        }

        fn get(w: &[u32]) -> Medium {
            let mut at = 0;
            Medium { $($field: Words::get(w, &mut at),)* }
        }
    };
}

const INF: f32 = f32::INFINITY;

medium! {
    /// The box's least corner, each axis (nothing: as far as the world reaches).
    lo: Vec3 = [-INF; 3], [lx, ly, lz];
    /// The box's greatest corner, each axis.
    hi: Vec3 = [INF; 3], [hx, hy, hz];
    /// How much of the light it takes away per unit of distance, per colour channel, at the
    /// height `base` (0: none).
    extinction: Vec3 = [0.0; 3], [extinction_r, extinction_g, extinction_b];
    /// The share of what it takes away it scatters (the rest it absorbs), per colour channel
    /// (1: all of it).
    scattering: Vec3 = [1.0; 3], [scattering_r, scattering_g, scattering_b];
    /// The light it gives of its own per unit of distance, per colour channel (0: none).
    emission: Vec3 = [0.0; 3], [emission_r, emission_g, emission_b];
    /// The phase's anisotropy g, -1 to 1: the mean cosine of the angle light is scattered by
    /// (0: evenly in every direction; above 0: mostly forward).
    anisotropy: f32 = 0.0, [anisotropy];
    /// The height over which the extinction halves going up, below `base` doubling the same
    /// way (0: even at every height).
    halving: f32 = 0.0, [halving];
    /// The height the extinction is stated at.
    base: f32 = 0.0, [base];
    /// The index of refraction of the matter (1: light goes straight through its surface).
    ior: f32 = 1.0, [ior];
}

impl Medium {
    /// This medium taking away `e` of the light in each channel.
    pub const fn with_extinction(self, e: f32) -> Medium {
        Medium { extinction: [e; 3], ..self }
    }
}

impl Default for Medium {
    /// Nothing anywhere.
    fn default() -> Self {
        Medium::everywhere(0.0)
    }
}

/// The words of a medium.
const N: usize = NAMES.len();

/// The fields shown, one per word.
const FIELDS: [Field; N] = {
    const BLANK: Field = Field { name: "", word: 0, number: Number::F32 };
    let mut a = [BLANK; N];
    let mut i = 0;
    while i < N {
        a[i] = Field { name: NAMES[i].0, word: i, number: Number::F32 };
        i += 1;
    }
    a
};

impl Element for Medium {
    const CATEGORY: Category = Category::new("media list", "One participating medium: the box it fills, its extinction, scattering, emission and phase per channel, how it thins with height and its index of refraction.");
    const WORDS: usize = N;
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "Medium", decls: DECL }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        put(self, out);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        get(w)
    }
    const FIELDS: &'static [Field] = &FIELDS;
    /// Per word, its rounding steps (kinds: the field holding it).
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        let (mut x, mut y) = (vec![], vec![]);
        a.write(&mut x);
        b.write(&mut y);
        (0..Self::WORDS)
            .filter(|&i| x[i] != y[i])
            .map(|i| {
                let steps = mr_core::math::rounding_steps(f32::from_bits(x[i]), f32::from_bits(y[i]));
                Difference { kind: NAMES[i].1, steps: Some(steps) }
            })
            .collect()
    });
}

/// What a media edge carries.
pub type Value = Arc<Vec<Medium>>;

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
pub const CATEGORY: Category = Category::new("media list", "A world's media: boxes of space filled with matter taking light away, scattering it and giving its own.");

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
        let m = Medium {
            lo: [1.0, f32::NEG_INFINITY, 3.0],
            hi: [4.0, 5.0, f32::INFINITY],
            scattering: [1.0, 0.5, 0.0],
            emission: [0.0, 0.25, 2.0],
            anisotropy: 0.75,
            halving: 8.0,
            base: -1.0,
            ior: 1.33,
            ..Medium::everywhere(0.25)
        };
        let mut w = vec![];
        m.write(&mut w);
        assert_eq!((w.len(), Medium::read(&w)), (Medium::WORDS, m));
    }

    #[test]
    fn every_word_is_declared_and_shown_once() {
        let names: Vec<_> = Medium::FIELDS.iter().map(|f| f.name).collect();
        let declared = DECL.matches(": f32").count();
        assert_eq!((names.len(), declared), (Medium::WORDS, Medium::WORDS));
        assert!(names.iter().enumerate().all(|(i, n)| DECL.contains(&format!(" {n}: f32")) && !names[..i].contains(n)));
    }
}
