//! The textures of the materials' faces, as the world ideally looks, in two layers: one texture
//! map per world, a single picture (width by height texels, each red, green and blue as a
//! material's colour is, rows from the top), and per material (block type) and face of a block
//! (+x, -x, +y, -y, +z, -z, numbered as `crate::side::side` does) its mapping into the map: the
//! texture's number (faces showing the same texture share it) and the coordinates of the face's
//! four corners in that texture, or none (the material's flat colour there). Each texture has
//! its rectangle in the map (least column and row, width and height), kept once by its number;
//! coordinates are in the texture's own units, `[0, 0]` its top left and `[1, 1]` its bottom
//! right. The corners are in the order of [`SQUARE`]: the face's top left, top right, bottom
//! right and bottom left, as it is seen from outside. A material chooses its mapping freely;
//! faces and materials may share a texture.
//!
//! Without the feature [`FRACTIONAL_COORDINATES`] a face shows its texture once, whole: its
//! corners' coordinates count as the nearest of the eight ways the unit square lies on itself,
//! four turns and their mirrorings ([`Face::of`]), so coordinates are how a picture is turned
//! and mirrored. That way is found once, when a mapping is made, and kept beside the
//! coordinates; a read only swaps and flips the place.
//!
//! With the feature a place of a face has the coordinates between those its corners state, the
//! face taken as the two triangles a mesh made of blocks has for it (`triangles::rectangle`), so
//! the two show the same: over each triangle they go evenly ([`Face::between`]). A picture repeats
//! past its edges: a coordinate below 0 or above 1 counts as its part past the whole number below
//! it. A mapping is read by one value saying whether the feature is on ([`Shown`]).
//!
//! The texel at the place `[u, v]` of a face (u across, v down, each from 0 to 1) is, at the
//! coordinates it takes there, the nearest one of the texture's rectangle: column `u` times the
//! width, row `v` times the height, each cut to a whole number and kept inside the rectangle; a
//! rectangle reaching outside the map gives none there, a number no rectangle is kept for none
//! at all. Material `k` (1 and up) has entry `k` - 1; a material past the end has no texture. A
//! reader reads a texture only through the mapping.
//!
//! Textures are data as well as images: besides the mapping of the faces' images, a world may
//! name further mappings into the same map, each a property of its materials described by a
//! texture (a [`Data`]: its name and, per material and face, a mapping as above). A reader asks
//! for one by its name ([`Shown::datum`]); the type knows no property, only names. The texel
//! of a datum is read as an image's is; what its red, green and blue mean is the reader's.
//!
//! Textures exist only with the feature [`TEXTURES`]: a port reading them exists only with it,
//! and an output whose structure feeds none does not use it.
//!
//! The stored form, one word per item (WGSL `PictureWord { w: u32 }`): the number of materials
//! `M`; the table of mappings, per material and face ten items: the texture's number plus one
//! (0: none, the others 0 too), the way its whole picture lies (bit 0: u and v swapped, then bit
//! 1: u flipped, bit 2: v flipped), the `f32` bits of its corners' coordinates (u, v of each);
//! the number of textures `T` and per texture its rectangle's least column, least row, width,
//! height; the map: its width, its height, its texels, each three items (the `f32` bits of red,
//! green, blue), rows from the top, each row from the left; then the number of data `D` and per
//! datum its key ([`key`] of its name), its number of materials and its table of mappings as the
//! images' is.
use std::sync::Arc;

use mr_core::{ApiType, Category, ElementPart, Field, Number, Port, Stored, TypePart, Vec3};

use super::Material;

#[cfg(test)]
#[path = "pictures_tests.rs"]
mod tests;

pub(crate) use crate::featured::FRACTIONAL_COORDINATES;
pub use crate::featured::TEXTURES;

/// The name of the texture used as data ([`Shown::datum`]) that refines the share of light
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

/// [`FRACTIONAL_COORDINATES`] as a member of the set of features a node is made with
/// (`crate::featured`).
pub struct Fractional;

impl ElementPart for Fractional {
    const PART: TypePart = crate::featured::part(FRACTIONAL_COORDINATES);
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

/// The rectangle of one texture in the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    /// Its least column and row in the map.
    pub at: [u32; 2],
    /// Its width and height in texels.
    pub size: [u32; 2],
}

/// The unit square: the corners of a face, in their order, as places on it, and the coordinates
/// of a face stating none.
pub(crate) const SQUARE: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

/// The mapping of one face: the texture's number and its corners' coordinates in the texture
/// (in the order of [`SQUARE`]), made by [`Face::of`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    id: u32,
    corners: [[f32; 2]; 4],
    /// The way the whole picture lies on the face ([`turned`]), found from the corners.
    turn: u32,
}

/// The sides (bit `s` side `s`: -x, -y and +z) whose two triangles meet along the line from the
/// face's top right to its bottom left; of the others it goes from the top left to the bottom
/// right (`triangles::rectangle` cuts each side along one diagonal of its axes).
const OTHERWISE: usize = 0b01_1010;

/// The coordinate `x` of a picture repeating past its edges, 0 and 1: as it is between them, else
/// its part past the whole number below it.
#[inline]
fn repeated(x: f32) -> f32 {
    if (0.0..=1.0).contains(&x) { x } else { x - x.floor() }
}

/// The place `[u, v]` taken by `turn`, one of the eight ways the unit square lies on itself:
/// with bit 0 u and v are swapped, then with bit 1 u is flipped and with bit 2 v (0: as it is).
#[inline]
pub(crate) fn turned(turn: u32, [u, v]: [f32; 2]) -> [f32; 2] {
    let [u, v] = if turn & 1 != 0 { [v, u] } else { [u, v] };
    [if turn & 2 != 0 { 1.0 - u } else { u }, if turn & 4 != 0 { 1.0 - v } else { v }]
}

/// The way ([`turned`]) whose corners lie nearest `corners`: the least sum of the squared
/// distances, of equal ones the first. The squares of the eight ways' corners sum to the same,
/// so the least distance is the greatest sum of products; taken about the square's middle, where
/// the coordinates lie and how large they are changes no choice.
fn nearest_whole(corners: &[[f32; 2]; 4]) -> u32 {
    let along = |turn| -> f64 {
        let products = |(p, c): (&[f32; 2], &[f32; 2])| {
            let q = turned(turn, *p);
            f64::from(q[0] - 0.5) * f64::from(c[0]) + f64::from(q[1] - 0.5) * f64::from(c[1])
        };
        SQUARE.iter().zip(corners).map(products).sum()
    };
    (1..8).fold(0, |best, turn| if along(turn) > along(best) { turn } else { best })
}

impl Face {
    /// Texture `id` over a face whose corners have the coordinates `corners`, in the order of
    /// [`SQUARE`]: shown once, whole, lying the nearest way ([`nearest_whole`]).
    pub fn of(id: u32, corners: [[f32; 2]; 4]) -> Face {
        Face { id, corners, turn: nearest_whole(&corners) }
    }

    /// The texture's number.
    #[inline]
    pub fn id(&self) -> u32 {
        self.id
    }

    /// Whether its corners cover the picture once, whole: shown the same with and without
    /// [`FRACTIONAL_COORDINATES`].
    fn is_whole(&self) -> bool {
        self.corners == SQUARE.map(|p| turned(self.turn, p))
    }

    /// The coordinates between those of its corners at the place `[u, v]` of the face, on `side`:
    /// the triangle of the two the place lies in ([`OTHERWISE`]) has one edge across the face and
    /// one down it, whose steps `u` and `v` count. In `f32`, exactly the place where the corners are
    /// the unit square's; the same in WGSL: `$self.coordinates` ([`texel_wgsl`]).
    #[inline]
    fn between(&self, side: usize, place: [f32; 2]) -> [f32; 2] {
        let [a, b, c, d] = self.corners;
        let (along, down) = self.steps(side, place);
        let [u, v] = place;
        let from = |i: usize| if OTHERWISE >> side & 1 != 0 && !top(side, place) { b[i] + d[i] - c[i] } else { a[i] };
        [0, 1].map(|i| from(i) + u * along[i] + v * down[i])
    }

    /// How far the coordinates go across the face and down it, over the one of its two triangles
    /// the place lies in ([`Face::between`]).
    #[inline]
    fn steps(&self, side: usize, place: [f32; 2]) -> ([f32; 2], [f32; 2]) {
        let [a, b, c, d] = self.corners;
        let top = top(side, place);
        let less = |p: [f32; 2], q: [f32; 2]| [p[0] - q[0], p[1] - q[1]];
        let along = if top { less(b, a) } else { less(c, d) };
        let down = if top != (OTHERWISE >> side & 1 != 0) { less(c, b) } else { less(d, a) };
        (along, down)
    }

    /// The coordinates in the texture at `place` of the face, its picture shown whole.
    #[inline]
    pub fn coordinates(&self, place: [f32; 2]) -> [f32; 2] {
        turned(self.turn, place)
    }

    /// How many texels of a texture of `size` lie across the face and down it.
    pub fn across(&self, [w, h]: [u32; 2]) -> [u32; 2] {
        if self.turn & 1 != 0 { [h, w] } else { [w, h] }
    }
}

/// Whether `[u, v]` on `side` lies in the first of the face's two triangles ([`OTHERWISE`]), the
/// one with the face's upper edge.
#[inline]
fn top(side: usize, [u, v]: [f32; 2]) -> bool {
    if OTHERWISE >> side & 1 != 0 { u + v <= 1.0 } else { u >= v }
}

/// A world's textures: its one map, where in it each lies and, per material, per face, the
/// mapping to one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Textures {
    pub map: Picture,
    /// Per texture, by its number, its rectangle in the map.
    pub rects: Vec<Rect>,
    /// Per material (1 and up at index 0 and up), per face, its mapping, or none.
    pub faces: Vec<[Option<Face>; 6]>,
    /// The mappings of textures used as data, each named ([`Data`]).
    pub data: Vec<Data>,
}

/// A world's textures as a node shows them: with [`FRACTIONAL_COORDINATES`] or without. The one
/// read of a mapping, whoever reads it.
#[derive(Clone, Copy, Debug)]
pub struct Shown<'a> {
    textures: &'a Textures,
    fractional: bool,
}

impl<'a> Shown<'a> {
    /// `textures`, their faces' coordinates as stated where `fractional`, else each picture whole.
    #[inline]
    pub(crate) fn of(textures: &'a Textures, fractional: bool) -> Shown<'a> {
        Shown { textures, fractional }
    }

    /// The textures themselves.
    #[inline]
    pub(crate) fn textures(&self) -> &'a Textures {
        self.textures
    }

    /// The coordinates in its texture, each 0 to 1, that `f` has at `place` on `side`.
    #[inline]
    pub(crate) fn coordinates(&self, f: &Face, side: usize, place: [f32; 2]) -> [f32; 2] {
        if self.fractional { f.between(side, place).map(repeated) } else { f.coordinates(place) }
    }

    /// The coordinates of the corner at `place` (one of [`SQUARE`]) of `side` of `material`, as
    /// stated (not repeated: they may lie past the picture's edge) or of the picture whole, and its
    /// texture's number: what a mesh made of blocks holds; `None` where it has no texture.
    pub(crate) fn corner(&self, material: u16, side: usize, place: [f32; 2]) -> Option<([f32; 2], u32)> {
        let (f, _) = self.textures.mapped(material, side)?;
        let k = SQUARE.iter().position(|c| *c == place).expect("a corner of the face");
        Some((if self.fractional { f.corners[k] } else { f.coordinates(place) }, f.id))
    }

    /// How far the coordinates of `f` go at `place` on `side` across the face and down it (its
    /// picture whole: which of the two goes which way, not towards which end).
    pub(crate) fn steps(&self, f: &Face, side: usize, place: [f32; 2]) -> ([f32; 2], [f32; 2]) {
        match (self.fractional, f.turn & 1) {
            (true, _) => f.steps(side, place),
            (false, 0) => ([1.0, 0.0], [0.0, 1.0]),
            (false, _) => ([0.0, 1.0], [1.0, 0.0]),
        }
    }

    /// How many texels of its texture, of size `[w, h]`, `f` shows at `place` on `side` across one
    /// side of a block, of columns and rows the more: with its corners' own coordinates how far they
    /// go there, both ways across the face at once; its picture whole, its larger side.
    #[inline]
    pub(crate) fn texels(&self, f: &Face, side: usize, place: [f32; 2], [w, h]: [u32; 2]) -> f64 {
        if !self.fractional {
            return f64::from(w.max(h));
        }
        let (along, down) = f.steps(side, place);
        let far = |i: usize| (f64::from(along[i]).powi(2) + f64::from(down[i]).powi(2)).sqrt();
        (f64::from(w) * far(0)).max(f64::from(h) * far(1))
    }

    /// The texel mapping `f` shows at `place` on `side`.
    #[inline]
    fn through(&self, f: &Face, side: usize, place: [f32; 2]) -> Option<Vec3> {
        self.read_at(f.id, || self.coordinates(f, side, place))
    }

    /// The coordinates `at` a hit states ([`crate::spot::InPicture`]) kept in the picture: with
    /// fractional coordinates repeated past its edges, else held to them.
    #[inline]
    pub(crate) fn held(&self, at: [f32; 2]) -> [f32; 2] {
        at.map(|x| if self.fractional { repeated(x) } else { x.clamp(0.0, 1.0) })
    }

    /// The texel of texture `number` at the coordinates `at` a hit states ([`Shown::held`]);
    /// `None` where there is none. The same in WGSL: `$self.stated_texel` ([`stated_texel_wgsl`]).
    #[inline]
    pub(crate) fn at(&self, number: u32, at: [f32; 2]) -> Option<Vec3> {
        self.read_at(number, || self.held(at))
    }

    /// The texel of texture `number` at the coordinates `at` gives, each 0 to 1.
    #[inline]
    fn read_at(&self, number: u32, at: impl FnOnce() -> [f32; 2]) -> Option<Vec3> {
        let Rect { at: from, size: [w, h] } = *self.textures.rects.get(number as usize)?;
        if w == 0 || h == 0 {
            return None;
        }
        let [u, v] = at();
        let x = from[0].saturating_add(((u * w as f32) as u32).min(w - 1));
        let y = from[1].saturating_add(((v * h as f32) as u32).min(h - 1));
        read(&self.textures.map, [x, y])
    }

    /// The texel of `material` on `side` (0 to 5) at `place`, the nearest one of its texture;
    /// `None` where it has no texture there. The same in WGSL: `$self.texel` ([`texel_wgsl`]).
    #[inline]
    pub(crate) fn texel(&self, material: u16, side: usize, place: [f32; 2]) -> Option<Vec3> {
        self.through(mapping(&self.textures.faces, material, side)?, side, place)
    }

    /// The texel of the datum named `name` of `material` on `side` at `place`, read as
    /// [`Shown::texel`] reads an image's; `None` where the world names no such datum or it
    /// maps no texture there.
    pub(crate) fn datum(&self, name: &str, material: u16, side: usize, place: [f32; 2]) -> Option<Vec3> {
        let d = self.textures.data.iter().find(|d| d.key == key(name))?;
        self.through(mapping(&d.faces, material, side)?, side, place)
    }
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

/// The mapping of `material` on `side` in `faces` (per material), or none.
fn mapping(faces: &[[Option<Face>; 6]], material: u16, side: usize) -> Option<&Face> {
    faces.get((material as usize).checked_sub(1)?)?[side].as_ref()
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
        out.extend(f.map_or([0; 2], |f| [f.id + 1, f.turn]));
        out.extend(f.map_or([[0; 2]; 4], |f| f.corners.map(|c| c.map(f32::to_bits))).as_flattened());
    }
}

/// A table of mappings from its stored form, and the words after it.
fn read_table(w: &[u32]) -> Option<(Mappings, &[u32])> {
    let m = *w.first()? as usize;
    let table = w.get(1..1 + 6 * FACE * m)?;
    let corners = |f: &[u32]| std::array::from_fn(|c| [f[2 + 2 * c], f[3 + 2 * c]].map(f32::from_bits));
    let face = |f: &[u32]| (f[0] != 0).then(|| Face { id: f[0] - 1, corners: corners(f), turn: f[1] });
    let faces = table.chunks(6 * FACE).map(|k| std::array::from_fn(|s| face(&k[FACE * s..FACE * (s + 1)]))).collect();
    Some((faces, &w[1 + 6 * FACE * m..]))
}

/// What a pictures edge carries.
pub type Value = Arc<Textures>;

/// Items of the table of mappings per face.
const FACE: usize = 10;

impl Textures {
    /// The textures of `pictures` packed into one map, side by side from the left, their tops
    /// on row 0 (the map as high as the highest, the texels no picture covers black), each
    /// material's face `faces` gives picture `p` mapped to it as texture `p`, its corners those
    /// of the picture ([`SQUARE`]): what a world keeping its textures as several pictures makes
    /// once, when it is loaded.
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
        let face = |p: u32| ((p as usize) < pictures.len()).then(|| Face::of(p, SQUARE));
        let mapped = |faces: &[[Option<u32>; 6]]| faces.iter().map(|f| f.map(|p| p.and_then(face))).collect();
        Textures {
            map: Picture { size: [w, h], texels },
            rects: pictures.iter().zip(&at).map(|(p, &x)| Rect { at: [x, 0], size: p.size }).collect(),
            faces: mapped(faces),
            data: data.iter().map(|&(name, f)| Data { key: key(name), faces: mapped(f) }).collect(),
        }
    }

    /// The mapping of the image of `material` on `side` (0 to 5) and its texture's rectangle in
    /// the map; `None` where it has no texture there.
    pub(crate) fn mapped(&self, material: u16, side: usize) -> Option<(&Face, Rect)> {
        let f = mapping(&self.faces, material, side)?;
        Some((f, *self.rects.get(f.id as usize)?))
    }

    /// Its textures each shown whole: as without [`FRACTIONAL_COORDINATES`].
    pub(crate) fn whole(&self) -> Shown<'_> {
        Shown::of(self, false)
    }

    /// The texel of `material` on `side` (0 to 5) at `place`, each picture shown whole
    /// ([`Shown::texel`]).
    pub(crate) fn texel(&self, material: u16, side: usize, place: [f32; 2]) -> Option<Vec3> {
        self.whole().texel(material, side, place)
    }

    /// Its stored form (see the module).
    pub fn words(&self) -> Vec<u32> {
        let mut out = vec![];
        table(&mut out, &self.faces);
        out.push(self.rects.len() as u32);
        out.extend(self.rects.iter().flat_map(|r| [r.at[0], r.at[1], r.size[0], r.size[1]]));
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
        let count = *w.first()? as usize;
        let rects = w.get(1..1 + 4 * count)?.chunks(4).map(|r| Rect { at: [r[0], r[1]], size: [r[2], r[3]] }).collect();
        let w = &w[1 + 4 * count..];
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
        Some(Textures { map: Picture { size, texels }, rects, faces, data })
    }
}

/// The colour of a surface of `material` (not 0): with textures, the texel at the place on the
/// side `at` gives (asked only with textures) where the material has a texture there, else (and
/// without textures) its flat colour by the list `list` ([`super::colour`]). The shaders' one
/// statement of it; in WGSL `$self.texel` ([`texel_wgsl`]).
#[inline]
pub(crate) fn surface(list: &[Material], pics: Option<Shown>, material: u16, at: impl FnOnce() -> (usize, [f32; 2])) -> Vec3 {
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

/// The same as [`Shown::texel`] in WGSL, for `concat!` into a shader's WGSL (inside `$with
/// textures`), its textures on the port `pictures`: `$self.texel(m, side, place, c)` the texel
/// of material `m` on `side` at `place` through its mapping, or `c` where it has no texture there;
/// `$self.texel_through(f, side, place, c)` that through the mapping at item `f`;
/// `$self.map_texel(x, y, c)` the texel `[x, y]` of the map, `c` outside it (the one read of the
/// map, which the mapping ends in); `$self.mapping(m, side)` the item its mapping begins at (0:
/// none), `$self.rect(id)` the rectangle of the texture of number plus one `id` (column, row,
/// width, height; past the last, all 0) and `$self.coordinates(f, side, place)` the coordinates
/// the mapping at item `f` has at `place` on `side` ([`Shown::coordinates`]: with the feature
/// `fractional_coordinates` those between its corners' own, `$self.stated_corner`, by how far they
/// go across the face and down it there, `$self.face_steps`: [`Face::steps`]).
macro_rules! texel_wgsl {
    () => {
        "fn $self.texel(m: u32, side: u32, place: vec2<f32>, c: vec3<f32>) -> vec3<f32> {
    let f = $self.mapping(m, side);
    if (f == 0u) { return c; }
    return $self.texel_through(f, side, place, c);
}
fn $self.texel_through(f: u32, side: u32, place: vec2<f32>, c: vec3<f32>) -> vec3<f32> {
    let r = $self.rect($any.pictures(f).w);
    if (r.z == 0u || r.w == 0u) { return c; }
    let p = $self.coordinates(f, side, place);
    let x = r.x + min(u32(p.x * f32(r.z)), r.z - 1u);
    let y = r.y + min(u32(p.y * f32(r.w)), r.w - 1u);
    return $self.map_texel(x, y, c);
}
fn $self.mapping(m: u32, side: u32) -> u32 {
    if ($count.pictures == 0u) { return 0u; }
    if (m == 0u || m > $any.pictures(0u).w) { return 0u; }
    let f = 1u + 10u * (6u * (m - 1u) + side);
    return select(f, 0u, $any.pictures(f).w == 0u);
}
fn $self.rect(id: u32) -> vec4<u32> {
    let rects = 1u + 60u * $any.pictures(0u).w;
    if (id > $any.pictures(rects).w) { return vec4<u32>(0u); }
    let r = rects + 1u + 4u * (id - 1u);
    return vec4<u32>($any.pictures(r).w, $any.pictures(r + 1u).w, $any.pictures(r + 2u).w, $any.pictures(r + 3u).w);
}
$with fractional_coordinates
fn $self.stated_corner(f: u32, k: u32) -> vec2<f32> {
    let i = f + 2u + 2u * k;
    return vec2<f32>(bitcast<f32>($any.pictures(i).w), bitcast<f32>($any.pictures(i + 1u).w));
}
fn $self.face_top(side: u32, place: vec2<f32>) -> bool {
    return select(place.x >= place.y, place.x + place.y <= 1.0, ((26u >> side) & 1u) != 0u);
}
fn $self.face_steps(f: u32, side: u32, place: vec2<f32>) -> vec4<f32> {
    let a = $self.stated_corner(f, 0u);
    let b = $self.stated_corner(f, 1u);
    let c = $self.stated_corner(f, 2u);
    let d = $self.stated_corner(f, 3u);
    let top = $self.face_top(side, place);
    return vec4<f32>(select(c - d, b - a, top), select(d - a, c - b, top != (((26u >> side) & 1u) != 0u)));
}
$end
fn $self.coordinates(f: u32, side: u32, place: vec2<f32>) -> vec2<f32> {
$with fractional_coordinates
    let a = $self.stated_corner(f, 0u);
    let far = $self.stated_corner(f, 1u) + $self.stated_corner(f, 3u) - $self.stated_corner(f, 2u);
    let steps = $self.face_steps(f, side, place);
    let from_ = select(a, far, ((26u >> side) & 1u) != 0u && !$self.face_top(side, place));
    let p = from_ + place.x * steps.xy + place.y * steps.zw;
    return select(p - floor(p), p, (p >= vec2<f32>(0.0)) & (p <= vec2<f32>(1.0)));
$else
    let turn = $any.pictures(f + 1u).w;
    let p = select(place, place.yx, (turn & 1u) != 0u);
    return select(p, vec2<f32>(1.0) - p, vec2<bool>((turn & 2u) != 0u, (turn & 4u) != 0u));
$end
}
fn $self.map_texel(x: u32, y: u32, c: vec3<f32>) -> vec3<f32> {
    let rects = 1u + 60u * $any.pictures(0u).w;
    let map = rects + 1u + 4u * $any.pictures(rects).w;
    let mw = $any.pictures(map).w;
    if (x >= mw || y >= $any.pictures(map + 1u).w) { return c; }
    let t = map + 2u + 3u * (y * mw + x);
    return vec3<f32>(bitcast<f32>($any.pictures(t).w), bitcast<f32>($any.pictures(t + 1u).w), bitcast<f32>($any.pictures(t + 2u).w));
}
"
    };
}
pub(crate) use texel_wgsl;

/// The same as [`Shown::datum`] in WGSL, for `concat!` after [`texel_wgsl!`]: `$self.datum(key, m,
/// side, place, c)` the texel of the datum of the [`key`] `key`, `c` where there is none.
macro_rules! datum_wgsl {
    () => {
        "fn $self.datum(key: u32, m: u32, side: u32, place: vec2<f32>, c: vec3<f32>) -> vec3<f32> {
    if ($count.pictures == 0u || m == 0u) { return c; }
    let rects = 1u + 60u * $any.pictures(0u).w;
    let map = rects + 1u + 4u * $any.pictures(rects).w;
    let data = map + 2u + 3u * $any.pictures(map).w * $any.pictures(map + 1u).w;
    if (data >= $count.pictures) { return c; }
    var at = data + 1u;
    for (var i = 0u; i < $any.pictures(data).w; i++) {
        let materials = $any.pictures(at + 1u).w;
        if ($any.pictures(at).w == key) {
            if (m > materials) { return c; }
            let f = at + 2u + 10u * (6u * (m - 1u) + side);
            if ($any.pictures(f).w == 0u) { return c; }
            return $self.texel_through(f, side, place, c);
        }
        at += 2u + 60u * materials;
    }
    return c;
}
"
    };
}
pub(crate) use datum_wgsl;

/// The same as [`Shown::at`] in WGSL, for `concat!` after [`texel_wgsl!`]: `$self.stated_texel(n,
/// at, c)` the texel of texture `n` at the coordinates `at` a hit states, `c` where there is none;
/// `$self.stated_held(at)` them kept in the picture ([`Shown::held`]).
macro_rules! stated_texel_wgsl {
    () => {
        "fn $self.stated_held(at: vec2<f32>) -> vec2<f32> {
$with fractional_coordinates
    return select(at - floor(at), at, (at >= vec2<f32>(0.0)) & (at <= vec2<f32>(1.0)));
$else
    return clamp(at, vec2<f32>(0.0), vec2<f32>(1.0));
$end
}
fn $self.stated_texel(n: u32, at: vec2<f32>, c: vec3<f32>) -> vec3<f32> {
    if ($count.pictures == 0u) { return c; }
    let r = $self.rect(n + 1u);
    if (r.z == 0u || r.w == 0u) { return c; }
    let p = $self.stated_held(at);
    let x = r.x + min(u32(p.x * f32(r.z)), r.z - 1u);
    let y = r.y + min(u32(p.y * f32(r.w)), r.w - 1u);
    return $self.map_texel(x, y, c);
}
"
    };
}
pub(crate) use stated_texel_wgsl;

const TYPES: &[ApiType] = &[ApiType { api: "wgsl", name: "PictureWord", decls: "struct PictureWord { w: u32 }\n" }];

/// The one word of an item (what it means is stated by its place in the list).
const FIELDS: &[Field] = &[Field { name: "w", word: 0, number: Number::U32 }];

/// Textures use textures where a face is mapped, fractional coordinates where a face's corners do
/// not cover its picture once, whole, and transparency where a face is mapped a
/// texture refining the light let through ([`TRANSMISSION`]).
pub(crate) fn uses() -> crate::Uses {
    let features = |words: &[u32]| -> Vec<&'static str> {
        let t = Textures::of(words);
        let mapped = |faces: &[[Option<Face>; 6]]| faces.iter().flatten().any(Option::is_some);
        let through = t.data.iter().any(|d| d.key == key(TRANSMISSION) && mapped(&d.faces));
        let pictured = mapped(&t.faces).then_some(TEXTURES.name);
        let mut faces = t.faces.iter().chain(t.data.iter().flat_map(|d| &d.faces)).flatten().flatten();
        let fractional = faces.any(|f| !f.is_whole()).then_some(FRACTIONAL_COORDINATES.name);
        pictured.into_iter().chain(fractional).chain(through.then_some(crate::featured::TRANSPARENCY.name)).collect()
    };
    crate::Uses { ty: port("").ty, features }
}

/// A port carrying a world's textures, whatever the features (a reader taking them only with
/// [`TEXTURES`] states so on its own port, optional: left unconnected, the structure does not use
/// textures); stored, one word per item; its WGSL readers given `ray_query_side`.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name).category(Category::new(
        "pictures",
        "The world's one texture map, each texture's rectangle in it and, per block type and face, a texture's number and the coordinates of the face's corners in it.",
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
