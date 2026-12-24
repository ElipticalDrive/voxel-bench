//! Meshes voxelised as Schwarz and Seidel 2010 do conservatively: each cell of a triangle's
//! bounds passes where the triangle's plane passes through it (tried at its two critical corners)
//! and the cell's three projections along the axes each meet the triangle's (three edge
//! functions each, their offsets set up once a triangle). In `f64`.
use crate::nodes::triangles_changes::{Corners, bounds, voxeliser};
use mr_core::Component;

/// The function `n[0] p[u] + n[1] p[v] + d` of a cell's lower corner `p`: not negative where the
/// cell reaches the inner side of one projected edge.
#[derive(Clone, Copy, Default)]
struct Edge {
    u: usize,
    v: usize,
    n: [f64; 2],
    d: f64,
}

/// What is set up once a triangle: its normal, the plane's offsets at the two critical corners,
/// and the nine edge functions.
struct Setup {
    normal: [f64; 3],
    plane: [f64; 2],
    edges: [Edge; 9],
}

impl Setup {
    /// None for a triangle of no area.
    fn of(v: &Corners) -> Option<Setup> {
        let e: [[f64; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|a| v[(i + 1) % 3][a] - v[i][a]));
        let normal: [f64; 3] = std::array::from_fn(|a| {
            let (b, c) = ((a + 1) % 3, (a + 2) % 3);
            e[0][b] * e[1][c] - e[0][c] * e[1][b]
        });
        if normal == [0.0; 3] {
            return None;
        }
        let critical = normal.map(|n| if n > 0.0 { 1.0 } else { 0.0 });
        let at = |c: [f64; 3]| (0..3).map(|a| normal[a] * (c[a] - v[0][a])).sum();
        let plane = [at(critical), at(critical.map(|c| 1.0 - c))];
        let mut edges = [Edge::default(); 9];
        for (k, edge) in edges.iter_mut().enumerate() {
            let (along, i) = (k / 3, k % 3);
            let (u, w) = ((along + 1) % 3, (along + 2) % 3);
            let s = if normal[along] >= 0.0 { 1.0 } else { -1.0 };
            let n = [-e[i][w] * s, e[i][u] * s];
            let d = -(n[0] * v[i][u] + n[1] * v[i][w]) + n[0].max(0.0) + n[1].max(0.0);
            *edge = Edge { u, v: w, n, d };
        }
        Some(Setup { normal, plane, edges })
    }

    /// Whether the triangle meets the cell of lower corner `p`, a cell of its bounds.
    fn meets(&self, p: [f64; 3]) -> bool {
        let np: f64 = (0..3).map(|a| self.normal[a] * p[a]).sum();
        (np + self.plane[0]) * (np + self.plane[1]) <= 0.0
            && self.edges.iter().all(|e| e.n[0] * p[e.u] + e.n[1] * p[e.v] + e.d >= 0.0)
    }
}

/// The cells the triangle `v` covers.
fn covered(v: &Corners) -> Vec<[i32; 3]> {
    let Some(setup) = Setup::of(v) else { return vec![] };
    bounds(v).filter(|c| setup.meets(c.map(f64::from))).collect()
}

pub type Is<'s> = crate::nodes::triangles_changes::TrianglesChanges<'s>;

pub fn component() -> Component {
    Component {
        meta: &[("is", "technique"), ("fill", "surface")],
        ..voxeliser(
            "A mesh's covered cells by the plane and projected edge tests of each cell of each triangle's bounds.",
            vec!["scalar"],
            covered,
        )
    }
}
