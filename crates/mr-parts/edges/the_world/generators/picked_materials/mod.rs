//! A generator of material colours for the checks of components: each frame one of the lists of
//! colours picked by hand below. `seed` chooses where among them it starts.
use std::sync::Arc;

use crate::edges::the_world::materials::{self, Material};
use crate::picked;
use mr_core::{Component, FnDecl, Out};

/// The lists, each with why it is there. Every component lies from 0 to 1.
fn lists() -> picked::Cases<materials::Value> {
    [
        ("eight that share no colour, black and white among them", vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 0.0], [0.0, 1.0, 1.0], [1.0, 0.0, 1.0], [1.0; 3], [0.0; 3]]),
        ("one, which every material has", vec![[0.2, 0.5, 0.7]]),
        ("none at all: everything black", vec![]),
        ("all white", vec![[1.0; 3]; 8]),
        ("two that differ in a last bit, by turns", (0..8).map(|k| if k % 2 == 0 { [0.5; 3] } else { [0.5f32.next_up(); 3] }).collect()),
        ("greys, each half the one before", (0..8).map(|k| [0.5f32.powi(k); 3]).collect()),
        ("all black", vec![[0.0; 3]; 8]),
    ]
    .map(|(why, colours): (_, Vec<[f32; 3]>)| (why, Arc::new(colours.into_iter().map(|colour| Material { colour }).collect())))
    .to_vec()
}

pub type Is<'s> = crate::nodes::materials_source::MaterialsSource<'s>;

pub fn component() -> Component {
    picked::component(
        "Material colours picked by hand, a list a frame.",
        crate::edges::the_world::port("materials").gives("materials.colours"),
        FnDecl { apis: vec!["scalar"], ..picked::give(Out::Emit) },
        vec![],
        |_| lists(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_meets_every_list_each_colour_from_0_to_1() {
        picked::holds(&lists());
        assert!(lists().iter().all(|(_, l)| l.iter().flat_map(|m| m.colour).all(|c| (0.0..=1.0).contains(&c))));
    }
}
