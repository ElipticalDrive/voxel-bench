//! Shading by material and face direction, as face_shade, the colour of a hit then blended
//! towards the lights' sky colour by its distance: the sky's share 1 - exp(-density * t)
//! (`sky::seen_through` with one density in every channel). Lossy
//! against the shading type's reference, which shows a hit's colour unblended: every lit hit at
//! t > 0 differs (none with `density` 0). The sky on a miss. Without lighting there is no sky:
//! the material's colour as it is, black on a miss (the lights neither bound nor read), as the
//! reference. With the feature `textures` (pictures fed on the port `pictures`): the surface's
//! colour is the texel at the place on the side hit where its material has a picture there.
use std::marker::PhantomData;

use crate::edges::{
    field,
    the_world::lighting::sky::{self, Lights},
    the_world::materials::{self, pictures::{self, Textures, Textured}},
    ray_query::{self, Hit, Orientation, Set},
};
use mr_core::{Component, DynNode, Io, KnobDecl};
use crate::image::Rgb;
use crate::nodes::shading;

/// The function per pixel, made with the features `F`: lit, the sky on a miss and the colour
/// times the light on the face's side blended towards the sky by the hit's distance; unlit,
/// black and the colour as it is.
#[inline]
fn shade<const H: u32, O: Set, F: Set>(density: f32, h: &Hit<O>, list: &[materials::Material], f: &F, pics: Option<&Textures>) -> Rgb {
    let surface = || shading::surface(h, list, pics);
    let n = || h.part::<Orientation>();
    let through = |c, l: &Lights| sky::seen_through::through([density; 3], h.t, c, l.sky);
    sky::lit::colour::<H>(h.material, f.get::<sky::Lit>(), |sky| sky, surface, n, through)
}

/// The same per pixel, in WGSL.
const WGSL: &str = shading::wgsl!(
    "vec3<f32>(l.r, l.g, l.b)",
    "lights_through(c, vec3<f32>(l.r, l.g, l.b), vec3<f32>(f32($knob.density)), h.t)"
);

/// The node, made with the features `F`; its field: the parts its hits hold, then `density`.
pub struct Node<F, const H: u32>(u32, f32, PhantomData<F>);

/// `colour` per pixel, for scalar code built together, its hits holding `O`, made with the
/// features `F` (given last).
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn colour<O: Set, F: Set, const H: u32>(
    node: &Node<F, H>, _: [u32; 2], _: [u32; 2], h: &Hit<O>, list: &materials::Value, f: F, pics: Option<&pictures::Value>,
) -> Rgb {
    shade::<H, _, _>(node.1, h, list, &f, pics.map(|p| &**p))
}
ray_query::holdings!(colour<>(node: &Node<F, headroom>, px: [u32; 2], extent: [u32; 2], h: &Hit<O>, list: &materials::Value)
    -> Rgb; [lighting: sky::Lit => l: &Lights, textures: Textured => ref pics: Option<&pictures::Value>]; const [headroom]);

impl<F: Set, const H: u32> DynNode for Node<F, H> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

impl<F: Set, const H: u32> ray_query::Holding for Node<F, H> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let density = self.1;
        shading::run::<S, F>(io, |_, h, list, f, pics| shade::<H, _, _>(density, h, list, f, pics))
    }
}

/// Makes its node with the features it is given; its field: the parts its hits hold, `density`.
struct Make(u32, f32);

impl crate::image::PickFormed for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set, const H: u32>(self) -> Box<dyn DynNode> {
        Box::new(Node::<F, H>(self.0, self.1, PhantomData))
    }
}

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: shading::ports(sky::seen_through::port("lights")),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![KnobDecl {
            name: "density",
            default: 0.02,
            doc: "how thick the fog is, per unit of distance (0: no fog)",
            ..Default::default()
        }],
        functions: vec![shading::function(vec!["scalar", "wgsl"])],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("colour", "hits"; [lighting, textures]; const [headroom])),
        ],
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "Colour from the material, times the light on the face's side; blended towards the sky by the hit's distance, 1 - exp(-density * t) (lossy: the reference does not blend); sky on a miss. Unlit: the material's colour, black on a miss.",
            mr_core::node_maker(|k| {
                crate::image::pick_formed::<holds::Features, _>(k, Make(ray_query::held_in(k, 0), k.get("density") as f32))
            }),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::Full;
    use mr_core::{Has, Nil};

    /// Random hits shaded as the shading type's reference states (the material's colour times
    /// the side's light) blended towards the sky by distance; with `density` 0 or at t 0 the
    /// reference's colour itself; a miss the sky; far away the sky within rounding.
    #[test]
    fn as_the_reference_blended_by_distance() {
        let lights = Lights { sky: [0.1, 0.2, 0.3], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
        let f = <Has<sky::Lit, Nil> as Set>::NONE.with::<sky::Lit>(|| lights);
        let list: Vec<materials::Material> =
            [[0.5, 0.25, 1.0], [0.75, 0.5, 0.125], [0.3, 0.6, 0.9]].map(|colour| materials::Material { colour }).to_vec();
        let mut s = 12345u64;
        let mut next = move || mr_seeded::next(&mut s);
        for i in 0..4000 {
            let material = (next() % 6) as u16;
            let mut n = [0.0f32; 3];
            if i % 5 != 0 {
                n = [0, 1, 2].map(|_| (next() % 5) as f32 - 2.0);
            }
            let t = if i % 7 == 0 { 0.0 } else { (next() % 1000) as f32 * 0.1 };
            let h = Hit::<Full>::new(t, [0; 3], material).orientation(|| n);
            if material == 0 {
                assert_eq!(shade::<{ crate::image::HIGHEST }, _, _>(0.02, &h, &list, &f, None), Rgb(lights.sky));
                continue;
            }
            let plain = materials::colour(&list, material).map(|c| c * lights.side(n));
            assert_eq!(shade::<{ crate::image::HIGHEST }, _, _>(0.0, &h, &list, &f, None), Rgb(plain), "{material} {n:?}");
            let share = 1.0 - (-0.02f32 * t).exp();
            let want = [0, 1, 2].map(|k| plain[k] + (lights.sky[k] - plain[k]) * share);
            assert_eq!(shade::<{ crate::image::HIGHEST }, _, _>(0.02, &h, &list, &f, None), Rgb(want), "{material} {n:?} {t}");
            if t == 0.0 {
                assert_eq!(want, plain);
            }
            let far = shade::<{ crate::image::HIGHEST }, _, _>(10.0, &Hit::<Full>::new(100.0, [0; 3], material).orientation(|| n), &list, &f, None);
            assert!((0..3).all(|k| (far[k] - lights.sky[k]).abs() < 1e-6), "{far:?}");
        }
    }
}
