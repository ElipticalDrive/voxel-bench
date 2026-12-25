//! The levels of means of a world's textures ([`super::pictures`]): each texture (by its number,
//! its rectangle in the map) followed by its levels, level 1 half its
//! width and height, each next half the last, down to one texel. A texel of a level is the exact
//! mean of the 2 by 2 texels of the level before it at twice its column and row; where the level
//! before has an odd width (height), its last column (row) is averaged alone, so the level is
//! half the size rounded up. Level 0 is the texture itself, read from the map; a texture whose
//! rectangle reaches outside the map has no levels. Made by [`made`], whoever makes them.
//!
//! A surface seen with levels shows, in place of the nearest texel, the nearest texel of the
//! level the ray's footprint chooses ([`level`]): the number of the texture's texels the ray
//! covers across, at the hit, `f` ([`footprint64`], from the hit's part `footprint`, as its camera
//! stated it, and the texels shown there per unit of the world); level `floor(log2 f)` (0 where `f`
//! is 1 or less, as for a ray of zero width), kept to the texture's last level. Level 0 is read as
//! without levels. A block's face shows its whole picture across its side of one unit, or where its
//! corners' coordinates count (fractional) as much of it as they span ([`Shown::texels`]); a hit
//! stating its own place in the map says how far its coordinates go per unit
//! ([`crate::spot::InPicture`]). Of columns and rows the more texels count.
//!
//! Levels exist only with the feature [`MIP_LEVELS`] (read only where textures are): a port
//! reading them exists only with it, and is optional (unconnected: the nearest texel, as
//! without; the feature is then not supported).
//!
//! The stored form, one word per item (WGSL `LevelWord { w: u32 }`): the number of textures
//! `P`; per texture its first level's number in the list of levels and its number of levels
//! (level 0 not counted); the number of levels `L`; per level its first texel's item, width and
//! height; the texels, each three items (the `f32` bits of red, green, blue), rows from the top.
use std::sync::Arc;

use mr_core::{ApiType, Category, ElementPart, Field, Number, Port, Stored, TypePart, Vec3};

use super::pictures::{Picture, Rect, Shown, Textures};
use crate::cone::Cone;
use crate::spot::InPicture;

#[cfg(test)]
#[path = "levels_tests.rs"]
mod tests;

pub use crate::featured::MIP_LEVELS;

/// [`MIP_LEVELS`] as a member of the set of features a node is made with (`crate::featured`):
/// the levels are passed beside the set, by reference.
pub struct Mipped;

impl ElementPart for Mipped {
    const PART: TypePart = crate::featured::part(MIP_LEVELS);
    type Value = ();
    const NONE: () = ();
}

/// The levels of every texture, by its number: of each, levels 1 and up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Levels {
    pub textures: Vec<Vec<Picture>>,
}

/// What a levels edge carries.
pub type Value = Arc<Levels>;

/// The level after `p`: per texel the mean of the 2 by 2 under it, an odd size's last column
/// or row averaged alone.
pub(crate) fn halved(p: &Picture) -> Picture {
    let [w, h] = p.size;
    let size = [w.div_ceil(2), h.div_ceil(2)];
    let texels = (0..size[1])
        .flat_map(|y| (0..size[0]).map(move |x| (x, y)))
        .map(|(x, y)| {
            let xs = 2 * x..(2 * x + 2).min(w);
            let ys = 2 * y..(2 * y + 2).min(h);
            let n = (xs.len() * ys.len()) as f32;
            let mut sum = [0.0f32; 3];
            for yy in ys {
                for xx in xs.clone() {
                    let t = p.texels[(yy * w + xx) as usize];
                    sum = [0, 1, 2].map(|c| sum[c] + t[c]);
                }
            }
            sum.map(|c| c / n)
        })
        .collect();
    Picture { size, texels }
}

/// The levels of a picture: [`halved`] again and again until one texel (an empty picture:
/// none).
pub fn of(p: &Picture) -> Vec<Picture> {
    let mut out: Vec<Picture> = vec![];
    let mut last = p;
    while last.size[0] * last.size[1] > 1 {
        out.push(halved(last));
        last = out.last().expect("pushed");
    }
    out
}

/// The rectangle `r` cut from `map`, or none where it reaches outside it.
fn cut(map: &Picture, r: &Rect) -> Option<Picture> {
    let ([x, y], [w, h]) = (r.at, r.size);
    if x.checked_add(w)? > map.size[0] || y.checked_add(h)? > map.size[1] {
        return None;
    }
    let row = |r: u32| (y + r) * map.size[0] + x;
    let texels = (0..h).flat_map(|r| (row(r)..row(r) + w).map(|i| map.texels.get(i as usize).copied())).collect::<Option<_>>()?;
    Some(Picture { size: [w, h], texels })
}

/// The levels of `textures`: of each texture its rectangle's ([`of`]), by its number.
pub fn made(textures: &Textures) -> Levels {
    Levels { textures: textures.rects.iter().map(|r| cut(&textures.map, r).map_or(vec![], |p| of(&p))).collect() }
}

/// The texel of `p` nearest `place` ([`super::pictures`]), `None` of an empty picture.
pub fn nearest(p: &Picture, place: [f32; 2]) -> Option<Vec3> {
    let [w, h] = p.size;
    if w == 0 || h == 0 {
        return None;
    }
    let x = ((place[0] * w as f32) as u32).min(w - 1);
    let y = ((place[1] * h as f32) as u32).min(h - 1);
    p.texels.get((y * w + x) as usize).copied()
}

/// The number of a picture's texels across a ray covers at a hit: the surface shows `texels` of
/// them per unit of the world; the hit is `t` along a ray of direction `dir`
/// and footprint `cone` on a face of normal `n`. The distance is `t |dir|`, the ray as wide
/// there as its cone says ([`Cone::at`]), and a face aslant stretches it by `|dir| / |dir . n|`
/// along the slope; a cone of zero width covers none. The same in WGSL: `levels_footprint`
/// ([`FOOTPRINT_WGSL`]); in `f64` [`footprint64`].
#[cfg(test)]
pub(crate) fn footprint(texels: f32, t: f32, dir: [f32; 3], n: [f32; 3], cone: Cone) -> f32 {
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    let cos = (dir[0] * n[0] + dir[1] * n[1] + dir[2] * n[2]).abs() / len;
    texels * (cone.width + cone.spread * t * len) / cos.max(1e-6)
}

/// [`footprint`] in `f64` (the references').
pub(crate) fn footprint64(texels: f64, t: f64, dir: [f64; 3], n: [f64; 3], cone: Cone) -> f64 {
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    let cos = (dir[0] * n[0] + dir[1] * n[1] + dir[2] * n[2]).abs() / len;
    texels * cone.at(t * len) / cos.max(1e-6)
}

/// The level a footprint `f` chooses among `count` levels past the picture: `floor(log2 f)`, 0
/// where `f` is 1 or less (or not a number), at most `count`.
pub fn level(f: f64, count: usize) -> usize {
    if f.is_nan() || f <= 1.0 { 0 } else { (f.log2().floor() as usize).min(count) }
}

impl Levels {
    /// The texel of `material` on `side` at `place` seen with the footprint `footprint` (a
    /// function of the texels shown per unit there, [`footprint64`]): the nearest texel of the level it
    /// chooses ([`level`]), level 0 as [`Shown::texel`] reads it; `None` where the material
    /// has no texture there.
    pub(crate) fn texel(&self, shown: Shown, material: u16, side: usize, place: [f32; 2], footprint: impl FnOnce(f64) -> f64) -> Option<Vec3> {
        let (f, r) = shown.textures().mapped(material, side)?;
        let levels = self.textures.get(f.id() as usize).map_or(&[][..], Vec::as_slice);
        match level(footprint(shown.texels(f, side, place, r.size)), levels.len()) {
            0 => shown.texel(material, side, place),
            l => nearest(&levels[l - 1], shown.coordinates(f, side, place)),
        }
    }

    /// The texel at the place `s` a hit states, seen with the footprint `footprint` as
    /// [`Levels::texel`]'s is, the coordinates going `s.stretch` per unit of the world: level 0 as
    /// [`Shown::at`] reads it; `None` where there is no such texture.
    pub(crate) fn at(&self, shown: Shown, number: u32, s: &InPicture, footprint: impl FnOnce(f64) -> f64) -> Option<Vec3> {
        let [w, h] = shown.textures().rects.get(number as usize)?.size;
        let levels = self.textures.get(number as usize).map_or(&[][..], Vec::as_slice);
        let [u, v] = s.stretch.map(f64::from);
        match level(footprint((f64::from(w) * u).max(f64::from(h) * v)), levels.len()) {
            0 => shown.at(number, s.at),
            l => nearest(&levels[l - 1], shown.held(s.at)),
        }
    }

    /// Its stored form (see the module).
    pub fn words(&self) -> Vec<u32> {
        let all: Vec<&Picture> = self.textures.iter().flatten().collect();
        let mut out = vec![self.textures.len() as u32];
        let mut first = 0;
        for p in &self.textures {
            out.extend([first as u32, p.len() as u32]);
            first += p.len();
        }
        out.push(all.len() as u32);
        let mut texel = out.len() + 3 * all.len();
        for p in &all {
            out.extend([texel as u32, p.size[0], p.size[1]]);
            texel += 3 * p.texels.len();
        }
        out.extend(all.iter().flat_map(|p| p.texels.iter().flatten().map(|c| c.to_bits())));
        out
    }

    /// From its stored form; too few words: no levels.
    pub fn of(words: &[u32]) -> Levels {
        Levels::read(words).unwrap_or_default()
    }

    fn read(w: &[u32]) -> Option<Levels> {
        let p = *w.first()? as usize;
        let heads = (0..p).map(|i| Some((*w.get(1 + 2 * i)? as usize, *w.get(2 + 2 * i)? as usize))).collect::<Option<Vec<_>>>()?;
        let at = 1 + 2 * p;
        let count = *w.get(at)? as usize;
        let mut all = vec![];
        for l in 0..count {
            let h = w.get(at + 1 + 3 * l..at + 4 + 3 * l)?;
            let (first, size) = (h[0] as usize, [h[1], h[2]]);
            let n = (size[0] * size[1]) as usize;
            let texels = w.get(first..first + 3 * n)?.chunks(3).map(|c| [c[0], c[1], c[2]].map(f32::from_bits)).collect();
            all.push(Picture { size, texels });
        }
        let textures = heads.into_iter().map(|(f, n)| all.get(f..f + n).map(<[Picture]>::to_vec)).collect::<Option<_>>()?;
        Some(Levels { textures })
    }
}

/// [`footprint`] in WGSL, `levels_footprint(texels, t, dir, n, cone)` (`cone`: width, spread).
const FOOTPRINT_WGSL: &str = "
fn levels_footprint(texels: f32, t: f32, dir: vec3<f32>, n: vec3<f32>, cone: vec2<f32>) -> f32 {
    let len = length(dir);
    let cos = abs(dot(dir, n)) / len;
    return texels * (cone.x + cone.y * t * len) / max(cos, 1e-6);
}
";

const TYPES: &[ApiType] = &[ApiType { api: "wgsl", name: "LevelWord", decls: "struct LevelWord { w: u32 }\n" }];

/// The one word of an item (what it means is stated by its place in the list).
const FIELDS: &[Field] = &[Field { name: "w", word: 0, number: Number::U32 }];

/// A port carrying levels, existing only with [`MIP_LEVELS`] and optional (left unconnected,
/// the nearest texel of the texture itself); stored, one word per item.
pub fn port(name: &'static str) -> Port {
    output(name).only_with(MIP_LEVELS).optional()
}

/// The port carrying levels whatever the features (a node making them gives them so).
pub fn output(name: &'static str) -> Port {
    Port::of::<Value>(name).category(Category::new(
        "picture levels",
        "Each texture's levels of means, each half the size of the one before, down to one texel.",
    ))
        .stored(Stored { types: TYPES, fields: FIELDS, ..Stored::new(1, upload, download) })
        .code("wgsl", FOOTPRINT_WGSL)
        .generators(&["texture_levels"])
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    v.downcast_ref::<Value>().expect("levels").words()
}

fn download(words: &[u32], _: Option<mr_core::Value>, _: u32) -> mr_core::Value {
    Box::new(Arc::new(Levels::of(words)) as Value)
}
