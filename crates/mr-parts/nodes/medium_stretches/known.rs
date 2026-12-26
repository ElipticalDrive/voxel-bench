//! What the known answers of this type's references share: a node of media given by hand, asked over
//! stretches of the rays of two pixels along +z, pixel i's from (0.5 + i, 0.5, 0).
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    light_share::{self, Shares},
    medium_stretch,
    the_world::lighting::{lights::{self, Light}, media::{self, Medium}, sky::Lights},
};
use mr_core::{Ray, Value};
use mr_core::known::{Expect, Frame, Known, given};

/// A stretch of which pixel's ray, from where, of what length, of which medium, and what it is to
/// keep and to add.
pub(crate) type Asked = (u32, f32, f32, usize, [[f64; 3]; 2]);

/// The share of a light, per colour, at a point, by the light's index.
pub(crate) type Told = fn([f32; 3], usize) -> [f32; 3];

struct Shared(Told);

impl Shares for Shared {
    fn share<const N: usize>(&self, p: [f32; 3], which: usize, _: [u32; 2]) -> [f32; N] {
        light_share::numbers((self.0)(p, which))
    }
}

/// The known answer of the media `ms` under the sky `sky` and the lights `ls`, their shares as
/// `told` where the node takes them: each stretch `asked`, each number within 1e-6.
pub(crate) fn case(name: &'static str, ms: &[Medium], sky: Lights, ls: &[Light], told: Option<Told>, asked: Vec<Asked>) -> Known {
    let shares = told.map(|told| given(Arc::new(Shared(told)) as light_share::Value));
    let lit = [given(sky), given(Arc::new(ls.to_vec()) as lights::Value)];
    answer(name, ms, lit.into_iter().chain(shares).collect(), asked)
}

/// The known answers without lighting, of a node taking `lit` inputs of light, none given: of the
/// light exp(-its depth) is kept, whatever share of it the medium scatters, and none added.
#[cfg(test)]
pub(crate) fn unlit(lit: usize) -> Vec<Known> {
    let media = [
        Medium::everywhere(0.02),
        Medium::everywhere(0.0),
        Medium { extinction: [0.1, 0.2, 0.0], scattering: [0.5; 3], ..Medium::everywhere(0.0) },
        Medium { halving: 2.0, base: -1.5, ..Medium::everywhere(0.02) },
    ];
    let through = |tau: [f64; 3]| [tau.map(|t| (-t).exp()), [0.0; 3]];
    // Of the last the ray lies 2 above its base and the halving is 2: half its extinction, 0.01.
    let asked = vec![
        (0, 0.0, 4.0, 0, through([0.08; 3])),
        (1, 3.0, 128.0, 0, through([2.56; 3])),
        (0, 1.0, 2.0, 1, through([0.0; 3])),
        (0, 1.0, 2.0, 2, through([0.2, 0.4, 0.0])),
        (1, 0.0, 4.0, 3, through([0.04; 3])),
        (0, 0.0, 4.0, 4, through([0.0; 3])),
        (0, 1.0, -1.0, 0, through([0.0; 3])),
    ];
    vec![answer("unlit", &media, (0..lit).map(|_| None).collect(), asked)]
}

/// The known answer of the media `ms` and the inputs `lit` that light them.
fn answer(name: &'static str, ms: &[Medium], lit: Vec<Option<Value>>, asked: Vec<Asked>) -> Known {
    let ray = |x: f32| Ray { origin: [x, 0.5, 0.0], dir: [0.0, 0.0, 1.0] };
    let camera: camera::Value = Arc::new(Rays(vec![ray(0.5), ray(1.5)]));
    let expect = Expect::asked(move |v: &medium_stretch::Value| {
        let wrong = |&(i, from, length, which, want): &Asked| {
            let got = v.seen(&ray(0.5 + i as f32), from, length, which, [i, 0]);
            let far = |a: [f32; 3], b: [f64; 3]| (0..3).any(|k| (f64::from(a[k]) - b[k]).abs() >= 1.0e-6);
            (far(got.kept, want[0]) || far(got.added, want[1]))
                .then(|| format!("medium {which} over {length} from {from} at pixel {i}: {got:?}, not {want:?} within 1e-6"))
        };
        asked.iter().filter_map(wrong).collect()
    });
    let mut inputs = vec![
        given(Arc::new(ms.to_vec()) as media::Value),
        given(View { w: 2, h: 1, ..View::EMPTY }),
        given(camera),
    ];
    inputs.extend(lit);
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(expect)] }] }
}
