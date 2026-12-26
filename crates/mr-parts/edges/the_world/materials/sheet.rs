//! The textures of the materials' faces shown as one sheet: a row per material (1 at the top),
//! a cell per face in the order of the type (+x, -x, +y, -y, +z, -z), the cells apart by a
//! line of [`GAP`] one pixel wide. Every cell has the size of the widest and of the highest
//! texture mapped, each as it lies on its face (at least 4 by 4, so that the mark of none
//! shows), each face's texture enlarged to it through its mapping, turned and mirrored as the
//! face shows it, the type's nearest texel at the middle of each pixel ([`Textures::texel`]), whole whatever its corners' coordinates. A face of none is marked by [`NONE`]: the observer sees the textures
//! alone, not the materials' flat colours.
//! No materials: one row of sides of none (material 1, past the end, has none).
use mr_core::Vec3;

use super::pictures::Textures;
use crate::image::{Rgb, Seen};

/// A side of no picture: mid grey, its two diagonals dark grey.
pub const NONE: [Vec3; 2] = [[0.5; 3], [0.25; 3]];

/// The lines between the cells.
pub(crate) const GAP: Vec3 = [0.0; 3];

/// The size of a cell: the widest and the highest texture mapped, as it lies on its face (one
/// turned by a quarter as wide as the texture is high), at least 4 by 4.
pub fn cell(p: &Textures) -> [u32; 2] {
    let sides = (1..=p.faces.len()).flat_map(|m| (0..6).map(move |s| (u16::try_from(m).unwrap_or(u16::MAX), s)));
    let sizes = sides.filter_map(|(m, s)| p.mapped(m, s)).map(|(f, r)| f.across(r.size));
    sizes.fold([4; 2], |most, size| [most[0].max(size[0]), most[1].max(size[1])])
}

/// The sheet of `p`.
pub(crate) fn sheet(p: Textures) -> Seen<'static> {
    let [cw, ch] = cell(&p);
    let rows = p.faces.len().max(1) as u32;
    let (w, h) = (6 * cw + 5, rows * ch + rows - 1);
    let mark = move |i: u32, j: u32| NONE[(j == i * ch / cw || j == (cw - 1 - i) * ch / cw) as usize];
    let at = move |x: u32, y: u32| {
        let ([side, row], [i, j]) = ([x / (cw + 1), y / (ch + 1)], [x % (cw + 1), y % (ch + 1)]);
        if i == cw || j == ch {
            return GAP;
        }
        let place = [(i as f32 + 0.5) / cw as f32, (j as f32 + 0.5) / ch as f32];
        let material = u16::try_from(row + 1).unwrap_or(u16::MAX);
        p.texel(material, side as usize, place).unwrap_or_else(|| mark(i, j))
    };
    Seen { w, h, colours: Box::new((0..w * h).map(move |k| Rgb(at(k % w, k / w)))) }
}

/// The textures in their stored form as a sheet; `extent` is not theirs (they are no grid).
pub fn seen(words: &[u32], _extent: [u32; 2]) -> Option<Seen<'_>> {
    Some(sheet(Textures::of(words)))
}
