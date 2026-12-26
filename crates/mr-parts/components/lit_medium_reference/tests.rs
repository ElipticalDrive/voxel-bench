use super::*;
use crate::edges::ray_query;
use crate::edges::the_world::lighting::sky::{direct, Lights};
use crate::image::Rgb;

/// How far a ray meeting nothing is followed.
const FAR: f32 = 128.0;

const LIGHTS: Lights = Lights { sky: [0.1, 0.2, 0.3], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };

/// In the open the parts' shares sum to 1 - exp(-tau) within 1e-12 (tau the depth over the ray,
/// density L where the medium is even, half of them thinning with height), whatever the number
/// of parts; the pixel is the closed form c exp(-tau) + strength (1 - exp(-tau)),
/// in f64 and rounded, within 2e-7; density 0 the colour given bit for bit.
#[test]
fn in_the_open_the_closed_form() {
    let mut s = 5u64;
    let mut next = move || mr_seeded::next(&mut s);
    let light = Light::direction([0.6, 0.8, 0.0], [0.75, 0.5, 0.25], 0.0);
    let ls = [light];
    for i in 0..2000 {
        let f = (next() >> 8) as f64 / 16_777_216.0;
        let (density, steps) = ((next() % 2001) as f32 * 1.0e-4, 1 + next() % MOST);
        let material = (i % 2) as u16;
        let h = ray_query::axis_hit(f as f32 * 100.0, [0, -1, 0], [0, 1, 0], material);
        let ray = Ray { origin: [0.5, 2.0, 0.25], dir: [0.25, -1.0, 0.5] };
        let length = if material == 0 { f64::from(FAR) } else { f64::from(h.t) };
        // Every other one thinning with height (halving 4 above y 1): the shares telescope alike.
        let m = Medium { halving: [0.0, 4.0][i % 2], base: 1.0, ..Medium::everywhere(density) };
        let all = 1.0 - (-m.depth_exact(&ray, 0.0, length)[0]).exp();
        let s = scattered(&ray, 0.0, length, &m, steps, |_| [1.0; 3])[0];
        assert!((s - all).abs() < 1.0e-12, "{density} {steps}: {s} {all}");
        let surface = if material == 0 { Rgb(LIGHTS.sky) } else { direct::shade([0.5, 0.25, 1.0], [0.0, 1.0, 0.0], h.t, &ray, &LIGHTS, &ls, 0.0, |_, _, _, _| [1.0; 3]) };
        let c = Rgb(through(&ray, 0.0, length, &Medium::everywhere(0.0), steps, &ls, 0.0, |_, _| [1.0; 3]).of(*surface));
        assert_eq!(c.map(f32::to_bits), surface.map(f32::to_bits));
        let got = through(&ray, 0.0, length, &m, steps, &ls, 0.0, |_, _| [1.0; 3]).of(*surface);
        for k in 0..3 {
            let want = f64::from(c[k]) * (1.0 - all) + f64::from(light.strength[k]) * all;
            assert!((f64::from(got[k]) - want).abs() < 2.0e-7, "{density} {steps}");
        }
    }
}

/// Made without coloured shadows the node asks a share of one number, without lighting none at all,
/// and gives the answers of that.
#[test]
fn each_feature_left_out_gives_its_answers() {
    for (without, answers) in [("coloured_shadows", known::grey()), ("lighting", medium_stretches::known::unlit(3))] {
        let c = component();
        let new = c.new.clone();
        let c = Component { new: mr_core::node_maker(move |k| new(&mr_core::Knobs { without: vec![without], ..k.clone() })), ..c };
        for k in answers {
            mr_core::known::run(&c, &k).unwrap_or_else(|e| panic!("without {without}: {e}"));
        }
    }
}
