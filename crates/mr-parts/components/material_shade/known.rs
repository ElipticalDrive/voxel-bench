//! Known answers, derived by hand from a look given here (not any world's): the sky on a miss;
//! else the colour of the material (material k at index k - 1, past the end the last, none in an
//! empty list: black) times the light of the side the surface looks most towards (+x, -x, +y,
//! -y, +z, -z: its orientation's largest component, of equal ones the first; none: up), each product an f32 one. The factors are powers of two and their sums, so the
//! products are exact. With pictures: where the material has a picture on the side hit, the
//! texel at the place in place of its colour (column u times the width, row v times the height,
//! cut, kept inside), with every feature on at the coordinates its corners state; no pictures (the cases before): the colours.
use std::sync::Arc;

use crate::edges::{
    field::{self, Field},
    the_world::lighting::sky::Lights,
    the_world::materials::{self, Material, levels, pictures::{self, Face, Picture, SQUARE, Textures}},
    ray_query::{Hit, Full, Place},
};
use mr_core::known::{Expect, Frame, Known, given};
use crate::edges::camera_data::View;
use crate::image::Rgb;

fn hit(material: u16, normal: [i8; 3]) -> Hit<Full> {
    oriented(material, normal.map(f32::from))
}

fn oriented(material: u16, n: [f32; 3]) -> Hit<Full> {
    Hit::new(1.0, [0, 0, 0], material).orientation(|| n)
}

const LIGHTS: Lights = Lights { sky: [0.1, 0.2, 0.3], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
const ONE: Rgb = Rgb([0.5, 0.25, 1.0]);
const TWO: Rgb = Rgb([0.75, 0.5, 0.125]);

fn case(name: &'static str, screen: View, hits: Vec<Hit<Full>>, colours: &[Rgb], colours_out: Vec<impl Into<Rgb>>) -> Known {
    let colours_out: Vec<Rgb> = colours_out.into_iter().map(Into::into).collect();
    pictured(name, screen, hits, colours, Textures::default(), colours_out)
}

fn pictured(name: &'static str, screen: View, hits: Vec<Hit<Full>>, colours: &[Rgb], pics: Textures, colours_out: Vec<impl Into<Rgb>>) -> Known {
    let colours_out: Vec<Rgb> = colours_out.into_iter().map(Into::into).collect();
    let hits: Vec<Hit<Full>> = hits;
    let hits = crate::edges::ray_query::laid::of(&hits);
    let list: materials::Value = Arc::new(colours.iter().map(|&colour| Material { colour: *colour }).collect());
    let want: field::Value<Rgb> = Arc::new(Field { values: colours_out });
    Known {
        name,
        at: vec![],
        frames: vec![Frame {
            inputs: vec![
                given(hits),
                given(screen),
                given(list),
                given(LIGHTS),
                given(Arc::new(pics) as pictures::Value),
                given(Arc::new(levels::Levels::default()) as levels::Value),
            ],
            expect: vec![Some(Expect::stored(want))],
        }],
    }
}

/// A hit of `material` facing `n` at the place `p` on its side.
fn placed(material: u16, n: [i8; 3], p: [f32; 2]) -> Hit<Full> {
    hit(material, n).with::<Place>(|| p)
}

const A: Rgb = Rgb([0.5, 0.5, 0.5]);
const B: Rgb = Rgb([1.0, 0.5, 0.25]);
const C: Rgb = Rgb([0.25, 0.75, 1.0]);
const D: Rgb = Rgb([0.0, 0.0, 1.0]);

fn times(c: Rgb, light: f32) -> Rgb {
    Rgb(c.map(|x| x * light))
}

pub fn answers() -> Vec<Known> {
    vec![
        case(
            "sky, every side, no normal, a material past the list",
            View { w: 3, h: 3, ..View::EMPTY },
            vec![
                Hit::MISS,
                hit(1, [0, 1, 0]),
                hit(2, [1, 0, 0]),
                hit(1, [-1, 0, 0]),
                hit(2, [0, -1, 0]),
                hit(1, [0, 0, 1]),
                hit(2, [0, 0, -1]),
                hit(9, [0, 1, 0]),
                hit(1, [0, 0, 0]),
            ],
            &[ONE, TWO],
            vec![
                // A miss: the sky.
                Rgb([0.1, 0.2, 0.3]),
                // Material 1 facing +y: light 1.
                ONE,
                // Material 2 facing +x: 0.5.
                times(TWO, 0.5),
                // Material 1 facing -x: 0.25.
                times(ONE, 0.25),
                // Material 2 facing -y: 0.125.
                times(TWO, 0.125),
                // Material 1 facing +z: 0.75.
                times(ONE, 0.75),
                // Material 2 facing -z: 0.375.
                times(TWO, 0.375),
                // Material 9, past the list of two: the last colour, facing +y.
                TWO,
                // Material 1 with no normal: as facing +y.
                ONE,
            ],
        ),
        // Sloped surfaces: (0.6, -0.8, 0) looks most towards -y (0.125); (0, 0.6, 0.8) towards +z
        // (0.75); (0.6, 0, -0.6), x and z equal, towards the first, +x (0.5).
        case(
            "sloped surfaces: the side looked most towards",
            View { w: 3, h: 1, ..View::EMPTY },
            vec![oriented(1, [0.6, -0.8, 0.0]), oriented(2, [0.0, 0.6, 0.8]), oriented(1, [0.6, 0.0, -0.6])],
            &[ONE, TWO],
            vec![times(ONE, 0.125), times(TWO, 0.75), times(ONE, 0.5)],
        ),
        // No colours: a hit is black, a miss the sky.
        case("an empty list", View { w: 2, h: 1, ..View::EMPTY }, vec![hit(3, [-1, 0, 0]), Hit::MISS], &[], vec![[0.0; 3], [0.1, 0.2, 0.3]]),
        // Material 1 shows on +y a picture of 2 by 2 texels, A B above C D; elsewhere, and
        // material 2 everywhere, the colours.
        pictured(
            "pictures: the texel at the place, the colour without a picture",
            View { w: 5, h: 1, ..View::EMPTY },
            vec![
                placed(1, [0, 1, 0], [0.75, 0.25]),
                placed(1, [0, 1, 0], [0.0, 1.0]),
                placed(1, [1, 0, 0], [0.75, 0.25]),
                placed(2, [0, 1, 0], [0.1, 0.9]),
                placed(1, [0, 1, 0], [0.5, 0.5]),
            ],
            &[ONE, TWO],
            Textures::packed(&[Picture { size: [2, 2], texels: vec![*A, *B, *C, *D] }], &[[None, None, Some(0), None, None, None]]),
            vec![
                // Column 1 of row 0, light 1.
                B,
                // v = 1 kept inside: row 1, column 0.
                C,
                // No picture on +x: the colour, light 0.5.
                times(ONE, 0.5),
                // Material 2 has no picture.
                TWO,
                // The middle: column 1 of row 1.
                D,
            ],
        ),
        // The same picture with corners from 0 to 2 on +y (material 1), four times; from 0.5 to 1
        // on -z (material 2), its bottom right alone; a trapezoid on -y (material 2, cut from its top
        // right to its bottom left), its bottom right corner at the middle of the picture's bottom.
        pictured(
            "pictures: at the coordinates the corners state, repeated past the edge",
            View { w: 6, h: 1, ..View::EMPTY },
            vec![
                placed(1, [0, 1, 0], [0.125, 0.125]),
                placed(1, [0, 1, 0], [0.625, 0.125]),
                placed(1, [0, 1, 0], [0.875, 0.625]),
                placed(2, [0, 0, -1], [0.125, 0.25]),
                placed(2, [0, -1, 0], [0.75, 0.75]),
                placed(2, [0, -1, 0], [0.25, 0.625]),
            ],
            &[ONE, TWO],
            Textures {
                faces: vec![
                    [None, None, Some(Face::of(0, SQUARE.map(|c| c.map(|x| 2.0 * x)))), None, None, None],
                    [
                        None,
                        None,
                        None,
                        Some(Face::of(0, [[0.0, 0.0], [1.0, 0.0], [0.5, 1.0], [0.0, 1.0]])),
                        None,
                        Some(Face::of(0, SQUARE.map(|c| c.map(|x| 0.5 + x / 2.0)))),
                    ],
                ],
                ..Textures::packed(&[Picture { size: [2, 2], texels: vec![*A, *B, *C, *D] }], &[])
            },
            vec![
                // (0.25, 0.25): column 0 of row 0.
                A,
                // (1.25, 0.25), the second across: the same.
                A,
                // (1.75, 1.25): (0.75, 0.25), column 1 of row 0.
                B,
                // (0.5625, 0.625): column 1 of row 1, light 0.375.
                times(D, 0.375),
                // Of the corners (0.5, 1), (1, 0) and (0, 1) the weights 0.5, 0.25 and 0.25: (0.5,
                // 0.75), column 1 of row 1, light 0.125.
                times(D, 0.125),
                // Of (0, 0), (1, 0) and (0, 1) the weights 0.125, 0.25 and 0.625: the place itself,
                // column 0 of row 1.
                times(C, 0.125),
            ],
        ),
    ]
}
