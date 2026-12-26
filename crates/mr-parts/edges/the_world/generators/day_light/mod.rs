//! The sun of an hour of a day as the one light of a list, a direction light of the angular size `sun_size` (radians, 0: hard shadows), the same each frame: its direction by the plain solar-position
//! rule of [`crate::edges::the_world::lighting::lights::day`] (knobs `hour`, `latitude`, `day`; +x east, +y up,
//! +z south). With s the sine of its elevation, its strength is smooth(0, 0.1, s) times the
//! colour (1, 0.5, 0.2) turning white (1, 1, 1) by smooth(0, 0.5, s) (smooth: the smooth step
//! of `day::smooth`): 0 at and below the horizon, rising to full and white by an elevation of
//! 30 degrees, reddish while low.
//!
//! Below the horizon the direction handed over is the sun's mirrored in the horizon plane (its
//! up component taken as |s|): a unit vector, never pointing down and never NaN (the sun at
//! the nadir hands over the zenith), the same as the sun's own on the horizon, so continuous
//! across it. The takers are safe with it: its strength is 0 there, so the direct term
//! (strength times n . toward times the share seen) is 0 whatever the direction, and a shadow
//! ray cast along it is an ordinary ray upwards.
use std::sync::Arc;

use crate::edges::the_world::lighting::lights::{self, day::{self, Day}};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, Out, Write};

struct Node(Day, f32);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<lights::Value>(0, Arc::new(vec![day::sun_light(&self.0, self.1)]));
    }
}

pub type Is<'s> = crate::nodes::light_list_source::LightListSource<'s>;

pub fn component() -> Component {
    Component {
        outputs: vec![crate::edges::the_world::port("lights").gives("lighting.lights")],
        knobs: day::knobs().into_iter().chain([day::size_knob()]).collect(),
        functions: vec![FnDecl {
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("lights", Domain::Once)
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "The sun at an hour of a day and a latitude, by the solar-position rule: its strength 0 below the horizon, reddish while low.",
            mr_core::node_maker(|k| Box::new(Node(Day::of(k), k.get("sun_size") as f32))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hour: f64, latitude: f64) -> lights::Light {
        day::sun_light(&Day { hour, latitude, day: 80.0 }, 0.0)
    }

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
    }

    #[test]
    fn known_answers() {
        let noon = at(12.0, 0.0);
        assert!(near(noon.at, [0.0, 1.0, 0.0]), "noon at the equator: the zenith, {noon:?}");
        assert_eq!(noon.strength, [1.0; 3]);
        assert!(near(at(6.0, 0.0).at, [1.0, 0.0, 0.0]), "hour 6: the horizon east");
        assert!(near(at(18.0, 0.0).at, [-1.0, 0.0, 0.0]), "hour 18: the horizon west");
        for latitude in [0.0, 45.0, -60.0] {
            let night = at(0.0, latitude);
            assert_eq!(night.strength, [0.0; 3], "midnight at {latitude}");
            assert!(night.at[1] >= 0.0 && night.at.iter().all(|c| c.is_finite()));
        }
        assert!(near(at(0.0, 0.0).at, [0.0, 1.0, 0.0]), "the nadir hands over the zenith");
        for h in 0..=48 {
            let pole = at(f64::from(h) / 2.0, 90.0);
            assert!(pole.at[1].abs() < 1e-6, "latitude 90, hour {}: on the horizon", f64::from(h) / 2.0);
        }
        // At 45 degrees north the noon sun stands 45 degrees up in the south.
        let s = std::f32::consts::FRAC_1_SQRT_2;
        assert!(near(at(12.0, 45.0).at, [0.0, s, s]));
    }

    #[test]
    fn a_unit_vector_never_down_over_hours_and_latitudes() {
        for day in [0.0, 80.0, 172.0, 355.0] {
            for l in -18..=18 {
                for h in 0..=96 {
                    let d = Day { hour: f64::from(h) / 4.0, latitude: f64::from(l) * 5.0, day };
                    let s = day::sun_light(&d, 0.0);
                    let len = s.at.iter().map(|c| c * c).sum::<f32>().sqrt();
                    assert!((len - 1.0).abs() < 1e-6, "{d:?}: length {len}");
                    assert!(s.at[1] >= 0.0 && s.strength.iter().all(|c| (0.0..=1.0).contains(c)), "{d:?}: {s:?}");
                }
            }
        }
    }

    #[test]
    fn continuous_over_the_horizon() {
        // Around hour 6 at the equator on the equinox, small steps of the hour change the
        // direction and the strength by little, across the horizon both ways.
        let step = 1e-4;
        let mut last = at(6.0 - 100.0 * step, 0.0);
        for i in -99..=100 {
            let now = at(6.0 + f64::from(i) * step, 0.0);
            for k in 0..3 {
                assert!((now.at[k] - last.at[k]).abs() < 1e-3, "direction jumps at {i}");
                assert!((now.strength[k] - last.strength[k]).abs() < 1e-3, "strength jumps at {i}");
            }
            last = now;
        }
        assert_eq!(at(6.0 - step, 0.0).strength, [0.0; 3]);
        assert!(at(6.0 + 10.0 * step, 0.0).strength[0] > 0.0);
    }
}
