//! The stepping of a walk through a voxel volume's cells (Amanatides and Woo), written once for
//! the walks over a volume to draw on, in Rust ([`Dda`]) and in WGSL ([`WGSL`], declared by a
//! walk's volume port through [`port`]): where a ray enters the bounds and the cell it enters,
//! one step across the nearest face, and a jump over an empty box to where the stepping would
//! leave it, crossing the same faces at the same distances.
use mr_core::{Port, Ray};

/// A ray's walk through the cells of the bounds `[lo, hi)`: the distance `t` it stands at, in
/// cell `cell`, entered across axis `axis` (`None`: it started inside), until `t_out`.
pub(crate) struct Dda {
    pub t: f32,
    pub t_out: f32,
    pub cell: [i32; 3],
    pub axis: Option<usize>,
    /// Per axis the direction of a step, 1 or -1.
    pub step: [i32; 3],
    pub lo: [i32; 3],
    pub hi: [i32; 3],
    o: [f32; 3],
    d: [f32; 3],
}

/// Where a ray enters the box `[lo, hi)` within `[0, tmax]`: `(t_in, t_out, axis entered)`, the
/// axis `None` when it starts inside (each axis `[lo, hi)`: from `hi` a ray going down enters
/// across it at once), of axes entered at once the highest (crossed last).
pub(crate) fn enter(ray: &Ray, lo: [f32; 3], hi: [f32; 3], tmax: f32) -> Option<(f32, f32, Option<usize>)> {
    let (mut t0, mut t1, mut axis) = (0.0f32, tmax, None);
    for a in 0..3 {
        let (o, d) = (ray.origin[a], ray.dir[a]);
        let (before, past) = if d > 0.0 { (o < lo[a], o >= hi[a]) } else { (o >= hi[a], o < lo[a]) };
        if past || (d == 0.0 && before) {
            return None;
        }
        if d == 0.0 {
            continue;
        }
        let (near, far) = if d > 0.0 { (lo[a], hi[a]) } else { (hi[a], lo[a]) };
        let (near, far) = ((near - o) / d, (far - o) / d);
        if before && near >= t0 {
            (t0, axis) = (near, Some(a));
        }
        t1 = t1.min(far);
    }
    (t0 <= t1).then_some((t0, t1, axis))
}

impl Dda {
    /// The walk of `ray` within `[0, tmax]` from the cell it enters the bounds `[lo, hi)` in, if
    /// it meets them: on every axis but the one entered the cell reached by the faces crossed
    /// before it (nearer, or as near and the axis lower), found from the point of entry.
    pub(crate) fn enter(ray: &Ray, lo: [i32; 3], hi: [i32; 3], tmax: f32) -> Option<Dda> {
        if (0..3).any(|a| hi[a] <= lo[a]) {
            return None;
        }
        let (t, t_out, axis) = enter(ray, lo.map(|v| v as f32), hi.map(|v| v as f32), tmax)?;
        let (o, d) = (ray.origin, ray.dir);
        let step = d.map(|v| if v > 0.0 { 1 } else { -1 });
        let mut w = Dda { t, t_out, cell: [0; 3], axis, step, lo, hi, o, d };
        for a in 0..3 {
            let first = if step[a] > 0 { (o[a].floor() as i32).max(lo[a]) } else { (o[a].floor() as i32).min(hi[a] - 1) };
            w.cell[a] = first;
            let Some(e) = axis.filter(|&e| e != a) else { continue };
            let c = w.reached(a, t, e, first);
            if c < lo[a] || c >= hi[a] {
                return None;
            }
            w.cell[a] = c;
        }
        Some(w)
    }

    /// The cell on axis `a` once the faces crossed before the crossing of axis `by` at `t`
    /// (nearer, or as near and the axis lower) are, from cell `start` it stood in on that axis,
    /// found from the point there; one past the bounds where it leaves them.
    pub(crate) fn reached(&self, a: usize, t: f32, by: usize, start: i32) -> i32 {
        if self.d[a] == 0.0 {
            return start;
        }
        let (lo, hi, step) = (self.lo[a], self.hi[a], self.step[a]);
        let crossed = |f: i32| self.face(a, f) < t || (self.face(a, f) == t && a < by);
        let mut c = ((self.o[a] + self.d[a] * t).floor() as i32).clamp(lo - 1, hi);
        if (c - start) * step < 0 {
            c = start;
        }
        while c != start && !crossed(c + (step < 0) as i32) {
            c -= step;
        }
        while (lo..hi).contains(&c) && crossed(c + (step > 0) as i32) {
            c += step;
        }
        c
    }

    /// The distance to face `f` of axis `a` (where a cell index changes), as each step computes
    /// it (infinite along an axis the ray does not move on).
    #[inline]
    pub fn face(&self, a: usize, f: i32) -> f32 {
        if self.d[a] == 0.0 { f32::INFINITY } else { (f as f32 - self.o[a]) / self.d[a] }
    }

    /// The distance to each face the cell is left through, computed afresh (no drift).
    #[inline]
    pub(crate) fn exits(&self) -> [f32; 3] {
        [0, 1, 2].map(|a| self.face(a, self.cell[a] + (self.step[a] > 0) as i32))
    }

    /// Whether the walk is still within the bounds and `t_out` after it crossed axis `a`.
    #[inline]
    pub fn within(&self, a: usize) -> bool {
        !(self.t > self.t_out || self.cell[a] < self.lo[a] || self.cell[a] >= self.hi[a])
    }

    /// The face the cell is left through first: its axis (the lowest on a tie) and distance.
    #[inline]
    pub fn exit(&self) -> (usize, f32) {
        let n = self.exits();
        let a = (0..3).min_by(|&x, &y| n[x].total_cmp(&n[y])).unwrap();
        (a, n[a])
    }

    /// One step across the nearest face (the lowest axis on a tie); false when it leaves the
    /// bounds or passes `t_out`.
    #[inline]
    pub fn step(&mut self) -> bool {
        let a;
        (a, self.t) = self.exit();
        self.cell[a] += self.step[a];
        self.axis = Some(a);
        self.within(a)
    }

    /// The same step as [`Dda::step`], the axis chosen with no branch: the distances to the
    /// three faces compared into masks (the lowest axis on a tie) by which the cell and the
    /// distance are moved and selected.
    #[inline]
    pub(crate) fn step_masked(&mut self) -> bool {
        let n = self.exits();
        let x = (n[0] <= n[1]) & (n[0] <= n[2]);
        let y = !x & (n[1] <= n[2]);
        let z = !x & !y;
        let a = y as usize + 2 * z as usize;
        self.t = n[a];
        let mask = [x as i32, y as i32, z as i32];
        for (c, (s, m)) in self.cell.iter_mut().zip(self.step.iter().zip(mask)) {
            *c += s * m;
        }
        self.axis = Some(a);
        self.within(a)
    }

    /// The jump over the empty box `[clo, chi)` holding the cell to where the stepping would
    /// leave it or the bounds, crossing the same faces; false when it leaves the bounds or
    /// passes `t_out`.
    #[inline]
    pub(crate) fn jump(&mut self, clo: [i32; 3], chi: [i32; 3]) -> bool {
        let (lo, hi, step) = (self.lo, self.hi, self.step);
        // Per axis the face crossed on leaving the box or the bounds; the first crossed (the
        // lowest axis on a tie, as each step chooses) ends the jump.
        let stop = [0, 1, 2].map(|a| if step[a] > 0 { chi[a].min(hi[a]) } else { clo[a].max(lo[a]) });
        let a = (0..3).min_by(|&x, &y| self.face(x, stop[x]).total_cmp(&self.face(y, stop[y]))).unwrap();
        let t = self.face(a, stop[a]);
        self.t = t;
        // Every other axis crosses the faces the steps would cross before.
        for x in (0..3).filter(|&x| x != a) {
            loop {
                let f = self.cell[x] + (step[x] > 0) as i32;
                let tx = self.face(x, f);
                if f == stop[x] || !(tx < t || (tx == t && x < a)) {
                    break;
                }
                self.cell[x] += step[x];
            }
        }
        self.cell[a] = if step[a] > 0 { stop[a] } else { stop[a] - 1 };
        self.axis = Some(a);
        self.within(a)
    }

    /// The face of the cell it stands in last crossed, outwards (zero where it started).
    #[inline]
    pub(crate) fn normal(&self) -> [i8; 3] {
        let mut n = [0i8; 3];
        if let Some(a) = self.axis {
            n[a] = -self.step[a] as i8;
        }
        n
    }

    /// The most steps a walk takes: each leaves the box through one face.
    pub fn limit(&self) -> usize {
        (0..3).map(|a| (self.hi[a] - self.lo[a]) as usize).sum::<usize>() + 1
    }
}

/// A volume port of a walk drawing on the WGSL stepping: [`super::port`] declaring [`WGSL`].
pub fn port(name: &'static str) -> Port {
    super::port(name).code("wgsl", WGSL)
}

/// The same stepping in WGSL: `volume_enter(ray, lo, hi, tmax)` where the ray enters the bounds
/// (as [`enter`]; `inside` false when it misses them or they hold no cell),
/// `volume_dda_enter(ray, lo, hi, tmax)` the walk
/// (`inside` false when the ray misses the bounds), `volume_dda_reached(w, ray, a, t, by, start)`
/// and `volume_dda_exit(w, ray)` as [`Dda::reached`] and [`Dda::exit`] (`axis` -1 where the
/// ray moves on no axis), `volume_dda_step(w, ray)` and
/// `volume_dda_jump(w, ray, clo, chi)` the walk one step or one jump on (`inside` false when it
/// leaves; `volume_dda_step_masked(w, ray)` the step choosing its axis by masks, with no
/// branch), `volume_dda_normal(w)` the face last crossed,
/// `volume_dda_limit(w)` the most steps a walk takes (as [`Dda::limit`]).
pub const WGSL: &str = "
struct VolumeDda { t: f32, t_out: f32, cell: vec3<i32>, axis: i32, step: vec3<i32>, lo: vec3<i32>, hi: vec3<i32>, inside: bool }
struct VolumeEntry { t_in: f32, t_out: f32, axis: i32, inside: bool }
struct VolumeExit { axis: i32, t: f32 }
fn volume_enter(ray: Ray, lo: vec3<i32>, hi: vec3<i32>, tmax: f32) -> VolumeEntry {
    var e: VolumeEntry;
    e.inside = false;
    if (any(hi <= lo)) { return e; }
    let lof = vec3<f32>(lo);
    let hif = vec3<f32>(hi);
    let o = ray.origin;
    let d = ray.dir;
    var t0 = 0.0;
    var t1 = tmax;
    var axis = -1;
    for (var a = 0; a < 3; a++) {
        let under = o[a] < lof[a];
        let over = o[a] >= hif[a];
        if (select(under, over, d[a] > 0.0) || (d[a] == 0.0 && over)) { return e; }
        if (d[a] == 0.0) { continue; }
        let near = (select(hif[a], lof[a], d[a] > 0.0) - o[a]) / d[a];
        let far = (select(lof[a], hif[a], d[a] > 0.0) - o[a]) / d[a];
        if (select(over, under, d[a] > 0.0) && near >= t0) { t0 = near; axis = a; }
        t1 = min(t1, far);
    }
    e.t_in = t0; e.t_out = t1; e.axis = axis;
    e.inside = t0 <= t1;
    return e;
}
fn volume_dda_enter(ray: Ray, lo: vec3<i32>, hi: vec3<i32>, tmax: f32) -> VolumeDda {
    var w: VolumeDda;
    w.inside = false;
    let e = volume_enter(ray, lo, hi, tmax);
    if (!e.inside) { return w; }
    let o = ray.origin;
    let d = ray.dir;
    let t1 = e.t_out;
    let axis = e.axis;
    let t = e.t_in;
    let step = select(vec3<i32>(-1), vec3<i32>(1), d > vec3<f32>(0.0));
    w.step = step; w.lo = lo; w.hi = hi;
    var cell: vec3<i32>;
    for (var a = 0; a < 3; a++) {
        let at = i32(floor(o[a]));
        let first = select(min(at, hi[a] - 1), max(at, lo[a]), step[a] > 0);
        cell[a] = first;
        if (axis == a || axis < 0) { continue; }
        cell[a] = volume_dda_reached(w, ray, a, t, axis, first);
        if (cell[a] < lo[a] || cell[a] >= hi[a]) { return w; }
    }
    w.t = t; w.t_out = t1; w.cell = cell; w.axis = axis;
    w.inside = true;
    return w;
}
fn volume_dda_reached(w: VolumeDda, ray: Ray, a: i32, t: f32, by: i32, start: i32) -> i32 {
    let o = ray.origin[a];
    let d = ray.dir[a];
    let step = w.step[a];
    if (d == 0.0) { return start; }
    var c = floor_within(o + d * t, w.lo[a] - 1, w.hi[a]);
    if ((c - start) * step < 0) { c = start; }
    loop {
        if (c == start) { break; }
        let tx = (f32(c + select(1, 0, step > 0)) - o) / d;
        if (tx < t || (tx == t && a < by)) { break; }
        c -= step;
    }
    loop {
        if (c < w.lo[a] || c >= w.hi[a]) { break; }
        let tx = (f32(c + select(0, 1, step > 0)) - o) / d;
        if (!(tx < t || (tx == t && a < by))) { break; }
        c += step;
    }
    return c;
}
fn volume_dda_exit(w: VolumeDda, ray: Ray) -> VolumeExit {
    var e = VolumeExit(-1, 0.0);
    for (var a = 0; a < 3; a++) {
        if (ray.dir[a] != 0.0) {
            let n = (f32(w.cell[a] + select(0, 1, w.step[a] > 0)) - ray.origin[a]) / ray.dir[a];
            if (e.axis < 0 || n < e.t) { e.axis = a; e.t = n; }
        }
    }
    return e;
}
fn volume_dda_limit(w: VolumeDda) -> i32 {
    return (w.hi.x - w.lo.x) + (w.hi.y - w.lo.y) + (w.hi.z - w.lo.z) + 1;
}
fn volume_dda_step(w0: VolumeDda, ray: Ray) -> VolumeDda {
    var w = w0;
    let e = volume_dda_exit(w, ray);
    let best = e.axis;
    w.t = e.t;
    w.cell[best] += w.step[best];
    w.axis = best;
    w.inside = !(w.t > w.t_out || w.cell[best] < w.lo[best] || w.cell[best] >= w.hi[best]);
    return w;
}
fn volume_dda_step_masked(w0: VolumeDda, ray: Ray) -> VolumeDda {
    var w = w0;
    let o = ray.origin;
    let d = ray.dir;
    let n = select(vec3<f32>(FAR), (vec3<f32>(w.cell + select(vec3<i32>(0), vec3<i32>(1), w.step > vec3<i32>(0))) - o) / d, d != vec3<f32>(0.0));
    let x = (n.x <= n.y) & (n.x <= n.z);
    let y = !x & (n.y <= n.z);
    let z = !x & !y;
    let mask = vec3<i32>(i32(x), i32(y), i32(z));
    w.t = select(select(n.x, n.y, y), n.z, z);
    w.cell += w.step * mask;
    w.axis = i32(y) + 2 * i32(z);
    w.inside = !(w.t > w.t_out || any(w.cell < w.lo) || any(w.cell >= w.hi));
    return w;
}
fn volume_dda_jump(w0: VolumeDda, ray: Ray, clo: vec3<i32>, chi: vec3<i32>) -> VolumeDda {
    var w = w0;
    let o = ray.origin;
    let d = ray.dir;
    var stop: vec3<i32>;
    var a = -1;
    var ta = 0.0;
    for (var x = 0; x < 3; x++) {
        stop[x] = select(max(clo[x], w.lo[x]), min(chi[x], w.hi[x]), w.step[x] > 0);
        if (d[x] != 0.0) {
            let n = (f32(stop[x]) - o[x]) / d[x];
            if (a < 0 || n < ta) { a = x; ta = n; }
        }
    }
    let t = ta;
    w.t = t;
    for (var x = 0; x < 3; x++) {
        if (x == a || d[x] == 0.0) { continue; }
        loop {
            let f = w.cell[x] + select(0, 1, w.step[x] > 0);
            let tx = (f32(f) - o[x]) / d[x];
            if (f == stop[x] || !(tx < t || (tx == t && x < a))) { break; }
            w.cell[x] += w.step[x];
        }
    }
    w.cell[a] = select(stop[a] - 1, stop[a], w.step[a] > 0);
    w.axis = a;
    w.inside = !(t > w.t_out || w.cell[a] < w.lo[a] || w.cell[a] >= w.hi[a]);
    return w;
}
fn volume_dda_normal(w: VolumeDda) -> vec3<i32> {
    var n = vec3<i32>(0);
    if (w.axis >= 0) { n[w.axis] = -w.step[w.axis]; }
    return n;
}
";

/// The WGSL of the hit a walk reports at the cell its stepping stands in (`w`) of material `m`:
/// `fn $self.hit(w: VolumeDda, m: u32) -> $type.query`, the distance, the cell, the material
/// and, where asked for, the face entered across.
macro_rules! hit_wgsl {
    () => {
        concat!(
            "fn $self.hit(w: VolumeDda, m: u32) -> $type.query {\n",
            "    var h: $type.query;\n",
            "    h.t = w.t; h.cx = w.cell.x; h.cy = w.cell.y; h.cz = w.cell.z; h.material = m;\n",
            "$holds query.orientation\n",
            "    let normal = volume_dda_normal(w);\n",
            "    h.nx = f32(normal.x); h.ny = f32(normal.y); h.nz = f32(normal.z);\n",
            "$end\n",
            "    return h;\n",
            "}\n"
        )
    };
}
pub(crate) use hit_wgsl;
