//! Known answers, derived by hand from a look given here (not any world's): the sky's colour
//! (0.125, 0.25, 0.5) and the -z side's light 0.375; two lights straight along -z, of strengths
//! (0.5, 0.25, 1) and (1, 1, 0.5); shares of them told by the point asked and the light; materials
//! 1 and 2 white, 3 of colour (0.5, 1, 0.5), 4 of colour (1, 0.5, 0.25), 5 of colour (0.5, 0.25,
//! 1), 6 white; material 2 letting through (0.5, 0.25, 0.75) on every side (its number 1 times its
//! texture of one texel named `transmission`), material 3 (0.25, 0.5, 0.5) (0.5 times (0.5, 1, 1)),
//! material 6 0.5 (its number, no texture), the others nothing (their number 0, whatever 4's texture
//! says); where a case tells it, how open the sky is, at the hit point alone; what the media do
//! over the stretches a case tells (nothing where it tells none); a query meeting the slabs a case
//! lists, the one a ray starts within at t 0. Each case is made without light arriving from other surfaces and with it, the
//! sky's colour at every hit point: each surface then gains its colour times that. Factors are sums of a
//! few powers of two, so every step is exact.
use std::sync::Arc;

use crate::edges::{
    arriving_light::{self, Arriving},
    camera::{self, Rays},
    camera_data::View,
    field::{self, Field},
    light_share::{self, Shares},
    medium_stretch::{self, Seen, Stretches},
    ray_query::{self, Exit, Full, Hit, RayQuery},
    sky_openness::{self, Openness},
    the_world::lighting::{lights::{self, Light}, sky::Lights},
    the_world::materials::{self, Material, pictures::{self, Picture, TRANSMISSION, Textures}, transmission::{self, Transmission}},
};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::Ray;

/// Meets the first of its slabs, each from its `t` to its exit along z, not behind a ray along +z;
/// one it starts within at t 0, looking nowhere.
struct Slabs(Vec<Hit<Full>>);

impl RayQuery<Full> for Slabs {
    fn cast(&self, ray: &Ray, _: f32) -> Option<Hit<Full>> {
        let z = ray.origin[2];
        let h = self.0.iter().find(|h| h.part::<Exit>() > z)?;
        let met = Hit { t: (h.t - z).max(0.0), ..*h }.with::<Exit>(|| h.part::<Exit>() - z);
        Some(if h.t > z { met } else { met.orientation(|| [0.0; 3]) })
    }
}

/// The share of a light, per colour, at a point.
struct Told(fn([f32; 3], usize) -> [f32; 3]);

impl Shares for Told {
    fn share<const N: usize>(&self, p: [f32; 3], which: usize, _: [u32; 2]) -> [f32; N] {
        light_share::numbers((self.0)(p, which))
    }
}

/// What a medium does over a stretch, told by where it starts, its length and which it is.
struct Around(fn(f32, f32, usize) -> Seen);

impl Stretches for Around {
    fn seen(&self, _: &Ray, from: f32, length: f32, which: usize, _: [u32; 2]) -> Seen {
        (self.0)(from, length, which)
    }
}

/// How open the sky is at the hit points of a face at z = 4: half looking to -z, three quarters
/// looking to +y, wholly with no orientation; asked elsewhere, or of another face, wrong.
struct PartlyOpen;

impl Openness for PartlyOpen {
    fn open(&self, p: [f32; 3], n: [f32; 3], _: [u32; 2]) -> f32 {
        match n {
            [0.0, 0.0, -1.0] if p[2] == before(4.0) => 0.5,
            [0.0, 1.0, 0.0] if p[1] == 0.5 + 1.0 / 1024.0 && p[2] == 4.0 => 0.75,
            [0.0, 0.0, 0.0] if p[1] == 0.5 && p[2] == 4.0 => 1.0,
            _ => 1024.0,
        }
    }
}

/// The light arriving, the same at the hit point of every face, asked as the face looks; asked
/// elsewhere, wrong.
struct AtFaces([f32; 3]);

impl Arriving for AtFaces {
    fn arriving(&self, p: [f32; 3], n: [f32; 3], _: [u32; 2]) -> [f32; 3] {
        let before = p[2].ceil() - p[2];
        let there = match n {
            [0.0, 0.0, -1.0] => before > 0.0 && before < 0.01,
            [0.0, 0.0, 1.0] => p[2] == 4.0 + 1.0 / 1024.0,
            [0.0, 1.0, 0.0] => p[1] == 0.5 + 1.0 / 1024.0 && p[2] == 4.0,
            _ => p[1] == 0.5 && p[2] == 4.0,
        };
        if there { self.0 } else { NEVER }
    }
}

/// What is told of a point no share may be asked at: no share, so any colour using it is wrong.
const NEVER: [f32; 3] = [1024.0; 3];
/// The z of the hit point of a face at `z` looking to -z.
const fn before(z: f32) -> f32 {
    z - 1.0 / 1024.0
}

const SKY: Lights = Lights { sky: [0.125, 0.25, 0.5], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
const LIGHTS: [Light; 2] = [Light::direction([0.0, 0.0, -1.0], [0.5, 0.25, 1.0], 0.0), Light::direction([0.0, 0.0, -1.0], [1.0, 1.0, 0.5], 0.0)];

/// What a case is made of: its hits, the slabs its query meets, its lights and their shares.
struct Look {
    hits: Vec<Hit<Full>>,
    slabs: Vec<Hit<Full>>,
    lights: &'static [Light],
    told: fn([f32; 3], usize) -> [f32; 3],
    openness: Option<sky_openness::Value>,
    media: fn(f32, f32, usize) -> Seen,
}

/// No medium anywhere.
const NONE: fn(f32, f32, usize) -> Seen = |_, _, _| Seen::CLEAR;

/// Pixel `i` looks along +z from (0.5 + i, 0.5, 0) and meets the hits' i-th first: the colours
/// without light arriving, and with it.
fn case(names: [&'static str; 2], look: Look, colours: Vec<[f32; 3]>, gained: Vec<[f32; 3]>) -> [Known; 2] {
    case_at(vec![], 0.5, names, look, colours, gained)
}

/// The same asked at the settings `at` of the node's knobs, pixel 0 looking from `x`.
fn case_at(at: Vec<(&'static str, &'static str)>, x: f32, [alone, gaining]: [&'static str; 2], look: Look, colours: Vec<[f32; 3]>, gained: Vec<[f32; 3]>) -> [Known; 2] {
    let Look { hits, slabs, lights, told, openness, media } = look;
    let w = hits.len() as u32;
    let cam: camera::Value = Arc::new(Rays((0..w).map(|i| Ray { origin: [x + i as f32, 0.5, 0.0], dir: [0.0, 0.0, 1.0] }).collect()));
    let query: ray_query::Value = Arc::new(ray_query::Kept(Slabs(slabs)));
    let share: light_share::Value = Arc::new(Told(told));
    let stretch: medium_stretch::Value = Arc::new(Around(media));
    let colours_of = [[1.0; 3], [1.0; 3], [0.5, 1.0, 0.5], [1.0, 0.5, 0.25], [0.5, 0.25, 1.0], [1.0; 3]];
    let list: materials::Value = Arc::new(colours_of.map(|colour| Material { colour }).to_vec());
    let shares = [[0.5, 0.25, 0.75], [0.5, 1.0, 1.0]].map(|t| Picture { size: [1, 1], texels: vec![t] });
    let data: &[[Option<u32>; 6]] = &[[None; 6], [Some(0); 6], [Some(1); 6], [Some(0); 6], [None; 6], [None; 6]];
    let numbers: transmission::Value = Arc::new([0.0, 1.0, 0.5, 0.0, 0.0, 0.5].map(|share| Transmission { share }).to_vec());
    let pics: pictures::Value = Arc::new(Textures::packed_with(&shares, &[[None; 6]; 6], &[(TRANSMISSION, data)]));
    let laid = ray_query::laid::of(&hits);
    let known = |name, arriving: Option<arriving_light::Value>, want: Vec<[f32; 3]>| {
        let want: field::Value<Rgb> = Arc::new(Field { values: want.into_iter().map(Rgb).collect() });
        let inputs = vec![
            given(laid.clone()), given(View { w, h: 1, ..View::EMPTY }), given(list.clone()), given(SKY), given(Arc::new(lights.to_vec()) as lights::Value),
            given(cam.clone()), given(share.clone()), openness.clone().and_then(given), arriving.and_then(given), given(stretch.clone()), given(query.clone()),
            given(pics.clone()), None, given(numbers.clone()),
        ];
        Known { name, at: at.clone(), frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(want))] }] }
    };
    [known(alone, None, colours), known(gaining, Some(Arc::new(AtFaces(SKY.sky))), gained)]
}

/// A slab of material `m` from `z` to `z + 1`, its face looking to -z.
fn slab(z: f32, m: u16) -> Hit<Full> {
    ray_query::axis_hit(z, [0, 0, z as i32], [0, 0, -1], m).with::<Exit>(|| z + 1.0)
}

/// The answers of a node made with transparency where `through`, with coloured shadows where
/// `coloured`, with media between surfaces where `between`.
fn answers_of(through: bool, coloured: bool, between: bool) -> Vec<Known> {
    fn of<T>(on: bool, a: T, b: T) -> T {
        if on { a } else { b }
    }
    // A face of colour (0.5, 0.25, 1), ambient (0.1875, 0.09375, 0.375). Pixel 0 sees no light;
    // pixel 1 the first light whole, plus (0.25, 0.0625, 1); pixel 2 (0.5, 0.25, 0.75) of the first
    // and 0.25 of the second, plus (0.125, 0.015625, 0.75) and (0.125, 0.0625, 0.125), the first
    // by its one number 0.5 plus (0.125, 0.03125, 0.5); pixel 3 the sky. Light arriving adds
    // (0.0625, 0.0625, 0.5).
    let shares = case(
        ["each light by its share, the sky", "each light by its share and light arriving, the sky"],
        Look {
            hits: vec![slab(4.0, 5), slab(4.0, 5), slab(4.0, 5), Hit::MISS],
            slabs: vec![],
            lights: &LIGHTS,
            told: |p, which| match (p[0] as u32, which) {
                _ if p[2] != before(4.0) => NEVER,
                (1, 0) => [1.0; 3],
                (2, 0) => [0.5, 0.25, 0.75],
                (2, 1) => [0.25; 3],
                _ => [0.0; 3],
            },
            openness: None,
            media: NONE,
        },
        vec![[0.1875, 0.09375, 0.375], [0.4375, 0.15625, 1.375], of(coloured, [0.4375, 0.171875, 1.25], [0.4375, 0.1875, 1.0]), SKY.sky],
        vec![[0.25, 0.15625, 0.875], [0.5, 0.21875, 1.875], of(coloured, [0.5, 0.234375, 1.75], [0.5, 0.25, 1.5]), SKY.sky],
    );
    // Facing +y (n . toward = 0) the colour times 1; facing +z (-1) times 0.75; no orientation, as
    // facing +y: no share is asked. Light arriving adds the same.
    let face = |n| ray_query::axis_hit(4.0, [0, 0, 4], n, 5);
    let turned = case(
        ["faces turned from the lights", "faces turned from the lights, light arriving"],
        Look { hits: vec![face([0, 1, 0]), face([0, 0, 1]), face([0, 0, 0])], slabs: vec![], lights: &LIGHTS, told: |_, _| NEVER, openness: None, media: NONE },
        vec![[0.5, 0.25, 1.0], [0.375, 0.1875, 0.75], [0.5, 0.25, 1.0]],
        vec![[0.5625, 0.3125, 1.5], [0.4375, 0.25, 1.25], [0.5625, 0.3125, 1.5]],
    );
    // White times 0.375 times the share the pane keeps, plus the sky times the share it lets
    // through: of the textured pane, and of the one of a number alone. Light arriving: white is
    // shaded 0.375 plus the sky's colour, (0.5, 0.625, 0.875).
    let white = [0.5, 0.625, 0.875];
    let sky = case(
        ["panes before the sky, one of no texture", "panes before the sky, light arriving"],
        Look { hits: vec![slab(1.0, 2), slab(1.0, 6)], slabs: vec![], lights: &[], told: |_, _| NEVER, openness: None, media: NONE },
        of(through, vec![[0.25, 0.34375, 0.46875], [0.25, 0.3125, 0.4375]], vec![[0.375; 3]; 2]),
        of(through, vec![[0.3125, 0.53125, 0.59375], [0.3125, 0.4375, 0.6875]], vec![white; 2]),
    );
    // Shaded: pane 2 (0.375, 0.375, 0.375), pane 3 (0.1875, 0.375, 0.1875), the solid (0.375,
    // 0.1875, 0.09375). Back to front: pane 3 (0.1875 * 0.75 + 0.375 * 0.25, 0.375 * 0.5 +
    // 0.1875 * 0.5, 0.1875 * 0.5 + 0.09375 * 0.5) = (0.234375, 0.28125, 0.140625); pane 2
    // (0.375 * 0.5 + 0.234375 * 0.5, 0.375 * 0.75 + 0.28125 * 0.25, 0.375 * 0.25 + 0.140625 *
    // 0.75). Light arriving, shaded: pane 2 (0.5, 0.625, 0.875), pane 3 (0.25, 0.625, 0.4375),
    // the solid (0.5, 0.3125, 0.21875); so pane 3 (0.3125, 0.46875, 0.328125), pane 2 (0.40625,
    // 0.5859375, 0.46484375).
    let two = case(
        ["two panes of different shares before a coloured solid face", "two panes before a solid face, light arriving"],
        Look { hits: vec![slab(1.0, 2)], slabs: vec![slab(1.0, 2), slab(3.0, 3), slab(5.0, 4)], lights: &[], told: |_, _| NEVER, openness: None, media: NONE },
        vec![of(through, [0.3046875, 0.3515625, 0.19921875], [0.375; 3])],
        vec![of(through, [0.40625, 0.5859375, 0.46484375], white)],
    );
    // The pane sees the light whole: 0.375 plus it, (0.875, 0.625, 1.375); the solid behind
    // (0.5, 0.25, 0.75) of it, (0.625, 0.4375, 1.125), by its one number 0.5 (0.625, 0.5, 0.875).
    // Seen through the pane: (0.4375, 0.46875, 0.34375) plus (0.3125, 0.109375, 0.84375), or plus
    // (0.3125, 0.125, 0.65625). Light arriving: each surface gains the sky's colour, so the pixel
    // that colour too, whatever the pane lets through.
    let behind = case(
        ["a solid face behind a pane, each asking its own share", "a solid face behind a pane, light arriving"],
        Look {
            hits: vec![slab(1.0, 2)],
            slabs: vec![slab(1.0, 2), slab(5.0, 1)],
            lights: &LIGHTS[..1],
            told: |p, _| if p[2] == before(1.0) { [1.0; 3] } else if p[2] > 4.99 && p[2] < 5.0 { [0.5, 0.25, 0.75] } else { NEVER },
            openness: None,
            media: NONE,
        },
        vec![of(through, of(coloured, [0.75, 0.578125, 1.1875], [0.75, 0.59375, 1.0]), [0.875, 0.625, 1.375])],
        vec![of(through, of(coloured, [0.875, 0.828125, 1.6875], [0.875, 0.84375, 1.5]), [1.0, 0.875, 1.875])],
    );
    // The solid touching the pane, its face theirs: as with space between.
    let touching = case(
        ["a solid face touching a pane, each asking its own share", "a solid face touching a pane, light arriving"],
        Look {
            hits: vec![slab(1.0, 2)],
            slabs: vec![slab(1.0, 2), slab(2.0, 1)],
            lights: &LIGHTS[..1],
            told: |p, _| if p[2] == before(1.0) { [1.0; 3] } else if p[2] > 1.99 && p[2] < 2.0 { [0.5, 0.25, 0.75] } else { NEVER },
            openness: None,
            media: NONE,
        },
        vec![of(through, of(coloured, [0.75, 0.578125, 1.1875], [0.75, 0.59375, 1.0]), [0.875, 0.625, 1.375])],
        vec![of(through, of(coloured, [0.875, 0.828125, 1.6875], [0.875, 0.84375, 1.5]), [1.0, 0.875, 1.875])],
    );
    // How open the sky is dims the sky's light alone: to -z half of the ambient (0.1875, 0.09375,
    // 0.375) plus the light whole (0.25, 0.0625, 1); to +y three quarters of the colour, the light
    // beside the face; with no orientation all of it. Light arriving: the sky taken as open.
    let dimmed = case(
        ["the sky half, three quarters and wholly open", "light arriving under a sky partly open"],
        Look {
            hits: vec![slab(4.0, 5), face([0, 1, 0]), face([0, 0, 0])],
            slabs: vec![],
            lights: &LIGHTS[..1],
            told: |p, _| if p[2] == before(4.0) { [1.0; 3] } else { NEVER },
            openness: Some(Arc::new(PartlyOpen)),
            media: NONE,
        },
        vec![[0.34375, 0.109375, 1.1875], [0.375, 0.1875, 0.75], [0.5, 0.25, 1.0]],
        vec![[0.5, 0.21875, 1.875], [0.5625, 0.3125, 1.5], [0.5625, 0.3125, 1.5]],
    );
    // Before a solid 4: touching cells letting light through are one surface, of one material
    // however many (more than `layers`) as of two; with empty space between them each is one. One
    // pane 2 before the solid: 0.375 * 0.5 + 0.375 * 0.5, 0.375 * 0.75 + 0.1875 * 0.25, 0.375 *
    // 0.25 + 0.09375 * 0.75; light arriving, of (0.5, 0.625, 0.875) and (0.5, 0.3125, 0.21875).
    // Another before it: that times what it lets through plus 0.375 times what it does not.
    let row = |names, slabs: Vec<Hit<Full>>, alone, gained| {
        let hits = vec![slabs[0]];
        let look = Look { hits, slabs, lights: &[], told: |_, _| NEVER, openness: None, media: NONE };
        case(names, look, vec![of(through, alone, [0.375; 3])], vec![of(through, gained, white)])
    };
    let one = ([0.375, 0.328125, 0.1640625], [0.5, 0.546875, 0.3828125]);
    let body = row(
        ["nine cells of one material deep, one surface", "nine cells of one material deep, light arriving"],
        (1..10).map(|z| slab(z as f32, 2)).chain([slab(12.0, 4)]).collect(), one.0, one.1,
    );
    let border = row(
        ["two materials side by side, one surface", "two materials side by side, light arriving"],
        vec![slab(1.0, 2), slab(2.0, 3), slab(5.0, 4)], one.0, one.1,
    );
    let apart = row(
        ["one material with empty space between, two surfaces", "one material with empty space between, light arriving"],
        vec![slab(1.0, 2), slab(3.0, 2), slab(5.0, 4)], [0.375, 0.36328125, 111.0 / 512.0], [0.5, 0.60546875, 259.0 / 512.0],
    );
    // The solid's 0.375 through the space before it, times 0.25 plus 0.25, 0.34375, through the
    // pane's inside, times 0.25, 0.0859375, and half of that let through beside the half of the
    // pane's 0.375. The stretch before the pane is not asked. Light arriving, the solid (0.5, 0.625,
    // 0.875): (0.375, 0.40625, 0.46875), (0.09375, 0.1015625, 0.1171875).
    let media = case(
        ["a solid behind a pane, media between", "a solid behind a pane, media between, light arriving"],
        Look {
            hits: vec![slab(1.0, 6)],
            slabs: vec![slab(1.0, 6), slab(4.0, 1)],
            lights: &[],
            told: |_, _| NEVER,
            openness: None,
            media: |from, length, which| match (from, length, which) {
                (1.0, 1.0, 6) => Seen { kept: [0.25; 3], added: [0.0; 3] },
                (2.0, 2.0, 0) => Seen { kept: [0.25; 3], added: [0.25; 3] },
                _ => Seen { kept: NEVER, added: NEVER },
            },
        },
        vec![of(through && between, [0.23046875; 3], [0.375; 3])],
        vec![of(through && between, [0.296875, 0.36328125, 0.49609375], white)],
    );
    [shares, turned, sky, two, behind, touching, dimmed, body, border, apart, media].into_iter().flatten().collect()
}

/// The answers of a node made with every feature.
pub fn answers() -> Vec<Known> {
    answers_of(true, true, true).into_iter().chain(edges()).collect()
}

/// Of a ray along the edge x = 1 of cells, whose hit point lies on it: a light is seen from x = 1 on
/// and not before it, so on one side of the edge the face is shaded with it, on the other without:
/// as cast it is at x = 1. The least step of f32 beside the edge there is one answer, without.
fn edges() -> Vec<Known> {
    let (lit, dark) = (([0.4375, 0.15625, 1.375], [0.5, 0.21875, 1.875]), ([0.1875, 0.09375, 0.375], [0.25, 0.15625, 0.875]));
    let on = ["a hit point on an edge", "a hit point on an edge, light arriving"];
    let beside = ["a hit point a rounding step beside an edge", "a hit point a rounding step beside an edge, light arriving"];
    let met = |names, x: f32, kept: [([f32; 3], [f32; 3]); 3]| {
        [("cast", "0"), ("any", "0"), ("any", "1")].into_iter().zip(kept).flat_map(move |((mode, rank), (alone, gained))| {
            let told = |p: [f32; 3], _| if p[0] < 1.0 { [0.0; 3] } else { [1.0; 3] };
            let look = Look { hits: vec![slab(4.0, 5)], slabs: vec![], lights: &LIGHTS[..1], told, openness: None, media: NONE };
            case_at(vec![("edge", mode), ("rank", rank)], x, names, look, vec![alone], vec![gained])
        })
    };
    met(on, 1.0, [lit, lit, dark]).chain(met(beside, 1.0f32.next_down(), [dark; 3])).collect()
}

/// Those of a node made without coloured shadows: a share is one number.
#[cfg(test)]
pub fn grey() -> Vec<Known> {
    answers_of(true, false, true)
}

/// Those of a node made without lighting: a face its colour, a miss black, and through a pane (0.5,
/// 0.25, 0.75) of the colour (1, 0.5, 0.25) behind it plus what it keeps of its own white; what a
/// share, the sky and light arriving would tell is not there to be asked.
#[cfg(test)]
pub fn unlit() -> Vec<Known> {
    let look = Look {
        hits: vec![slab(4.0, 5), slab(1.0, 2), Hit::MISS],
        slabs: vec![slab(1.0, 2), slab(5.0, 4)],
        lights: &LIGHTS,
        told: |_, _| NEVER,
        openness: Some(Arc::new(PartlyOpen)),
        media: NONE,
    };
    let colours = vec![[0.5, 0.25, 1.0], [1.0, 0.875, 0.4375], [0.0; 3]];
    case(["faces, a pane and a miss unlit", "faces, a pane and a miss unlit, light arriving"], look, colours.clone(), colours).into()
}

/// Those of a node made without transparency: every surface opaque.
#[cfg(test)]
pub fn opaque() -> Vec<Known> {
    answers_of(false, true, true)
}

/// Those of a node made without media between surfaces: what lies there is not the shading's.
#[cfg(test)]
pub fn clear() -> Vec<Known> {
    answers_of(true, true, false)
}
