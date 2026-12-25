//! A generator of meshes for the checks of components: each frame one of the meshes picked by
//! hand below, a few triangles near the origin. `seed` chooses where in their list it starts.
//! With `touch` 1 it gives those alone whose triangles touch on the cell grid
//! ([`triangles::TOUCHING`]), with `touch` 2 those near the origin of short legs as well
//! ([`triangles::CROWDED`]). With texture coordinates, triangle `k` shows
//! picture `k` mod 5 (0: none), its corners on quarters of it from one picture before it to one past
//! it.
use crate::edges::triangles::{self, Cornered, Triangle, none, rectangle};
use crate::picked;
use mr_core::{Component, FnDecl, KnobDecl, Knobs, Out};

type Corners = [[f32; 3]; 3];

const UP: [i8; 3] = [0, 1, 0];

/// The meshes, each with why it is there.
fn meshes() -> Vec<(&'static str, Vec<Triangle>)> {
    let of = |corners: Corners, material| Triangle { corners, material, parts: none() };
    let square = |cell, normal, side, material| rectangle(cell, normal, [side; 2], material).to_vec();
    let slanted = [[-3.3, 0.7, -2.1], [4.6, 1.9, -1.2], [0.4, 5.3, 2.7]];
    // The six sides of the block of two cells a side at the origin, facing out.
    let block: [([i32; 3], [i8; 3]); 6] = [([1, 0, 0], [1, 0, 0]), ([0; 3], [-1, 0, 0]), ([0, 1, 0], UP), ([0; 3], [0, -1, 0]), ([0, 0, 1], [0, 0, 1]), ([0; 3], [0, 0, -1])];
    vec![
        ("two that share an edge", square([-2, 0, -2], UP, 4, 1)),
        ("one slanted, of the largest material", vec![of(slanted, u16::MAX)]),
        ("two squares folded at an edge", [square([0; 3], UP, 2, 1), square([0, 1, 0], [-1, 0, 0], 2, 2)].concat()),
        ("a square twice, of two materials", [square([-1, 1, -1], UP, 2, 3), square([-1, 1, -1], UP, 2, 4)].concat()),
        ("in the plane of a face, off the grid along it", vec![of([[0.3, 2.0, 0.4], [3.7, 2.0, 0.9], [1.1, 2.0, 4.2]], 5)]),
        ("two squares of one plane, partly on each other, facing apart", [square([-2, 0, 0], [0, 0, 1], 4, 1), square([0, 1, 1], [0, 0, -1], 2, 2)].concat()),
        ("no triangle at all", vec![]),
        ("of no area: two corners the same, all on a line; beside a sound one", vec![
            of([[1.2, 0.3, 0.8], [2.9, 1.7, 0.1], [2.9, 1.7, 0.1]], 1),
            of([[0.5, 0.25, 0.5], [1.0, 0.5, 1.0], [2.0, 1.0, 2.0]], 2),
            of(slanted, 3),
        ]),
        ("a closed block", block.iter().zip(1..).flat_map(|(&(at, normal), m)| rectangle(at, normal, [2; 2], m)).collect()),
        ("a square of three cells, far from the origin", square([5, -7, 4], [1, 0, 0], 3, 6)),
        ("two that pass through each other", vec![of(slanted, 1), of([[-2.4, 3.6, -2.9], [3.1, 3.2, 2.8], [1.7, -1.4, -0.6]], 2)]),
        ("a sliver, 16 cells long and a 64th wide", vec![of([[-8.0, 1.5, 0.3], [8.0, 1.515_625, 0.7], [-8.0, 1.515_625, 0.3]], 7)]),
    ]
}

/// The meshes the knobs keep, holding the parts asked for.
fn kept(k: &Knobs) -> picked::Cases<triangles::Value> {
    let held = triangles::held_out(k, 0);
    let all = meshes().into_iter().map(|(why, mesh)| (why, triangles::holding(held, mesh, |k, _| Some(coordinates(k))))).collect();
    match k.get("touch") as u32 {
        0 => all,
        1 => picked::inside(all, &triangles::TOUCHING),
        _ => picked::inside(all, &triangles::CROWDED),
    }
}

/// The picture triangle `k` shows and where its corners lie in it.
fn coordinates(k: usize) -> Cornered {
    let quarter = |i: usize| (i % 13) as f32 / 4.0 - 1.0;
    let corner = |c: usize| [quarter(5 * k + 4 * c + 3), quarter(7 * k + 9 * c + 4)];
    Cornered { picture: k as u32 % 5, at: [corner(0), corner(1), corner(2)] }
}

pub type Is<'s> = crate::nodes::triangles_source::TrianglesSource<'s>;

pub fn component() -> Component {
    picked::component(
        "Meshes picked by hand, one a frame.",
        triangles::port("triangles").gives(triangles::COORDINATES).within(triangles::TOUCHING, &[("touch", 1.0)]).within(triangles::CROWDED, &[("touch", 2.0)]),
        FnDecl { apis: vec!["scalar"], ..picked::give(Out::Emit) },
        vec![KnobDecl { name: "touch", default: Some(0.0), doc: "1: those alone whose triangles touch on the cell grid; 2: of those, the ones near the origin with legs of 1, 2 or 4 cells", step: 1.0, ..Default::default() }],
        kept,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A check meets every mesh, and within a region every one that lies there, some with
    /// triangles.
    #[test]
    fn a_check_meets_every_mesh_and_every_one_of_each_region() {
        let all: picked::Cases<triangles::Value> = meshes().into_iter().map(|(why, m)| (why, m.into())).collect();
        picked::holds(&all);
        for region in [triangles::TOUCHING, triangles::CROWDED] {
            let own = picked::inside(all.clone(), &region);
            picked::holds(&own);
            assert!(own.len() < all.len() && own.iter().any(|(_, m)| !m.is_empty()), "{}", region.name);
        }
    }
}
