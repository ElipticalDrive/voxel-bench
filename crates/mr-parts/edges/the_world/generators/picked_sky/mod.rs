//! A generator of lights and sky for the checks of components: each frame one of those picked by
//! hand below. `seed` chooses where among them it starts.
use crate::edges::the_world::lighting::sky::Lights;
use crate::picked;
use mr_core::{Component, FnDecl, Out};

/// The lights, each with why it is there. Every number lies from 0 to 1.
fn lights() -> picked::Cases<Lights> {
    vec![
        ("each side lit otherwise, a blue sky", Lights { sky: [0.3, 0.5, 0.9], sides: [0.8, 0.6, 1.0, 0.3, 0.7, 0.5] }),
        ("a black sky, no light", Lights { sky: [0.0; 3], sides: [0.0; 6] }),
        ("a white sky, every side fully lit", Lights { sky: [1.0; 3], sides: [1.0; 6] }),
        ("light on the sides alone, a black sky", Lights { sky: [0.0; 3], sides: [0.5; 6] }),
        ("a sky alone, no light on any side", Lights { sky: [1.0, 0.5, 0.25], sides: [0.0; 6] }),
        ("the top alone lit, a sky of one channel", Lights { sky: [0.0, 0.0, 1.0], sides: [0.0, 0.0, 1.0, 0.0, 0.0, 0.0] }),
        ("one side of each axis lit", Lights { sky: [0.1; 3], sides: [1.0, 0.0, 1.0, 0.0, 1.0, 0.0] }),
    ]
}

pub type Is<'s> = crate::nodes::lights_source::LightsSource<'s>;

pub fn component() -> Component {
    picked::component(
        "Lights and sky picked by hand, one a frame.",
        crate::edges::the_world::port("sky").gives("lighting.sky"),
        FnDecl { apis: vec!["scalar"], ..picked::give(Out::One) },
        vec![],
        |_| lights(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_meets_every_sky_each_number_from_0_to_1() {
        picked::holds(&lights());
        assert!(lights().iter().all(|(_, l)| l.sky.iter().chain(&l.sides).all(|c| (0.0..=1.0).contains(c))));
    }
}
