//! A planted storage keeping the cells of a part of the world that left, found by the generators
//! the world lists.
use std::collections::BTreeMap;
use std::sync::Arc;

use mr_core::check::{Sampling, Score, check};
use mr_core::guard::key;
use mr_core::{Component, DynNode, Io};

use crate::edges::the_world::geometry::{self, Cells, Change};
use crate::edges::voxel_volume::{self, VoxelVolume};

/// How far beyond the cells its newest changes set the storage [`Forgetful`] looks after its
/// cells: further than the frames of a world standing around the origin reach.
const LOOKS_AFTER: i32 = 32;

/// A storage of the cells its changes set, forgetting those that leave beyond [`LOOKS_AFTER`] of
/// the newest set.
#[derive(Clone, Default)]
struct Forgetful(BTreeMap<[i32; 3], u16>);

impl VoxelVolume for Forgetful {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        let cells = || self.0.keys().copied();
        let lo = cells().reduce(|a, b| [0, 1, 2].map(|i| a[i].min(b[i])));
        let hi = cells().reduce(|a, b| [0, 1, 2].map(|i| a[i].max(b[i])));
        (lo.unwrap_or([0; 3]), hi.map_or([0; 3], |c| c.map(|v| v + 1)))
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        self.0.get(&cell).copied().unwrap_or(0)
    }
}

impl DynNode for Forgetful {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f != 0 {
            return voxel_volume::give(io, 0, Arc::new(self.clone()));
        }
        let changes: &geometry::Value = io.input(0);
        let (gone, come): (Vec<Change>, Vec<Change>) = changes.iter().partition(|c| c.material == 0);
        let near = |c: &Change| come.iter().any(|n| (0..3).all(|a| n.cell[a].abs_diff(c.cell[a]) <= LOOKS_AFTER as u32));
        let gone: Vec<Change> = gone.into_iter().filter(|c| come.is_empty() || near(c)).collect();
        self.0.apply(&gone);
        self.0.apply(&come);
    }
}

/// A storage told nothing of which part of the world it holds is checked over parts arriving
/// and leaving: one planted that keeps the cells left far behind is exact over random changes
/// around the origin, every other cell right, and is found by the world held in part alone
/// (the same library without that generator does not see it). The reference planted as a
/// technique is exact over both.
#[test]
fn a_storage_keeping_the_cells_of_a_part_that_left_is_found() {
    const PLANTED: &str = "a_planted_storage";
    const PASSING: &str = "passing_cells";
    let with = |forgets: bool, passing: bool| {
        let mut lib = crate::library();
        let whole = Component { meta: &[("is", "technique")], ..super::reference() };
        let new = mr_core::node_maker(|_| Box::new(Forgetful::default()));
        let c = if forgets { Component { new, code: vec![], ..whole } } else { whole };
        lib.components_mut().push((PLANTED, mr_core::component_of::<super::Is>(move || c.clone())));
        let all = lib.components().len();
        lib.components_mut().retain(|(n, _)| passing || *n != PASSING);
        assert_eq!(lib.components().len(), all - usize::from(!passing), "the generator is listed");
        check(&lib, PLANTED, &Sampling::default())
    };
    let exact = |scores: &[Score]| -> Vec<bool> {
        let ideal = |s: &Score| s.outcome.as_ref().unwrap_or_else(|e| panic!("{}: {}", key(s), e.why)).fraction() == 1.0;
        scores.iter().map(ideal).collect()
    };
    for (forgets, passing) in [(true, false), (true, true), (false, true)] {
        let scores = with(forgets, passing);
        let fed = |s: &Score| s.outcome.as_ref().is_ok_and(|i| i.fed.iter().flatten().any(|p| p.starts_with(PASSING)));
        assert!(!scores.is_empty() && scores.iter().all(|s| fed(s) == passing), "{scores:?}");
        let exact = exact(&scores);
        assert!(exact.iter().all(|&e| e != (forgets && passing)), "forgets {forgets}, passing {passing}: {scores:?}");
    }
}
