//! Known answers, derived by hand from cells given here (not any world's): a camera's ray from
//! (-2, 0.5, 0.5) along +x; the medium around the cells takes away 1/8 of the light per unit of
//! distance, that in cells of material 2 1/4, those in the others nothing, none adding any. So a
//! colour c is seen as c exp(-tau), tau the sum of the lengths crossed times what the medium there
//! takes away; in f64, each number within 1e-6.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    field::{self, Field},
    medium_stretch::{self, Seen, Stretches},
    ray_query::{self, Exit, Full, Hit, RayQuery},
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
    let camera: camera::Value = Arc::new(Rays(vec![Ray { origin, dir: [1.0, 0.0, 0.0] }]));
    let query: ray_query::Value = Arc::new(ray_query::Kept(Cells(cells.to_vec())));
    let colours: field::Value<Rgb> = Arc::new(Field { values: vec![Rgb(COLOUR)] });
    let expect = Expect::asked(move |got: &field::Value<Rgb>| {
        let want = COLOUR.map(|c| f64::from(c) * (-tau).exp());
        let near = got.values.len() == 1 && (0..3).all(|k| (f64::from(got.values[0][k]) - want[k]).abs() < 1.0e-6);
        if near { vec![] } else { vec![format!("{:?}, not {want:?} within 1e-6", got.values)] }
    });
    let stretch: medium_stretch::Value = Arc::new(Told);
    let inputs = vec![given(colours), given(View { w: 1, h: 1, ..View::EMPTY }), given(camera), given(query), given(stretch)];
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(expect)] }] }
}

pub fn answers() -> Vec<Known> {
    let eye = [-2.0, 0.5, 0.5];
    vec![
        // 5 of the medium around the cells: that of material 1, which stands behind, nothing.
        case("a wall", eye, &[(3, 1)], 5.0 / 8.0),
        // Nothing met: 128 of it.
        case("past every cell", [-2.0, 1.0, 0.5], &[(0, 1), (3, 1)], 16.0),
        // From where it starts, up to the wall.
        case("a wall nearer", [1.0, 0.5, 0.5], &[(3, 1)], 2.0 / 8.0),
    ]
}
