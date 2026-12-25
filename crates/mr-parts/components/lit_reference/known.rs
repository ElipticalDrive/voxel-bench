//! Known answers, derived by hand from a look given here (not any world's): the sky's colour
//! (0.125, 0.25, 0.5) and the -z side's light 0.375; two suns straight along -z, of strengths
//! (0.5, 0.25, 1) and (1, 1, 0.5); shares of them told by the point asked and the light; materials
//! 1 and 2 white, 3 of colour (0.5, 1, 0.5), 4 of colour (1, 0.5, 0.25), 5 of colour (0.5, 0.25,
//! 1); material 2 letting through (0.5, 0.25, 0.75) on every side (its number 1 times its texture
//! of one texel named `transmission`), material 3 (0.25, 0.5, 0.5) (0.5 times (0.5, 1, 1)), the
//! others nothing; where a case tells them, how open the sky is and the light arriving, at the hit
//! point alone; a query meeting the slabs a case lists. Factors are sums of a few powers of two,
//! so every step is exact.
use std::sync::Arc;

use crate::edges::{
    arriving_light::{self, Arriving},
    camera::{self, Rays},
    camera_data::View,
    field::{self, Field},
    light_share::{self, Shares},
    ray_query::{self, Exit, Full, Hit, RayQuery},
    sky_openness::{self, Openness},
    the_world::lighting::{lights::{self, Light}, sky::Lights},
    the_world::materials::{self, Material, pictures::{self, Picture, TRANSMISSION, Textures}, transmission::{self, Transmission}},
};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::Ray;

/// Meets the first of its slabs, each from its `t` to its exit along z, ahead of a ray along +z.
struct Slabs(Vec<Hit<Full>>);

impl RayQuery<Full> for Slabs {
    fn cast(&self, ray: &Ray, _: f32) -> Option<Hit<Full>> {
        let z = ray.origin[2];
        let h = self.0.iter().find(|h| h.t > z)?;
        Some(Hit { t: h.t - z, ..*h }.with::<Exit>(|| h.part::<Exit>() - z))
    }
}

/// The share of a light, per colour, at a point.
struct Told(fn([f32; 3], usize) -> [f32; 3]);

impl Shares for Told {
    fn share<const N: usize>(&self, p: [f32; 3], which: usize, _: [u32; 2]) -> [f32; N] {
        light_share::numbers((self.0)(p, which))
    }
}

/// How open the sky is, and the light arriving, at the hit point of a face at z = 4 looking to -z.
struct There<T>(T);

/// Whether what is asked is asked there.
fn there(p: [f32; 3], n: [f32; 3]) -> bool {
    p[2] == before(4.0) && n == [0.0, 0.0, -1.0]
}

impl Openness for There<f32> {
    fn open(&self, p: [f32; 3], n: [f32; 3], _: [u32; 2]) -> f32 {
        if there(p, n) { self.0 } else { 1024.0 }
    }
}

impl Arriving for There<[f32; 3]> {
    fn arriving(&self, p: [f32; 3], n: [f32; 3], _: [u32; 2]) -> [f32; 3] {
        if there(p, n) { self.0 } else { [1024.0; 3] }
    }
}

/// What is told of a point no share may be asked at: no share, so any colour using it is wrong.
const NEVER: [f32; 3] = [1024.0; 3];
/// The z of the hit point of a face at `z` looking to -z.
const fn before(z: f32) -> f32 {
    z - 1.0 / 1024.0
}

const SKY: Lights = Lights { sky: [0.125, 0.25, 0.5], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
const SUNS: [Light; 2] = [Light::direction([0.0, 0.0, -1.0], [0.5, 0.25, 1.0], 0.0), Light::direction([0.0, 0.0, -1.0], [1.0, 1.0, 0.5], 0.0)];

/// Pixel `i` looks along +z from (0.5 + i, 0.5, 0) and meets `hits`' i-th first; the query meets
/// `slabs`, the world's lights are `suns`, their shares as `told`.
fn case(name: &'static str, hits: Vec<Hit<Full>>, slabs: Vec<Hit<Full>>, suns: &[Light], told: fn([f32; 3], usize) -> [f32; 3], colours_out: Vec<[f32; 3]>) -> Known {
    let w = hits.len() as u32;
    let cam: camera::Value = Arc::new(Rays((0..w).map(|i| Ray { origin: [0.5 + i as f32, 0.5, 0.0], dir: [0.0, 0.0, 1.0] }).collect()));
    let query: ray_query::Value = Arc::new(ray_query::Kept(Slabs(slabs)));
    let share: light_share::Value = Arc::new(Told(told));
    let colours = [[1.0; 3], [1.0; 3], [0.5, 1.0, 0.5], [1.0, 0.5, 0.25], [0.5, 0.25, 1.0]];
    let list: materials::Value = Arc::new(colours.map(|colour| Material { colour }).to_vec());
    let shares = [[0.5, 0.25, 0.75], [0.5, 1.0, 1.0]].map(|t| Picture { size: [1, 1], texels: vec![t] });
    let data: &[[Option<u32>; 6]] = &[[None; 6], [Some(0); 6], [Some(1); 6], [None; 6], [None; 6]];
    let numbers: transmission::Value = Arc::new([0.0, 1.0, 0.5, 0.0, 0.0].map(|share| Transmission { share }).to_vec());
    let pics: pictures::Value = Arc::new(Textures::packed_with(&shares, &[[None; 6]; 5], &[(TRANSMISSION, data)]));
    let want: field::Value<Rgb> = Arc::new(Field { values: colours_out.into_iter().map(Rgb).collect() });
    let inputs = vec![
        given(ray_query::laid::of(&hits)), given(View { w, h: 1, ..View::EMPTY }), given(list), given(SKY), given(Arc::new(suns.to_vec()) as lights::Value),
        given(cam), given(share), None, None, given(query), given(pics), None, given(numbers),
    ];
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(want))] }] }
}

/// A slab of material `m` from `z` to `z + 1`, its face looking to -z.
fn slab(z: f32, m: u16) -> Hit<Full> {
    ray_query::axis_hit(z, [0, 0, z as i32], [0, 0, -1], m).with::<Exit>(|| z + 1.0)
}

/// The answers of a node made with transparency where `through`, with coloured shadows where
/// `coloured`.
fn answers_of(through: bool, coloured: bool) -> Vec<Known> {
    let of = |on: bool, a, b| if on { a } else { b };
    // A face of colour (0.5, 0.25, 1), ambient (0.1875, 0.09375, 0.375). Pixel 0 sees no light;
    // pixel 1 the first sun whole, plus (0.25, 0.0625, 1); pixel 2 (0.5, 0.25, 0.75) of the first
    // and 0.25 of the second, plus (0.125, 0.015625, 0.75) and (0.125, 0.0625, 0.125), the first
    // by its one number 0.5 plus (0.125, 0.03125, 0.5); pixel 3 the sky.
    let shares = case(
        "each light by its share, the sky",
        vec![slab(4.0, 5), slab(4.0, 5), slab(4.0, 5), Hit::MISS],
        vec![],
        &SUNS,
        |p, which| match (p[0] as u32, which) {
            _ if p[2] != before(4.0) => NEVER,
            (1, 0) => [1.0; 3],
            (2, 0) => [0.5, 0.25, 0.75],
            (2, 1) => [0.25; 3],
            _ => [0.0; 3],
        },
        vec![[0.1875, 0.09375, 0.375], [0.4375, 0.15625, 1.375], of(coloured, [0.4375, 0.171875, 1.25], [0.4375, 0.1875, 1.0]), SKY.sky],
    );
    // Facing +y (n . toward = 0) the colour times 1; facing +z (-1) times 0.75; no orientation, as
    // facing +y: no share is asked.
    let face = |n| ray_query::axis_hit(4.0, [0, 0, 4], n, 5);
    let turned = case(
        "faces turned from the suns",
        vec![face([0, 1, 0]), face([0, 0, 1]), face([0, 0, 0])],
        vec![],
        &SUNS,
        |_, _| NEVER,
        vec![[0.5, 0.25, 1.0], [0.375, 0.1875, 0.75], [0.5, 0.25, 1.0]],
    );
    // White times 0.375 times the share the pane keeps, plus the sky times the share it lets
    // through.
    let sky = case("a pane before the sky", vec![slab(1.0, 2)], vec![], &[], |_, _| NEVER, vec![of(through, [0.25, 0.34375, 0.46875], [0.375; 3])]);
    // Shaded: pane 2 (0.375, 0.375, 0.375), pane 3 (0.1875, 0.375, 0.1875), the solid (0.375,
    // 0.1875, 0.09375). Back to front: pane 3 (0.1875 * 0.75 + 0.375 * 0.25, 0.375 * 0.5 +
    // 0.1875 * 0.5, 0.1875 * 0.5 + 0.09375 * 0.5) = (0.234375, 0.28125, 0.140625); pane 2
    // (0.375 * 0.5 + 0.234375 * 0.5, 0.375 * 0.75 + 0.28125 * 0.25, 0.375 * 0.25 + 0.140625 *
    // 0.75).
    let two = case(
        "two panes of different shares before a coloured solid face",
        vec![slab(1.0, 2)],
        vec![slab(1.0, 2), slab(3.0, 3), slab(5.0, 4)],
        &[],
        |_, _| NEVER,
        vec![of(through, [0.3046875, 0.3515625, 0.19921875], [0.375; 3])],
    );
    // The pane sees the sun whole: 0.375 plus it, (0.875, 0.625, 1.375); the solid behind
    // (0.5, 0.25, 0.75) of it, (0.625, 0.4375, 1.125), by its one number 0.5 (0.625, 0.5, 0.875).
    // Seen through the pane: (0.4375, 0.46875, 0.34375) plus (0.3125, 0.109375, 0.84375), or plus
    // (0.3125, 0.125, 0.65625).
    let behind = case(
        "a solid face behind a pane, each asking its own share",
        vec![slab(1.0, 2)],
        vec![slab(1.0, 2), slab(5.0, 1)],
        &SUNS[..1],
        |p, _| if p[2] == before(1.0) { [1.0; 3] } else if p[2] > 4.99 && p[2] < 5.0 { [0.5, 0.25, 0.75] } else { NEVER },
        vec![of(through, of(coloured, [0.75, 0.578125, 1.1875], [0.75, 0.59375, 1.0]), [0.875, 0.625, 1.375])],
    );
    // The sun not seen: the face's ambient (0.1875, 0.09375, 0.375), half of it where the sky is
    // half open; or whole, plus its colour times the light arriving (0.5, 1, 0.25), (0.25, 0.25,
    // 0.25), however open the sky is.
    let gathered = |name, openness: Option<f32>, arriving: Option<[f32; 3]>, want| {
        let mut k = case(name, vec![slab(4.0, 5)], vec![], &SUNS[..1], |_, _| [0.0; 3], vec![want]);
        let inputs = &mut k.frames[0].inputs;
        inputs[7] = openness.and_then(|o| given(Arc::new(There(o)) as sky_openness::Value));
        inputs[8] = arriving.and_then(|a| given(Arc::new(There(a)) as arriving_light::Value));
        k
    };
    let (dimmed, bounced) = ([0.09375, 0.046875, 0.1875], [0.4375, 0.34375, 0.625]);
    let half = gathered("the sky half open", Some(0.5), None, dimmed);
    let lit = gathered("light arriving", None, Some([0.5, 1.0, 0.25]), bounced);
    let both = gathered("light arriving under a sky half open", Some(0.5), Some([0.5, 1.0, 0.25]), bounced);
    vec![shares, turned, sky, two, behind, half, lit, both]
}

/// The answers of a node made with every feature.
pub fn answers() -> Vec<Known> {
    answers_of(true, true)
}

/// Those of a node made without coloured shadows: a share is one number.
#[cfg(test)]
pub fn grey() -> Vec<Known> {
    answers_of(true, false)
}

/// Those of a node made without transparency: every surface opaque.
#[cfg(test)]
pub fn opaque() -> Vec<Known> {
    answers_of(false, true)
}
