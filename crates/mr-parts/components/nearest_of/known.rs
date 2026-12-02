//! Known answers, derived by hand: two planted queries, each answering one fixed hit (or none)
//! for every ray within its `tmax`; the join answers the smaller t, the first's of equal ones.
use std::sync::Arc;

use crate::edges::ray_query::{self, Hit, Orientation, RayQuery};
use mr_core::Ray;
use mr_core::known::{Frame, Known, given};

/// Answers `hit` to every ray whose `tmax` reaches it.
struct Fixed(Option<Hit<Orientation>>);

impl RayQuery<Orientation> for Fixed {
    fn cast(&self, _: &Ray, tmax: f32) -> Option<Hit<Orientation>> {
        self.0.filter(|h| h.t <= tmax)
    }
}

fn at(t: f32, material: u16) -> Option<Hit<Orientation>> {
    Some(ray_query::axis_hit(t, [material as i32, 0, 0], [0, 1, 0], material))
}

fn case(first: Option<Hit<Orientation>>, second: Option<Hit<Orientation>>, tmax: f32, want: Option<Hit<Orientation>>) -> Frame {
    let q = |h| -> ray_query::Value<Orientation> { Arc::new(Fixed(h)) };
    let ray = Ray {
        origin: [0.0; 3],
        dir: [0.0, 0.0, 1.0],
    };
    Frame {
        inputs: vec![given(q(first)), given(q(second))],
        expect: vec![Some(ray_query::answers(vec![(ray, tmax, want)]))],
    }
}

pub fn answers() -> Vec<Known> {
    vec![
        Known {
            name: "the nearer; the first of equal ones",
            frames: vec![
                // 3 before 5, either way round.
                case(at(3.0, 1), at(5.0, 2), 100.0, at(3.0, 1)),
                case(at(5.0, 1), at(3.0, 2), 100.0, at(3.0, 2)),
                // Equal: the first.
                case(at(4.0, 1), at(4.0, 2), 100.0, at(4.0, 1)),
            ],
        },
        Known {
            name: "a miss gives the other; tmax",
            frames: vec![
                // One misses: the other; both: none.
                case(None, at(5.0, 2), 100.0, at(5.0, 2)),
                case(at(5.0, 1), None, 100.0, at(5.0, 1)),
                case(None, None, 100.0, None),
                // tmax 4 reaches only the hit at 3.
                case(at(5.0, 1), at(3.0, 2), 4.0, at(3.0, 2)),
            ],
        },
    ]
}
