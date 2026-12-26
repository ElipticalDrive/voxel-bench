//! Known answers, derived by hand from a query given here (not any world's), with the default 4
//! occlusion rays: it answers only short rays (t up to 2) heading +x and -z from points at x < 1,
//! so of a face's four turned diagonals those pointing that way are occluded; or every short ray.
//! Then water, a ray starting within it: of material 2, its number 1 times its texture of one texel
//! (0.5, 0.25, 0.75), so of mean 0.5; or of material 3, letting half through, no texture.
use std::sync::Arc;

use crate::edges::{
    camera_data::View,
    ray_query::{self, Exit, Full, Hit, RayQuery},
    sky_openness::Value,
    the_world::materials::{pictures::{self, Picture, TRANSMISSION, Textures}, transmission::{self, Transmission}},
};
use mr_core::Ray;
use mr_core::known::{Expect, Frame, Known, given};

/// Occludes short rays: heading +x and -z from points at x < 1, or everywhere.
struct Wall {
    everywhere: bool,
}

const WALL: Hit<Full> = ray_query::axis_hit(1.0, [1, 0, 3], [-1, 0, 0], 1);

impl RayQuery<Full> for Wall {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        let heading = ray.dir[0] > 0.0 && ray.dir[2] < 0.0 && ray.origin[0] < 1.0;
        ((self.everywhere || heading) && tmax <= 2.0).then_some(WALL)
    }
}

/// A bed's water, from the origin's height up to 1 above it, of the materials 2 and 3 in this order
/// from below, or of 2 alone; above it the lid of [`Shape::Lid`], or nothing.
#[derive(Clone, Copy)]
struct Water {
    two: bool,
    lid: bool,
}

impl RayQuery<Full> for Water {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        let (y, up) = (ray.origin[1], ray.dir[1]);
        if up <= 0.0 {
            return None;
        }
        let tops: &[(f32, u16)] = if self.two { &[(0.5, 2), (1.0, 3)] } else { &[(1.0, 2)] };
        if let Some(&(top, material)) = tops.iter().find(|(top, _)| *top > y) {
            return Some(Hit { material, ..ray_query::axis_hit(0.0, [0; 3], [0; 3], 1) }.with::<Exit>(|| (top - y) / up));
        }
        let t = (3f32.sqrt() - y) / up;
        (self.lid && t <= tmax).then_some(Hit { t, ..WALL })
    }
}

/// The inputs of a node whose query is `q`.
fn inputs(q: impl RayQuery<Full> + Send + Sync + 'static) -> Vec<Option<mr_core::Value>> {
    let texel = Picture { size: [1, 1], texels: vec![[0.5, 0.25, 0.75]] };
    let data: &[[Option<u32>; 6]] = &[[None; 6], [Some(0); 6]];
    let pics: pictures::Value = Arc::new(Textures::packed_with(&[texel], &[[None; 6]; 3], &[(TRANSMISSION, data)]));
    let numbers: transmission::Value = Arc::new([0.0, 1.0, 0.5].map(|share| Transmission { share }).to_vec());
    vec![given(View::EMPTY), given(Arc::new(ray_query::Kept(q)) as ray_query::Value), given(pics), given(numbers)]
}

/// A bed at the origin looking up through `water`: how open the sky is by four rays and truly.
fn bed(name: &'static str, water: Water, [few, all]: [f32; 2]) -> Known {
    let asked = |want: f32| Expect::asked(move |v: &Value| {
        let got = v.open([0.0; 3], [0.0, 1.0, 0.0], [3, 5]);
        ((got - want).abs() > 1.0 / 128.0).then(|| format!("a bed under water: {got}, expected {want}")).into_iter().collect()
    });
    Known { name, at: vec![], frames: vec![Frame { inputs: inputs(water), expect: vec![Some(asked(few)), Some(asked(all))] }] }
}

/// A look through `wall`, asked at each point, its surface facing so: how open the sky is there.
fn look(name: &'static str, wall: Wall, asked: [([f32; 3], [f32; 3], f32); 4]) -> Known {
    let expect = Expect::asked(move |v: &Value| {
        let wrong = |&(p, n, want): &([f32; 3], [f32; 3], f32)| {
            let got = v.open(p, n, [3, 5]);
            (got != want).then(|| format!("at {p:?} facing {n:?}: {got}, expected {want}"))
        };
        asked.iter().filter_map(wrong).collect()
    });
    let inputs = inputs(wall);
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(expect)] }] }
}

/// What is met by the rays asked for the truth, as long as a diagonal of 2 is, 2 sqrt 3 in the
/// world: nothing; all heading to +x, a wall at the point's side; a lid sqrt 3 above the origin,
/// met where the way to it, sqrt 3 over the direction's height, is no longer than the ray.
enum Shape {
    Open,
    Side,
    Lid,
}

impl RayQuery<Full> for Shape {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        let met = match self {
            Shape::Open => false,
            Shape::Side => ray.dir[0] > 0.0,
            Shape::Lid => ray.dir[1] > 0.0 && 3f32.sqrt() / ray.dir[1] <= tmax,
        };
        met.then_some(WALL)
    }
}

/// The truth among `shape`, of a surface at the origin facing so, to within 1/128.
fn truly(name: &'static str, shape: Shape, asked: Vec<([f32; 3], f32)>) -> Known {
    let expect = Expect::asked(move |v: &Value| {
        let wrong = |&(n, want): &([f32; 3], f32)| {
            let got = v.open([0.0; 3], n, [3, 5]);
            let near = (got - want).abs() <= 1.0 / 128.0 && got.to_bits() == v.open([0.0; 3], n, [8, 1]).to_bits();
            (!near).then(|| format!("facing {n:?}: truly {got}, expected {want}"))
        };
        asked.iter().filter_map(wrong).collect()
    });
    let inputs = inputs(shape);
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![None, Some(expect)] }] }
}

/// With eight rays off a surface facing `up` below the lid: their heights are the roots of 1/16,
/// 3/16, .. 15/16, and the two below 1/2 pass the lid by.
fn eight(up: [f32; 3]) -> Known {
    let expect = Expect::asked(move |v: &Value| {
        let got = v.open([0.0; 3], up, [3, 5]);
        (got != 0.25).then(|| format!("eight rays under a lid: {got}, expected 0.25")).into_iter().collect()
    });
    let inputs = inputs(Shape::Lid);
    Known { name: "a lid reached by six rays of eight", at: vec![("occlusion_rays", "8")], frames: vec![Frame { inputs, expect: vec![Some(expect), None] }] }
}

pub fn answers() -> Vec<Known> {
    let (near, far) = ([0.5, 0.5, 4.0], [1.5, 0.5, 4.0]);
    let (back, up, none) = ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [0.0; 3]);
    // Facing -z: diagonals 0-3 turned to its side are (-1,-1,-1), (1,-1,-1), (-1,1,-1),
    // (1,1,-1); at x 0.5 two head +x. At x 1.5 nothing is occluded. Facing +y: (1,1,1),
    // (-1,1,1), (-1,1,-1), (1,1,-1); one heads +x and -z.
    let wall = [(near, back, 0.5), (far, back, 1.0), (near, up, 0.75), (near, none, 1.0)];
    let closed = [(near, back, 0.0), (far, back, 0.0), (near, up, 0.0), (near, none, 1.0)];
    vec![
        look("half, a quarter and nothing occluded, no orientation", Wall { everywhere: false }, wall),
        look("everything occluded, no orientation", Wall { everywhere: true }, closed),
        truly("an open plane, truly", Shape::Open, vec![(up, 1.0), (back, 1.0), (none, 1.0)]),
        // It fills half of what a surface along it looks to, all of what one before it does.
        truly("a wall over half the hemisphere, truly", Shape::Side, vec![(up, 0.5), (back, 0.5), ([1.0, 0.0, 0.0], 0.0), ([-1.0, 0.0, 0.0], 1.0), (none, 1.0)]),
        // The ray reaches the lid where its height is at least 1/2, within 60 degrees of straight
        // up: 1 - cos^2 60 = 3/4 of the cosine's weight. Rays as long as their direction's length
        // times 2 alone would reach another part.
        truly("a lid reached by the steeper rays, truly", Shape::Lid, vec![(up, 0.25), ([0.0, -1.0, 0.0], 1.0)]),
        eight(up),
        // Under the open sky the water's share, 0.5; of two waters touching one surface, the first
        // met; under a lid nothing by the four diagonals, all reaching it, truly the share of the
        // quarter passing it by.
        bed("a bed under water open to the sky", Water { two: false, lid: false }, [0.5; 2]),
        bed("a bed under two waters touching", Water { two: true, lid: false }, [0.5; 2]),
        bed("a bed under water and a lid", Water { two: false, lid: true }, [0.0, 0.125]),
    ]
}

/// Those of a node made without textures: the water of number 1 lets all through.
#[cfg(test)]
pub fn untextured() -> Vec<Known> {
    vec![bed("a bed under clear water", Water { two: false, lid: false }, [1.0; 2])]
}

/// Those of a node made without transparency: water stops every ray.
#[cfg(test)]
pub fn opaque() -> Vec<Known> {
    vec![bed("a bed under what stops light", Water { two: false, lid: false }, [0.0; 2])]
}
