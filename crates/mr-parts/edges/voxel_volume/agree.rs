//! The tests every storage made from cells shares: it answers the material of every cell as the
//! reference [`Given`] does, its bounds hold every cell, it holds the ends of its region.
use std::sync::Arc;

use super::{Given, VoxelVolume};
use crate::edges::ray_query::{Contact, Full, Hit, Orientation, Rules, nearest_cell_in};
use crate::edges::{voxel_volume, world_changes::{self, Change}};
use mr_core::Ray;
use mr_testing::same_bits::{Made, same_bits};

/// Random cells in a box, 64 random cells asked of the storage `made` from them and of the
/// reference: the same materials, over inputs holding both empty and filled answers.
pub fn gives_the_materials_of_the_reference<V: VoxelVolume>(made: impl Fn(&[([i32; 3], u16)]) -> V) {
    let answers = same_bits(
        200,
        5,
        |m: &mut Made, _| {
            let cells = m.cells([-4; 3], [5; 3], 1, 3, 7);
            let asked: Vec<[i32; 3]> =
                (0..64).map(|_| [0, 1, 2].map(|_| m.below(11) as i32 - 5)).collect();
            (cells, asked)
        },
        |(cells, asked)| {
            let t = made(cells);
            (t.bounds(), asked.iter().map(|&c| t.material(c)).collect::<Vec<_>>())
        },
        |(cells, asked)| {
            let g = Given { bounds: ([-4; 3], [5; 3]), cells: cells.clone() };
            let ours = made(cells).bounds();
            // The reference's bounds may be larger; ours must hold every cell.
            let (lo, hi) = ours;
            assert!(cells.iter().all(|(c, _)| (0..3).all(|a| lo[a] <= c[a] && c[a] < hi[a])));
            (ours, asked.iter().map(|&c| g.material(c)).collect::<Vec<_>>())
        },
    );
    assert!(answers.iter().any(|a| a.1.iter().any(|&m| m != 0)));
    assert!(answers.iter().any(|a| a.1.contains(&0)));
}

/// At the bound of the region the component's first input states, `made` from cells at both
/// ends of it (the widest span it accepts, `±2^29`) holds them, a cell one past either end lies
/// outside the region, the bounds are the span, no end is said empty, the inside between is.
pub fn holds_the_ends_of_its_region<V: VoxelVolume>(
    component: &mr_core::Component,
    made: impl Fn(&[([i32; 3], u16)]) -> V,
) {
    let region = component.inputs[0].within[0].region;
    let (lo, hi) = (-(1 << 29), (1 << 29) - 1);
    let ends = [[lo; 3], [hi; 3], [lo, hi, lo], [hi, lo, 0]];
    let changes = |cells: &[[i32; 3]]| -> mr_core::Value {
        let changes: Vec<_> = cells.iter().map(|&cell| Change { cell, material: 1 }).collect();
        Box::new(Arc::new(changes) as world_changes::Value)
    };
    assert!(region.contains(&changes(&ends)));
    assert!(!region.contains(&changes(&[[hi + 1, 0, 0]])));
    assert!(!region.contains(&changes(&[[0, lo - 1, 0]])));
    let t = made(&ends.iter().enumerate().map(|(i, &c)| (c, i as u16 + 1)).collect::<Vec<_>>());
    for (i, &c) in ends.iter().enumerate() {
        assert_eq!(t.material(c), i as u16 + 1, "end {i}");
    }
    assert_eq!(t.material([lo + 1, lo, lo]), 0);
    assert_eq!(t.bounds(), ([lo; 3], [hi + 1; 3]));
    for (i, &c) in ends.iter().enumerate() {
        assert!(!t.empty(c, c.map(|v| v + 1)), "end {i} said empty");
    }
    assert!(t.empty([lo + 1; 3], [hi; 3]), "the inside between the ends said not empty");
}

/// Rays from a generator of fixed seed, a third of them on a grid of quarters (so that faces
/// are met at once), against cells of a volume with bounds `[-1, 5)`: the hits of each walk
/// `walks` makes over the volume, against the reference's stepping, bit by bit.
pub fn hit_what_the_references_stepping_hits<const N: usize>(
    walks: impl Fn(voxel_volume::Value, &Ray) -> [Option<Hit<Full>>; N],
) {
    let mut seed = 12345u64;
    let mut random = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) as u32 % 1000) as f32 / 1000.0
    };
    for k in 0..3000 {
        let mut cells: Vec<([i32; 3], u16)> =
            (0..40).map(|_| ([0; 3].map(|_| (random() * 6.0) as i32 - 1), 1)).collect();
        cells.sort_by_key(|c| (c.0[2], c.0[1], c.0[0]));
        cells.dedup_by_key(|c| c.0);
        let snap = |v: f32| if k % 3 == 0 { (v * 4.0).round() / 4.0 } else { v };
        let origin = [0; 3].map(|_| snap(random() * 12.0 - 3.0));
        let dir = [0; 3].map(|_| snap(random() * 2.0 - 1.0));
        let ray = Ray { origin, dir };
        let rules = Rules { contact: Contact::Step, ..Rules::default() };
        let want = nearest_cell_in::<Full>(&cells, &ray, 1000.0, rules);
        let volume: voxel_volume::Value = Arc::new(Given { bounds: ([-1; 3], [5; 3]), cells });
        let bits = |h: Option<Hit<Full>>| {
            h.map(|h| (h.t.to_bits(), h.cell, h.part::<Orientation>().map(f32::to_bits)))
        };
        for got in walks(volume, &ray) {
            assert!(bits(got) == bits(want), "{ray:?}: got {:?}, want {:?}", bits(got), bits(want));
        }
    }
}
