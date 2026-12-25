//! A generator of the share of light materials let through, for the checks of components: each
//! frame one of the lists picked by hand below. `seed` chooses where among them it starts.
use std::sync::Arc;

use crate::edges::the_world::materials::transmission::{self, Transmission};
use crate::picked;
use mr_core::{Component, FnDecl, Out};

/// The lists, each with why it is there. Every share lies from 0 to 1.
fn lists() -> picked::Cases<transmission::Value> {
    [
        ("opaque and clear by turns", vec![0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0]),
        ("none stated: everything opaque", vec![]),
        ("all clear: nothing held back", vec![1.0; 8]),
        ("all half clear, so that what passes several is halved again and again", vec![0.5; 8]),
        ("the first alone, clear but for a little", vec![0.9]),
        ("all opaque, stated", vec![0.0; 8]),
        ("almost opaque and almost clear", vec![f32::EPSILON, 1f32.next_down(), 0.001, 0.999, f32::EPSILON, 1f32.next_down(), 0.001, 0.999]),
    ]
    .map(|(why, shares)| (why, Arc::new(shares.into_iter().map(|share| Transmission { share }).collect())))
    .to_vec()
}

pub type Is<'s> = crate::nodes::transmission_source::TransmissionSource<'s>;

pub fn component() -> Component {
    picked::component(
        "Shares of light the materials let through picked by hand, a list a frame.",
        crate::edges::the_world::port("transmission").gives("materials.transmission"),
        FnDecl { apis: vec!["scalar"], ..picked::give(Out::Emit) },
        vec![],
        |_| lists(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_meets_every_list_each_share_from_0_to_1() {
        picked::holds(&lists());
        assert!(lists().iter().all(|(_, l)| l.iter().all(|t| (0.0..=1.0).contains(&t.share))));
    }
}
