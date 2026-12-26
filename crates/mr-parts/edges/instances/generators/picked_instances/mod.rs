//! A generator of instances for the checks of components: each frame one of the lists of
//! placements picked by hand below. `seed` chooses where among them it starts. With `whole` 1 it
//! gives those alone whose copies each place cells on cells ([`instances::WHOLE`]).
use std::sync::Arc;

use crate::edges::instances::{self, Instance};
use crate::picked;
use mr_core::{Component, FnDecl, KnobDecl, Knobs, Out};

/// The lists, each with why it is there.
fn lists() -> picked::Cases<instances::Value> {
    let placed = |[a, b, c]: [[f32; 3]; 3], [x, y, z]: [f32; 3]| Instance { m: [[a[0], a[1], a[2], x], [b[0], b[1], b[2], y], [c[0], c[1], c[2], z]] };
    let scaled = |[x, y, z]: [f32; 3], at| placed([[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, z]], at);
    let same = Instance::IDENTITY;
    [
        ("two copies on each other, both in place", vec![same, same]),
        ("mirrored along x, moved by whole cells", vec![scaled([-1.0, 1.0, 1.0], [3.0, -2.0, 1.0])]),
        ("a quarter turn about y, moved by half cells", vec![placed([[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]], [0.5, 1.5, -2.5])]),
        ("no copy at all", vec![]),
        ("one of no extent along y, beside a sound one", vec![scaled([1.0, 0.0, 1.0], [0.0, 2.0, 0.0]), same]),
        ("a small copy within a large one", vec![scaled([4.0; 3], [0.0; 3]), scaled([0.25; 3], [1.0; 3])]),
        ("turned about a slanted axis, off the grid", vec![placed([[0.6, -0.64, 0.48], [0.8, 0.48, -0.36], [0.0, 0.6, 0.8]], [1.3, -0.7, 2.1])]),
        ("sheared", vec![placed([[1.0, 0.5, 0.0], [0.0, 1.0, 0.0], [0.0, -0.25, 1.0]], [0.0, 1.0, 0.0])]),
        ("turned inside out, longer along z", vec![scaled([-1.0, -1.0, -3.0], [0.0, 4.0, 0.0])]),
        ("three in a row, two cells apart", (0..3).map(|k| scaled([1.0; 3], [2.0 * k as f32, 0.0, 0.0])).collect()),
    ]
    .map(|(why, list)| (why, Arc::new(list)))
    .to_vec()
}

/// The lists the knobs keep.
fn kept(k: &Knobs) -> picked::Cases<instances::Value> {
    if k.get("whole") == 1.0 { picked::inside(lists(), &instances::WHOLE) } else { lists() }
}

pub type Is<'s> = crate::nodes::instances_source::InstancesSource<'s>;

pub fn component() -> Component {
    picked::component(
        "Placements of copies of a mesh picked by hand, a list a frame.",
        instances::port("instances").within(instances::WHOLE, &[("whole", 1.0)]),
        FnDecl { apis: vec!["scalar"], ..picked::give(Out::Emit) },
        vec![KnobDecl { name: "whole", default: Some(0.0), doc: "1: those alone whose copies each place cells on cells", step: 1.0, ..Default::default() }],
        kept,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_meets_every_list_and_every_number_is_finite() {
        picked::holds(&lists());
        assert!(lists().iter().all(|(_, l)| l.iter().all(|i| i.m.iter().flatten().all(|v| v.is_finite()))));
    }

    /// Those whose copies place cells on cells, some with copies, are met whole within the region.
    #[test]
    fn a_check_meets_every_whole_list_of_the_region() {
        let whole = picked::inside(lists(), &instances::WHOLE);
        picked::holds(&whole);
        assert!(whole.len() < lists().len() && whole.iter().any(|(_, l)| !l.is_empty()));
    }
}
