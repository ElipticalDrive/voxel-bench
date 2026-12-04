//! The application's icon, drawn in code: four voxels seen from above at an angle, each face its
//! own shade of the editor's blue. Every window of the editor carries it ([`viewport`]).
use std::sync::{Arc, OnceLock};

/// The icon's side in pixels.
pub const SIDE: u32 = 64;
/// The voxels, at whole positions (x, y, z), drawn from the back.
const VOXELS: [[f32; 3]; 4] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
/// The shades of the top, the face looking along y and the face looking along x.
pub const SHADES: [[u8; 3]; 3] = [[160, 200, 255], [80, 125, 210], [45, 80, 150]];
/// Samples per pixel along each side: the edges are smooth.
const SAMPLES: u32 = 4;

/// Where point `p` falls on the picture: x across, y down; voxel edges one unit.
fn project([x, y, z]: [f32; 3]) -> [f32; 2] {
    [(x - y) * 0.866, (x + y) * 0.5 - z]
}

/// Whether `p` is inside the convex polygon `at` (its corners in either turn).
fn inside(p: [f32; 2], at: &[[f32; 2]; 4]) -> bool {
    let side = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let turns: Vec<f32> = (0..4).map(|i| side(at[i], at[(i + 1) % 4])).collect();
    turns.iter().all(|t| *t >= 0.0) || turns.iter().all(|t| *t <= 0.0)
}

/// The faces seen, each with its shade's index, back to front.
fn faces() -> Vec<([[f32; 2]; 4], usize)> {
    let mut voxels = VOXELS.to_vec();
    voxels.sort_by(|a, b| (a[0] + a[1] + a[2]).total_cmp(&(b[0] + b[1] + b[2])));
    let mut out = vec![];
    for [x, y, z] in voxels {
        let quad = |c: [[f32; 3]; 4]| c.map(project);
        out.push((quad([[x, y + 1.0, z], [x + 1.0, y + 1.0, z], [x + 1.0, y + 1.0, z + 1.0], [x, y + 1.0, z + 1.0]]), 1));
        out.push((quad([[x + 1.0, y, z], [x + 1.0, y + 1.0, z], [x + 1.0, y + 1.0, z + 1.0], [x + 1.0, y, z + 1.0]]), 2));
        out.push((quad([[x, y, z + 1.0], [x + 1.0, y, z + 1.0], [x + 1.0, y + 1.0, z + 1.0], [x, y + 1.0, z + 1.0]]), 0));
    }
    out
}

/// The icon, `side` pixels square: RGBA, rows from the top.
pub fn rgba(side: u32) -> Vec<u8> {
    let faces = faces();
    let corners = faces.iter().flat_map(|f| f.0);
    let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
    for c in corners {
        (0..2).for_each(|i| (min[i], max[i]) = (min[i].min(c[i]), max[i].max(c[i])));
    }
    // Fitted with a margin, centred.
    let scale = side as f32 * 0.92 / (max[0] - min[0]).max(max[1] - min[1]);
    let offset = [0, 1].map(|i| (side as f32 - (max[i] - min[i]) * scale) / 2.0 - min[i] * scale);
    let mut out = vec![0; (side * side * 4) as usize];
    for py in 0..side {
        for px in 0..side {
            let mut sum = [0u32; 3];
            let mut hit = 0;
            for s in 0..SAMPLES * SAMPLES {
                let at = [px as f32 + ((s % SAMPLES) as f32 + 0.5) / SAMPLES as f32, py as f32 + ((s / SAMPLES) as f32 + 0.5) / SAMPLES as f32];
                let p = [0, 1].map(|i| (at[i] - offset[i]) / scale);
                if let Some((_, shade)) = faces.iter().rev().find(|f| inside(p, &f.0)) {
                    (0..3).for_each(|c| sum[c] += SHADES[*shade][c] as u32);
                    hit += 1;
                }
            }
            if hit > 0 {
                let i = ((py * side + px) * 4) as usize;
                (0..3).for_each(|c| out[i + c] = (sum[c] / hit) as u8);
                out[i + 3] = (hit * 255 / (SAMPLES * SAMPLES)) as u8;
            }
        }
    }
    out
}

/// The icon as a window takes it, made once.
pub fn data() -> Arc<egui::IconData> {
    static MADE: OnceLock<Arc<egui::IconData>> = OnceLock::new();
    MADE.get_or_init(|| Arc::new(egui::IconData { rgba: rgba(SIDE), width: SIDE, height: SIDE })).clone()
}

/// A window of the editor titled `title`, with the icon.
pub fn viewport(title: &str) -> egui::ViewportBuilder {
    egui::ViewportBuilder::default().with_title(title).with_icon(data())
}
