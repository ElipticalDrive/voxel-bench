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

#[cfg(test)]
mod tests {
    use super::*;
    use mr_core::known::run;

    /// What every mode of every case decides, worked by hand: of hits at the same t the one named
    /// by the mode (material 1 the first's, 2 the second's) is kept; where t differs, or one query
    /// misses (or lies past `tmax`), the mode decides nothing.
    fn decided(case: &str, mode: &str) -> Vec<Frame> {
        let kept = match (case, mode) {
            ("join", "first") => 1,
            ("join", "second") => 2,
            _ => panic!("no answers for {case} {mode}"),
        };
        vec![
            // 4 = 4, also at t = 0 and at tmax itself: the mode's.
            self::case(at(4.0, 1), at(4.0, 2), 100.0, at(4.0, kept)),
            self::case(at(0.0, 1), at(0.0, 2), 100.0, at(0.0, kept)),
            self::case(at(4.0, 1), at(4.0, 2), 4.0, at(4.0, kept)),
            // Apart by one: the nearer, either way round.
            self::case(at(3.0, 1), at(4.0, 2), 100.0, at(3.0, 1)),
            self::case(at(4.0, 1), at(3.0, 2), 100.0, at(3.0, 2)),
            // Only one hit, or neither (both past tmax): the mode has nothing to decide.
            self::case(at(4.0, 1), None, 100.0, at(4.0, 1)),
            self::case(None, at(4.0, 2), 100.0, at(4.0, 2)),
            self::case(at(4.0, 1), at(4.0, 2), 3.5, None),
        ]
    }

    #[test]
    fn every_mode_of_every_case_gives_the_answers_worked_by_hand() {
        let c = super::super::component();
        for d in &c.cases.decides {
            let k = c.knobs.iter().position(|k| k.name == d.knob).expect("a knob per case");
            for m in c.knobs[k].modes {
                let mut set = c.clone();
                set.knobs[k].default = m.value;
                run(&set, &Known { name: m.name, frames: decided(d.knob, m.name) }).unwrap_or_else(|e| panic!("{} {e}", d.knob));
            }
        }
    }
}
