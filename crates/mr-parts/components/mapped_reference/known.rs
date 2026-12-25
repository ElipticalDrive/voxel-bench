//! Known answers, derived by hand. The triangle A (0, 0, -2), B (4, 0, -2), C (0, 4, -2) of
//! edges e1 = (4, 0, 0) and e2 = (0, 4, 0): e1.e1 = e2.e2 = 16, e1.e2 = 0, so a coordinate going
//! up by d1 along e1 and d2 along e2 goes `sqrt((16 d1^2 + 16 d2^2) / 256)` per unit. With the
//! coordinates (0, 0), (1, 0), (0, 1) u has d = (1, 0) and v (0, 1): 1/4 each; a point of weights
//! w1, w2 lies at (w1, w2). A copy scaled by 4 has edges four times as long: 1/16 each. The query asked is a planted one: every ray meets the same hit.
use std::sync::Arc;

use crate::edges::{
    instances::{self, Instance},
    ray_query::{self, Full, Hit, Kept, Mapped, RayQuery, Weights},
    triangles::{self, Coordinates, Cornered, Triangle},
};
use crate::spot::InPicture;
use mr_core::Ray;
use mr_core::known::{Frame, Known, given};

/// Every ray meets this hit.
struct Fixed(Hit<Full>);

impl RayQuery<Full> for Fixed {
    fn cast(&self, _: &Ray, _: f32) -> Option<Hit<Full>> {
        Some(self.0)
    }
}

type Corners = [[f32; 3]; 3];

const T: Corners = [[0.0, 0.0, -2.0], [4.0, 0.0, -2.0], [0.0, 4.0, -2.0]];
const SQUARE: [[f32; 2]; 3] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];

/// A hit of the id `id` on a mesh of the triangle `corners` naming the picture `picture`, a copy of
/// it scaled by each of `scales` (none: in place): it holds `want` beside what it held.
fn case(name: &'static str, corners: Corners, picture: u32, id: u32, scales: &[f32], want: InPicture) -> Known {
    let mesh = Triangle { corners, material: 7, parts: triangles::none() }.with::<Coordinates>(|| Cornered { picture, at: SQUARE });
    let weights = if id == 0 { [0.0; 2] } else { [0.25, 0.5] };
    let hit: Hit<Full> = Hit::new(3.0, [1, 2, -2], 7).orientation(|| [0.0, 0.0, -1.0]).with::<Weights>(|| (weights, id).into());
    let query: ray_query::Value = Arc::new(Kept(Fixed(hit)));
    let ray = Ray { origin: [1.0, 2.0, -5.0], dir: [0.0, 0.0, 1.0] };
    let met = hit.with::<Mapped>(|| want);
    let mesh = triangles::Value::of::<triangles::Full>(&[mesh]);
    let scaled = |s: &f32| Instance { m: std::array::from_fn(|r| std::array::from_fn(|c| if r == c { *s } else { 0.0 })) };
    let copies = (!scales.is_empty()).then(|| -> instances::Value { Arc::new(scales.iter().map(scaled).collect()) });
    let expect = vec![Some(ray_query::answers(vec![(ray, 100.0, Some(met))]))];
    Known { name, at: vec![], frames: vec![Frame { inputs: vec![given(query), given(mesh), copies.and_then(given), None], expect }] }
}

pub fn answers() -> Vec<Known> {
    let there = |stretch| InPicture { picture: 2, at: [0.25, 0.5], stretch };
    let line: Corners = [T[0], T[1], T[1]];
    // e1 = (2, 0, 0), e2 = (0, 0, 4): u goes up by 1 over 2 units, v by 1 over 4.
    let lying: Corners = [[0.0; 3], [2.0, 0.0, 0.0], [0.0, 0.0, 4.0]];
    vec![
        case("a point of a triangle showing texture 0", T, 1, 1, &[], there([0.25; 2])),
        case("a hit on no triangle", T, 1, 0, &[], InPicture::NONE),
        case("a triangle showing no picture", T, 0, 1, &[], InPicture::PLAIN),
        case("the triangle of a second copy, listed after the first's", T, 1, 2, &[], there([0.25; 2])),
        case("the second copy, scaled by 4", T, 1, 2, &[1.0, 4.0], there([0.0625; 2])),
        case("the first of them, in its size", T, 1, 1, &[1.0, 4.0], there([0.25; 2])),
        case("a triangle of no area", line, 1, 1, &[], there([0.0; 2])),
        case("edges of two lengths, in another plane", lying, 1, 1, &[], there([0.5, 0.25])),
    ]
}
