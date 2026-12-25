//! A world of panes letting light through around solid blocks: a cube of `size` cells a side of
//! material 1 (solid), wrapped in a shell one cell thick of material 2 (panes). Material 1 shows a
//! 4 by 4 checker on every side; material 2 its flat colour, letting 7/8 of the light
//! through, times what the texture `transmission` of the map says (a 2 by 2 picture: all of the
//! green and a little less of red and blue at the top, less at the bottom).
//! Its world changes: first the whole world as changes from an empty one; after that, `edits` cells a value, chosen by `seed` and the
//! value's number. How it ideally looks, the same every value: the colours and pictures of its
//! materials, its lights and sky.

use mr_core::KnobDecl;

use crate::setting;
use crate::edges::{
    the_world::lighting::sky::{Lighting, Lights},
    the_world::materials::{
        Coloured,
        pictures::{self, Picture, Pictured, Textures},
    },
    the_world::geometry::{self, Change, Edited, Seeded},
};

/// The cube's shape, from the settings' values.
#[derive(Clone, Copy, Debug)]
struct Shape {
    size: i32,
}

impl Seeded for Shape {
    const SETTINGS: usize = SETTINGS.len();

    fn of(values: &[f64]) -> Shape {
        Shape { size: (values[0] as i32).max(1) }
    }

    /// The solid cube at 1 to `size` on each axis, the shell at 0 and `size` + 1 around it (no
    /// cell of it is chosen by the seed).
    fn whole(&self, _: u32) -> Vec<Change> {
        let e = self.size + 1;
        let shell = |c: i32| c == 0 || c == e;
        let cells = (0..=e).flat_map(|x| (0..=e).flat_map(move |y| (0..=e).map(move |z| [x, y, z])));
        cells.map(|c| Change { cell: c, material: if c.iter().copied().any(shell) { 2 } else { 1 } }).collect()
    }

    /// The cube it lies in: its least coordinate on each axis, and its edge.
    fn cube(&self) -> (i32, i32) {
        (0, self.size + 2)
    }
}

impl Coloured for Shape {
    /// The flat colours of materials 1 (seen where it has no picture) and 2.
    const COLOURS: &'static [[f32; 3]] = &[[0.6, 0.55, 0.5], [0.7, 0.85, 0.9]];
}

impl Pictured for Shape {
    /// Picture 0: a 4 by 4 checker of white and dark red, material 1's on every side; 1: the
    /// factor of the light material 2 lets through, 2 by 2, named `transmission` on
    /// every side of it.
    fn pictures() -> Textures {
        let checker = (0..16).map(|i| if (i % 4 + i / 4) % 2 == 0 { [1.0, 1.0, 1.0] } else { [0.5, 0.1, 0.1] }).collect();
        let share = vec![[0.875, 1.0, 0.875], [0.875, 1.0, 0.875], [0.5, 0.75, 0.5], [0.5, 0.75, 0.5]];
        let pictures = [Picture { size: [4, 4], texels: checker }, Picture { size: [2, 2], texels: share }];
        let transmission: &[[Option<u32>; 6]] = &[[None; 6], [Some(1); 6]];
        Textures::packed_with(&pictures, &[[Some(0); 6], [None; 6]], &[(pictures::TRANSMISSION, transmission)])
    }
}

impl Lighting for Shape {
    /// A pale sky; full light from above, less on the sides, little from below.
    const LIGHTS: Lights = Lights { sky: [0.55, 0.7, 0.9], sides: [0.8, 0.7, 1.0, 0.4, 0.9, 0.6] };
}

/// The settings, in the order a feed is given their values: the shape's, then `edits` and
/// `seed`.
const SETTINGS: &[KnobDecl] = &[
    setting::size("size", 2.0, (1.0, 64.0), "the solid cube's edge, in cells (at least 1)"),
    setting::edits("cells changed each value after the first"),
    setting::seed("which edits"),
];

/// The solid cube in its shell of panes as a world the program feeds input nodes with.
pub fn world() -> crate::World {
    crate::edges::the_world::world::<Shape>(
        "A solid cube of size cells a side in a shell of panes letting through 7/8 of the light, less where their texture transmission says so; then `edits` cells a value. Colours, a picture, a sky and side lights.",
        SETTINGS,
    )
}

impl crate::edges::the_world::Own for Shape {
    const SMALL: &'static [(&'static str, f64)] = &[("size", 1.0)];
    const GEOMETRY: crate::NewFeed = geometry::feed::<Edited<Shape>>;
    const PICTURES: Option<crate::NewFeed> = Some(pictures::feed::<Shape>);
    /// Material 1 opaque, material 2 letting 7/8 through.
    const TRANSMISSION: &'static [f32] = &[0.0, 0.875];
}
