//! Known answers, derived by hand: sky (0.55, 0.7, 0.9) on a miss; else the colour of the
//! material (1 to 5 from the table, any other grey 0.7) times the light of the side the face
//! looks to (up 1, x 0.8, z 0.65, down 0.45), each product an f32 one. The colours and lights
//! are stated nowhere but in this reference itself (no edge type or document states them), so
//! these cases check the arithmetic and the choice of entry, not the values of the table.
use std::sync::Arc;

use crate::edges::{
    field::{self, Field},
    ray_query::Hit,
};
use mr_core::known::{Expect, Frame, Known, given};
use crate::edges::camera_data::View;
use crate::image::Rgb;

fn hit(material: u16, normal: [i8; 3]) -> Hit {
    Hit { t: 1.0, cell: [0, 0, 0], normal, material }
}

fn case(name: &'static str, screen: View, hits: Vec<Hit>, colours: Vec<Rgb>) -> Known {
    let hits: field::Value<Hit> = Arc::new(Field { values: hits });
    let want: field::Value<Rgb> = Arc::new(Field { values: colours });
    Known { name, frames: vec![Frame { inputs: vec![given(hits), given(screen)], expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    vec![
        case(
            "sky, every light, the grey of an unknown material",
            View { w: 3, h: 2, ..View::EMPTY },
            vec![Hit::MISS, hit(1, [0, 1, 0]), hit(4, [1, 0, 0]), hit(2, [0, -1, 0]), hit(5, [0, 0, -1]), hit(9, [0, 1, 0])],
            vec![
                // A miss: sky.
                [0.55, 0.7, 0.9],
                // Material 1 (0.45, 0.6, 0.3) facing up: light 1.
                [0.45, 0.6, 0.3],
                // Material 4 (0.8, 0.3, 0.25) facing +x: light 0.8.
                [0.8 * 0.8, 0.3 * 0.8, 0.25 * 0.8],
                // Material 2 (0.35, 0.5, 0.25) facing down: light 0.45.
                [0.35 * 0.45, 0.5 * 0.45, 0.25 * 0.45],
                // Material 5 (0.3, 0.4, 0.75) facing -z: light 0.65.
                [0.3 * 0.65, 0.4 * 0.65, 0.75 * 0.65],
                // Material 9, not in the table: grey, facing up.
                [0.7, 0.7, 0.7],
            ],
        ),
        // Material 3 (0.6, 0.55, 0.5) facing -x: light 0.8.
        case("one pixel", View { w: 1, h: 1, ..View::EMPTY }, vec![hit(3, [-1, 0, 0])], vec![[0.6 * 0.8, 0.55 * 0.8, 0.5 * 0.8]]),
    ]
}
