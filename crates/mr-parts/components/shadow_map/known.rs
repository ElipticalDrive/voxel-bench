//! Its known answer, derived by hand from a look given here (not any world's): the light
//! straight above, of no extent, over a floor at y = 0 with a slab 4 above it where x < 2 and
//! z < 50. The points the hits show lie 1 from the slab's edge, a hundred times the side of a
//! texel, so the texels tested around each met all the slab or all the floor.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    light_share::{Shares, Value},
    ray_query::{self, Full, Hit, RayQuery, axis_hit, laid},
    the_world::lighting::lights::{self, Light},
};
use mr_core::{Ray, known::{Expect, Frame, Known, given}};

/// The slab and the floor met by rays straight down, the slab by those straight up from under it.
struct Slab;

impl RayQuery<Full> for Slab {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        let [x, y, z] = ray.origin;
        let under = x < 2.0 && z < 50.0;
        let t = match ray.dir {
            [0.0, -1.0, 0.0] => y - if under { 4.0 } else { 0.0 },
            [0.0, 1.0, 0.0] if under && y < 4.0 => 4.0 - y,
            _ => return None,
        };
        (t <= tmax).then_some(axis_hit(t, [0, 0, 0], [0, 1, 0], 1))
    }
}

/// How far a point lies off the floor.
const OFF: f32 = 1.0 / 1024.0;

/// Three pixels looking down on the floor from between it and the slab, at x = 1, 3 and 5, the
/// third a miss: under the slab none of the light, beside it all. Of points the map was not cast
/// for a ray says it: under the slab at x = -1 none, and at z = 60 all, though the map's nearest
/// texels met the slab. Of no light, 0.
pub fn answers() -> Vec<Known> {
    let down = |x: f32| Ray { origin: [x, 2.0, 0.5], dir: [0.0, -1.0, 0.0] };
    let on = |x| axis_hit(2.0, [x, -1, 0], [0, 1, 0], 1);
    let inputs = vec![
        given(laid::of(&[on(1), on(3), Hit::<Full>::MISS])),
        given(View { w: 3, h: 1, ..View::EMPTY }),
        given(Arc::new(Rays(vec![down(1.0), down(3.0), down(5.0)])) as camera::Value),
        given(Arc::new(vec![Light::direction([0.0, 1.0, 0.0], [1.0; 3], 0.0)]) as lights::Value),
        given(Arc::new(ray_query::Kept(Slab)) as ray_query::Value),
    ];
    let expect = Expect::asked(|v: &Value| {
        let asked = [([1.0, OFF, 0.5], 0, 0.0), ([3.0, OFF, 0.5], 0, 1.0), ([-1.0, OFF, 0.5], 0, 0.0), ([1.0, OFF, 60.0], 0, 1.0), ([3.0, OFF, 0.5], 1, 0.0)];
        let wrong = |&(p, which, want): &([f32; 3], usize, f32)| {
            let [got] = v.share(p, which, [0, 0]);
            (got != want).then(|| format!("light {which} from {p:?}: {got}, expected {want}"))
        };
        asked.iter().filter_map(wrong).collect()
    });
    vec![Known { name: "under a slab, beside it, off the map", at: vec![], frames: vec![Frame { inputs, expect: vec![Some(expect)] }] }]
}
