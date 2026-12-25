//! A generator of textures for the checks of components: each frame one of the worlds' textures
//! picked by hand below, for up to 8 materials. `seed` chooses where among them it starts.
use std::sync::Arc;

use crate::edges::the_world::materials::pictures::{self, Data, Face, Picture, Rect, SQUARE, TRANSMISSION, Textures};
use crate::picked;
use mr_core::{Component, FnDecl, Out};

/// A picture of `size` whose texels all differ, from 0 to 1.
fn distinct(size: [u32; 2]) -> Picture {
    let n = size[0] * size[1];
    let texels = (0..n).map(|i| [i as f32 / n as f32, 1.0 - i as f32 / n as f32, (i % 2) as f32]).collect();
    Picture { size, texels }
}

/// The textures, each with why they are there.
fn textures() -> picked::Cases<pictures::Value> {
    // Per material and side the picture `of` gives (material 0 the first, side).
    let faces = |of: fn(u32, u32) -> Option<u32>| -> Vec<[Option<u32>; 6]> { (0..8).map(|m| std::array::from_fn(|s| of(m, s as u32))).collect() };
    let (all, none) = (faces(|_, _| Some(0)), faces(|_, _| None));
    let sizes = [[1, 1], [4, 1], [1, 4], [3, 2], [2, 2], [4, 4]].map(distinct);
    let of_sizes = faces(|m, s| Some((m + s) % 6));
    // Rectangles laid by hand in a map of 4 by 4.
    let laid = [([1, 1], [2, 2]), ([2, 2], [2, 2]), ([3, 0], [3, 2]), ([4, 4], [1, 1]), ([0, 0], [0, 0])];
    let rects = laid.map(|(at, size)| Rect { at, size }).to_vec();
    let one = |id| Some(Face::of(id, SQUARE));
    let sides = [one(0), one(1), one(2), one(3), one(4), None];
    // Corners by hand, of a picture of 3 by 2.
    let of = |id, corners| Some(Face::of(id, corners));
    let turned = [
        of(0, [[1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.0, 0.0]]),
        of(0, [[1.0, 0.0], [0.0, 0.0], [0.0, 1.0], [1.0, 1.0]]),
        of(0, [[0.4, 0.4], [0.2, 0.4], [0.2, 0.2], [0.4, 0.2]]),
        of(0, [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]),
        of(0, [[0.5; 2]; 4]),
        of(1, SQUARE),
    ];
    [
        ("one of 4 by 4 on every side", Textures::packed(&[distinct([4, 4])], &all)),
        ("none at all", Textures::default()),
        ("of every shape, each side another, the light let through by them too", Textures::packed_with(&sizes, &of_sizes, &[(TRANSMISSION, &of_sizes)])),
        ("rectangles that overlap, reach outside the map, lie outside it, have no texel", Textures { map: distinct([4, 4]), rects, faces: vec![sides; 8], data: vec![Data { key: pictures::key(TRANSMISSION), faces: vec![sides; 8] }] }),
        ("one texel for all", Textures::packed(&[distinct([1, 1])], &all)),
        ("the light let through alone, no side's image", Textures::packed_with(&[distinct([2, 2])], &none, &[(TRANSMISSION, &all)])),
        ("turned, mirrored, a part of a picture turned by half, past its edge, corners at one point, a number past the last", Textures { faces: vec![turned; 8], ..Textures::packed(&[distinct([3, 2])], &[]) }),
        ("two materials alone, on every other side", Textures::packed(&[distinct([2, 3])], &faces(|_, s| (s % 2 == 0).then_some(0))[..2])),
    ]
    .map(|(why, t)| (why, Arc::new(t)))
    .to_vec()
}

pub type Is<'s> = crate::nodes::pictures_source::PicturesSource<'s>;

pub fn component() -> Component {
    picked::component(
        "Textures of the materials' faces picked by hand, a world's a frame.",
        crate::edges::the_world::port("pictures").gives("materials.pictures"),
        FnDecl { apis: vec!["scalar"], ..picked::give(Out::Emit) },
        vec![],
        |_| textures(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A check meets them all; each comes back from its stored form; every texel lies from 0 to 1.
    #[test]
    fn a_check_meets_all_the_textures() {
        picked::holds(&textures());
        for (why, t) in textures() {
            assert_eq!(Textures::of(&t.words()), *t, "{why}");
            assert!(t.map.texels.iter().flatten().all(|c| (0.0..=1.0).contains(c)), "{why}");
        }
    }
}
