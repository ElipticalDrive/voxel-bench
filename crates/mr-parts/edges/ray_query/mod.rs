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

/// How a ray meets cells where it touches their faces, edges or corners (it starts on a face
/// two cells share, passes exactly through an edge or corner between cells): the corner case
/// `contact` the walk references decide, a knob of theirs with these modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contact {
    /// Cells are closed boxes along every axis the ray moves on: a cell it only touches is hit
    /// at the touch; of equal `t` the first in the list; the normal is the lowest axis among
    /// those entered last. Along an axis it does not move on, a cell holds `[lo, lo + 1)`.
    Touch,
    /// The cells a walk stepping one face at a time visits: it starts in the cell holding the
    /// origin (each axis `[lo, lo + 1)`), crosses the faces in the order met, of faces met at
    /// once the lower axis first; a cell it is in for no length is visited only when it
    /// enters it by lower axes than it leaves by. Of equal `t` the first visited; the normal is
    /// the axis of the last face crossed into the cell.
    Step,
}

impl Contact {
    /// The modes of the knob `contact`, in its values' order.
    pub const MODES: &'static [mr_core::Mode] = &[mr_core::Mode { value: 0.0, name: "touch" }, mr_core::Mode { value: 1.0, name: "step" }];

    /// The mode the knob's value picks.
    pub fn of(value: f64) -> Contact {
        if value == 1.0 { Contact::Step } else { Contact::Touch }
    }
}

/// The rays asked of a ray query that exercise [`Contact`]: from points on faces, through edges
/// and corners between cells, along faces. A region of what is asked of the query, not of the
/// query itself (every query lies inside); a probe states the knobs making its rays so.
pub const CONTACTS: mr_core::Region = mr_core::Region { name: "contacts", ty: std::any::TypeId::of::<Value>, contains: |_| true };

/// The walk references' case: [`Contact`], exercised by [`CONTACTS`].
pub const CONTACT_CASE: mr_core::Case = mr_core::Case { knob: "contact", any: None, made: &[CONTACTS] };

/// The knob of [`CONTACT_CASE`], at its default `touch`.
pub fn contact_knob() -> mr_core::KnobDecl {
    mr_core::KnobDecl { name: "contact", default: 0.0, doc: "how a ray meets faces, edges and corners: 0 touch, 1 step (Contact)", modes: Contact::MODES }
}

/// [`nearest_cell`] in mode `contact`.
pub fn nearest_cell_in(cells: &[([i32; 3], u16)], ray: &Ray, tmax: f32, contact: Contact) -> Option<Hit> {
    match contact {
        Contact::Touch => nearest_cell(cells, ray, tmax),
        Contact::Step => stepped_cell(cells, ray, tmax),
    }
}

/// The first cell of `cells` a walk stepping face by face visits ([`Contact::Step`]), each cell
/// tested on its own: the distances at which the ray enters and leaves each axis's slab of it.
fn stepped_cell(cells: &[([i32; 3], u16)], ray: &Ray, tmax: f32) -> Option<Hit> {
    // The best so far, ordered by (t in, t out, axes entered at t in).
    let mut best: Option<(Hit, f32, usize)> = None;
    'cells: for &(cell, material) in cells {
        let (mut entry, mut exit) = ([None; 3], [f32::INFINITY; 3]);
        for a in 0..3 {
            let (o, d, lo) = (ray.origin[a], ray.dir[a], cell[a] as f32);
            let inside = o >= lo && o < lo + 1.0;
            if d == 0.0 {
                if !inside {
                    continue 'cells;
                }
                continue;
            }
            let (enter, leave) = if d > 0.0 { ((lo - o) / d, (lo + 1.0 - o) / d) } else { ((lo + 1.0 - o) / d, (lo - o) / d) };
            if !inside {
                if enter < 0.0 {
                    continue 'cells;
                }
                entry[a] = Some(enter);
            }
            exit[a] = leave;
        }
        let t_in = entry.iter().flatten().fold(0.0f32, |m, &e| m.max(e));
        let t_out = exit.iter().fold(f32::INFINITY, |m, &e| m.min(e));
        if t_in > tmax || t_in > t_out {
            continue;
        }
        let entering: Vec<usize> = (0..3).filter(|&a| entry[a] == Some(t_in)).collect();
        if t_in == t_out && !entering.is_empty() {
            let leaving = (0..3).filter(|&a| exit[a] == t_out).min().unwrap_or(3);
            if entering.iter().any(|&a| a > leaving) {
                continue;
            }
        }
        let mut normal = [0i8; 3];
        let mut t = t_in;
        if let Some(&a) = entering.last() {
            normal[a] = if ray.dir[a] > 0.0 { -1 } else { 1 };
            t = entry[a].expect("entered");
        }
        let key = (t_in, t_out, entering.len());
        if best.as_ref().is_some_and(|(b, out, n)| (b.t, *out, *n) <= key) {
            continue;
        }
        best = Some((Hit { t, cell, normal, material }, t_out, entering.len()));
    }
    best.map(|(h, ..)| h)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn cast(cells: &[[i32; 3]], origin: [f32; 3], dir: [f32; 3], contact: Contact) -> Option<([i32; 3], f32, [i8; 3])> {
        let cells: Vec<([i32; 3], u16)> = cells.iter().map(|&c| (c, 1)).collect();
        nearest_cell_in(&cells, &Ray { origin, dir }, 1000.0, contact).map(|h| (h.cell, h.t, h.normal))
    }

    /// A ray starting on the face x = 1 between cells (0, 0, 0) and (1, 0, 0), only the first
    /// filled: touching, it is hit at once whichever way the ray goes; stepping, the ray starts
    /// in (1, 0, 0) (each axis [lo, lo + 1)), so going +x it never meets the filled cell and
    /// going -x it enters it at once through the face x = 1 (t = -0, as (0 + 1 - 1) / -1).
    #[test]
    fn a_ray_starting_on_a_shared_face() {
        let (o, at) = ([1.0, 0.5, 0.5], [0, 0, 0]);
        assert_eq!(cast(&[at], o, [1.0, 0.0, 0.0], Contact::Touch), Some((at, 0.0, [0, 0, 0])));
        assert_eq!(cast(&[at], o, [1.0, 0.0, 0.0], Contact::Step), None);
        assert_eq!(cast(&[at], o, [-1.0, 0.0, 0.0], Contact::Touch), Some((at, 0.0, [0, 0, 0])));
        let stepped = cast(&[at], o, [-1.0, 0.0, 0.0], Contact::Step).unwrap();
        assert_eq!((stepped.0, stepped.2), (at, [1, 0, 0]));
        assert!(stepped.1 == 0.0 && stepped.1.is_sign_negative());
    }

    /// A ray from (0.5, 0.5, 0.5) along (1, 1, 0) passes through the edge x = y = 1 at t = 0.5.
    /// Touching, either side cell is hit there, and the diagonal cell's normal is the lower
    /// axis; stepping, x is crossed first: only the side cell across x is visited, and the
    /// diagonal is entered last across y.
    #[test]
    fn a_ray_through_an_edge() {
        let (o, d) = ([0.5, 0.5, 0.5], [1.0, 1.0, 0.0]);
        for (side, normal) in [([1, 0, 0], [-1, 0, 0]), ([0, 1, 0], [0, -1, 0])] {
            assert_eq!(cast(&[side], o, d, Contact::Touch), Some((side, 0.5, normal)));
        }
        assert_eq!(cast(&[[1, 0, 0]], o, d, Contact::Step), Some(([1, 0, 0], 0.5, [-1, 0, 0])));
        assert_eq!(cast(&[[0, 1, 0]], o, d, Contact::Step), None);
        assert_eq!(cast(&[[1, 1, 0]], o, d, Contact::Touch), Some(([1, 1, 0], 0.5, [-1, 0, 0])));
        assert_eq!(cast(&[[1, 1, 0]], o, d, Contact::Step), Some(([1, 1, 0], 0.5, [0, -1, 0])));
        // Both the side across x and the diagonal: of equal t the one visited first.
        assert_eq!(cast(&[[1, 1, 0], [1, 0, 0]], o, d, Contact::Step), Some(([1, 0, 0], 0.5, [-1, 0, 0])));
    }

    /// Along a face (no motion across it), a cell holds [lo, lo + 1) in both modes.
    #[test]
    fn a_ray_along_a_face() {
        let (o, d) = ([0.5, 1.0, 0.5], [1.0, 0.0, 0.0]);
        for contact in [Contact::Touch, Contact::Step] {
            assert_eq!(cast(&[[2, 0, 0]], o, d, contact), None);
            assert_eq!(cast(&[[2, 1, 0]], o, d, contact), Some(([2, 1, 0], 1.5, [-1, 0, 0])));
        }
    }
}
