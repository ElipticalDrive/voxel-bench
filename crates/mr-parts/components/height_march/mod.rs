//! A heightfield march: steps a ray column by column through a heightfield's (x, z) bounds
//! (Amanatides and Woo in the plane) and stops at the first column whose solid span the ray
//! meets while over it. One ray per call, any camera. It hits what a walk stepping cell by cell
//! would: the faces of columns and the ends of their spans are crossed in the order met, of
//! those met at once the lower axis first, and each column and span holds `[lo, hi)` per axis.
use crate::edges::{
    heightfield::{self, Heightfield},
    ray_query::{self, Hit, Set, RayQuery, Rules},
};
use mr_core::{Access, Component, Domain, DynNode, FnDecl, Io, Out, Ray, Read, Write};

/// The plane's axes in a ray's coordinates.
const AXES: [usize; 2] = [0, 2];

/// The march over heightfield `H`, with its bounds asked once when it is made (once a frame),
/// not per ray.
pub struct March<H>(H, ([i32; 2], [i32; 2]));

impl<H: Heightfield, O: Set> RayQuery<O> for March<H> {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let (lo, hi) = self.1;
        if (0..2).any(|i| hi[i] <= lo[i]) {
            return None;
        }
        let (o, d) = (ray.origin, ray.dir);
        // Where the ray enters the plane's box within [0, tmax], and the axis entered (none when
        // it starts inside, each axis [lo, hi)); of axes entered at once the last crossed.
        let (mut t, mut t_out, mut axis) = (0.0f32, tmax, None);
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
            if before && near >= t {
                (t, axis) = (near, Some(i));
            }
            t_out = t_out.min(far);
        }
        if t > t_out {
            return None;
        }
        let step = AXES.map(|a| if d[a] > 0.0 { 1 } else { -1 });
        // The distance to face `f` of axis `a` (where a cell index changes).
        let face = |a: usize, f: i32| (f as f32 - o[a]) / d[a];
        // The cell on axis `a` once the faces crossed before the crossing of axis `by` at `t`
        // (nearer, or as near and the axis lower) are, found from the point there; `none` by: at
        // the start.
        let reached = |a: usize, t: f32, by: Option<usize>| {
            let first = o[a].floor() as i32;
            let Some(by) = by.filter(|_| d[a] != 0.0) else { return first };
            let up = d[a] > 0.0;
            let step = if up { 1 } else { -1 };
            let crossed = |f: i32| face(a, f) < t || (face(a, f) == t && a < by);
            let mut c = (o[a] + d[a] * t).floor() as i32;
            while (c - first) * step > 0 && !crossed(c + !up as i32) {
                c -= step;
            }
            if (c - first) * step < 0 {
                c = first;
            }
            while crossed(c + up as i32) {
                c += step;
            }
            c
        };
        let mut cell = [0; 2];
        for (i, a) in AXES.into_iter().enumerate() {
            cell[i] = if axis == Some(i) {
                if step[i] > 0 { lo[i] } else { hi[i] - 1 }
            } else {
                reached(a, t, axis.map(|i| AXES[i]))
            };
            if cell[i] < lo[i] || cell[i] >= hi[i] {
                return None;
            }
        }
        let mut normal = [0i8; 3];
        if let Some(i) = axis {
            normal[AXES[i]] = -step[i] as i8;
        }
        // What the ray crossed into this column: the axis (before all at the start).
        let mut by = axis.map(|i| AXES[i]);
        // The distance to each side this column is left through, computed afresh (no drift).
        let next = |cell: [i32; 2], i: usize| {
            let a = AXES[i];
            if d[a] == 0.0 { f32::INFINITY } else { ((cell[i] + (step[i] > 0) as i32) as f32 - o[a]) / d[a] }
        };
        let limit = (0..2).map(|i| (hi[i] - lo[i]) as usize).sum::<usize>() + 1;
        for _ in 0..limit {
            let i = if next(cell, 0) <= next(cell, 1) { 0 } else { 1 };
            if let Some(c) = self.0.column(cell[0], cell[1]) {
                // Where the ray enters and leaves the column's heights, [bottom, top + 1).
                let (b, top) = (c.bottom, c.top + 1);
                let inside = o[1] >= b as f32 && o[1] < top as f32;
                let (near, far) = if d[1] > 0.0 { (b, top) } else { (top, b) };
                let ahead = inside || (d[1] != 0.0 && (o[1] < b as f32) == (d[1] > 0.0));
                let y1 = if d[1] == 0.0 { f32::INFINITY } else { face(1, far) };
                // Whether crossing (t, axis) comes before another.
                let before = |x: (f32, usize), y: (f32, usize)| x.0 < y.0 || (x.0 == y.0 && x.1 < y.1);
                let left = (next(cell, i), AXES[i]);
                // Entered within the heights, or the heights entered within the column.
                let entered = by.is_none() && inside || by.is_some_and(|x| before((t, x), (y1, 1)) && (inside || !before((t, x), (face(1, near), 1))));
                if ahead && entered {
                    let y = reached(1, t, by).clamp(c.bottom, c.top);
                    return Some(Hit::new(t, [cell[0], y, cell[1]], c.material).orientation(|| normal.map(f32::from)));
                }
                let y0 = (face(1, near), 1);
                if ahead && !inside && y0.0 <= t_out && before(y0, left) && by.is_none_or(|x| before((t, x), y0)) {
                    let y = if d[1] > 0.0 { c.bottom } else { c.top };
                    return Some(Hit::new(y0.0, [cell[0], y, cell[1]], c.material).orientation(|| [0.0, -d[1].signum(), 0.0]));
                }
            }
            t = next(cell, i);
            cell[i] += step[i];
            if t > t_out || cell[i] < lo[i] || cell[i] >= hi[i] {
                return None;
            }
            normal = [0; 3];
            normal[AXES[i]] = -step[i] as i8;
            by = Some(AXES[i]);
        }
        None
    }
}

/// The same march in WGSL.
const WGSL: &str = "
// The cell on an axis (origin `o`, direction `d`, its number `a`) once the faces crossed before
// the crossing of axis `by` at `t` are; by < 0: at the start.
fn $self.reached(o: f32, d: f32, a: i32, t: f32, by: i32) -> i32 {
    let first = i32(floor(o));
    if (by < 0 || d == 0.0) { return first; }
    let up = d > 0.0;
    let step = select(-1, 1, up);
    var c = i32(floor(o + d * t));
    loop {
        if ((c - first) * step <= 0) { break; }
        let tx = (f32(c + select(1, 0, up)) - o) / d;
        if (tx < t || (tx == t && a < by)) { break; }
        c -= step;
    }
    if ((c - first) * step < 0) { c = first; }
    loop {
        let tx = (f32(c + select(0, 1, up)) - o) / d;
        if (!(tx < t || (tx == t && a < by))) { break; }
        c += step;
    }
    return c;
}

// Whether crossing (t, axis) comes before another.
fn $self.before(t: f32, a: i32, u: f32, b: i32) -> bool {
    return t < u || (t == u && a < b);
}

fn $self.query.cast(ray: Ray, tmax: f32) -> $type.query {
    var miss: $type.query;
    let lo = $heightfield.bounds_min();
    let hi = $heightfield.bounds_max();
    if (any(hi <= lo)) { return miss; }
    let o = vec2<f32>(ray.origin.x, ray.origin.z);
    let d = vec2<f32>(ray.dir.x, ray.dir.z);
    let lof = vec2<f32>(lo);
    let hif = vec2<f32>(hi);
    var t = 0.0;
    var t_out = tmax;
    var axis = -1;
    for (var a = 0; a < 2; a++) {
        let under = o[a] < lof[a];
        let over = o[a] >= hif[a];
        if (select(under, over, d[a] > 0.0) || (d[a] == 0.0 && over)) { return miss; }
        if (d[a] == 0.0) { continue; }
        let near = (select(hif[a], lof[a], d[a] > 0.0) - o[a]) / d[a];
        let far = (select(lof[a], hif[a], d[a] > 0.0) - o[a]) / d[a];
        if (select(over, under, d[a] > 0.0) && near >= t) { t = near; axis = a; }
        t_out = min(t_out, far);
    }
    if (!(t <= t_out)) { return miss; }
    let step = select(vec2<i32>(-1), vec2<i32>(1), d > vec2<f32>(0.0));
    var cell: vec2<i32>;
$holds query.orientation
    var normal = vec3<i32>(0);
$end
    for (var a = 0; a < 2; a++) {
        if (axis == a) {
            cell[a] = select(hi[a] - 1, lo[a], step[a] > 0);
        } else {
            cell[a] = $self.reached(o[a], d[a], 2 * a, t, 2 * axis);
        }
        if (cell[a] < lo[a] || cell[a] >= hi[a]) { return miss; }
    }
    // What the ray crossed into this column: the axis (of three; negative at the start).
    var by = 2 * axis;
$holds query.orientation
    if (axis == 0) { normal.x = -step.x; }
$end
$holds query.orientation
    if (axis == 1) { normal.z = -step.y; }
$end
    let oy = ray.origin.y;
    let dy = ray.dir.y;
    let limit = (hi.x - lo.x) + (hi.y - lo.y) + 1;
    for (var n = 0; n < limit; n++) {
        var nx = 1e30;
        var nz = 1e30;
        if (d.x != 0.0) { nx = (f32(cell.x + select(0, 1, step.x > 0)) - o.x) / d.x; }
        if (d.y != 0.0) { nz = (f32(cell.y + select(0, 1, step.y > 0)) - o.y) / d.y; }
        let i = select(1, 0, nx <= nz);
        let leave = select(nz, nx, i == 0);
        let c = $heightfield.column(cell.x, cell.y);
        if (c.material != 0u) {
            let b = f32(c.bottom);
            let top = f32(c.top) + 1.0;
            let inside = oy >= b && oy < top;
            let ahead = inside || (dy != 0.0 && (oy < b) == (dy > 0.0));
            var y0 = 1e30;
            var y1 = 1e30;
            if (dy != 0.0) {
                y0 = (select(top, b, dy > 0.0) - oy) / dy;
                y1 = (select(b, top, dy > 0.0) - oy) / dy;
            }
            let within = by >= 0 && $self.before(t, by, y1, 1) && (inside || !$self.before(t, by, y0, 1));
            if (ahead && (within || (by < 0 && inside))) {
                let y = clamp($self.reached(oy, dy, 1, t, by), c.bottom, c.top);
                var h: $type.query;
                h.t = t; h.cx = cell.x; h.cy = y; h.cz = cell.y; h.material = c.material;
$holds query.orientation
                h.nx = f32(normal.x); h.ny = f32(normal.y); h.nz = f32(normal.z);
$end
                return h;
            }
            if (ahead && !inside && y0 <= t_out && $self.before(y0, 1, leave, 2 * i) && (by < 0 || $self.before(t, by, y0, 1))) {
                let y = select(c.top, c.bottom, dy > 0.0);
                var h: $type.query;
                h.t = y0; h.cx = cell.x; h.cy = y; h.cz = cell.y; h.material = c.material;
$holds query.orientation
                h.nx = 0.0; h.ny = select(1.0, -1.0, dy > 0.0); h.nz = 0.0;
$end
                return h;
            }
        }
        t = select(nz, nx, i == 0);
        cell[i] += step[i];
        if (t > t_out || cell[i] < lo[i] || cell[i] >= hi[i]) { return miss; }
$holds query.orientation
        normal = vec3<i32>(0);
$end
$holds query.orientation
        if (i == 0) { normal.x = -step.x; } else { normal.z = -step.y; }
$end
        by = 2 * i;
    }
    return miss;
}
";

/// The node; its field: the parts its query's hits hold ([`ray_query::held_out`]).
pub struct Node(u32);

/// Its query, for scalar code built together (the heightfield compiled in where the build gives
/// it as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn cast<H: Heightfield>(_: &Node, heightfield: H) -> March<H> {
    let bounds = heightfield.bounds();
    March(heightfield, bounds)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let field: &heightfield::Value = io.input(0);
        ray_query::put(io, 0, self.0, cast(self, field.clone()));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![heightfield::port("heightfield")],
        outputs: vec![ray_query::port("query").gives(ray_query::ORIENTATION)],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("cast", Domain::Open)
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{cast}"))],
        meta: &[("is", "technique")],
        // It hits what a walk stepping face by face through the columns' cells does; in wgsl, of
        // faces met at once, by the one the device's division rounds nearer.
        cases: Rules::stepping(&["scalar"], &["wgsl"]),
        ..Component::new(
            "Steps column by column through the heightfield to the first solid span the ray meets.",
            mr_core::node_maker(|k| Box::new(Node(ray_query::held_out(k, 0)))),
        )
    }
}
