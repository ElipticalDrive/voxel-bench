//! Known answers, derived by hand from a scene given here (not any world's): slabs across z, each
//! met by rays along -z (one a ray starts within at t 0), before lights toward -z: pane 2 (z 1 to 2), its number 1 times its
//! texture of one texel (0.5, 0.25, 0.75); pane 3 (z 3 to 4), its number 0.5 times (0.25, 0.5,
//! 0.75); the solid 1 (z 5 to 6), its number 0; pane 4 (z 7 to 8), its number 0.5, no texture.
//! One number of pane 2 is its mean 0.5, of pane 3 0.25, of pane 4 0.5. A ray across a direction
//! light goes along -z + x u + y v, u and v without z, so it meets what the one along -z meets.
//! Every factor is a sum of a few powers of two, so every step is exact.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    light_share::{Shares, Value},
    ray_query::{self, Exit, Full, Hit, RayQuery, laid},
    the_world::{
        lighting::lights::{self, Light},
        materials::{pictures::{self, Picture, TRANSMISSION, Textures}, transmission::{self, Transmission}},
    },
};
use mr_core::Ray;
use mr_core::known::{Expect, Frame, Known, given};

/// The slabs, each from its `t` to its exit along z, met by a ray along -z from behind them.
struct Slabs(Vec<Hit<Full>>);

impl RayQuery<Full> for Slabs {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        let z = ray.origin[2];
        let h = self.0.iter().rev().find(|h| h.t < z)?;
        let met = Hit { t: (z - h.part::<Exit>()).max(0.0), ..*h }.with::<Exit>(|| z - h.t).orientation(|| [0.0, 0.0, 1.0]);
        (met.t <= tmax).then_some(met)
    }
}

/// Toward -z, of no extent; the same half a radian across; a point between the two first panes.
const LIGHTS: [Light; 3] = [
    Light::direction([0.0, 0.0, -1.0], [1.0; 3], 0.0),
    Light::direction([0.0, 0.0, -1.0], [1.0; 3], 0.5),
    Light::point([0.5, 0.5, 2.5], [1.0; 3]),
];

/// A question: the point's z, the light, the one number and the colours'.
type Asked = (f32, usize, f32, [f32; 3]);

/// The slabs of most cases, by their z and material.
const FOUR: &[(f32, u16)] = &[(1.0, 2), (3.0, 3), (5.0, 1), (7.0, 4)];

/// The questions `asked` of `slabs`.
fn case(name: &'static str, slabs: &[(f32, u16)], asked: Vec<Asked>) -> Known {
    let slab = |z: f32, m| ray_query::axis_hit(z, [0, 0, z as i32], [0, 0, 1], m).with::<Exit>(|| z + 1.0);
    let query: ray_query::Value = Arc::new(ray_query::Kept(Slabs(slabs.iter().map(|&(z, m)| slab(z, m)).collect())));
    let texels = [[0.5, 0.25, 0.75], [0.25, 0.5, 0.75]].map(|t| Picture { size: [1, 1], texels: vec![t] });
    let data: &[[Option<u32>; 6]] = &[[None; 6], [Some(0); 6], [Some(1); 6], [None; 6]];
    let pics: pictures::Value = Arc::new(Textures::packed_with(&texels, &[[None; 6]; 4], &[(TRANSMISSION, data)]));
    let numbers: transmission::Value = Arc::new([0.0, 1.0, 0.5, 0.5].map(|share| Transmission { share }).to_vec());
    let camera: camera::Value = Arc::new(Rays(vec![]));
    let hits: laid::Value = laid::of(&[Hit::<Full>::MISS; 0]);
    let inputs = vec![given(hits), given(View::EMPTY), given(camera), given(Arc::new(LIGHTS.to_vec()) as lights::Value), given(query), given(pics), given(numbers)];
    let expect = Expect::asked(move |v: &Value| {
        let wrong = |&(z, which, one, colours): &Asked| {
            let p = [0.5, 0.5, z];
            let got: ([f32; 1], [f32; 3]) = (v.share(p, which, [3, 5]), v.share(p, which, [3, 5]));
            (got != ([one], colours)).then(|| format!("light {which} from z {z}: {got:?}, expected {one} and {colours:?}"))
        };
        asked.iter().filter_map(wrong).collect()
    });
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(expect)] }] }
}

/// The answers of a node made with every feature.
pub fn answers() -> Vec<Known> {
    let both = |z, one, colours| (0..2).map(move |which| (z, which, one, colours));
    vec![
        case("nothing between", &[], both(8.5, 1.0, [1.0; 3]).collect()),
        // Before every slab all of it; behind the solid nothing, through pane 4 as well.
        case("open, and stopped by a solid", FOUR, [both(0.5, 1.0, [1.0; 3]), both(6.5, 0.0, [0.0; 3]), both(8.5, 0.0, [0.0; 3])].into_iter().flatten().collect()),
        // Behind pane 2, its share; behind panes 3 and 2, (0.125, 0.25, 0.375) times that,
        // (0.0625, 0.0625, 0.28125), and of the means 0.25 times 0.5: no mean of the colours'.
        case("through one pane and two", FOUR, both(2.5, 0.5, [0.5, 0.25, 0.75]).chain(both(4.5, 0.125, [0.0625, 0.0625, 0.28125])).collect()),
        case("no light: an index past the list", FOUR, vec![(0.5, 3, 0.0, [0.0; 3])]),
        // Touching cells letting light through are one surface, the first met, of one material
        // however many as of two; with empty space between them each is one.
        case("nine cells of one material deep", &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0].map(|z| (z, 2)), both(10.5, 0.5, [0.5, 0.25, 0.75]).collect()),
        case("two materials side by side", &[(1.0, 2), (2.0, 3)], both(3.5, 0.25, [0.125, 0.25, 0.375]).collect()),
        case("one material with empty space between", &[(1.0, 2), (3.0, 2)], both(4.5, 0.25, [0.25, 0.0625, 0.5625]).collect()),
        // The point light at z 2.5 from behind pane 3: pane 2, beyond the light, stops nothing.
        case("a pane beyond the light", FOUR, vec![(4.5, 2, 0.25, [0.125, 0.25, 0.375])]),
        // A solid 1200 away, the lights reaching 1000: nothing stops them.
        far(1.0),
    ]
}

/// The one number and the colours' `seen` of the direction lights 1200 before a solid.
pub fn far(seen: f32) -> Known {
    case("a solid 1200 away", &[(5.0, 1)], vec![(1206.0, 0, seen, [seen; 3]), (1206.0, 1, seen, [seen; 3])])
}

/// Those of a node made without textures: a pane lets through its number alone.
#[cfg(test)]
pub fn untextured() -> Vec<Known> {
    vec![case("panes of a number alone", FOUR, vec![(2.5, 0, 1.0, [1.0; 3]), (4.5, 1, 0.5, [0.5; 3]), (6.5, 0, 0.0, [0.0; 3])])]
}

/// Those of a node made without transparency: every slab stops a ray.
#[cfg(test)]
pub fn opaque() -> Vec<Known> {
    vec![case("every surface opaque", FOUR, vec![(0.5, 1, 1.0, [1.0; 3]), (2.5, 0, 0.0, [0.0; 3]), (4.5, 2, 0.0, [0.0; 3])])]
}
