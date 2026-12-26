//! What the world's media do to the light over a stretch of a ray on its way to the eye
//! (`edges::medium_stretch`): the share of the light kept over it, exp(-tau) per colour, tau the
//! medium's optical depth there (`Medium::depth`, the world's description's), and the light
//! scattered in, by the subtype `scattering`, from the sky or from the world's lights. How much of
//! each light is seen from a point of the stretch it takes from another node (`edges::light_share`),
//! as `nodes::lit_shading` does, so any technique finding shares goes with it. All of that light is
//! read with the feature lighting alone: without it a medium keeps of the light what its extinction
//! leaves and adds none ([`unlit`]), and nothing is asked of another node for its light. Which stretches
//! are asked, and what the light then meets, is another node's (`nodes::medium`), so any medium goes
//! with any walk.
//!
//! Its components share their inputs ([`ports`], [`ports_lit`]), their open function ([`function`]),
//! which medium a question names ([`found`], in WGSL [`found_wgsl!`]), what a reference may render
//! of one ([`renders`]) and, those that march the lights' shafts, the march ([`through`],
//! [`steps`]), told the share of a light seen from a point.
pub(crate) mod known;

use crate::edges::{
    camera, camera_data,
    light_share::{self, COLOUR},
    medium_stretch::{self, Seen},
    the_world::{self, lighting::{lights::{self, Light}, media::{self, Medium}, sky::{self, direct}}},
};
#[cfg(test)]
use crate::edges::ray_query::{RayQuery, Set};
use crate::featured::{COLOURED_SHADOWS, EXTENT, LIGHTING, TRANSPARENCY};
use mr_core::{Access, Domain, FnDecl, MetaField, Out, Port, Ray, Read, Write};

/// The subtype: how the light is taken away and scattered in.
const SCATTERING: MetaField = MetaField {
    name: "scattering",
    doc: "How the light is taken away and scattered in; the values are those its references state, each its own.",
    subtype: true,
    ..MetaField::NONE
};

mr_core::node_type! {
    MediumStretches: "What the world's media do to the light over a stretch of a ray, lit by its lights and sky, the share of each light seen from a point taken from another node: how much of the light is kept and what is scattered in, nothing without lighting.";
    takes {
        media: media::Value,
        view: camera_data::View,
        camera: camera::Value,
        sky: sky::Lights,
        lights: lights::Value,
    }
    may_take { share: light_share::Value }
    gives { stretch: medium_stretch::Value }
    form: &[MetaField::IS_COMPARED, SCATTERING],
}

/// The inputs of a component of this type: read or called.
pub(crate) const MEDIA: usize = 0;
pub(crate) const VIEW: usize = 1;
pub(crate) const CAMERA: usize = 2;
pub(crate) const SKY: usize = 3;
pub(crate) const LIGHTS: usize = 4;
pub(crate) const SHARE: usize = 5;

/// The inputs of a component scattering the light of the sky alone, read by `sky`, in this order:
/// the media, the view, the camera (for techniques working once a frame on what it sees), the
/// sky's light and the lights, both only with lighting.
pub(crate) fn ports(sky: Port) -> Vec<Port> {
    let lit = [sky, lights::reading("lights")].map(|port| port.only_with(LIGHTING));
    [media::reading("media"), camera_data::port("view"), camera::port("camera")].into_iter().chain(lit).collect()
}

/// The sky's light as a medium scattering it alone reads it: the same with lights of a size and
/// with surfaces letting light through, so it supports both.
pub(crate) fn unshadowed() -> Port {
    the_world::port("sky").reads("lighting.sky").reads_with("lighting.sky", EXTENT).reads_with("lighting.sky", TRANSPARENCY)
}

/// The inputs of a component scattering the lights' light: [`ports`], and the shares of the lights,
/// only with lighting too, per colour with coloured shadows.
pub(crate) fn ports_lit() -> Vec<Port> {
    let mut inputs = ports(the_world::port("sky").reads("lighting.sky"));
    inputs.push(light_share::port("share").reads_with(COLOUR, COLOURED_SHADOWS).only_with(LIGHTING));
    inputs
}

/// The output of a component of this type. One scattering the lights' light carries what its shares
/// support (`Port::carries`): a light's extent, say, its shafts show too.
pub(crate) fn stretch() -> Port {
    medium_stretch::port("stretch")
}

/// The open function `stretch` of a component, in `apis`, reading the media and `reads`.
pub(crate) fn function(apis: Vec<&'static str>, reads: &[(usize, Access)]) -> FnDecl {
    let reads = [(MEDIA, Access::AtAny)].iter().chain(reads);
    FnDecl {
        reads: reads.map(|&(input, how)| Read::Input { input, how }).collect(),
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        apis,
        ..FnDecl::new("stretch", Domain::Open)
    }
}

/// What the function of a component marching the lights' shafts reads beside the media.
pub(crate) const LIT: &[(usize, Access)] = &[(LIGHTS, Access::AtAny), (SHARE, Access::Calls)];

/// Medium `which` of the world's list `media` where a stretch of `length` holds some of it that
/// takes light away; none past the list, over no length and where it takes nothing.
#[inline]
pub fn found(media: &[Medium], which: usize, length: f32) -> Option<&Medium> {
    media.get(which).filter(|m| length > 0.0 && m.extinction.iter().any(|&e| e > 0.0))
}

/// [`found`] in WGSL at the start of the open function: gives [`Seen::CLEAR`] where there is none,
/// else the medium as `me`; its arguments named as `edges::medium_stretch` states them.
macro_rules! found_wgsl {
    () => {
        "
    let clear = MediumSeen(vec3<f32>(1.0), vec3<f32>(0.0));
    if (which >= $count.media || !(length > 0.0)) { return clear; }
    let me = $any.media(which);
    if (!(max(me.extinction_r, max(me.extinction_g, me.extinction_b)) > 0.0)) { return clear; }
"
    };
}
pub(crate) use found_wgsl;

/// Whether `m` holds nothing a reference of this type does not render: no emission, an even
/// phase and an index of refraction of 1 (the world describes more than a technique renders: a
/// reference refuses what it would otherwise ignore). Every shape of its extinction it renders
/// (`media::Medium::depth_exact`).
pub fn renders(m: &Medium) -> bool {
    let none = Medium::everywhere(0.0);
    (m.emission, m.anisotropy, m.ior) == (none.emission, none.anisotropy, none.ior)
}

/// [`found`] for a reference, which refuses one it does not render ([`renders`]).
pub fn rendered(media: &[Medium], which: usize, length: f32) -> Option<&Medium> {
    let m = found(media, which, length)?;
    assert!(renders(m), "refused: a medium this reference does not render (emission, anisotropy or refraction): {m:?}");
    Some(m)
}

/// The most parts of a stretch a march takes.
pub const MOST: u32 = 32;

/// The parts of a stretch the knob `steps` says, 1 to [`MOST`].
pub fn steps(k: &mr_core::Knobs) -> u32 {
    (k.get("steps") as u32).clamp(1, MOST)
}

/// Whether one ray from `p` towards `light` meets nothing before it, as its share of every colour:
/// for the unit tests of the marches.
#[cfg(test)]
pub(crate) fn sees<I: Set, Q: RayQuery<I> + ?Sized>(query: &Q, light: &Light, p: [f32; 3]) -> [f32; 3] {
    let met = query.cast(&Ray { origin: p, dir: lights::toward(light, p) }, lights::reach(light, p, 1000.0));
    if met.is_none() { [1.0; 3] } else { [0.0; 3] }
}

/// What the medium `m` does over the stretch of `ray` from `from` on of `length` without lighting: of
/// the light it keeps exp(-its depth there), and adds none.
#[inline]
pub fn unlit(m: &Medium, ray: &Ray, from: f32, length: f32) -> Seen {
    Seen { kept: m.depth(ray, from, length).map(|d| (-d).exp()), ..Seen::CLEAR }
}

/// What the medium `m` lit by `ls` does over the stretch of `ray` from `from` on of `length` (above
/// 0): of the light it keeps exp(-its depth there), and adds per light counting at the stretch's
/// middle its strength there times the medium's scattering share times the sum, over `steps` equal
/// parts of the stretch, of the share of the light each takes away times the share of the light seen
/// from its middle: `shared(index, t, point)` per colour, the light's index in `ls`, the middle's t
/// along the ray and its place.
#[allow(clippy::too_many_arguments)]
pub fn through(
    m: &Medium, ray: &Ray, from: f32, length: f32, steps: u32, ls: &[Light], faintest: f32,
    shared: impl Fn(usize, f32, [f32; 3]) -> [f32; 3],
) -> Seen {
    let n = steps as f32;
    let added = lights::summed([0.0; 3], m.scattering, ls, direct::at(ray, from + length * 0.5), faintest, |light, _| {
        let mut parts = [crate::mean::Exact::default(); 3];
        for i in 0..steps {
            let t = from + length * ((i as f32 + 0.5) / n);
            let seen = shared(light, t, direct::at(ray, t));
            if seen != [0.0; 3] {
                let before = m.depth(ray, from, length * (i as f32 / n));
                let part = m.depth(ray, from + length * (i as f32 / n), length / n);
                (0..3).for_each(|k| parts[k].add((-before[k]).exp() * sky::seen_through::share(part[k]) * seen[k], 1));
            }
        }
        parts.map(|e| e.sum())
    });
    Seen { added, ..unlit(m, ray, from, length) }
}
