//! Known answers, derived by hand from media and lights given here (not any world's), at the
//! knobs' defaults (8 parts): around the cells an even medium of 0.02, in cells of material 1 none,
//! of material 2 one of 0.1 half scattered; the light straight up (+y), its strength (1, 0.5, 0.25);
//! pixel i looks along +z from (0.5 + i, 0.5, 0); the share of the light nothing from x < 1 and
//! z >= 2 (a roof over pixel 0's ray), else all of it. And two lights, a share between nothing and
//! all of each, told apart by the light, the colour and the point. The medium's closed forms in
//! f64, each number within 1e-6.
use crate::edges::the_world::lighting::{lights::Light, media::Medium, sky::Lights};
use crate::nodes::medium_stretches::known::{Asked, case};
use mr_core::known::Known;

const LIGHTS: Lights = Lights { sky: [0.1, 0.2, 0.3], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
const LIGHT: Light = Light::direction([0.0, 1.0, 0.0], [1.0, 0.5, 0.25], 0.0);

/// A second light, whose share is a quarter everywhere.
const LAMP: Light = Light::direction([1.0, 0.0, 0.0], [0.25, 1.0, 0.5], 0.0);

/// exp(-tau) of the light kept, and the light's strength times the share `lit` scattered in.
fn seen(tau: f64, lit: f64) -> [[f64; 3]; 2] {
    [[(-tau).exp(); 3], LIGHT.strength.map(|s| f64::from(s) * lit)]
}

const CLEAR: [[f64; 3]; 2] = [[1.0; 3], [0.0; 3]];

/// The answers, a share told per colour where `coloured`, else by its one number.
fn answers_of(coloured: bool) -> Vec<Known> {
    let media = [Medium::everywhere(0.02), Medium::everywhere(0.0), Medium { scattering: [0.5; 3], ..Medium::everywhere(0.1) }];
    let of = |name, ls: &[Light], told, asked: Vec<Asked>| case(name, &media, LIGHTS, ls, Some(told), asked);
    let roofed = |p: [f32; 3], _: usize| if p[0] < 1.0 && p[2] >= 2.0 { [0.0; 3] } else { [1.0; 3] };
    // Of a length L all seen the closed form 1 - exp(-0.02 L).
    let all = |length: f64| seen(0.02 * length, 1.0 - (-0.02 * length).exp());
    let open = vec![
        // Pixel 0 over 4: parts of 0.5, middles at z 0.25 to 3.75; those below z 2 (the first
        // four) see the light: 1 - exp(-0.02 * 2) scattered in. From z 1 over 2: the first half.
        (0, 0.0, 4.0, 0, seen(0.08, 1.0 - (-0.04f64).exp())),
        (0, 1.0, 2.0, 0, seen(0.04, 1.0 - (-0.02f64).exp())),
        (1, 0.0, 4.0, 0, all(4.0)),
        (1, 3.0, 2.0, 0, all(2.0)),
        (1, 0.0, 128.0, 0, all(128.0)),
    ];
    let inside = vec![
        (1, 1.0, 2.0, 1, CLEAR),
        (1, 1.0, 2.0, 2, seen(0.2, 0.5 * (1.0 - (-0.2f64).exp()))),
        (1, 1.0, 2.0, 3, CLEAR),
        (1, 1.0, 0.0, 0, CLEAR),
        (1, 1.0, -1.0, 2, CLEAR),
    ];
    // Pixel 1 over 4, the light's shares before z 2 (0.5, 0.25, 0.75), their one number 0.5, beyond it
    // half of every colour; the lamp's a quarter: each times what its half of the ray takes away.
    let (first, second) = (1.0 - (-0.04f64).exp(), (-0.04f64).exp() - (-0.08f64).exp());
    let near = if coloured { [0.5, 0.25, 0.75] } else { [0.5; 3] };
    let partly = [0, 1, 2].map(|k| {
        f64::from(LIGHT.strength[k]) * (near[k] * first + 0.5 * second) + f64::from(LAMP.strength[k]) * 0.25 * (first + second)
    });
    let told = |p: [f32; 3], which: usize| match which {
        0 if p[2] < 2.0 => [0.5, 0.25, 0.75],
        0 => [0.5; 3],
        _ => [0.25; 3],
    };
    vec![
        of("a shaft, the open", &[LIGHT], roofed, open),
        of("in cells of a material, past the list, over no length", &[LIGHT], roofed, inside),
        of("two lights partly seen", &[LIGHT, LAMP], told, vec![(1, 0.0, 4.0, 0, [[(-0.08f64).exp(); 3], partly])]),
    ]
}

/// The answers of a node made with every feature.
pub fn answers() -> Vec<Known> {
    answers_of(true)
}

/// Those of a node made without coloured shadows: a share is one number.
#[cfg(test)]
pub fn grey() -> Vec<Known> {
    answers_of(false)
}
