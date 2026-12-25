//! Known answers, derived by hand from a look given here (not any world's): a query answering only
//! bounce rays (t up to 8) from points at x < 1, each with a hit at t = 0 in cell (0, 0, 3), so the
//! bounce brings the same whatever direction is drawn, in every frame, and its hit point is where
//! the bounce leaves; one light towards +z of strength (0.5, 0.25, 1), its share told by the point.
//! Factors are powers of two and their sums, so every product is exact.
use std::sync::Arc;

use crate::edges::{
    arriving_light::Value,
    camera_data::View,
    light_share::{self, Shares},
    ray_query::{self, Full, Hit, RayQuery},
    the_world::{
        lighting::{lights::{self, Light}, sky::Lights},
        materials::{self, Material, pictures::{self, Textures}},
    },
};
use mr_core::Ray;
use mr_core::known::{Expect, Frame, Known, given};

/// Meets bounce rays from points at x < 1 at once, in cell (0, 0, 3); of a point before z = 4, off
/// a face looking to -z, only those heading to that side; or nothing.
struct Floor {
    /// Whether it is there at all.
    there: bool,
}

const FLOOR: Hit<Full> = ray_query::axis_hit(0.0, [0, 0, 3], [0, 0, 0], 1);

impl RayQuery<Full> for Floor {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        let turned = ray.origin[2] >= 4.0 || ray.dir[2] <= 0.0;
        (self.there && ray.origin[0] < 1.0 && turned && tmax == 8.0).then_some(FLOOR)
    }
}

/// The share of the light at the points a bounce may meet something at: y tells them apart.
struct Told;

impl Shares for Told {
    fn share<const N: usize>(&self, p: [f32; 3], which: usize, _: [u32; 2]) -> [f32; N] {
        let met = which == 0 && (p[2] == 4.0 || p[2] == 4.0 + 1.0 / 1024.0);
        light_share::numbers(if !met { [1024.0; 3] } else if p[1] == 0.5 { [0.0; 3] } else { [0.5, 0.25, 0.75] })
    }
}

const SKY: Lights = Lights { sky: [0.5, 0.25, 0.125], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
const LIGHT: Light = Light::direction([0.0, 0.0, 1.0], [0.5, 0.25, 1.0], 0.0);

/// The answers, a light's share seen per colour where `coloured`.
fn answers_of(coloured: bool) -> Vec<Known> {
    let before = 4.0 - 1.0 / 1024.0;
    // The bounce leaves from z 4 - 1/1024 and meets cell (0, 0, 3) there, nearest its upper z
    // bound: oriented +z, its side's 0.75, so its colour (0.5, 0.25, 1) times that; of the light
    // nothing at y 0.5; at y 0.25 its colour times the strength (0.25, 0.0625, 1) times the share,
    // (0.125, 0.015625, 0.75), or by its one number 0.5 (0.125, 0.03125, 0.5).
    let dark = [0.375, 0.1875, 0.75];
    let lit = if coloured { [0.5, 0.203125, 1.5] } else { [0.5, 0.21875, 1.25] };
    // Of no orientation the direction is not turned: the bounce leaves from z 4 itself, on the
    // cell's upper z bound, so +z again.
    let asked = move |v: &Value, [first, second]: [[f32; 3]; 2]| {
        let back = [0.0, 0.0, -1.0];
        let asked = [
            ([0.5, 0.5, before], back, first), ([0.5, 0.25, before], back, second), ([1.5, 0.5, before], back, SKY.sky),
            ([0.5, 0.5, 4.0], [0.0; 3], first), ([0.5, 0.25, 4.0], [0.0; 3], second),
        ];
        let wrong = |&(p, n, want): &([f32; 3], [f32; 3], [f32; 3])| {
            let got = v.arriving(p, n, [3, 5]);
            (got != want).then(|| format!("at {p:?} facing {n:?}: {got:?}, expected {want:?}"))
        };
        asked.iter().filter_map(wrong).collect()
    };
    let frame = |there: bool, wants: [[f32; 3]; 2]| Frame {
        inputs: vec![
            given(View::EMPTY),
            given(Arc::new(vec![Material { colour: [0.5, 0.25, 1.0] }]) as materials::Value),
            given(SKY),
            given(Arc::new(vec![LIGHT]) as lights::Value),
            given(Arc::new(ray_query::Kept(Floor { there })) as ray_query::Value),
            given(Arc::new(Told) as light_share::Value),
            given(Arc::new(Textures::default()) as pictures::Value),
        ],
        expect: vec![Some(Expect::asked(move |v| asked(v, wants)))],
    };
    let three = |there, wants| [0; 3].map(|_| frame(there, wants)).into();
    vec![
        Known { name: "a bounce meeting a face out of the light and in it, one meeting nothing", at: vec![], frames: three(true, [dark, lit]) },
        Known { name: "every bounce meeting nothing", at: vec![], frames: three(false, [SKY.sky; 2]) },
    ]
}

/// The answers of a node made with every feature.
pub fn answers() -> Vec<Known> {
    answers_of(true)
}

/// Those of a node made without coloured shadows: a share is one number.
#[cfg(test)]
pub fn grey() -> Vec<Known> {
    answers_of(false)
}
