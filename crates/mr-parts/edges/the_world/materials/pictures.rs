//! The textures of the materials' faces, as the world ideally looks, in two layers: one texture
//! map per world, a single picture (width by height texels, each red, green and blue as a
//! material's colour is, rows from the top), and per material (block type) and face of a block
//! (+x, -x, +y, -y, +z, -z, numbered as `crate::side::side` does) its mapping into the map: the
//! texture's number (faces showing the same texture share it) and its rectangle in the map
//! (least column and row, width and height), or none (the material's flat colour there). A
//! material chooses its mapping freely; faces and materials may share a rectangle. The texel at
//! the place `[u, v]` of a face (u across, v down, each from 0 to 1) is the nearest one of its
//! rectangle: column `u` times the width, row `v` times the height, each cut to a whole number
//! and kept inside the rectangle; a rectangle reaching outside the map gives none there.
//! Material `k` (1 and up) has entry `k` - 1; a material past the end has no texture. A reader
//! reads a texture only through the mapping.
//!
//! Textures are data as well as images: besides the mapping of the faces' images, a world may
//! name further mappings into the same map, each a property of its materials described by a
//! texture (a [`Data`]: its name and, per material and face, a mapping as above). A reader asks
//! for one by its name ([`Textures::datum`]); the type knows no property, only names. The texel
//! of a datum is read as an image's is; what its red, green and blue mean is the reader's.
//!
//! Textures exist only with the feature [`TEXTURES`]: a port reading them exists only with it,
//! and an output whose structure feeds none does not use it.
//!
//! The stored form, one word per item (WGSL `PictureWord { w: u32 }`): the number of materials
//! `M`; the table of mappings, per material and face five items: the texture's number plus one
//! (0: none), the rectangle's least column, least row, width, height; the map: its width, its
//! height, its texels, each three items (the `f32` bits of red, green, blue), rows from the top,
//! each row from the left; then the number of data `D` and per datum its key ([`key`] of its
//! name), its number of materials and its table of mappings as the images' is.
use std::sync::Arc;

use mr_core::{ApiType, Category, ElementPart, Field, Number, Port, Stored, TypePart, Vec3};

use super::Material;

#[cfg(test)]
#[path = "pictures_tests.rs"]
mod tests;

pub use crate::featured::TEXTURES;

/// The name of the texture used as data ([`Textures::datum`]) that refines the share of light
/// a material lets through on a face, by the rule of [`super::transmission`]: red, green and blue
/// each a factor of that colour's share, 0 to 1; a face it maps no texture on is not refined.
pub const TRANSMISSION: &str = "transmission";

/// [`TEXTURES`] as a member of the set of features a node is made with (`crate::featured`):
/// the textures are passed beside the set, by reference.
pub struct Textured;

impl ElementPart for Textured {
    const PART: TypePart = crate::featured::part(TEXTURES);
    type Value = ();
    const NONE: () = ();
}

/// One picture: its size, width by height texels, and its texels, rows from the top. A world's
/// texture map is one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub size: [u32; 2],
    pub texels: Vec<Vec3>,
}

/// The mapping of one face into the map: the texture's number and its rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Face {
    pub id: u32,
    /// The rectangle's least column and row in the map.
    pub at: [u32; 2],
    /// Its width and height in texels.
    pub size: [u32; 2],
}

/// A world's textures: its one map and, per material, per face, the mapping into it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Textures {
    pub map: Picture,
    /// Per material (1 and up at index 0 and up), per face, its mapping, or none.
    pub faces: Vec<[Option<Face>; 6]>,
    /// The mappings of textures used as data, each named ([`Data`]).
    pub data: Vec<Data>,
}

/// A texture of the map used as data: the name a reader asks for, as its [`key`], and per
/// material (1 and up at index 0 and up), per face, its mapping, or none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Data {
    pub key: u32,
    pub faces: Vec<[Option<Face>; 6]>,
}

/// The key of the name of a datum: its bytes hashed (FNV-1a, 32 bits), what the stored form
/// holds in place of the name.
pub const fn key(name: &str) -> u32 {
    let b = name.as_bytes();
    let (mut h, mut i) = (0x811c_9dc5u32, 0);
    while i < b.len() {
        h = (h ^ b[i] as u32).wrapping_mul(0x0100_0193);
        i += 1;
    }
    h
}

/// Per material, per face, a mapping or none.
type Mappings = Vec<[Option<Face>; 6]>;

/// The texel of a face's mapping in `faces` (per material) at `place` in `map`.
fn through(map: &Picture, faces: &[[Option<Face>; 6]], material: u16, side: usize, place: [f32; 2]) -> Option<Vec3> {
    let k = (material as usize).checked_sub(1)?;
    let f = faces.get(k)?[side]?;
    let [w, h] = f.size;
    if w == 0 || h == 0 {
        return None;
    }
    let x = f.at[0].saturating_add(((place[0] * w as f32) as u32).min(w - 1));
    let y = f.at[1].saturating_add(((place[1] * h as f32) as u32).min(h - 1));
    read(map, [x, y])
}

/// The texel `[x, y]` of the map (from its top left), `None` outside it: the one read of the
/// map every mapping ends in (in WGSL `$self.map_texel`, [`texel_wgsl`]).
fn read(map: &Picture, [x, y]: [u32; 2]) -> Option<Vec3> {
    let [mw, mh] = map.size;
    if x >= mw || y >= mh {
        return None;
    }
    map.texels.get((y * mw + x) as usize).copied()
}

fn table(out: &mut Vec<u32>, faces: &[[Option<Face>; 6]]) {
    out.push(faces.len() as u32);
    for f in faces.iter().flatten() {
        out.extend(f.map_or([0; FACE], |f| [f.id + 1, f.at[0], f.at[1], f.size[0], f.size[1]]));
    }
}

/// A table of mappings from its stored form, and the words after it.
fn read_table(w: &[u32]) -> Option<(Mappings, &[u32])> {
    let m = *w.first()? as usize;
    let table = w.get(1..1 + 6 * FACE * m)?;
    let face = |f: &[u32]| (f[0] != 0).then(|| Face { id: f[0] - 1, at: [f[1], f[2]], size: [f[3], f[4]] });
    let faces = table.chunks(6 * FACE).map(|k| std::array::from_fn(|s| face(&k[FACE * s..FACE * (s + 1)]))).collect();
    Some((faces, &w[1 + 6 * FACE * m..]))
}

/// What a pictures edge carries.
pub type Value = Arc<Textures>;

/// Items of the table of mappings per face.
const FACE: usize = 5;

impl Textures {
    /// The textures of `pictures` packed into one map, side by side from the left, their tops
    /// on row 0 (the map as high as the highest, the texels no picture covers black), each
    /// material's face `faces` gives picture `p` mapped to it as texture `p`: what a world
    /// keeping its textures as several pictures makes once, when it is loaded.
    pub fn packed(pictures: &[Picture], faces: &[[Option<u32>; 6]]) -> Textures {
        Textures::packed_with(pictures, faces, &[])
    }

    /// [`Textures::packed`], and per datum named in `data` its mapping as `faces` gives the
    /// images': a picture used as data is packed as any other.
    pub(crate) fn packed_with(pictures: &[Picture], faces: &[[Option<u32>; 6]], data: &[(&str, &[[Option<u32>; 6]])]) -> Textures {
        let mut at = vec![];
        let w = pictures.iter().fold(0, |x, p| {
            at.push(x);
            x + p.size[0]
        });
        let h = pictures.iter().map(|p| p.size[1]).max().unwrap_or(0);
        let mut texels = vec![[0.0; 3]; (w * h) as usize];
        for (p, &x) in pictures.iter().zip(&at) {
            for (i, &t) in p.texels.iter().enumerate().take((p.size[0] * p.size[1]) as usize) {
                let (c, r) = (i as u32 % p.size[0], i as u32 / p.size[0]);
                texels[(r * w + x + c) as usize] = t;
            }
        }
        let face = |p: u32| pictures.get(p as usize).map(|q| Face { id: p, at: [at[p as usize], 0], size: q.size });
        let mapped = |faces: &[[Option<u32>; 6]]| faces.iter().map(|f| f.map(|p| p.and_then(face))).collect();
        Textures {
            map: Picture { size: [w, h], texels },
            faces: mapped(faces),
            data: data.iter().map(|&(name, f)| Data { key: key(name), faces: mapped(f) }).collect(),
        }
    }

    /// The texel of `material` on `side` (0 to 5) at `place`, the nearest one of its rectangle;
    /// `None` where it has no texture there. The same in WGSL: `$self.texel` ([`texel_wgsl`]).
    pub(crate) fn texel(&self, material: u16, side: usize, place: [f32; 2]) -> Option<Vec3> {
        through(&self.map, &self.faces, material, side, place)
    }

    /// The texel of the datum named `name` of `material` on `side` at `place`, read as
    /// [`Textures::texel`] reads an image's; `None` where the world names no such datum or it
    /// maps no texture there.
    pub(crate) fn datum(&self, name: &str, material: u16, side: usize, place: [f32; 2]) -> Option<Vec3> {
        let d = self.data.iter().find(|d| d.key == key(name))?;
        through(&self.map, &d.faces, material, side, place)
    }

    /// Its stored form (see the module).
    pub fn words(&self) -> Vec<u32> {
        let mut out = vec![];
        table(&mut out, &self.faces);
        out.extend(self.map.size);
        out.extend(self.map.texels.iter().flatten().map(|c| c.to_bits()));
        out.push(self.data.len() as u32);
        for d in &self.data {
            out.push(d.key);
            table(&mut out, &d.faces);
        }
        out
    }

    /// From its stored form; too few words: no textures.
    pub fn of(words: &[u32]) -> Textures {
        Textures::read(words).unwrap_or_default()
    }

    fn read(w: &[u32]) -> Option<Textures> {
        let (faces, w) = read_table(w)?;
        let size = [*w.first()?, *w.get(1)?];
        let n = (size[0] as usize).checked_mul(size[1] as usize)?;
        let texels = w.get(2..2 + 3 * n)?.chunks(3).map(|c| [c[0], c[1], c[2]].map(f32::from_bits)).collect();
        let mut rest = w.get(2 + 3 * n..).unwrap_or(&[]);
        let count = rest.first().map_or(0, |&d| d as usize);
        rest = rest.get(1..).unwrap_or(&[]);
        let mut data = vec![];
        for _ in 0..count {
            let key = *rest.first()?;
            let (faces, after) = read_table(&rest[1..])?;
            data.push(Data { key, faces });
            rest = after;
        }
        Some(Textures { map: Picture { size, texels }, faces, data })
    }
}

/// The colour of a surface of `material` (not 0): with textures, the texel at the place on the
/// side `at` gives (asked only with textures) where the material has a texture there, else (and
/// without textures) its flat colour by the list `list` ([`super::colour`]). The shaders' one
/// statement of it; in WGSL `$self.texel` ([`texel_wgsl`]).
#[inline]
pub(crate) fn surface(list: &[Material], pics: Option<&Textures>, material: u16, at: impl FnOnce() -> (usize, [f32; 2])) -> Vec3 {
    let flat = || super::colour(list, material);
    match pics {
        Some(p) => {
            let (side, place) = at();
            p.texel(material, side, place).unwrap_or_else(flat)
        }
        None => flat(),
    }
}

/// A world whose textures are the same every value: what [`feed`] needs of it.
pub trait Pictured {
    /// The world's textures, made in code.
    fn pictures() -> Textures;
}

/// The textures of a [`Pictured`] world, each value.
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
pub(crate) fn decoded(bytes: &[u8]) -> Result<Picture, String> {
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
        $crate::edges::the_world::materials::pictures::file($name, include_bytes!(concat!("pictures/", $name)))
    };
}
pub(crate) use picture_file;

/// The same as [`Textures::texel`] in WGSL, for `concat!` into a shader's WGSL (inside `$with
/// textures`), its textures on the port `pictures`: `$self.texel(m, side, place, c)` the texel
/// of material `m` on `side` at `place` through its mapping, or `c` where it has no texture there;
/// `$self.map_texel(x, y, c)` the texel `[x, y]` of the map, `c` outside it (the one read of the
/// map, which the mapping ends in).
macro_rules! texel_wgsl {
    () => {
        "fn $self.texel(m: u32, side: u32, place: vec2<f32>, c: vec3<f32>) -> vec3<f32> {
    if ($count.pictures == 0u) { return c; }
    let count = $any.pictures(0u).w;
    if (m == 0u || m > count) { return c; }
    let f = 1u + 5u * (6u * (m - 1u) + side);
    if ($any.pictures(f).w == 0u) { return c; }
    let w = $any.pictures(f + 3u).w;
    let h = $any.pictures(f + 4u).w;
    if (w == 0u || h == 0u) { return c; }
    let x = $any.pictures(f + 1u).w + min(u32(place.x * f32(w)), w - 1u);
    let y = $any.pictures(f + 2u).w + min(u32(place.y * f32(h)), h - 1u);
    return $self.map_texel(x, y, c);
}
fn $self.map_texel(x: u32, y: u32, c: vec3<f32>) -> vec3<f32> {
    let map = 1u + 30u * $any.pictures(0u).w;
    let mw = $any.pictures(map).w;
    if (x >= mw || y >= $any.pictures(map + 1u).w) { return c; }
    let t = map + 2u + 3u * (y * mw + x);
    return vec3<f32>(bitcast<f32>($any.pictures(t).w), bitcast<f32>($any.pictures(t + 1u).w), bitcast<f32>($any.pictures(t + 2u).w));
}
"
    };
}
pub(crate) use texel_wgsl;

const TYPES: &[ApiType] = &[ApiType { api: "wgsl", name: "PictureWord", decls: "struct PictureWord { w: u32 }\n" }];

/// The one word of an item (what it means is stated by its place in the list).
const FIELDS: &[Field] = &[Field { name: "w", word: 0, number: Number::U32 }];

/// Textures use textures where a face is mapped, and transparency where a face is mapped a
/// texture refining the light let through ([`TRANSMISSION`]).
pub(crate) fn uses() -> crate::Uses {
    let features = |words: &[u32]| -> Vec<&'static str> {
        let t = Textures::of(words);
        let mapped = |faces: &[[Option<Face>; 6]]| faces.iter().flatten().any(Option::is_some);
        let through = t.data.iter().any(|d| d.key == key(TRANSMISSION) && mapped(&d.faces));
        let pictured = mapped(&t.faces).then_some(TEXTURES.name);
        pictured.into_iter().chain(through.then_some(crate::featured::TRANSPARENCY.name)).collect()
    };
    crate::Uses { ty: port("").ty, features }
}

/// A port carrying a world's textures, whatever the features (a reader taking them only with
/// [`TEXTURES`] states so on its own port, optional: left unconnected, the structure does not use
/// textures); stored, one word per item; its WGSL readers given `ray_query_side`.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name).category(Category::new(
        "pictures",
        "The world's one texture map and, per block type and face, the texture's number and its rectangle in the map.",
    ))
        .stored(Stored { types: TYPES, fields: FIELDS, ..Stored::new(1, upload, download) })
        .code("wgsl", crate::side::WGSL)
}

fn upload(v: &mr_core::Value) -> Vec<u32> {
    v.downcast_ref::<Value>().expect("pictures").words()
}

fn download(words: &[u32], _: Option<mr_core::Value>, _: u32) -> mr_core::Value {
    Box::new(Arc::new(Textures::of(words)) as Value)
}
