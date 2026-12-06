//! The test every storage made from cells shares: it answers the material of every cell as the
//! reference [`Given`] does, and its bounds hold every cell.
use super::{Given, VoxelVolume};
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
