//! The reference of meshes voxelised: a triangle covers a cell where the closed triangle and the
//! closed box `[c, c + 1]³` share a point, a triangle of no area covering none. Every cell of a
//! triangle's bounds is tried by the separating-axis test (Akenine-Möller 2001) over its 13
//! axes, in `f64`.
mod known;

use crate::nodes::triangles_changes::{Corners, bounds, voxeliser};
use mr_core::Component;

type V = [f64; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Whether `axis` separates the triangle `v` from the box of half-extent 1/2 around the origin
/// (touching does not separate). A zero axis separates nothing.
fn separates(axis: V, v: &[V; 3]) -> bool {
    let p = v.map(|p| dot(axis, p));
    let r = 0.5 * (axis[0].abs() + axis[1].abs() + axis[2].abs());
    p[0].min(p[1]).min(p[2]) > r || p[0].max(p[1]).max(p[2]) < -r
}

/// The cells the triangle `v` covers.
fn covered(v: &Corners) -> Vec<[i32; 3]> {
    let edges = [sub(v[1], v[0]), sub(v[2], v[1]), sub(v[0], v[2])];
    let normal = cross(edges[0], edges[1]);
    if normal == [0.0; 3] {
        return vec![];
    }
    let boxes: [V; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let mut axes = vec![normal];
    axes.extend(boxes);
    axes.extend(edges.iter().flat_map(|&e| boxes.map(|b| cross(e, b))));
    let meets = |c: &[i32; 3]| {
        let centre = c.map(|c| f64::from(c) + 0.5);
        let from = v.map(|p| sub(p, centre));
        !axes.iter().any(|&axis| separates(axis, &from))
    };
    bounds(v).filter(meets).collect()
}

pub type Is<'s> = crate::nodes::triangles_changes::TrianglesChanges<'s>;

pub fn component() -> Component {
    Component {
        meta: &[("is", "reference"), ("fill", "surface")],
        known: mr_core::known_maker(known::answers),
        ..voxeliser(
            "Reference: every cell of each triangle's bounds tried by the separating-axis test, in f64.",
            vec!["scalar"],
            covered,
        )
    }
}
