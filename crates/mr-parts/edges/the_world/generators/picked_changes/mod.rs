//! A generator of world changes for the checks of components: worlds of a few hundred cells
//! within 16 of the origin, built and edited by the scripts picked by hand below, a frame of
//! one after another, a script as long as the run of a check. `seed` chooses the script it
//! starts with. The scripts after the first are set upon what those before left, where a run
//! goes on that long.
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edges::the_world::geometry::{self, Change};
use crate::picked;
use mr_core::{Component, FnDecl, Out};

/// A box of cells: its lower corner, its upper corner (not included), and what its cells are
/// set to.
type Put = ([i32; 3], [i32; 3], Fill);

/// What the cells of a box are set to: a material, 0 to clear them.
#[derive(Clone, Copy)]
enum Fill {
    All(u16),
    /// Every other cell, along each axis.
    Checker(u16),
}
use Fill::{All, Checker};

/// The changes setting the cells of `boxes`, where they overlap the later one's: each cell once.
fn set(boxes: &[Put]) -> Vec<Change> {
    let mut cells = BTreeMap::new();
    for &(lo, hi, fill) in boxes {
        for (x, y, z) in (lo[0]..hi[0]).flat_map(|x| (lo[1]..hi[1]).flat_map(move |y| (lo[2]..hi[2]).map(move |z| (x, y, z)))) {
            match fill {
                All(material) => cells.insert([x, y, z], material),
                Checker(material) if (x + y + z) % 2 == 0 => cells.insert([x, y, z], material),
                Checker(_) => None,
            };
        }
    }
    cells.into_iter().map(Change::from).collect()
}

/// The frames of the scripts, one script after another, each with why it is there.
fn frames() -> Vec<(&'static str, Vec<Put>)> {
    // Every way cells may lie to each other.
    let shapes = [
        ([-2; 3], [2; 3], All(1)),
        ([-6, -3, -5], [-5, 4, 5], All(2)),
        ([4, 0, -4], [8, 4, 0], Checker(3)),
        ([4, 0, 4], [5, 1, 5], All(4)),
        ([5, 1, 4], [6, 2, 5], All(5)),
        ([6, 2, 5], [7, 3, 6], All(6)),
        ([0, 7, 0], [1, 8, 1], All(u16::MAX)),
    ];
    let grown = [
        ([-9, 0, 0], [-8, 1, 1], All(1)),
        ([9, 0, 0], [10, 1, 1], All(2)),
        ([0, -9, 0], [1, -8, 1], All(3)),
        ([0, 9, 0], [1, 10, 1], All(4)),
        ([0, 0, -9], [1, 1, -8], All(5)),
        ([0, 0, 9], [1, 1, 10], All(6)),
        ([1; 3], [2; 3], All(7)),
    ];
    let cleared = shapes.iter().chain(&grown).map(|&(lo, hi, _)| (lo, hi, All(0))).collect();
    vec![
        ("a block over the origin, a wall one cell thick, a checker, neighbours by an edge and by a corner, a cell alone", shapes.to_vec()),
        ("the world grown on every side, a cell made another material", grown.to_vec()),
        ("the highest layers cleared, and cells already empty", vec![([0, 7, 0], [1, 10, 1], All(0))]),
        ("all of it cleared", cleared),
        // From one cell up.
        ("one cell, at the origin", vec![([0; 3], [1; 3], All(1))]),
        ("a hollow block about it, a floor under both, longer than 16 cells", vec![
            ([-3; 3], [4; 3], All(2)),
            ([-2; 3], [3; 3], All(0)),
            ([0; 3], [1; 3], All(1)),
            ([-10, -4, -10], [10, -3, 10], All(3)),
        ]),
        ("a hole through a wall of it, the same material set again", vec![
            ([3, 0, 0], [4, 1, 1], All(0)),
            ([-10, -4, -10], [-6, -3, -6], All(3)),
        ]),
        ("nothing changed", vec![]),
        // From nothing.
        ("nothing in the world yet", vec![]),
        ("steps, a post beside them, a cell far below", vec![
            ([-4, 0, -4], [4, 1, 4], All(1)),
            ([-3, 1, -4], [4, 2, 4], All(2)),
            ([-2, 2, -4], [4, 3, 4], All(3)),
            ([-6, 0, 0], [-5, 7, 1], All(4)),
            ([15, -16, 15], [16, -15, 16], All(5)),
        ]),
        ("the far cell cleared, so that the bounds shrink, and a tunnel through the steps", vec![
            ([15, -16, 15], [16, -15, 16], All(0)),
            ([-4, 0, -1], [4, 2, 1], All(0)),
        ]),
        ("the tunnel filled, a cell on the steps", vec![([-4, 0, -1], [4, 2, 1], All(6)), ([1, 3, 1], [2, 4, 2], All(7))]),
    ]
}

fn changes() -> picked::Cases<geometry::Value> {
    frames().into_iter().map(|(why, boxes)| (why, Arc::new(set(&boxes)))).collect()
}

pub type Is<'s> = crate::nodes::changes_source::ChangesSource<'s>;

pub fn component() -> Component {
    picked::component(
        "Worlds and edits picked by hand, a frame of a script after another.",
        crate::edges::the_world::port("changes").gives("geometry").within(geometry::NEAR_2_20, &[]).within(geometry::NEAR_2_29, &[]),
        FnDecl { apis: vec!["scalar"], ..picked::give(Out::Emit) },
        vec![],
        |_| changes(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::the_world::geometry::Cells;
    use mr_core::check::Sampling;

    /// A check meets every frame, each run of it a whole script from its start; every frame keeps
    /// the contract of changes and lies near the origin; the scripts empty the world and have a
    /// change that changes nothing.
    #[test]
    fn a_check_meets_every_script_from_its_start() {
        let all = changes();
        picked::holds(&all);
        let length = Sampling::default().frames;
        assert_eq!(all.len() % length, 0);
        for seed in Sampling::default().seeds {
            assert_eq!(picked::which(seed, 0, all.len()) % length, 0, "seed {seed} starts within a script");
        }
        for near in [geometry::NEAR_2_20, geometry::NEAR_2_29] {
            assert_eq!(picked::inside(all.clone(), &near).len(), all.len(), "{}", near.name);
        }
        for (why, c) in &all {
            assert!(!geometry::breaches(c).contains(&1), "{why}");
            assert!(c.iter().flat_map(|c| c.cell).all(|x| (-16..16).contains(&x)), "{why}");
        }
        let (mut emptied, mut idle) = (false, false);
        for script in all.chunks(length) {
            let mut world = BTreeMap::new();
            for (_, c) in script {
                let (before, all) = (world.clone(), c.len());
                Cells::apply(&mut world, c);
                emptied |= world.is_empty() && !before.is_empty();
                idle |= all > 0 && c.iter().any(|c| before.get(&c.cell) == Some(&c.material));
                assert!(world.len() < 1000, "{} cells", world.len());
            }
        }
        assert!(emptied && idle);
    }

    /// Known answers: a later box stands over an earlier one, a cell is set once.
    #[test]
    fn a_later_box_stands_over_an_earlier_one() {
        let got = set(&[([0; 3], [2, 1, 1], All(1)), ([1, 0, 0], [3, 1, 1], Checker(2)), ([0; 3], [1; 3], All(0))]);
        let want = [([0, 0, 0], 0), ([1, 0, 0], 1), ([2, 0, 0], 2)].map(Change::from);
        assert_eq!(got, want);
    }
}
