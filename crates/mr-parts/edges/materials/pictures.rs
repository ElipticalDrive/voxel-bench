//! The pictures on the materials' faces, as the world ideally looks: per material, per side of
//! a block (+x, -x, +y, -y, +z, -z, numbered as `crate::side::side` does) the picture it shows,
//! or none (the material's flat colour there); sides and materials may share a picture. Each
//! picture states its size, width by height texels, each texel red, green and blue as a
//! material's colour is; the texel at the place `[u, v]` of a side (u across, v down, each from 0
//! to 1) is the nearest one: column `u` times the width, row `v` times the height, each cut to a
//! whole number and kept inside the picture. Material `k` (1 and up) has entry `k` - 1; a
//! material past the end has no picture.
//!
//! Pictures exist only with the feature [`TEXTURES`]: a port reading them exists only with it,
//! and an output whose graph feeds no pictures does not use it.
//!
//! The stored form, one word per item (WGSL `PictureWord { w: u32 }`): the number of materials
//! `M`; per material and side, the picture's number plus one (0: none); the number of pictures
//! `P`; per picture its first texel's item, width and height; the texels, each three items (the
//! `f32` bits of red, green, blue), a picture's rows from the top, each row from the left.
use std::sync::Arc;

use mr_core::{ApiType, ElementPart, Feature, Field, Number, Port, Stored, TypePart, Vec3};

use super::Material;

#[cfg(test)]
#[path = "pictures_tests.rs"]
mod tests;

/// Textures: a picture on the faces of a block in place of its material's one flat colour.
/// Without it every face shows its material's colour; a port reading pictures exists only with
/// it.
pub const TEXTURES: Feature = Feature {
    name: "textures",
    doc: "a picture on the faces of blocks, the texel at the place hit in place of the material's flat colour; without it: flat colours",
};

/// [`TEXTURES`] as a member of the set of features a node is made with (`crate::featured`):
/// the pictures are passed beside the set, by reference.
pub struct Textured;

impl ElementPart for Textured {
    const PART: TypePart = TypePart { name: TEXTURES.name, doc: TEXTURES.doc, needs: &[] };
    type Value = ();
    const NONE: () = ();
}

/// One picture: its size, width by height texels, and its texels, rows from the top.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub size: [u32; 2],
    pub texels: Vec<Vec3>,
}

/// The pictures of the materials' sides.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pictures {
    /// Per material (1 and up at index 0 and up), per side, the picture's index, or none.
    pub sides: Vec<[Option<u32>; 6]>,
    pub pictures: Vec<Picture>,
}

/// What a pictures edge carries.
pub type Value = Arc<Pictures>;

impl Pictures {
    /// The texel of `material` on `side` (0 to 5) at `place`, the nearest one; `None` where it
    /// has no picture there. The same in WGSL: `$self.texel` ([`texel_wgsl`]).
    pub fn texel(&self, material: u16, side: usize, place: [f32; 2]) -> Option<Vec3> {
        let k = (material as usize).checked_sub(1)?;
        let p = self.pictures.get(self.sides.get(k)?[side]? as usize)?;
        let [w, h] = p.size;
        if w == 0 || h == 0 {
            return None;
        }
        let x = ((place[0] * w as f32) as u32).min(w - 1);
        let y = ((place[1] * h as f32) as u32).min(h - 1);
        p.texels.get((y * w + x) as usize).copied()
    }

    /// Its stored form (see the module).
    pub fn words(&self) -> Vec<u32> {
        let m = self.sides.len();
        let mut out = vec![m as u32];
        out.extend(self.sides.iter().flat_map(|s| s.map(|p| p.map_or(0, |p| p + 1))));
        out.push(self.pictures.len() as u32);
        let mut first = out.len() + 3 * self.pictures.len();
        for p in &self.pictures {
            out.extend([first as u32, p.size[0], p.size[1]]);
            first += 3 * p.texels.len();
        }
        out.extend(self.pictures.iter().flat_map(|p| p.texels.iter().flatten().map(|c| c.to_bits())));
        out
    }

    /// From its stored form; too few words: no pictures.
    pub fn of(words: &[u32]) -> Pictures {
        Pictures::read(words).unwrap_or_default()
    }

    fn read(w: &[u32]) -> Option<Pictures> {
        let m = *w.first()? as usize;
        let side = |i: usize| w.get(i).map(|&p| p.checked_sub(1));
        let sides = (0..m).map(|k| (0..6).map(|s| side(1 + 6 * k + s)).collect::<Option<Vec<_>>>()).collect::<Option<Vec<_>>>()?;
        let at = 1 + 6 * m;
        let count = *w.get(at)? as usize;
        let mut pictures = vec![];
        for p in 0..count {
            let h = w.get(at + 1 + 3 * p..at + 4 + 3 * p)?;
            let (first, size) = (h[0] as usize, [h[1], h[2]]);
            let n = (size[0] * size[1]) as usize;
            let texels = w.get(first..first + 3 * n)?.chunks(3).map(|c| [c[0], c[1], c[2]].map(f32::from_bits)).collect();
            pictures.push(Picture { size, texels });
        }
        Some(Pictures { sides: sides.into_iter().map(|s| [s[0], s[1], s[2], s[3], s[4], s[5]]).collect(), pictures })
    }
}

/// The colour of a surface of `material` (not 0): with pictures, the texel at the place on the
/// side `at` gives (asked only with pictures) where the material has a picture there, else (and
/// without pictures) its flat colour by the list `list` ([`super::colour`]). The shaders' one
/// statement of it; in WGSL `$self.texel` ([`texel_wgsl`]).
#[inline]
pub fn surface(list: &[Material], pics: Option<&Pictures>, material: u16, at: impl FnOnce() -> (usize, [f32; 2])) -> Vec3 {
    let flat = || super::colour(list, material);
    match pics {
        Some(p) => {
            let (side, place) = at();
            p.texel(material, side, place).unwrap_or_else(flat)
        }
        None => flat(),
    }
}

/// A world whose pictures are the same every value: what [`feed`] needs of it.
pub trait Pictured {
    /// The pictures of the materials' sides, made in code.
    fn pictures() -> Pictures;
}

/// The pictures of a [`Pictured`] world, each value.
pub fn feed<P: Pictured>(_: &[f64]) -> crate::Feed {
    let words = P::pictures().words();
    Box::new(move || words.clone())
}

/// A picture from the bytes of a PNG file: its size and texels, rows from the top. Read: 8 bits
/// or fewer per sample, grey, grey with alpha, RGB, RGBA or a palette (of an animation, its first
/// frame). The samples are taken as sRGB whatever the file says of its colour space, and made
/// linear, red, green and blue 0 to 1 for what a white light shows as white, as a material's
/// colour and a picture made in code are; grey is the same in all three. Alpha is dropped: a
/// picture is opaque, a texel its colour however transparent the file has it. Anything else
/// (16 bits per sample, bytes no PNG decoder reads) is an error saying what.
pub fn decoded(bytes: &[u8]) -> Result<Picture, String> {
    let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
    d.set_transformations(png::Transformations::EXPAND);
    let mut r = d.read_info().map_err(|e| format!("not read as PNG: {e}"))?;
    let (ty, depth) = (r.info().color_type, r.info().bit_depth);
    if depth == png::BitDepth::Sixteen {
        return Err(format!("16 bits per sample ({ty:?}): only 8 bits or fewer are read"));
    }
    let n = r.output_color_type().0.samples();
    let mut buf = vec![0; r.output_buffer_size().ok_or("too large to decode")?];
    let f = r.next_frame(&mut buf).map_err(|e| format!("not read as PNG: {e}"))?;
    let linear = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let (w, h) = (f.width as usize, f.height as usize);
    let texels = (0..h)
        .flat_map(|y| (0..w).map(move |x| y * f.line_size + x * n))
        .map(|i| match n {
            1 | 2 => [linear(buf[i]); 3],
            _ => [buf[i], buf[i + 1], buf[i + 2]].map(linear),
        })
        .collect();
    Ok(Picture { size: [f.width, f.height], texels })
}

/// The picture of the PNG file `name` of a world, for [`picture_file`]: [`decoded`], an error
/// stopping with the file's name (the file is the world's own, fixed when it is compiled).
pub fn file(name: &str, bytes: &[u8]) -> Picture {
    decoded(bytes).unwrap_or_else(|e| panic!("the picture file {name}: {e}"))
}

/// `picture_file!("NAME")`: the picture of the PNG file `NAME` in the folder `pictures/` beside
/// the world's `mod.rs` naming it ([`file`]); the file's bytes are part of the compiled world,
/// decoded when the world makes its pictures, so a world reads nothing when it runs.
macro_rules! picture_file {
    ($name:literal) => {
        $crate::edges::materials::pictures::file($name, include_bytes!(concat!("pictures/", $name)))
    };
}
pub(crate) use picture_file;

/// The same as [`Pictures::texel`] in WGSL, for `concat!` into a shader's WGSL (inside `$with
/// textures`), its pictures on the port `pictures`: `$self.texel(m, side, place, c)` the texel
/// of material `m` (not 0) on `side` at `place`, or `c` where it has no picture there.
macro_rules! texel_wgsl {
    () => {
        "fn $self.texel(m: u32, side: u32, place: vec2<f32>, c: vec3<f32>) -> vec3<f32> {
    if ($count.pictures == 0u) { return c; }
    let count = $any.pictures(0u).w;
    if (m > count) { return c; }
    let pic = $any.pictures(1u + 6u * (m - 1u) + side).w;
    if (pic == 0u) { return c; }
    let at = 2u + 6u * count + 3u * (pic - 1u);
    let first = $any.pictures(at).w;
    let w = $any.pictures(at + 1u).w;
    let h = $any.pictures(at + 2u).w;
    if (w == 0u || h == 0u) { return c; }
    let x = min(u32(place.x * f32(w)), w - 1u);
    let y = min(u32(place.y * f32(h)), h - 1u);
    let t = first + 3u * (y * w + x);
    return vec3<f32>(bitcast<f32>($any.pictures(t).w), bitcast<f32>($any.pictures(t + 1u).w), bitcast<f32>($any.pictures(t + 2u).w));
}
"
    };
}
pub(crate) use texel_wgsl;

const TYPES: &[ApiType] = &[ApiType { api: "wgsl", name: "PictureWord", decls: "struct PictureWord { w: u32 }\n" }];

/// The one word of an item (what it means is stated by its place in the list).
const FIELDS: &[Field] = &[Field { name: "w", word: 0, number: Number::U32 }];

/// A port carrying pictures, existing only with [`TEXTURES`] and optional (left unconnected,
/// the graph does not use textures); stored, one word per item; its WGSL readers given
/// `ray_query_side`.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name)
        .stored(Stored { types: TYPES, fields: FIELDS, ..Stored::new(1, upload, download) })
        .code("wgsl", crate::side::WGSL)
        .only_with(TEXTURES)
        .optional()
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    v.downcast_ref::<Value>().expect("pictures").words()
}

fn download(words: &[u32], _: Option<mr_core::Value>) -> mr_core::Value {
    Box::new(Arc::new(Pictures::of(words)) as Value)
}
