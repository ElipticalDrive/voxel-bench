//! The pictures of the materials' sides shown as one sheet: a row per material (1 at the top),
//! a cell per side in the order of the type (+x, -x, +y, -y, +z, -z), the cells apart by a
//! line of [`GAP`] one pixel wide. Every cell has the size of the widest and of the highest
//! picture (at least 4 by 4, so that the mark of none shows), each picture enlarged to it by
//! the type's nearest texel at the middle of each pixel ([`Pictures::texel`]). A side of none is
//! marked by [`NONE`]: the observer sees the pictures alone, not the materials' flat colours.
//! No materials: one row of sides of none (material 1, past the end, has none).
use crate::image::Rgb;
use mr_core::Vec3;

use super::pictures::Pictures;
use crate::image::Image;

/// A side of no picture: mid grey, its two diagonals dark grey.
pub const NONE: [Vec3; 2] = [[0.5; 3], [0.25; 3]];

/// The lines between the cells.
pub const GAP: Vec3 = [0.0; 3];

/// The size of a cell: the widest and the highest picture, at least 4 by 4.
pub fn cell(p: &Pictures) -> [u32; 2] {
    let most = |i: usize| p.pictures.iter().map(|q| q.size[i]).max().unwrap_or(0).max(4);
    [most(0), most(1)]
}

/// The sheet of `p`.
pub fn sheet(p: &Pictures) -> Image {
    let [cw, ch] = cell(p);
    let rows = p.sides.len().max(1) as u32;
    let (w, h) = (6 * cw + 5, rows * ch + rows - 1);
    let mark = |i: u32, j: u32| NONE[(j == i * ch / cw || j == (cw - 1 - i) * ch / cw) as usize];
    let at = move |x: u32, y: u32| {
        let ([side, row], [i, j]) = ([x / (cw + 1), y / (ch + 1)], [x % (cw + 1), y % (ch + 1)]);
        if i == cw || j == ch {
            return GAP;
        }
        let place = [(i as f32 + 0.5) / cw as f32, (j as f32 + 0.5) / ch as f32];
        let material = u16::try_from(row + 1).unwrap_or(u16::MAX);
        p.texel(material, side as usize, place).unwrap_or_else(|| mark(i, j))
    };
    Image::of(w, h, (0..h).flat_map(|y| (0..w).map(move |x| Rgb(at(x, y)))))
}

/// The pictures in their stored form as a sheet; `extent` is not theirs (they are no grid).
pub fn image(words: &[u32], _extent: [u32; 2]) -> Option<Image> {
    Some(sheet(&Pictures::of(words)))
}
