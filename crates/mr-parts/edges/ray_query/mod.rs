//! A ray query: asked along a ray, answers with the first hit.
use std::sync::Arc;

use mr_core::{ApiType, Difference, Element, Port, Ray, math::rounding_steps};

/// Where a ray first meets the world. A hit's material is never 0 (empty): stored, a `Hit`
/// with material 0 means nothing was hit ([`Hit::MISS`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Distance along the ray, in units of its direction.
    pub t: f32,
    /// The cell hit.
    pub cell: [i32; 3],
    /// The outward normal of the face entered (all zero if the ray starts inside the cell).
    pub normal: [i8; 3],
    pub material: u16,
}

impl Hit {
    pub const MISS: Hit = Hit { t: 0.0, cell: [0; 3], normal: [0; 3], material: 0 };
}

/// What WGSL code sees of a hit, and what a provider of `cast` defines:
const WGSL: &str = "struct Hit { t: f32, cx: i32, cy: i32, cz: i32, nx: i32, ny: i32, nz: i32, material: u32 }
// A ray query provides: fn $self.PORT.cast(ray: Ray, tmax: f32) -> Hit (material 0: nothing hit)
";

impl Element for Hit {
    const WORDS: usize = 8;
    const TYPES: &'static [ApiType] = &[ApiType { api: "wgsl", name: "Hit", decls: WGSL }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(self.t.to_bits());
        out.extend(self.cell.map(|c| c as u32));
        out.extend(self.normal.map(|n| n as i32 as u32));
        out.push(self.material as u32);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Hit {
            t: f32::from_bits(w[0]),
            cell: [w[1] as i32, w[2] as i32, w[3] as i32],
            normal: [w[4] as i32 as i8, w[5] as i32 as i8, w[6] as i32 as i8],
            material: w[7] as u16,
        }
    }
    /// A wrong cell (another cell or material, or a hit for a miss); else the normal entered,
    /// and t in rounding steps.
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(|a, b| {
        if a.cell != b.cell || a.material != b.material {
            return vec![Difference { kind: "wrong cell", steps: None }];
        }
        let mut out = vec![];
        if a.normal != b.normal {
            out.push(Difference { kind: "normal", steps: None });
        }
        if a.t.to_bits() != b.t.to_bits() {
            out.push(Difference { kind: "t", steps: Some(rounding_steps(a.t, b.t)) });
        }
        out
    });
}

/// A port carrying a ray query. Its empty value: every ray misses.
pub fn port(name: &'static str) -> Port {
    Port::of::<Value>(name).code("wgsl", WGSL).empty(mr_core::Empty {
        native: || Box::new(Arc::new(Misses) as Value),
        code: &[("wgsl", "fn $self.value.cast(ray: Ray, tmax: f32) -> Hit {\n    var miss: Hit;\n    return miss;\n}\n")],
    })
}

/// The empty ray query: nothing to hit.
struct Misses;

impl RayQuery for Misses {
    fn cast(&self, _: &Ray, _: f32) -> Option<Hit> {
        None
    }
}

pub trait RayQuery {
    /// The first hit with `0 <= t <= tmax`, if any.
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit>;
}

/// The references' walk: `ray` against the box of every cell of `cells`, the nearest kept;
/// of equal `t`, the first in `cells` (references list cells in (z, y, x) order). Slow by
/// design and simple enough to trust.
pub fn nearest_cell(cells: &[([i32; 3], u16)], ray: &Ray, tmax: f32) -> Option<Hit> {
    let mut best: Option<Hit> = None;
    for &(cell, material) in cells {
        let (mut t0, mut t1, mut axis) = (0.0f32, tmax, None);
        let mut miss = false;
        for a in 0..3 {
            let (o, d, lo) = (ray.origin[a], ray.dir[a], cell[a] as f32);
            if d == 0.0 {
                miss |= o < lo || o >= lo + 1.0;
                continue;
            }
            let (ta, tb) = ((lo - o) / d, (lo + 1.0 - o) / d);
            let (near, far) = if ta < tb { (ta, tb) } else { (tb, ta) };
            if near > t0 {
                (t0, axis) = (near, Some(a));
            }
            t1 = t1.min(far);
        }
        if miss || t0 > t1 || best.is_some_and(|b| b.t <= t0) {
            continue;
        }
        let mut normal = [0i8; 3];
        if let Some(a) = axis {
            normal[a] = if ray.dir[a] > 0.0 { -1 } else { 1 };
        }
        best = Some(Hit { t: t0, cell, normal, material });
    }
    best
}

/// What a ray-query edge carries.
pub type Value = Arc<dyn RayQuery + Send + Sync>;


/// For known answers: rays asked with their `tmax` and the hit expected of each (`None`: none).
pub fn answers(asked: Vec<(Ray, f32, Option<Hit>)>) -> mr_core::known::Expect {
    mr_core::known::Expect::asked(move |q: &Value| {
        asked
            .iter()
            .filter_map(|(ray, tmax, want)| {
                let got = q.cast(ray, *tmax);
                (got != *want).then(|| format!("{ray:?} up to {tmax}: {got:?}, expected {want:?}"))
            })
            .collect()
    })
}
