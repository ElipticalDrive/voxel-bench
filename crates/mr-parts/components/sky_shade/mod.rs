//! Shading by material and face direction, as face_shade, but a miss shows a vertical gradient
//! of the sky: the lights' sky colour at the top of the image, darkening row by row towards the
//! bottom by the share `fall`. Lossy against the shading type's reference, which fixes a miss to
//! the sky colour itself: every lit miss below the top differs (none with `fall` 0). Without
//! lighting: the material's colour as it is, black on a miss (the lights neither bound nor
//! read), as the reference.
//! With the feature `textures` (pictures fed on the port `pictures`): the surface's colour is
//! the texel at the place on the side hit where its material has a picture there.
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

/// The sky's factor in row `y` of `rows`: 1 - fall * (y + 0.5) / rows, each step an f32 one.
#[inline]
fn gradient(fall: f32, y: u32, rows: u32) -> f32 {
    1.0 - fall * ((y as f32 + 0.5) / rows as f32)
}

/// The function per pixel, made with the features `F`: lit, the sky times the row's gradient on
/// a miss and the colour times the light on the face's side; unlit, black and the colour as it
/// is.
#[inline]
#[allow(clippy::too_many_arguments)]
fn shade<const H: u32, O: Set, F: Set>(fall: f32, px: [u32; 2], screen: [u32; 2], h: &Hit<O>, list: &[materials::Material], f: &F, pics: Option<&Textures>) -> Rgb {
    let surface = || shading::surface(h, list, pics);
    let n = || h.part::<Orientation>();
    let miss = |sky: [f32; 3]| sky.map(|c| c * gradient(fall, px[1], screen[1]));
    sky::lit::colour::<H>(h.material, f.get::<sky::Lit>(), miss, surface, n, |c, _| c)
}

/// The same per pixel, in WGSL.
const WGSL: &str = shading::wgsl!(
    "vec3<f32>(l.r, l.g, l.b) * (1.0 - f32($knob.fall) * ((f32(px.y) + 0.5) / f32(screen.y)))",
    "c"
);

/// The node, made with the features `F`; its field: the parts its hits hold, then `fall`.
pub struct Node<F, const H: u32>(u32, f32, PhantomData<F>);

/// `colour` per pixel, for scalar code built together, its hits holding `O`, made with the
/// features `F` (given last).
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn colour<O: Set, F: Set, const H: u32>(
    node: &Node<F, H>, px: [u32; 2], extent: [u32; 2], h: &Hit<O>, list: &materials::Value, f: F, pics: Option<&pictures::Value>,
) -> Rgb {
    shade::<H, _, _>(node.1, px, extent, h, list, &f, pics.map(|p| &**p))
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
        let (extent, fall) = (io.extent, self.1);
        shading::run::<S, F>(io, |px, h, list, f, pics| shade::<H, _, _>(fall, px, extent, h, list, f, pics))
    }
}

/// Makes its node with the features it is given; its field: the parts its hits hold, `fall`.
struct Make(u32, f32);

impl crate::image::PickFormed for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set, const H: u32>(self) -> Box<dyn DynNode> {
        Box::new(Node::<F, H>(self.0, self.1, PhantomData))
    }
}

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: shading::ports(sky::lit::port("lights")),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![KnobDecl {
            name: "fall",
            default: 0.5,
            doc: "the share of the sky's colour lost from the top of the image to its bottom (0: the sky everywhere)",
            range: Some((0.0, 1.0)), ..Default::default()
        }],
        functions: vec![shading::function(vec!["scalar", "wgsl"])],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("colour", "hits"; [lighting, textures]; const [headroom])),
        ],
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "Colour from the material, times the light on the face's side; on a miss the sky darkening towards the bottom of the image by `fall` (lossy: the reference shows the sky itself). Unlit: the material's colour, black on a miss.",
            mr_core::node_maker(|k| {
                crate::image::pick_formed::<holds::Features, _>(k, Make(ray_query::held_in(k, 0), k.get("fall") as f32))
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
    /// the side's light), misses the sky times the row's gradient; with `fall` 0 the sky itself.
    #[test]
    fn hits_as_the_reference_misses_by_row() {
        let lights = Lights { sky: [0.1, 0.2, 0.3], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
        let f = <Has<sky::Lit, Nil> as Set>::NONE.with::<sky::Lit>(|| lights);
        let list: Vec<materials::Material> =
            [[0.5, 0.25, 1.0], [0.75, 0.5, 0.125], [0.3, 0.6, 0.9]].map(|colour| materials::Material { colour }).to_vec();
        let mut s = 12345u64;
        let mut next = move || mr_seeded::next(&mut s);
        let screen = [7, 9];
        for i in 0..4000 {
            let px = [next() % screen[0], next() % screen[1]];
            let material = (next() % 6) as u16;
            let mut n = [0.0f32; 3];
            if i % 5 != 0 {
                n = [0, 1, 2].map(|_| (next() % 5) as f32 - 2.0);
            }
            let h = Hit::<Full>::new(1.0, [0; 3], material).orientation(|| n);
            let got = shade::<{ crate::image::HIGHEST }, _, _>(0.5, px, screen, &h, &list, &f, None);
            let want = if material == 0 {
                let g = 1.0 - 0.5 * ((px[1] as f32 + 0.5) / 9.0);
                lights.sky.map(|c| c * g)
            } else {
                materials::colour(&list, material).map(|c| c * lights.side(n))
            };
            assert_eq!(got, Rgb(want), "{px:?} {material} {n:?}");
            if material == 0 {
                assert_eq!(shade::<{ crate::image::HIGHEST }, _, _>(0.0, px, screen, &h, &list, &f, None), Rgb(lights.sky));
            }
        }
    }
}
