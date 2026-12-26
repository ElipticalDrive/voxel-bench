//! Known answers, derived by hand from a look given here (not any world's): a query answering only
//! bounce rays (t up to 8) from points at x < 1, each with a hit at t = 0 on cell (0, 0, 3)'s +z, so
//! the bounce brings the same whatever direction is drawn, in every frame, and its hit point is where
//! the bounce leaves; one light towards +z of strength (0.5, 0.25, 1), its share told by the point.
//! Factors are powers of two and their sums, so every product is exact.
use std::sync::Arc;

use crate::edges::{
    arriving_light::Value,
    camera_data::View,
    light_share::{self, Shares},
    ray_query::{self, Exit, Full, Hit, RayQuery},
    the_world::{
        lighting::{lights::{self, Light}, sky::Lights},
        materials::{self, Material, pictures::{self, Textures}, transmission::{self, Transmission}},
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

const FLOOR: Hit<Full> = ray_query::axis_hit(0.0, [0, 0, 3], [0, 0, 1], 1);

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

/// What is met by the rays asked for the truth: nothing; all heading to +x, a wall facing -x; all
/// heading up, a lid 100 away, past the reach of the one ray drawn, facing down.
enum Shape {
    Open,
    Side,
    Lid,
    /// A lid 4 above the origin, facing down, met by rays reaching 8 where at most 60 degrees from
    /// straight up.
    Low,
    /// Water 1 deep over the origin, a ray starting within it, and above it nothing or, 2 above the
    /// origin, a lid facing down.
    Water { lid: bool },
}

impl RayQuery<Full> for Shape {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        let (met, hit) = match self {
            Shape::Water { .. } if ray.dir[1] <= 0.0 => (false, FLOOR),
            Shape::Water { .. } if ray.origin[1] < 1.0 => {
                let within = Hit { material: 2, ..ray_query::axis_hit(0.0, [0; 3], [0; 3], 1) };
                (true, within.with::<Exit>(|| (1.0 - ray.origin[1]) / ray.dir[1]))
            }
            Shape::Water { lid } => (*lid, ray_query::axis_hit((2.0 - ray.origin[1]) / ray.dir[1], [0, 2, 0], [0, -1, 0], 1)),
            Shape::Open => (false, FLOOR),
            Shape::Side => (ray.dir[0] > 0.0, ray_query::axis_hit(0.0, [0; 3], [-1, 0, 0], 1)),
            Shape::Lid => (ray.dir[1] > 0.0, ray_query::axis_hit(100.0, [0, 100, 0], [0, -1, 0], 1)),
            Shape::Low => (ray.dir[1] > 0.0, ray_query::axis_hit(4.0 / ray.dir[1].max(1e-6), [0, 4, 0], [0, -1, 0], 1)),
        };
        (met && hit.t <= tmax).then_some(hit)
    }
}

/// The materials: 1 letting no light through, 2 (water, white) half of it.
fn list() -> materials::Value {
    Arc::new([[0.5, 0.25, 1.0], [1.0; 3]].map(|colour| Material { colour }).to_vec())
}

/// Half of every light, wherever asked.
struct Half;

impl Shares for Half {
    fn share<const N: usize>(&self, _: [f32; 3], _: usize, _: [u32; 2]) -> [f32; N] {
        [0.5; N]
    }
}

/// The one direction's light under the low lid: its mean over 4096 pixels is, within four
/// deviations of so many draws, 3/4 of the lid's light and 1/4 of the sky's, the light of all
/// directions reaching so far. Of directions drawn otherwise dense it is another.
fn low(up: [f32; 3], [lid, sky]: [[f32; 3]; 2]) -> Known {
    let mut known = truly("many bounces under a low lid", || Shape::Low, vec![]);
    for frame in &mut known.frames {
        frame.expect = vec![Some(Expect::asked(move |v: &Value| {
            let sum = (0..4096).map(|i| v.arriving([0.0; 3], up, [i % 64, i / 64])).fold([0.0f64; 3], |s, c| [0, 1, 2].map(|k| s[k] + f64::from(c[k])));
            let wrong = |k: usize| {
                let (a, b) = (f64::from(lid[k]), f64::from(sky[k]));
                let (got, want) = (sum[k] / 4096.0, 0.75 * a + 0.25 * b);
                ((got - want).abs() > 4.0 * 0.433 / 64.0 * (a - b).abs()).then(|| format!("colour {k}: {got} in the mean, expected {want}"))
            };
            (0..3).filter_map(wrong).collect()
        })), None];
    }
    known
}

/// The truth among `shape`, of a surface at the origin facing so, to within 1/128, the same
/// whatever the pixel and in each of three frames.
fn truly(name: &'static str, shape: fn() -> Shape, asked: Vec<([f32; 3], [f32; 3])>) -> Known {
    let frame = |asked: Vec<([f32; 3], [f32; 3])>| Frame {
        inputs: vec![
            given(View::EMPTY),
            given(list()),
            given(SKY),
            given(Arc::new(vec![Light::direction([0.0, -1.0, 0.0], [0.5, 0.25, 1.0], 0.0)]) as lights::Value),
            given(Arc::new(ray_query::Kept(shape())) as ray_query::Value),
            given(Arc::new(Half) as light_share::Value),
            given(Arc::new(Textures::default()) as pictures::Value),
            given(Arc::new([0.0, 0.5].map(|share| Transmission { share }).to_vec()) as transmission::Value),
        ],
        expect: vec![None, Some(Expect::asked(move |v: &Value| {
            let wrong = |&(n, want): &([f32; 3], [f32; 3])| {
                let got = v.arriving([0.0; 3], n, [3, 5]);
                let near = got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1.0 / 128.0) && got == v.arriving([0.0; 3], n, [8, 1]);
                (!near).then(|| format!("facing {n:?}: truly {got:?}, expected {want:?}"))
            };
            asked.iter().filter_map(wrong).collect()
        }))],
    };
    Known { name, at: vec![], frames: (0..3).map(|_| frame(asked.clone())).collect() }
}

/// The lid's light: its colour (0.5, 0.25, 1) times its side's 0.125, plus half the light straight
/// on it, (0.125, 0.03125, 0.5).
const LID: [f32; 3] = [0.1875, 0.0625, 0.625];

/// The truth of a floor under the lid 100 away: the lid's light where it is `met`, else the sky's.
pub fn lid(met: bool) -> Known {
    let above = if met { LID } else { SKY.sky };
    truly("a floor under a lid, truly", || Shape::Lid, vec![([0.0, 1.0, 0.0], above), ([0.0, -1.0, 0.0], SKY.sky)])
}

/// The truth of a bed under water open to the sky, and with a lid above: of the water, of no
/// orientation there, half its colour's light, `half`, and half of what lies behind it.
fn beds() -> [Known; 2] {
    let water = SKY.side([0.0; 3]);
    let through = |behind: [f32; 3]| behind.map(|c| 0.5 * water + 0.5 * c);
    [
        truly("a bed under water open to the sky, truly", || Shape::Water { lid: false }, vec![([0.0, 1.0, 0.0], through(SKY.sky))]),
        truly("a bed under water and a lid, truly", || Shape::Water { lid: true }, vec![([0.0, 1.0, 0.0], through(LID))]),
    ]
}

/// The answers, a light's share seen per colour where `coloured`.
fn answers_of(coloured: bool) -> Vec<Known> {
    let before = 4.0 - 1.0 / 1024.0;
    // The bounce leaves from z 4 - 1/1024 and meets cell (0, 0, 3) there, oriented +z: its side's
    // 0.75, so its colour (0.5, 0.25, 1) times that; of the light nothing at y 0.5; at y 0.25 its
    // colour times the strength (0.25, 0.0625, 1) times the share,
    // (0.125, 0.015625, 0.75), or by its one number 0.5 (0.125, 0.03125, 0.5).
    let dark = [0.375, 0.1875, 0.75];
    let lit = if coloured { [0.5, 0.203125, 1.5] } else { [0.5, 0.21875, 1.25] };
    // Of no orientation the direction is not turned: the bounce leaves from z 4 itself, what
    // it meets oriented +z again.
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
            given(list()),
            given(SKY),
            given(Arc::new(vec![LIGHT]) as lights::Value),
            given(Arc::new(ray_query::Kept(Floor { there })) as ray_query::Value),
            given(Arc::new(Told) as light_share::Value),
            given(Arc::new(Textures::default()) as pictures::Value),
            given(Arc::new([0.0, 0.5].map(|share| Transmission { share }).to_vec()) as transmission::Value),
        ],
        expect: vec![Some(Expect::asked(move |v| asked(v, wants)))],
    };
    let (up, none) = ([0.0, 1.0, 0.0], [0.0; 3]);
    // The wall gives its colour (0.5, 0.25, 1) times its side's 0.25, the light along it nothing:
    // (0.125, 0.0625, 0.25), and over half the hemisphere the sky.
    let half = [0.3125, 0.15625, 0.1875];
    let three = |there, wants| [0; 3].map(|_| frame(there, wants)).into();
    let [open, lidded] = beds();
    vec![
        open,
        lidded,
        Known { name: "a bounce meeting a face out of the light and in it, one meeting nothing", at: vec![], frames: three(true, [dark, lit]) },
        Known { name: "every bounce meeting nothing", at: vec![], frames: three(false, [SKY.sky; 2]) },
        truly("an open plane, truly", || Shape::Open, vec![(up, SKY.sky), (none, SKY.sky)]),
        truly("a wall over half the hemisphere and half the sphere, truly", || Shape::Side, vec![(up, half), (none, half)]),
        self::lid(true),
        low(up, [LID, SKY.sky]),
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
