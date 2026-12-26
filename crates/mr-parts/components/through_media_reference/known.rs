//! Known answers, derived by hand from cells given here (not any world's): a camera's ray from
//! (-2, 0.5, 0.5) along +x; the medium around the cells takes away 1/8 of the light per unit of
//! distance, that in cells of material 2 1/4, those in the others nothing, none adding any. So a
//! colour c is seen as c exp(-tau), tau the sum of the lengths crossed times what the medium there
//! takes away; in f64, each number within 1e-6. Cells of material 2 let all light through, those of
//! 3 half of it, those of 1 none.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    field::{self, Field},
    medium_stretch::{self, Seen, Stretches},
    ray_query::{self, Exit, Full, Hit, RayQuery},
    the_world::materials::transmission::{self, Transmission},
};
use crate::image::Rgb;
use mr_core::Ray;
use mr_core::known::{Expect, Frame, Known, given};

/// The cells (x, 0, 0) of a material, each a unit cube.
struct Cells(Vec<(i32, u16)>);

impl RayQuery<Full> for Cells {
    /// Along +x alone: the nearest cell not behind the origin, from within one at t 0.
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        let [x, y, z] = ray.origin;
        assert_eq!(ray.dir, [1.0, 0.0, 0.0], "a ray of its own");
        if !(0.0..1.0).contains(&y) || !(0.0..1.0).contains(&z) {
            return None;
        }
        let ahead = self.0.iter().filter(|(c, _)| (c + 1) as f32 > x);
        let &(c, material) = ahead.min_by_key(|(c, _)| *c)?;
        let t = (c as f32 - x).max(0.0);
        let n = if t > 0.0 { [-1, 0, 0] } else { [0; 3] };
        (t <= tmax).then(|| ray_query::axis_hit(t, [c, 0, 0], n, material).with::<Exit>(|| (c + 1) as f32 - x))
    }
}

/// What each medium takes away per unit of distance, by its index.
const TAKES: [f64; 3] = [0.125, 0.0, 0.25];

struct Told;

impl Stretches for Told {
    fn seen(&self, _: &Ray, _: f32, length: f32, which: usize, _: [u32; 2]) -> Seen {
        let takes = TAKES.get(which).copied().unwrap_or(0.0);
        if length <= 0.0 { Seen::CLEAR } else { Seen { kept: [(-takes * f64::from(length)).exp() as f32; 3], ..Seen::CLEAR } }
    }
}

const COLOUR: [f32; 3] = [0.25, 0.5, 1.0];

/// The colour seen through the depth `tau` from `origin` among `cells`.
fn case(name: &'static str, origin: [f32; 3], cells: &[(i32, u16)], tau: f64) -> Known {
    asked(name, vec![], Ray { origin, dir: [1.0, 0.0, 0.0] }, Arc::new(ray_query::Kept(Cells(cells.to_vec()))), tau)
}

/// The colour seen through the depth `tau` along `ray` into `query`, at the settings `at` of the
/// node's knobs.
fn asked(name: &'static str, at: Vec<(&'static str, &'static str)>, ray: Ray, query: ray_query::Value, tau: f64) -> Known {
    let camera: camera::Value = Arc::new(Rays(vec![ray]));
    let colours: field::Value<Rgb> = Arc::new(Field { values: vec![Rgb(COLOUR)] });
    let expect = Expect::asked(move |got: &field::Value<Rgb>| {
        let want = COLOUR.map(|c| f64::from(c) * (-tau).exp());
        let near = got.values.len() == 1 && (0..3).all(|k| (f64::from(got.values[0][k]) - want[k]).abs() < 1.0e-6);
        if near { vec![] } else { vec![format!("{:?}, not {want:?} within 1e-6", got.values)] }
    });
    let stretch: medium_stretch::Value = Arc::new(Told);
    let list: transmission::Value = Arc::new([0.0, 1.0, 0.5].map(|share| Transmission { share }).to_vec());
    let inputs = vec![given(colours), given(View { w: 1, h: 1, ..View::EMPTY }), given(camera), given(query), given(stretch), given(list)];
    Known { name, at, frames: vec![Frame { inputs, expect: vec![Some(expect)] }] }
}

/// The eye of every case but where one says another.
const EYE: [f32; 3] = [-2.0, 0.5, 0.5];

/// The answers of a node made for a view asking for media between surfaces (or for no
/// transparency): the medium around the cells up to the first met, the rest the shading's.
pub fn answers() -> Vec<Known> {
    // Rays meeting an edge of cells (or passing just beside it): of the medium around the cells as
    // much as lies before what is met on the side asked, 128 where nothing is.
    let edges = ray_query::beside::worked::edges().into_iter().map(|a| {
        let far = if a.hit.material == 0 { 128.0 } else { f64::from(a.hit.t) };
        asked(a.name, a.at, a.ray, a.query, far / 8.0)
    });
    edges.chain([
        // 5 of the medium around the cells: that of material 1, which stands behind, nothing.
        case("a wall", EYE, &[(3, 1)], 5.0 / 8.0),
        // Nothing met: 128 of it.
        case("past every cell", [-2.0, 1.0, 0.5], &[(0, 1), (3, 1)], 16.0),
        // From where it starts, up to the wall.
        case("a wall nearer", [1.0, 0.5, 0.5], &[(3, 1)], 2.0 / 8.0),
        case("up to the water", EYE, &[(0, 2), (1, 2), (3, 1)], 2.0 / 8.0),
        case("from within the water", [0.5, 0.5, 0.5], &[(0, 2), (1, 2), (3, 1)], 0.0),
    ])
    .collect()
}

/// Those of a node going on through what lets light through, water of material 2 before a wall.
#[cfg(test)]
pub fn through() -> Vec<Known> {
    let water = [(0, 2), (1, 2), (2, 2), (3, 1)];
    vec![
        case("a wall", EYE, &[(3, 1)], 5.0 / 8.0),
        case("past every cell", [-2.0, 1.0, 0.5], &water, 16.0),
        // 2 around the cells, 3 of water, the wall touching it.
        case("a wall under water", EYE, &water, 2.0 / 8.0 + 3.0 / 4.0),
        // A ray just inside the water's face at y 1.
        case("grazing the water's face", [-2.0, 1.0 - 1.0 / 16777216.0, 0.5], &water, 2.0 / 8.0 + 3.0 / 4.0),
        case("from within the water", [0.5, 0.5, 0.5], &water, 2.5 / 4.0),
        // 2 and 1 around the cells, 1 of water twice.
        case("two waters apart", EYE, &[(0, 2), (2, 2), (3, 1)], 3.0 / 8.0 + 2.0 / 4.0),
        // Behind it, up to 128 from the eye.
        case("nothing behind the water", EYE, &water[..3], 125.0 / 8.0 + 3.0 / 4.0),
        // Glass of material 3 holds no medium: 2 and 3 around it.
        case("a wall behind glass", EYE, &[(0, 3), (4, 1)], 5.0 / 8.0),
        // Two materials side by side: at the border the medium changes.
        case("water touching glass", EYE, &[(0, 2), (1, 3), (3, 1)], 3.0 / 8.0 + 1.0 / 4.0),
    ]
}

/// Those of a node going on through water, media gathered up to 4 from the eye.
#[cfg(test)]
pub fn near() -> Vec<Known> {
    vec![
        case("a wall beyond the reach", EYE, &[(3, 1)], 4.0 / 8.0),
        case("a wall within it", EYE, &[(1, 1)], 3.0 / 8.0),
        case("past every cell", [-2.0, 1.0, 0.5], &[(0, 1)], 4.0 / 8.0),
        // 2 around the cells and 2 of the 3 of water.
        case("water across it", EYE, &[(0, 2), (1, 2), (2, 2), (3, 1)], 2.0 / 8.0 + 2.0 / 4.0),
        case("water beyond it", EYE, &[(0, 2), (4, 2)], 3.0 / 8.0 + 1.0 / 4.0),
    ]
}
