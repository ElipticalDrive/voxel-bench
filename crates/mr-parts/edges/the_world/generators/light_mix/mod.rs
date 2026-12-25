//! A list of lights of every kind a reader may meet beside the sun, for the checks of the
//! readers of a world's lights: the sun of an hour of a day (the direction light of
//! `day::sun_light`, knobs `hour`, `latitude`, `day`, `sun_size`), a second direction light
//! from the west-north-west and above, bluish and of the angular size `sky_size`, a point
//! light off the cell grid near the origin, warm, of strength 40 at distance 1, and an area light
//! off the grid on the origin's other side, its two edges of different lengths, neither along an
//! axis nor square to the other; the same each frame. The reference generator of a world's lights (the type lists it first), so each reader of
//! the list and its reference meet more than one light and more than one kind.
use std::sync::Arc;

use crate::edges::the_world::lighting::lights::{self, day::{self, Day}, Light};
use mr_core::{Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Write};

/// The lights of the day `d`, the sun of angular size `sun`, the second direction light `sky`.
pub(crate) fn mix(d: &Day, sun: f32, sky: f32) -> Vec<Light> {
    vec![
        day::sun_light(d, sun),
        Light::direction(lights::unit([-0.8, 0.5, -0.3]), [0.25, 0.3, 0.45], sky),
        Light::point([2.5, 7.25, -3.75], [40.0, 30.0, 20.0]),
        Light::area([-4.25, 6.5, 3.75], [20.0, 25.0, 30.0], [1.5, 0.25, 0.5], [0.25, -0.5, 0.75]),
    ]
}

struct Node(Vec<Light>);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put::<lights::Value>(0, Arc::new(self.0.clone()));
    }
}

pub type Is<'s> = crate::nodes::light_list_source::LightListSource<'s>;

pub fn component() -> Component {
    let sky = KnobDecl { name: "sky_size", default: Some(0.2), doc: "the second direction light's angular size, radians", range: Some((0.0, 1.5)), ..Default::default() };
    Component {
        outputs: vec![crate::edges::the_world::port("lights").gives("lighting.lights")],
        knobs: day::knobs().into_iter().chain([day::size_knob(), sky]).collect(),
        functions: vec![FnDecl {
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec!["scalar"],
            ..FnDecl::new("lights", Domain::Once)
        }],
        meta: &[("is", "generator")],
        ..Component::new(
            "The sun of a day beside a second, bluish direction light and a warm point light: lights of more than one kind for the checks of their readers.",
            mr_core::node_maker(|k| Box::new(Node(mix(&Day::of(k), k.get("sun_size") as f32, k.get("sky_size") as f32)))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::the_world::lighting::lights::Kind;

    #[test]
    fn holds_the_sun_a_second_direction_light_a_point_and_an_area() {
        let d = Day { hour: 12.0, latitude: 45.0, day: 80.0 };
        let l = mix(&d, 0.0, 0.2);
        assert_eq!(l[0], day::sun_light(&d, 0.0));
        assert_eq!(l.iter().map(|l| l.kind).collect::<Vec<_>>(), [Kind::Direction, Kind::Direction, Kind::Point, Kind::Area]);
        let len = l[1].at.iter().map(|c| c * c).sum::<f32>().sqrt();
        assert!((len - 1.0).abs() < 1e-6 && l[1].at[1] > 0.0);
        assert!(l[2..].iter().all(|l| l.at.iter().all(|c| c.fract() != 0.0)), "off every face of the grid");
        let ([u, v], squared) = ([l[3].u, l[3].v], |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| a[k] * b[k]).sum::<f32>());
        assert!(squared(u, u) != squared(v, v) && squared(u, v) != 0.0, "its edges told apart");
    }
}
