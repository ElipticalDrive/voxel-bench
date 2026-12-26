//! How much light each of a world's materials lets through: a list of plain numbers, material
//! `k` (1 and up) at index `k` - 1, 0 (opaque) to 1 (nothing held back). A material past the end
//! of the list is opaque, so a world saying nothing states the empty list. The world's textures
//! may refine it: where a face maps a texture named [`TRANSMISSION`], what passes there is the
//! number times the texture's share, per colour, so a coloured pane colours the light; anywhere
//! else it is the number, alike for every colour ([`share`], the one statement of it).
//!
//! Read only with the feature [`TRANSPARENCY`], on a port of its own ([`reading`]); it needs no
//! textures.
use mr_core::{ApiType, Category, Element, ElementPart, Field, Number, Port, TypePart};

use super::pictures::{Shown, TRANSMISSION};
use crate::featured::TRANSPARENCY;
use crate::list;

/// [`TRANSPARENCY`] as a member of the set of features a node is made with
/// (`crate::featured`).
pub struct Transparent;

impl ElementPart for Transparent {
    const PART: TypePart = crate::featured::part(TRANSPARENCY);
    type Value = ();
    const NONE: () = ();
}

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
pub type Value = list::Value<Transmission>;

/// The number of `material` (0: none) in `list`, kept within 0 to 1; past it 0.
#[inline]
pub fn number(list: &[Transmission], material: u16) -> f32 {
    (material as usize).checked_sub(1).and_then(|k| list.get(k)).map_or(0.0, |t| t.share.clamp(0.0, 1.0))
}

/// The share of light, per colour, `material` (not 0) lets through: its number in `list`, times
/// the texel of [`TRANSMISSION`] at the place on the side `at` gives (asked only with textures)
/// where the material maps that texture there; the number and the texel each kept within 0 to 1.
#[inline]
pub fn share(list: &[Transmission], pics: Option<Shown>, material: u16, at: impl FnOnce() -> (usize, [f32; 2])) -> [f32; 3] {
    let number = number(list, material);
    let texel = pics.filter(|_| number > 0.0).and_then(|p| {
        let (side, place) = at();
        p.datum(TRANSMISSION, material, side, place)
    });
    texel.map_or([number; 3], |c| c.map(|x| number * x.clamp(0.0, 1.0)))
}

/// The share of light the hit `h` of the port `query`, met along `r`, lets through, one number, in
/// WGSL: [`share`] and the mean of its colours, `fn $self.let_through(r: Ray, h: $type.query) -> f32`,
/// and whether cells of a material let light through, whatever a texture says,
/// `fn $self.clear(material: u32) -> bool`; for a node with the inputs `transmission` and `pictures`
/// and hits holding their orientation, holding `divide_wgsl!`.
macro_rules! let_through_wgsl {
    () => {
        concat!(
            "fn $self.number(material: u32) -> f32 {
    if (material == 0u || material > $count.transmission) { return 0.0; }
    return clamp($any.transmission(material - 1u).share, 0.0, 1.0);
}
fn $self.clear(material: u32) -> bool { return $self.number(material) > 0.0; }
$with textures
",
            $crate::edges::the_world::materials::pictures::texel_wgsl!(),
            $crate::edges::the_world::materials::pictures::datum_wgsl!(),
            "$end
fn $self.let_through(r: Ray, h: $type.query) -> f32 {
    let number = $self.number(h.material);
$with textures
    if (number == 0.0) { return 0.0; }
    let n = vec3<f32>(h.nx, h.ny, h.nz);
    let place = ray_query_place(r, h.t, vec3<i32>(h.cx, h.cy, h.cz), n);
    // The key of the name `transmission`.
    let texel = $self.datum(0x079280e5u, h.material, ray_query_side(n), place, vec3<f32>(1.0));
    let c = number * clamp(texel, vec3<f32>(0.0), vec3<f32>(1.0));
    return $self.divide(c.x + c.y + c.z, 3.0);
$else
    return number;
$end
}
"
        )
    };
}
pub(crate) use let_through_wgsl;

const _: () = assert!(super::pictures::key(TRANSMISSION) == 0x0792_80e5, "the key named in WGSL");

/// A port carrying the list; stored, one number per material.
pub fn port(name: &'static str) -> Port {
    list::port::<Transmission>(name).category(Category::new("transmission list", "The share of light each of a world's materials lets through."))
}

/// A port reading the list (`materials.transmission`), existing only with [`TRANSPARENCY`];
/// left unconnected, its node does not support the feature.
pub(crate) fn reading(name: &'static str) -> Port {
    super::super::port(name).reads("materials.transmission").only_with(TRANSPARENCY).optional()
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
    use super::super::pictures::{Picture, Textures};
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
        assert_eq!(of(Some(pics.whole()), 1, 1), [0.5; 3]);
        assert_eq!(of(Some(pics.whole()), 1, 0), [0.25, 0.125, 0.5]);
        assert_eq!(of(Some(pics.whole()), 2, 0), [0.0; 3]);
        assert_eq!(of(Some(pics.whole()), 3, 0), [0.5, 0.25, 1.0]);
        assert_eq!(of(Some(pics.whole()), 4, 0), [0.0; 3]);
    }

    #[test]
    fn a_number_above_0_uses_transparency() {
        let used = |shares: &[f32]| (uses().features)(&shares.iter().map(|s| s.to_bits()).collect::<Vec<_>>());
        assert!(used(&[]).is_empty() && used(&[0.0, 0.0]).is_empty());
        assert_eq!(used(&[0.0, 0.25]), [TRANSPARENCY.name]);
    }
}
