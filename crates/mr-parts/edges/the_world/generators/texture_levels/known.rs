//! Known answers, derived by hand: of a texture 3 by 2 with texels 1 to 6 (rows from the top;
//! each texel v as red v, green 2v, blue 0) the levels 2 by 1 (means 3 and 4.5: the odd last
//! column averaged alone) and 1 by 1 (3.75); of a texture of one texel, none; no textures, no
//! levels. The numbers are halves and quarters, so the means are exact.
use std::sync::Arc;

use crate::edges::the_world::materials::{levels::{self, Levels}, pictures::{self, Picture, Textures}};
use mr_core::known::{Expect, Frame, Known, given};

fn t(v: f32) -> [f32; 3] {
    [v, 2.0 * v, 0.0]
}

fn case(name: &'static str, pictures: Vec<Picture>, want: Vec<Vec<Picture>>) -> Known {
    let faces: Vec<[Option<u32>; 6]> = (0..pictures.len() as u32).map(|p| [Some(p), None, None, None, None, None]).collect();
    let pics: pictures::Value = Arc::new(Textures::packed(&pictures, &faces));
    let want: levels::Value = Arc::new(Levels { textures: want });
    Known { name, at: vec![], frames: vec![Frame { inputs: vec![given(pics)], expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    let six = Picture { size: [3, 2], texels: [1.0, 2.0, 3.0, 4.0, 5.0, 6.0].map(t).to_vec() };
    let one = Picture { size: [1, 1], texels: vec![t(0.5)] };
    vec![
        case("no textures", vec![], vec![]),
        case(
            "a texture of 3 by 2 and one of a texel",
            vec![six, one],
            vec![
                vec![Picture { size: [2, 1], texels: vec![t(3.0), t(4.5)] }, Picture { size: [1, 1], texels: vec![t(3.75)] }],
                vec![],
            ],
        ),
    ]
}
