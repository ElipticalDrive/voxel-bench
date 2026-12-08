//! A world of textured blocks: a row of `size` blocks along x, one cell apart, their materials 1,
//! 2, 3 in turn. Material 1 shows one picture on every side (a 4 by 4 checker), material 2
//! different ones (a 3 by 2 strip on its x sides, the checker on its y sides, four quarters on its
//! z sides), material 3 pictures from files of the world's folder `pictures/` on three sides (a
//! palette's bands on +x, tiles on +y, grey grain on -y) and none on the others (its flat
//! colour). The others are made in code; the files are made again by the test
//! `tests/picture_files.rs` (`MR_MAKE_PICTURES=1`), which states them.
//! Its world changes: first the whole world as changes from an empty one; after that, `edits`
//! cells a value, chosen by `seed` and the value's number. How it ideally looks, the same every
//! value: the colours and pictures of its materials, its lights and sky.
use std::any::TypeId;

use crate::edges::{
    the_world::lighting::sky::{self, Lighting, Lights},
    the_world::materials::{
        self, Coloured,
        pictures::{self, Picture, Pictured, Textures, picture_file},
    },
    the_world::geometry::{self, Change, Edited, Seeded},
};

#[cfg(test)]
mod tests;

/// The row's shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
}

impl Seeded for Shape {
    const SETTINGS: usize = SETTINGS.len();

    fn of(values: &[f64]) -> Shape {
        Shape { size: (values[0] as i32).max(1) }
    }

    /// The blocks at x = 0, 2, 4 ..., materials 1, 2, 3 in turn (no cell of it is chosen by the
    /// seed).
    fn whole(&self, _: u32) -> Vec<Change> {
        (0..self.size).map(|i| Change { cell: [2 * i, 0, 0], material: 1 + (i % 3) as u16 }).collect()
    }

    /// The cube it lies in: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, 2 * self.size)
    }
}

impl Coloured for Shape {
    /// The flat colours of materials 1 to 3 (seen where a material has no picture).
    const COLOURS: &'static [[f32; 3]] = &[[0.6, 0.55, 0.5], [0.45, 0.6, 0.3], [0.3, 0.4, 0.75]];
}

impl Pictured for Shape {
    /// Picture 0: a 4 by 4 checker of white and dark red; 1: a strip 3 wide and 2 high, each
    /// texel its own colour; 2: 2 by 2 quarters, red, green, blue, yellow from the top left.
    /// 3, 4, 5: the files `bands.png`, `tiles.png`, `grain.png`, 16 by 16. Material 1 shows
    /// picture 0 everywhere, material 2 picture 1 on +x and -x, 0 on +y and -y, 2 on +z and -z;
    /// material 3 picture 3 on +x, 4 on +y, 5 on -y, none on -x, +z and -z. The pictures are
    /// packed into the world's one map when it is loaded, each its own texture.
    fn pictures() -> Textures {
        let checker = (0..16).map(|i| if (i % 4 + i / 4) % 2 == 0 { [1.0, 1.0, 1.0] } else { [0.5, 0.1, 0.1] }).collect();
        let strip = (0..6).map(|i| [i as f32 / 5.0, 0.5, 1.0 - i as f32 / 5.0]).collect();
        let quarters = vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 0.0]];
        let pictures = [
            Picture { size: [4, 4], texels: checker },
            Picture { size: [3, 2], texels: strip },
            Picture { size: [2, 2], texels: quarters },
            picture_file!("bands.png"),
            picture_file!("tiles.png"),
            picture_file!("grain.png"),
        ];
        Textures::packed(&pictures, &[
            [Some(0); 6],
            [Some(1), Some(1), Some(0), Some(0), Some(2), Some(2)],
            [Some(3), None, Some(4), Some(5), None, None],
        ])
    }
}

impl Lighting for Shape {
    /// A pale sky; full light from above, less on the sides, little from below.
    const LIGHTS: Lights = Lights { sky: [0.55, 0.7, 0.9], sides: [0.8, 0.7, 1.0, 0.4, 0.9, 0.6] };
}

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[(&str, f64, &str)] = &[
    ("size", 3.0, "blocks in the row (at least 1)"),
    ("edits", 0.0, "cells changed each value after the first"),
    ("seed", 0.0, "which edits"),
];

/// The row of textured blocks as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::lighting::sunlight::day::sunlit(crate::World {
        doc: "A row of size blocks along x, materials 1 to 3 in turn: one picture on every side, different pictures per side, none; then `edits` cells a value. Colours, pictures, a sky and side lights.",
        settings: SETTINGS,
        feeds: vec![
            (TypeId::of::<geometry::Value>(), geometry::feed::<Edited<Shape>>),
            (TypeId::of::<materials::Value>(), materials::feed::<Shape>),
            (TypeId::of::<pictures::Value>(), pictures::feed::<Shape>),
            (TypeId::of::<Lights>(), sky::feed::<Shape>),
        ],
    })
}
