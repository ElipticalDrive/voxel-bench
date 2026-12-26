//! Relief mapping's search (Policarpo, Oliveira and Comba, I3D 2005) over a heightfield: a
//! linear search in fixed steps (the knob `step`, in cells of the plane) along the ray, the
//! last point its end, for the
//! first point inside a column's solid span, then a binary search (`refine` halvings) between
//! it and the step before. Cheap per step, no column-by-column stepping.
//! Lossy by design: a feature thinner than a step is missed, the distance of a hit is the
//! search's (within a step's `2^-refine` of the surface), and the orientation is derived from the
//! cells of the last two points; and at most [`MOST`] points of a ray are searched, so what stands
//! farther than that many steps is missed, however long the ray. It scores
//! below 100 % against the references.
use crate::edges::{
    heightfield::{self, Heightfield},
    ray_query::{self, Finds, Hit, Members},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Ray, Read, Write};

/// The plane's axes in a ray's coordinates.
const AXES: [usize; 2] = [0, 2];
/// The step between points, in cells of the plane; and the halvings of the binary search.
const STEP: f64 = 0.5;
const REFINE: f64 = 6.0;
/// A step below [`LEAST`] is [`LEAST`]; at most [`MOST`] points of a ray; at most [`HALVINGS`].
const LEAST: f32 = 1.0 / 64.0;
const MOST: f32 = 16384.0;
const HALVINGS: u32 = 30;

/// The march over heightfield `H`: its bounds (asked once when it is made, once a frame), step
/// and halvings.
pub struct March<H>(H, ([i32; 2], [i32; 2]), f32, u32);

impl<H: Heightfield> March<H> {
    /// The column's material if the point is inside a solid span (0: none), and its cell.
    fn solid(&self, p: [f32; 3]) -> (u16, [i32; 3]) {
        let (lo, hi) = self.1;
        let c = p.map(|v| v.clamp(-1.0e9, 1.0e9).floor() as i32);
        if c[0] < lo[0] || c[0] >= hi[0] || c[2] < lo[1] || c[2] >= hi[1] {
            return (0, c);
        }
        match self.0.column(c[0], c[2]) {
            Some(col) if col.bottom <= c[1] && c[1] <= col.top => (col.material, c),
            _ => (0, c),
        }
    }
}

impl<H: Heightfield> Finds for March<H> {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        let (lo, hi) = self.1;
        if (0..2).any(|i| hi[i] <= lo[i]) {
            return None;
        }
        let (o, d) = (ray.origin, ray.dir);
        // Where the ray is within the plane's box (each axis [lo, hi)) within [0, tmax].
        let (mut t0, mut t1) = (0.0f32, tmax);
        // The axis whose plane the ray entered the box by (none: it starts inside).
        let mut entered = None;
        for (i, a) in AXES.into_iter().enumerate() {
            let (l, h) = (lo[i] as f32, hi[i] as f32);
            let (before, past) = if d[a] > 0.0 { (o[a] < l, o[a] >= h) } else { (o[a] >= h, o[a] < l) };
            if past || (d[a] == 0.0 && before) {
                return None;
            }
            if d[a] == 0.0 {
                continue;
            }
            let (near, far) = if d[a] > 0.0 { (l, h) } else { (h, l) };
            let (near, far) = ((near - o[a]) / d[a], (far - o[a]) / d[a]);
            if before && near >= t0 {
                t0 = near;
                entered = Some(a);
            }
            t1 = t1.min(far);
        }
        if t0 > t1 {
            return None;
        }
        let along = d[0].abs().max(d[2].abs());
        let along = if along == 0.0 { d[1].abs() } else { along };
        if along == 0.0 {
            return None;
        }
        let dt = self.2.max(LEAST) / along;
        let at = |t: f32| [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
        // The last point is the end: no point past it, and none more where a step ends on it.
        let samples = ((t1 - t0) / dt).ceil().clamp(0.0, MOST) as u32;
        let (mut found, mut before) = (None, t0);
        for k in 0..=samples {
            let t = (t0 + k as f32 * dt).min(t1);
            if self.solid(at(t)).0 != 0 {
                found = Some((t, k));
                break;
            }
            before = t;
        }
        let (t, first) = found?;
        let (mut below, mut upper) = (before, t);
        for _ in 0..self.3.min(HALVINGS) {
            let mid = 0.5 * (below + upper);
            if self.solid(at(mid)).0 != 0 {
                upper = mid;
            } else {
                below = mid;
            }
        }
        let (material, cell) = self.solid(at(upper));
        let cb = self.solid(at(below)).1;
        Some(Hit::of(none, upper, cell, material).orientation(|| {
            if first == 0 {
                return ray_query::face(entered, d);
            }
            // The face entered: of the axes the cell changed along, the last crossed.
            let mut axis = None;
            let mut latest = f32::NEG_INFINITY;
            for a in 0..3 {
                if cb[a] != cell[a] && d[a] != 0.0 {
                    let boundary = if d[a] > 0.0 { cell[a] } else { cell[a] + 1 };
                    let ta = (boundary as f32 - o[a]) / d[a];
                    if ta >= latest {
                        (latest, axis) = (ta, Some(a));
                    }
                }
            }
            ray_query::face(axis, d)
        }))
    }
}

/// The same search in WGSL.
const WGSL: &str = "
// The material of the column holding the point if it is inside a solid span, else 0.
fn $self.solid(p: vec3<f32>, lo: vec2<i32>, hi: vec2<i32>) -> u32 {
    let c = vec3<i32>(floor(clamp(p, vec3<f32>(-1.0e9), vec3<f32>(1.0e9))));
    if (c.x < lo.x || c.x >= hi.x || c.z < lo.y || c.z >= hi.y) { return 0u; }
    let col = $heightfield.column(c.x, c.z);
    if (col.material != 0u && col.bottom <= c.y && c.y <= col.top) { return col.material; }
    return 0u;
}

fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var miss: $type.query;
    let lo = $heightfield.bounds_min();
    let hi = $heightfield.bounds_max();
    if (any(hi <= lo)) { return miss; }
    let o = ray.origin;
    let d = ray.dir;
    let lof = vec2<f32>(lo);
    let hif = vec2<f32>(hi);
    var t0 = 0.0;
    var t1 = tmax;
    var entered = -1;
    for (var i = 0; i < 2; i++) {
        let a = 2 * i;
        let under = o[a] < lof[i];
        let over = o[a] >= hif[i];
        if (select(under, over, d[a] > 0.0) || (d[a] == 0.0 && over)) { return miss; }
        if (d[a] == 0.0) { continue; }
        let near = (select(hif[i], lof[i], d[a] > 0.0) - o[a]) / d[a];
        let far = (select(lof[i], hif[i], d[a] > 0.0) - o[a]) / d[a];
        if (select(over, under, d[a] > 0.0) && near >= t0) { t0 = near; entered = a; }
        t1 = min(t1, far);
    }
    if (!(t0 <= t1)) { return miss; }
    var along = max(abs(d.x), abs(d.z));
    if (along == 0.0) { along = abs(d.y); }
    if (along == 0.0) { return miss; }
    let dt = max(f32($knob.step), 0.015625) / along;
    let samples = u32(clamp(ceil((t1 - t0) / dt), 0.0, 16384.0));
    var t = 0.0;
    var before = t0;
    var found = false;
    var first = 0u;
    for (var k = 0u; k <= samples; k++) {
        t = min(t0 + f32(k) * dt, t1);
        if ($self.solid(o + d * t, lo, hi) != 0u) { found = true; first = k; break; }
        before = t;
    }
    if (!found) { return miss; }
    var below = before;
    var upper = t;
    let halvings = min(u32($knob.refine), 30u);
    for (var k = 0u; k < halvings; k++) {
        let mid = 0.5 * (below + upper);
        if ($self.solid(o + d * mid, lo, hi) != 0u) { upper = mid; } else { below = mid; }
    }
    let p = o + d * upper;
    let cell = vec3<i32>(floor(clamp(p, vec3<f32>(-1.0e9), vec3<f32>(1.0e9))));
    var h: $type.query;
    h.t = upper; h.cx = cell.x; h.cy = cell.y; h.cz = cell.z;
    h.material = $self.solid(p, lo, hi);
$holds query.orientation
    var axis = entered;
    if (first != 0u) {
        axis = -1;
        let cb = vec3<i32>(floor(clamp(o + d * below, vec3<f32>(-1.0e9), vec3<f32>(1.0e9))));
        var latest = -FAR;
        for (var a = 0; a < 3; a++) {
            if (cb[a] != cell[a] && d[a] != 0.0) {
                let boundary = select(cell[a] + 1, cell[a], d[a] > 0.0);
                let ta = (f32(boundary) - o[a]) / d[a];
                if (ta >= latest) { latest = ta; axis = a; }
            }
        }
    }
    h.nx = 0.0; h.ny = 0.0; h.nz = 0.0;
    if (axis >= 0) {
        let n = select(1.0, -1.0, d[axis] > 0.0);
        if (axis == 0) { h.nx = n; } else if (axis == 1) { h.ny = n; } else { h.nz = n; }
    }
$end
    return h;
}
";

/// The node; its fields: the step and the halvings refining a crossing.
pub struct Node(f32, u32);

/// Its query, for scalar code built together (the heightfield compiled in where the build gives
/// it as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn cast<H: Heightfield>(node: &Node, heightfield: H) -> March<H> {
    let bounds = heightfield.bounds();
    March(heightfield, bounds, node.0, node.1)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let field: &heightfield::Value = io.input(0);
        ray_query::put(io, 0, cast(self, field.clone()));
    }
}

pub type Is<'s> = crate::nodes::height_query::HeightQuery<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![heightfield::port("heightfield")],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        knobs: vec![
            KnobDecl { name: "step", default: Some(STEP), doc: "the distance between points of the linear search, in cells of the plane (at least 1/64)", ..Default::default() },
            KnobDecl { name: "refine", default: Some(REFINE), doc: "the halvings of the binary search", step: 1.0, ..Default::default() },
        ],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("cast", Domain::Open)
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{cast}"))],
        meta: &[("is", "technique")],
        // It decides no corner case: which cell of those met at once it reports, if any, is where
        // its samples fall.
        loss: mr_core::Loss::Design,
        ..Component::new(
            "Searches along the ray in fixed steps for the first point inside a column, then halves: lossy, thin features missed.",
            mr_core::node_maker(|k| Box::new(Node(k.get("step") as f32, k.get("refine") as u32))),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::edges::ray_query::{RayQuery, Set};
    use super::*;
    use crate::edges::ray_query::{Full, Rules, nearest_cell_in};
    use crate::same_bits::Made;

    fn march(h: heightfield::Given, step: f32, refine: u32) -> March<heightfield::Given> {
        let bounds = h.bounds();
        March(h, bounds, step, refine)
    }

    #[test]
    fn a_ray_down_onto_one_column() {
        let column = heightfield::Column { bottom: 0, top: 0, material: 3 };
        let h = heightfield::Given { bounds: ([0, 0], [1, 1]), columns: vec![([0, 0], column)] };
        let ray = Ray { origin: [0.5, 3.0, 0.5], dir: [0.0, -1.0, 0.0] };
        let hit: Hit<Full> = march(h, 0.125, 12).cast(&ray, 1000.0).unwrap();
        assert_eq!((hit.cell, hit.material), ([0, 0, 0], 3));
        assert!((hit.t - 2.0).abs() <= 2.0f32.powi(-12), "{}", hit.t);
    }

    #[test]
    fn the_face_entered_is_given() {
        let column = heightfield::Column { bottom: 0, top: 0, material: 3 };
        let one = || heightfield::Given { bounds: ([0, 0], [1, 1]), columns: vec![([0, 0], column)] };
        let two = || heightfield::Given {
            bounds: ([0, 0], [2, 1]),
            columns: vec![([0, 0], column), ([1, 0], heightfield::Column { bottom: 0, top: 2, material: 3 })],
        };
        let cases = [
            (one(), [0.5, 3.0, 0.5], [0.0, -1.0, 0.0], 2.0078125, [0, 0, 0], [0.0, 1.0, 0.0]),
            (one(), [-1.5, 0.5, 0.5], [1.0, 0.0, 0.0], 1.5, [0, 0, 0], [-1.0, 0.0, 0.0]),
            (two(), [-0.5, 1.5, 0.5], [1.0, 0.0, 0.0], 1.5, [1, 1, 0], [-1.0, 0.0, 0.0]),
            (two(), [-0.75, 2.5, 0.5], [1.0, -0.5, 0.0], 1.75, [1, 1, 0], [-1.0, 0.0, 0.0]),
        ];
        for (h, origin, dir, t, cell, normal) in cases {
            let hit: Hit<Full> = march(h, 0.5, 6).cast(&Ray { origin, dir }, 1000.0).unwrap();
            assert_eq!((hit.t, hit.cell, hit.part::<ray_query::Orientation>()), (t, cell, normal), "{origin:?}");
        }
    }

    #[test]
    fn a_ray_ending_on_a_surface_hits_it() {
        let column = heightfield::Column { bottom: 0, top: 0, material: 3 };
        let h = heightfield::Given { bounds: ([0, 0], [1, 1]), columns: vec![([0, 0], column)] };
        let ray = Ray { origin: [0.5, -2.25, 0.5], dir: [0.0, 1.0, 0.0] };
        let hit: Hit<Full> = march(h, 0.5, 6).cast(&ray, 2.25).unwrap();
        assert_eq!((hit.t, hit.cell, hit.part::<ray_query::Orientation>()), (2.25, [0, 0, 0], [0.0, -1.0, 0.0]));
    }

    /// Every hit is in a solid cell; of the rays the reference hits, at least 80 % name its cell (measured 86 %: steep rays step far in y).
    #[test]
    fn hits_are_solid_and_mostly_the_references() {
        let mut made = Made::new(7);
        let (mut asked, mut agreed, mut hits) = (0, 0, 0);
        for k in 0..300 {
            let mut columns = vec![];
            for z in 0..6 {
                for x in 0..6 {
                    if made.chance(2, 3) {
                        let bottom = made.below(4) as i32;
                        let top = bottom + made.below(3) as i32;
                        columns.push(([x, z], heightfield::Column { bottom, top, material: 1 + made.below(3) as u16 }));
                    }
                }
            }
            let h = heightfield::Given { bounds: ([0, 0], [6, 6]), columns };
            let cells = heightfield::cells(&h);
            let ours = march(h, 0.125, 12);
            for _ in 0..40 {
                let ray = made.ray_at([0; 3], [6, 8, 6]);
                let got: Option<Hit<Full>> = ours.cast(&ray, 1000.0);
                let want = nearest_cell_in(&cells, &ray, 1000.0, Rules::default(), Full::NONE);
                if let Some(g) = &got {
                    hits += 1;
                    assert!(cells.iter().any(|(c, m)| *c == g.cell && *m == g.material), "{k}: {ray:?} {g:?}");
                }
                if let Some(w) = want {
                    asked += 1;
                    agreed += got.is_some_and(|g| g.cell == w.cell) as u32;
                }
            }
        }
        assert!(hits > 0 && asked > 0);
        assert!(agreed * 100 >= asked * 80, "{agreed} of {asked}");
    }
}
