//! Hole detection `coverage` for discovery on the CPU (the holes node's host form; its GPU
//! form is `crate::holes::coverage::GPU_WGSL` over GPU discovery's face set): the faces
//! drawn last pass are rasterised at the camera discovery uses (what the drawer covers
//! drawing them there: each record a unit quad, the nearest per pixel centre), then
//!
//! * faces covering a pixel count as seen (confirmed without a ray), faces inside the view
//!   that cover none stay `keep_unseen` passes;
//! * a level-0 tile (8 px, unjittered) needs discovery if it has an
//!   uncovered pixel that was not sky last pass (sky reprojected by the camera's rotation:
//!   sky is at infinity), an occlusion edge the camera's translation can open by more than
//!   `parallax_px` pixels (then also the tiles within the revealed width, at most
//!   `reveal_tiles`), its turn of the round-robin `refresh`, or the world changed (every tile:
//!   the GPU form marks only the edited blocks' tiles);
//! * after the pass, an uncovered pixel is sky if the sampler judged it so (a discovered
//!   tile) or it was known sky (another tile); one in a tile accepted on a face is a hole.
//!
//! The quadtree then looks only at the tiles that need discovery (it keeps the tiles of every
//! level touching one). A face with a corner
//! behind the camera is not rasterised: its pixels stay uncovered and are discovered.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use glam::{IVec3, Vec2, Vec3};
use mr_core::{Camera, Face};
use rayon::prelude::*;

use super::{InView, Rays, State, unpack_record};

/// The holes node's knobs (the GPU form's others ignored), with the pass's world changes.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(default)]
pub struct CoverKnobs {
    pub keep_unseen: u32,
    pub refresh: u32,
    pub parallax_px: f32,
    pub reveal_tiles: u32,
    /// The world changed since the last pass: every tile.
    #[serde(skip)]
    pub world_changed: bool,
}

impl Default for CoverKnobs {
    fn default() -> Self {
        Self { keep_unseen: 64, refresh: 16, parallax_px: 0.5, reveal_tiles: 4, world_changed: false }
    }
}

impl CoverKnobs {
    /// Sets knob `name`; `None` if it is not one.
    pub fn set(&mut self, name: &str, value: &mr_core::ParamValue) -> Option<()> {
        let int = |d: i64| value.as_i64().unwrap_or(d) as u32;
        match name {
            "keep_unseen" => self.keep_unseen = int(64),
            "refresh" => self.refresh = int(16),
            "parallax_px" => self.parallax_px = value.as_f64().unwrap_or(0.5) as f32,
            "reveal_tiles" => self.reveal_tiles = int(4),
            _ => return None,
        }
        Some(())
    }
}

/// The level-0 tile's size (px): the GPU form's default tile. The sampler keeps the tiles
/// (at every level) touching one that needs discovery.
const TILE: u32 = 8;

/// The knobs both forms of `coverage` read, as parameters.
pub fn params() -> Vec<mr_core::ParamSpec> {
    use mr_core::ParamSpec;
    vec![
        ParamSpec::int("keep_unseen", "Incremental: frames a face inside the view stays in S without covering a pixel (faces outside the view use keep_frames)", 1, 1000, 64, true).of("holes", &["coverage"]),
        ParamSpec::int("refresh", "Incremental: re-discover every Nth tile each frame regardless (0 = never)", 0, 1024, 16, true).of("holes", &["coverage"]),
        ParamSpec::float("parallax_px", "Incremental: an occlusion edge needs discovery if the camera's translation can reveal more than this many pixels behind it", 0.05, 16.0, false, 0.5, true).of("holes", &["coverage"]),
        ParamSpec::int("reveal_tiles", "Incremental: largest reveal radius around an edge, in level-0 tiles", 1, 16, 4, true).of("holes", &["coverage"]),
    ]
}

/// Where discovery looks this pass and what the drawn faces already cover.
pub(crate) struct Cover {
    tile: u32,
    cols: u32,
    rows: u32,
    /// Per level-0 tile: needs discovery.
    need: Vec<bool>,
    /// Per pixel: no drawn face covers it.
    uncovered: Vec<bool>,
    /// The face keys of the drawn faces covering a pixel.
    pub(crate) seen: Vec<u64>,
    pub(crate) ms: f32,
}

impl Cover {
    /// Whether a pixel of `x0..=x1, y0..=y1` (clamped to the image) lies in a tile that needs
    /// discovery.
    pub(crate) fn needs(&self, x0: u32, y0: u32, x1: u32, y1: u32) -> bool {
        let (c1, r1) = ((x1 / self.tile).min(self.cols - 1), (y1 / self.tile).min(self.rows - 1));
        (y0 / self.tile..=r1).any(|r| (x0 / self.tile..=c1).any(|c| self.need[(r * self.cols + c) as usize]))
    }

    /// Whether pixel `(x, y)` lies in a tile that needs discovery.
    fn needs_px(&self, x: u32, y: u32) -> bool {
        self.need[((y / self.tile).min(self.rows - 1) * self.cols + (x / self.tile).min(self.cols - 1)) as usize]
    }

    pub(crate) fn tiles_needed(&self) -> usize {
        self.need.iter().filter(|&&n| n).count()
    }

    pub(crate) fn tiles(&self) -> usize {
        self.need.len()
    }

    /// The sky mask after the pass: an uncovered pixel of a discovered tile is sky if the
    /// sampler judged it so (inside a tile accepted as sky, or a missed sample), of another
    /// tile if it was known sky; kept with the camera for the next pass.
    pub(crate) fn keep_sky(&self, st: &mut State, rays: &Rays, cam: &Camera, w: u32, h: u32) {
        let prev = st.sky_cam.as_ref().map(|c| (Rays::new(c, w, h, rays.margin), &st.sky));
        let sky: Vec<u8> = (0..w * h)
            .into_par_iter()
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let sky = self.uncovered[i as usize]
                    && if self.needs_px(x, y) { st.pass_sky.get(i as usize).is_some_and(|&s| s != 0) } else { prev.as_ref().is_some_and(|(r, s)| sky_known(rays, r, s, x, y)) };
                sky as u8
            })
            .collect();
        st.sky = sky;
        st.sky_cam = Some(*cam);
    }
}

/// Whether pixel `(x, y)` of `rays` was sky in the previous pass's mask `sky` (camera
/// `prev`): its direction mapped into that image.
fn sky_known(rays: &Rays, prev: &Rays, sky: &[u8], x: u32, y: u32) -> bool {
    let d = rays.dir(x as f32 + 0.5, y as f32 + 0.5);
    let Some(q) = prev.project(prev.o + d) else { return false };
    if q.x < 0.0 || q.y < 0.0 || q.x >= prev.w || q.y >= prev.h {
        return false;
    }
    sky.get(q.y as usize * prev.w as usize + q.x as usize).is_some_and(|&s| s != 0)
}

/// The four corners of face `face` of the block at `cell` (camera-block relative), in order
/// around the quad.
fn corners(cell: IVec3, face: u32) -> [Vec3; 4] {
    let n = Face::from_index(face as usize).normal();
    let a = if n.x != 0 { 0 } else if n.y != 0 { 1 } else { 2 };
    let (u, v) = ((a + 1) % 3, (a + 2) % 3);
    let mut base = cell.as_vec3();
    if n[a] > 0 {
        base[a] += 1.0;
    }
    let (mut du, mut dv) = (Vec3::ZERO, Vec3::ZERO);
    du[u] = 1.0;
    dv[v] = 1.0;
    [base, base + du, base + du + dv, base + dv]
}

/// The hole-detection pass before discovery from `cam`: rasterises the drawn records, marks
/// the faces seen and the faces inside the view (`st.in_view`, kept `keep_unseen`), and the
/// tiles that need discovery.
pub(crate) fn pass(st: &mut State, rays: &Rays, cam: &Camera, w: u32, h: u32, k: &CoverKnobs) -> Cover {
    let start = Instant::now();
    let n = (w * h) as usize;
    let tile = TILE;
    let (cols, rows) = (w.div_ceil(tile), h.div_ceil(tile));
    // Per pixel centre: view depth bits << 32 | slot (u64::MAX: uncovered).
    let px: Vec<AtomicU64> = (0..n).map(|_| AtomicU64::new(u64::MAX)).collect();
    let slots = st.recs.len();
    let in_view: Vec<AtomicBool> = (0..slots).map(|_| AtomicBool::new(false)).collect();
    if let Some(anchor) = st.anchor {
        let fwd = rays.f;
        st.recs.par_iter().enumerate().for_each(|(slot, &r)| {
            let (cell, face, _) = unpack_record(r, anchor);
            let q = corners(cell - rays.cb, face);
            let mut p = [Vec2::ZERO; 4];
            for (i, c) in q.iter().enumerate() {
                match rays.project(*c) {
                    Some(s) => p[i] = s.truncate(),
                    None => {
                        // Behind or at the camera: left uncovered (discovered), inside the view.
                        in_view[slot].store(true, Ordering::Relaxed);
                        return;
                    }
                }
            }
            let lo = p.iter().fold(Vec2::splat(f32::MAX), |m, v| m.min(*v));
            let hi = p.iter().fold(Vec2::splat(f32::MIN), |m, v| m.max(*v));
            // Pixel centres x + 0.5 inside [lo, hi].
            let (x0, y0) = ((lo.x - 0.5).ceil().max(0.0), (lo.y - 0.5).ceil().max(0.0));
            let (x1, y1) = ((hi.x - 0.5).floor().min(w as f32 - 1.0), (hi.y - 0.5).floor().min(h as f32 - 1.0));
            if x0 > x1 || y0 > y1 {
                return;
            }
            in_view[slot].store(true, Ordering::Relaxed);
            let area = (0..4).map(|i| p[i].perp_dot(p[(i + 1) % 4])).sum::<f32>();
            if area == 0.0 {
                return;
            }
            let s = area.signum();
            let normal = Face::from_index(face as usize).normal();
            let a = if normal.x != 0 { 0 } else if normal.y != 0 { 1 } else { 2 };
            let plane = q[0][a] - rays.o[a];
            for y in y0 as u32..=y1 as u32 {
                for x in x0 as u32..=x1 as u32 {
                    let c = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    if (0..4).any(|i| s * (p[(i + 1) % 4] - p[i]).perp_dot(c - p[i]) < 0.0) {
                        continue;
                    }
                    let d = rays.dir(c.x, c.y);
                    if d[a].abs() < 1e-12 {
                        continue;
                    }
                    let z = (plane / d[a]) * d.dot(fwd);
                    if z <= 0.0 {
                        continue;
                    }
                    px[(y * w + x) as usize].fetch_min((z.to_bits() as u64) << 32 | slot as u64, Ordering::Relaxed);
                }
            }
        });
    }
    let px: Vec<u64> = px.into_iter().map(AtomicU64::into_inner).collect();
    let uncovered: Vec<bool> = px.par_iter().map(|&v| v == u64::MAX).collect();
    let seen_slot: Vec<AtomicBool> = (0..slots).map(|_| AtomicBool::new(false)).collect();
    px.par_iter().filter(|&&v| v != u64::MAX).for_each(|&v| seen_slot[(v & 0xffff_ffff) as usize].store(true, Ordering::Relaxed));
    let seen = (0..slots).filter(|&i| seen_slot[i].load(Ordering::Relaxed)).map(|i| st.keys[i]).collect();
    st.in_view = (0..slots).filter(|&i| in_view[i].load(Ordering::Relaxed)).map(|i| st.keys[i]).collect::<InView>();
    st.keep_unseen = k.keep_unseen;

    // Which tiles need discovery.
    let ntiles = (cols * rows) as usize;
    let first = st.sky_cam.is_none() || st.sky.len() != n;
    let mut need = vec![first || k.world_changed; ntiles];
    if !first && !k.world_changed {
        let prev_cam = st.sky_cam.expect("checked");
        let prev = Rays::new(&prev_cam, w, h, rays.margin);
        let sky = &st.sky;
        // Translation since the last pass (blocks) and the focal length (px).
        let moved = ((cam.position - prev_cam.position).length()) as f32;
        let focal = h as f32 / (2.0 * rays.ty);
        let inv = |x: i64, y: i64| -> f32 {
            let v = px[(y as u32 * w + x as u32) as usize];
            if v == u64::MAX { 0.0 } else { 1.0 / f32::from_bits((v >> 32) as u32) }
        };
        // Per tile: reveal radius + 1 in tiles (0: none), and uncovered unknown pixels.
        let raw: Vec<(bool, u32)> = (0..ntiles)
            .into_par_iter()
            .map(|t| {
                let (tx, ty) = ((t as u32 % cols) * tile, (t as u32 / cols) * tile);
                let mut hole = false;
                let (mut lo, mut hi) = (f32::MAX, f32::MIN);
                for y in ty as i64 - 1..=(ty + tile) as i64 {
                    for x in tx as i64 - 1..=(tx + tile) as i64 {
                        if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
                            continue;
                        }
                        let inside = x >= tx as i64 && y >= ty as i64 && x < (tx + tile) as i64 && y < (ty + tile) as i64;
                        if inside && uncovered[(y as u32 * w + x as u32) as usize] && !sky_known(rays, &prev, sky, x as u32, y as u32) {
                            hole = true;
                        }
                        let d = inv(x, y);
                        lo = lo.min(d);
                        hi = hi.max(d);
                    }
                }
                let reveal = if moved > 0.0 && hi >= lo { focal * moved * (hi - lo) } else { 0.0 };
                let r = if reveal > k.parallax_px { 1 + ((reveal / tile as f32).ceil() as u32).min(k.reveal_tiles) } else { 0 };
                (hole, r)
            })
            .collect();
        for (t, &(hole, r)) in raw.iter().enumerate() {
            if hole {
                need[t] = true;
            }
            if r > 0 {
                let (c, rr) = ((t as u32 % cols) as i64, (t as u32 / cols) as i64);
                let r = (r - 1) as i64;
                for y in (rr - r).max(0)..=(rr + r).min(rows as i64 - 1) {
                    for x in (c - r).max(0)..=(c + r).min(cols as i64 - 1) {
                        need[(y as u32 * cols + x as u32) as usize] = true;
                    }
                }
            }
            if k.refresh > 0 && (t as u32).wrapping_add(st.frame).is_multiple_of(k.refresh) {
                need[t] = true;
            }
        }
    }
    Cover { tile, cols, rows, need, uncovered, seen, ms: start.elapsed().as_secs_f32() * 1e3 }
}
