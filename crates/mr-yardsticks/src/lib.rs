//! Yardsticks: the spine (a pinhole camera over the small test world in a dense grid, walked cell
//! by cell, shaded by material and face) written by hand as one Rust loop and as one WGSL shader,
//! with no structure, no nodes and no compiler. They make the same pixels as the spine structure
//! and measure what the system's generality costs against code written for the one case.
//!
//! They are measuring instruments, not parts: nothing in the library uses them, and they copy
//! the spine's arithmetic so their images can be compared pixel for pixel.
mod gpu;

pub use gpu::GpuSpine;
use mr_core::{Vec3, math};

/// A linear colour, nominally 0..1 per channel.
pub type Rgb = Vec3;

/// The size of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub w: u32,
    pub h: u32,
}

impl Screen {
    pub(crate) fn pixels(self) -> usize {
        self.w as usize * self.h as usize
    }
}

/// The spine's camera knobs: eye, target, vertical field of view in degrees.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub eye: Vec3,
    pub target: Vec3,
    pub fov: f32,
}

impl Default for Pose {
    fn default() -> Pose {
        Pose {
            eye: [-10.0, 20.0, -10.0],
            target: [16.0, 4.0, 16.0],
            fov: 60.0,
        }
    }
}

/// Eye, forward, right, up and tan(fov / 2), as the pinhole camera keeps them.
#[derive(Clone, Copy)]
struct Cam {
    eye: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    half: f32,
}

impl Cam {
    fn of(p: Pose) -> Cam {
        // In f64 and rounded once, as the spine's camera finds them.
        let unit = |a: [f64; 3]| a.map(|x| x / (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt());
        let [x, y, z] = unit([0, 1, 2].map(|k| f64::from(p.target[k]) - f64::from(p.eye[k])));
        // forward x (0, 1, 0), then right x forward.
        let [a, _, c] = unit([-z, 0.0, x]);
        let axes = [[x, y, z], [a, 0.0, c], [-c * y, c * x - a * z, a * y]];
        let [forward, right, up] = axes.map(|v| v.map(|x| x as f32));
        let half = ((p.fov as f64).to_radians() as f32 / 2.0).tan();
        Cam {
            eye: p.eye,
            forward,
            right,
            up,
            half,
        }
    }

    fn words(&self) -> Vec<f32> {
        [self.eye, self.forward, self.right, self.up]
            .concat()
            .into_iter()
            .chain([self.half])
            .collect()
    }
}

/// The test world in a dense grid: the box of its non-empty cells, one material per cell.
pub struct Grid {
    pub min: [i32; 3],
    pub size: [i32; 3],
    pub cells: Vec<u32>,
}

impl Grid {
    /// The world of floor edge `size` (at least 10): a floor, three pillars, a ball, an overhang.
    pub fn world(size: i32) -> Grid {
        let s = size.max(10);
        let mut set: Vec<([i32; 3], u32)> = vec![];
        for x in 0..s {
            for z in 0..s {
                set.push(([x, 0, z], 1 + ((x / 4 + z / 4) % 2) as u32));
            }
        }
        for (px, pz) in [(s / 5, s / 5), (s - s / 5, s / 5), (s / 5, s - s / 5)] {
            for y in 1..s / 2 {
                set.push(([px, y, pz], 3));
                set.push(([px + 1, y, pz], 3));
            }
        }
        let (c, r) = ([s / 2, s / 4 + 1, s / 2], s / 5);
        for x in c[0] - r..=c[0] + r {
            for y in c[1] - r..=c[1] + r {
                for z in c[2] - r..=c[2] + r {
                    let d = [x - c[0], y - c[1], z - c[2]];
                    if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= r * r {
                        set.push(([x, y, z], 4));
                    }
                }
            }
        }
        for x in s / 5..s - s / 5 {
            for z in s / 5..s / 5 + 2 {
                set.push(([x, s / 2, z], 5));
            }
        }
        let lo = [0, 1, 2].map(|a| set.iter().map(|c| c.0[a]).min().unwrap());
        let hi = [0, 1, 2].map(|a| set.iter().map(|c| c.0[a]).max().unwrap() + 1);
        let size = [0, 1, 2].map(|a| hi[a] - lo[a]);
        let mut g = Grid {
            min: lo,
            size,
            cells: vec![0; (size[0] * size[1] * size[2]) as usize],
        };
        for (c, m) in set {
            let i = g.index(c).unwrap();
            g.cells[i] = m;
        }
        g
    }

    fn index(&self, c: [i32; 3]) -> Option<usize> {
        let l = [0, 1, 2].map(|a| c[a] - self.min[a]);
        (0..3)
            .all(|a| l[a] >= 0 && l[a] < self.size[a])
            .then(|| ((l[2] * self.size[1] + l[1]) * self.size[0] + l[0]) as usize)
    }

    fn material(&self, c: [i32; 3]) -> u32 {
        self.index(c).map_or(0, |i| self.cells[i])
    }
}

/// One frame by hand on the CPU: one thread, one loop over the pixels.
pub fn cpu_frame(grid: &Grid, pose: Pose, screen: Screen, tmax: f32, out: &mut Vec<Rgb>) {
    let cam = Cam::of(pose);
    out.clear();
    out.reserve(screen.pixels());
    let aspect = screen.w as f32 / screen.h as f32;
    for y in 0..screen.h {
        for x in 0..screen.w {
            let u = ((x as f32 + 0.5) / screen.w as f32 * 2.0 - 1.0) * cam.half * aspect;
            let v = (1.0 - (y as f32 + 0.5) / screen.h as f32 * 2.0) * cam.half;
            let dir = math::add(
                cam.forward,
                math::add(math::scale(cam.right, u), math::scale(cam.up, v)),
            );
            let dir = math::normalize(dir);
            out.push(shade(cast(grid, cam.eye, dir, tmax)));
        }
    }
}

/// The first non-empty cell along the ray: its material and the normal of the face entered.
fn cast(g: &Grid, o: Vec3, d: Vec3, tmax: f32) -> Option<(u32, [i32; 3])> {
    let lo = g.min;
    let hi = [0, 1, 2].map(|a| g.min[a] + g.size[a]);
    if (0..3).any(|a| hi[a] <= lo[a]) {
        return None;
    }
    let (mut t0, mut t1, mut axis) = (0.0f32, tmax, None);
    for a in 0..3 {
        let (lof, hif) = (lo[a] as f32, hi[a] as f32);
        if d[a] == 0.0 {
            if o[a] < lof || o[a] >= hif {
                return None;
            }
            continue;
        }
        let (ta, tb) = ((lof - o[a]) / d[a], (hif - o[a]) / d[a]);
        let (near, far) = if ta < tb { (ta, tb) } else { (tb, ta) };
        if near > t0 {
            (t0, axis) = (near, Some(a));
        }
        t1 = t1.min(far);
    }
    if t0 > t1 {
        return None;
    }
    let step = d.map(|v| if v > 0.0 { 1 } else { -1 });
    let mut cell = [0; 3];
    for a in 0..3 {
        cell[a] = if axis == Some(a) {
            if step[a] > 0 { lo[a] } else { hi[a] - 1 }
        } else {
            ((o[a] + d[a] * t0).floor() as i32).clamp(lo[a], hi[a] - 1)
        };
    }
    let mut normal = [0; 3];
    if let Some(a) = axis {
        normal[a] = -step[a];
    }
    let limit = (0..3).map(|a| (hi[a] - lo[a]) as usize).sum::<usize>() + 1;
    for _ in 0..limit {
        let m = g.material(cell);
        if m != 0 {
            return Some((m, normal));
        }
        let next = |a: usize| {
            if d[a] == 0.0 {
                f32::INFINITY
            } else {
                ((cell[a] + (step[a] > 0) as i32) as f32 - o[a]) / d[a]
            }
        };
        let a = (0..3).min_by(|&x, &y| next(x).total_cmp(&next(y))).unwrap();
        let t = next(a);
        cell[a] += step[a];
        if t > t1 || cell[a] < lo[a] || cell[a] >= hi[a] {
            return None;
        }
        normal = [0; 3];
        normal[a] = -step[a];
    }
    None
}

fn shade(hit: Option<(u32, [i32; 3])>) -> Rgb {
    let Some((material, normal)) = hit else {
        return [0.55, 0.7, 0.9];
    };
    let base: Rgb = match material {
        1 => [0.45, 0.6, 0.3],
        2 => [0.35, 0.5, 0.25],
        3 => [0.6, 0.55, 0.5],
        4 => [0.8, 0.3, 0.25],
        5 => [0.3, 0.4, 0.75],
        _ => [0.7, 0.7, 0.7],
    };
    let light = match normal {
        [0, 0, 0] | [0, 1, 0] => 1.0,
        [0, -1, 0] => 0.45,
        [_, 0, 0] => 0.8,
        _ => 0.65,
    };
    base.map(|c| c * light)
}
