//! Known answers, derived by hand from media given here (not any world's): the sky
//! (0.1, 0.2, 0.3), rays along +z at height 0.5. The medium's closed forms in f64, each number
//! within 1e-6.
use crate::edges::the_world::lighting::{media::Medium, sky::Lights};
use crate::nodes::medium_stretches::known::{Asked, case};
use mr_core::known::Known;

const LIGHTS: Lights = Lights { sky: [0.1, 0.2, 0.3], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };

/// Over a depth `tau` alike in every channel of a medium scattering the share `q`.
fn through(tau: f64, q: f64) -> [[f64; 3]; 2] {
    [[(-tau).exp(); 3], LIGHTS.sky.map(|s| f64::from(s) * q * (1.0 - (-tau).exp()))]
}

const CLEAR: [[f64; 3]; 2] = [[1.0; 3], [0.0; 3]];

pub fn answers() -> Vec<Known> {
    let of = |name, media: &[Medium], asked: Vec<Asked>| case(name, media, LIGHTS, &[], None, asked);
    // Around the cells an even medium of 0.02; none in cells of material 1; in those of material 2
    // one of 0.1 half scattered; in those of material 3 one thinning, the ray 2 above its base and
    // the halving 2: half its extinction, 0.01.
    let media = [
        Medium::everywhere(0.02),
        Medium::everywhere(0.0),
        Medium { scattering: [0.5; 3], ..Medium::everywhere(0.1) },
        Medium { halving: 2.0, base: -1.5, ..Medium::everywhere(0.02) },
    ];
    vec![
        of("around the cells", &media, vec![(0, 0.0, 4.0, 0, through(0.08, 1.0)), (0, 3.0, 4.0, 0, through(0.08, 1.0)), (0, 0.0, 128.0, 0, through(2.56, 1.0))]),
        of("in cells of a material", &media, vec![(0, 1.0, 2.0, 1, CLEAR), (0, 1.0, 2.0, 2, through(0.2, 0.5)), (1, 0.0, 4.0, 3, through(0.04, 1.0))]),
        of("past the list, and over no length", &media, vec![(0, 0.0, 4.0, 4, CLEAR), (0, 0.0, 0.0, 0, CLEAR), (0, 1.0, -1.0, 2, CLEAR)]),
        of("a world of no media", &[], vec![(0, 0.0, 4.0, 0, CLEAR)]),
    ]
}
