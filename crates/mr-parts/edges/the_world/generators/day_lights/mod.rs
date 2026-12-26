//! The sky and the light from it at an hour of a day, the same each frame: the sun's elevation
//! by the solar-position rule of [`crate::edges::the_world::lighting::lights::day`] (knobs `hour`, `latitude`,
//! `day`), the companion of the generator `day_light` of the same knobs. With s the sine of the
//! elevation, the sky is the dusk colour (0.9, 0.5, 0.3) turning into the day's
//! (0.45, 0.65, 1.0) by smooth(0, 0.4, s), and the night's (0.02, 0.03, 0.06) turning into
//! that by smooth(-0.15, 0.05, s), smooth the smooth step of `day::smooth`. The light on a
//! face is the sky's mean a = (r + g + b) / 3 times the share of the sky it faces: 0.5 facing
//! up, 0.3 facing sideways, 0.1 facing down (light thrown back by the ground).
use crate::edges::the_world::lighting::sky::Lights;
use crate::edges::the_world::lighting::lights::day::{self, Day};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, Out, Write};

/// The lights and sky of `d`.
pub fn lights(d: &Day) -> Lights {
    let s = d.elevation();
    let lit = day::blend([0.9, 0.5, 0.3], [0.45, 0.65, 1.0], day::smooth(0.0, 0.4, s));
    let sky = day::blend([0.02, 0.03, 0.06], lit, day::smooth(-0.15, 0.05, s));
    let a = (sky[0] + sky[1] + sky[2]) / 3.0;
    let sides = [0.3, 0.3, 0.5, 0.1, 0.3, 0.3].map(|share| (a * share) as f32);
    Lights { sky: day::narrow(sky), sides }
}

struct Node(Day);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<Lights>(0, lights(&self.0));
    }
}

pub type Is<'s> = crate::nodes::lights_source::LightsSource<'s>;

pub fn component() -> Component {
    Component {
        outputs: vec![crate::edges::the_world::port("sky").gives("lighting.sky")],
        knobs: day::knobs(),
        functions: vec![FnDecl {
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("lights", Domain::Once)
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "The sky and its light on faces at an hour of a day and a latitude: blue by day, reddish at dusk, dark at night.",
            mr_core::node_maker(|k| Box::new(Node(Day::of(k)))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hour: f64) -> Lights {
        lights(&Day { hour, latitude: 0.0, day: 80.0 })
    }

    #[test]
    fn day_dusk_and_night() {
        assert_eq!(at(12.0).sky, [0.45, 0.65, 1.0]);
        assert_eq!(at(0.0).sky, [0.02, 0.03, 0.06]);
        let dusk = at(18.0).sky;
        assert!(dusk[0] > dusk[2], "reddish at dusk: {dusk:?}");
        let noon = at(12.0);
        assert!(noon.sides[2] > noon.sides[0] && noon.sides[0] > noon.sides[3]);
    }

    #[test]
    fn continuous_over_the_day() {
        let mut last = at(0.0);
        for i in 1..=2400 {
            let now = at(f64::from(i) / 100.0);
            let words = now.sky.iter().chain(&now.sides).zip(last.sky.iter().chain(&last.sides));
            assert!(words.into_iter().all(|(a, b)| (a - b).abs() < 0.05), "a jump at {i}");
            last = now;
        }
    }
}
