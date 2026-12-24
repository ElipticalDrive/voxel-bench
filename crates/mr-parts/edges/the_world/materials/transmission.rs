//! How much light each of a world's materials lets through: a list of plain numbers, material
//! `k` (1 and up) at index `k` - 1, 0 (opaque) to 1 (nothing held back). A material past the end
//! of the list is opaque, so a world saying nothing states the empty list. The world's textures
//! may refine it: where a face maps a texture named [`TRANSMISSION`], what passes there is the
//! number times the texture's share, per colour, so a coloured pane colours the light; anywhere
//! else it is the number, alike for every colour ([`share`], the one statement of it).
//!
//! Read only with the feature [`TRANSPARENCY`], on a port of its own ([`reading`]); it needs no
//! textures.
use std::sync::Arc;

use mr_core::{ApiType, Category, Element, Field, Number, Port, Stored, measure_of};

use super::pictures::{TRANSMISSION, Textures};
use crate::featured::TRANSPARENCY;

/// The share of light one material lets through, before any texture refines it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transmission {
    pub share: f32,
}

impl Element for Transmission {
    const CATEGORY: Category = Category::new("transmission", "The share of light one material lets through.");
    const WORDS: usize = 1;
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "Transmission", decls: "struct Transmission { share: f32 }\n" }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(self.share.to_bits());
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Transmission { share: f32::from_bits(w[0]) }
    }
    const FIELDS: &'static [Field] = &[Field { name: "share", word: 0, number: Number::F32 }];
}

/// What a transmission edge carries.
pub type Value = Arc<Vec<Transmission>>;

/// The share of light, per colour, `material` (not 0) lets through: its number in `list`, times
/// the texel of [`TRANSMISSION`] at the place on the side `at` gives (asked only with textures)
/// where the material maps that texture there; the number and the texel each kept within 0 to 1.
#[inline]
pub fn share(list: &[Transmission], pics: Option<&Textures>, material: u16, at: impl FnOnce() -> (usize, [f32; 2])) -> [f32; 3] {
    let number = (material as usize).checked_sub(1).and_then(|k| list.get(k)).map_or(0.0, |t| t.share.clamp(0.0, 1.0));
    let texel = pics.filter(|_| number > 0.0).and_then(|p| {
        let (side, place) = at();
        p.datum(TRANSMISSION, material, side, place)
    });
    texel.map_or([number; 3], |c| c.map(|x| number * x.clamp(0.0, 1.0)))
}

/// A port carrying the list; stored, one number per material.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name).category(Category::new("transmission list", "The share of light each of a world's materials lets through.")).stored(Stored {
        types: Transmission::TYPES,
        measure: measure_of::<Transmission>(),
        fields: Transmission::FIELDS,
        ..Stored::new(Transmission::WORDS, upload, download)
    })
}

/// A port reading the list (`materials.transmission`), existing only with [`TRANSPARENCY`];
/// left unconnected, its node does not support the feature.
pub(crate) fn reading(name: &'static str) -> Port {
    super::super::port(name).reads("materials.transmission").only_with(TRANSPARENCY).optional()
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    let mut out = vec![];
    v.downcast_ref::<Value>().expect("transmission").iter().for_each(|t| t.write(&mut out));
    out
}

fn download(words: &[u32], _: Option<mr_core::Value>, _: u32) -> mr_core::Value {
    let list = words.iter().map(|&w| Transmission::read(&[w])).collect();
    Box::new(Arc::new(list) as Value)
}

/// A material letting light through uses transparency.
pub(crate) fn uses() -> crate::Uses {
    let features = |words: &[u32]| words.iter().any(|&w| f32::from_bits(w) > 0.0).then_some(TRANSPARENCY.name).into_iter().collect();
    crate::Uses { ty: port("").ty, features }
}

/// The numbers a world stating `W` of its own gives ([`super::super::Own::TRANSMISSION`]), each
/// value.
pub fn feed<W: super::super::Own>(_: &[f64]) -> crate::Feed {
    let words: Vec<u32> = W::TRANSMISSION.iter().map(|s| s.to_bits()).collect();
    Box::new(move || words.clone())
}

#[cfg(test)]
mod tests {
    use super::super::pictures::Picture;
    use super::*;

    /// The number alone without textures and where no texture is mapped, times the texel where
    /// one is, 0 for a material the list does not reach whatever its texture says; each factor
    /// kept within 0 to 1.
    #[test]
    fn what_passes_is_the_number_times_the_textures_share() {
        let list = [0.5, 0.0, 2.0].map(|share| Transmission { share });
        let texel = Picture { size: [1, 1], texels: vec![[0.5, 0.25, 3.0]] };
        let faces = [[Some(0), None, None, None, None, None]; 4];
        let pics = Textures::packed_with(&[texel], &[], &[(TRANSMISSION, &faces)]);
        let of = |pics, material, side| share(&list, pics, material, || (side, [0.5; 2]));
        assert_eq!(of(None, 1, 0), [0.5; 3]);
        assert_eq!(of(Some(&pics), 1, 1), [0.5; 3]);
        assert_eq!(of(Some(&pics), 1, 0), [0.25, 0.125, 0.5]);
        assert_eq!(of(Some(&pics), 2, 0), [0.0; 3]);
        assert_eq!(of(Some(&pics), 3, 0), [0.5, 0.25, 1.0]);
        assert_eq!(of(Some(&pics), 4, 0), [0.0; 3]);
    }

    #[test]
    fn a_number_above_0_uses_transparency() {
        let used = |shares: &[f32]| (uses().features)(&shares.iter().map(|s| s.to_bits()).collect::<Vec<_>>());
        assert!(used(&[]).is_empty() && used(&[0.0, 0.0]).is_empty());
        assert_eq!(used(&[0.0, 0.25]), [TRANSPARENCY.name]);
    }
}
