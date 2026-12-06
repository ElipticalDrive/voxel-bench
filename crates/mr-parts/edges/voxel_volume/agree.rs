//! The tests every storage made from cells shares: it answers the material of every cell as the
//! reference [`Given`] does, its bounds hold every cell, it holds the ends of its region.
use std::sync::Arc;

use super::{Given, VoxelVolume};
use crate::edges::world_changes::{self, Change};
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
