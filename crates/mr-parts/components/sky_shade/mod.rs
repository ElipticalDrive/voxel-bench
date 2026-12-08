//! Shading by material and face direction, as face_shade, but a miss shows a vertical gradient
//! of the sky: the lights' sky colour at the top of the image, darkening row by row towards the
//! bottom by the share `fall`. Lossy against the shading type's reference, which fixes a miss to
//! the sky colour itself: every lit miss below the top differs (none with `fall` 0). Without
//! lighting: the material's colour as it is, black on a miss (the lights neither bound nor
//! read), as the reference.
//! With the feature `textures` (pictures fed on the port `pictures`): the surface's colour is
//! the texel at the place on the side hit where its material has a picture there.
use std::marker::PhantomData;
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    lights::{self, Lights},
    materials::{self, pictures::{self, Textures, Textured}},
    ray_query::{self, Hit, Orientation, Place, Set},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, PickParts, Read, Write};
use crate::image::Rgb;

/// The sky's factor in row `y` of `rows`: 1 - fall * (y + 0.5) / rows, each step an f32 one.
#[inline]
fn gradient(fall: f32, y: u32, rows: u32) -> f32 {
    1.0 - fall * ((y as f32 + 0.5) / rows as f32)
}

/// The function per pixel, made with the features `F`: lit, the sky times the row's gradient on
/// a miss and the colour times the light on the face's side; unlit, black and the colour as it
/// is.
#[inline]
fn shade<O: Set, F: Set>(fall: f32, px: [u32; 2], screen: [u32; 2], h: &Hit<O>, list: &[materials::Material], f: &F, pics: Option<&Textures>) -> Rgb {
    let lit = f.get::<lights::Lit>();
    if h.material == 0 {
        let g = gradient(fall, px[1], screen[1]);
        return Rgb(lit.map_or([0.0; 3], |l| l.sky.map(|c| c * g)));
    }
    let at = || (ray_query::side(h.part::<Orientation>()), h.part::<Place>());
    Rgb(lights::lit::face(pictures::surface(list, pics, h.material, at), || h.part::<Orientation>(), f.get::<lights::Lit>()))
}

/// The same per pixel, in WGSL.
const WGSL: &str = concat!("
$with textures
", pictures::texel_wgsl!(), "$end
fn $self.colour(px: vec2<u32>, screen: vec2<u32>, h: $type.hits) -> Rgb {
$with lighting
    let l = $any.lights(0u);
    if (h.material == 0u) {
        let g = 1.0 - f32($knob.fall) * ((f32(px.y) + 0.5) / f32(screen.y));
        return Rgb(l.r * g, l.g * g, l.b * g);
    }
$else
    if (h.material == 0u) { return Rgb(0.0, 0.0, 0.0); }
$end
    let count = $count.materials;
    if (count == 0u) { return Rgb(0.0, 0.0, 0.0); }
    let m = $any.materials(min(h.material - 1u, count - 1u));
$with textures
    let n = vec3<f32>(h.nx, h.ny, h.nz);
    let s = $self.texel(h.material, ray_query_side(n), vec2<f32>(h.u, h.v), vec3<f32>(m.r, m.g, m.b));
$with lighting
    let light = lights_side(l, n);
    return Rgb(s.x * light, s.y * light, s.z * light);
$else
    return Rgb(s.x, s.y, s.z);
$end
$else
$with lighting
    let n = vec3<f32>(h.nx, h.ny, h.nz);
    let light = lights_side(l, n);
    return Rgb(m.r * light, m.g * light, m.b * light);
$else
    return Rgb(m.r, m.g, m.b);
$end
$end
}
");

/// The node, made with the features `F`; its field: the parts its hits hold, then `fall`.
pub struct Node<F>(u32, f32, PhantomData<F>);

/// `colour` per pixel, for scalar code built together, its hits holding `O`, made with the
/// features `F` (given last).
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn colour<O: Set, F: Set>(
    node: &Node<F>, px: [u32; 2], extent: [u32; 2], h: &Hit<O>, list: &materials::Value, f: F, pics: Option<&pictures::Value>,
) -> Rgb {
    shade(node.1, px, extent, h, list, &f, pics.map(|p| &**p))
}
ray_query::holdings!(colour<>(node: &Node<F>, px: [u32; 2], extent: [u32; 2], h: &Hit<O>, list: &materials::Value)
    -> Rgb; [lighting: lights::Lit => l: &Lights, textures: Textured => ref pics: Option<&pictures::Value>]);

impl<F: Set> DynNode for Node<F> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

impl<F: Set> ray_query::Holding for Node<F> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(0).clone();
        let list: &materials::Value = io.input(2);
        let f = F::NONE.with::<lights::Lit>(|| *io.input::<Lights>(3));
        let pics = mr_core::holds::<F, Textured>().then(|| &**io.input::<pictures::Value>(4));
        let (extent, rows, fall) = (io.extent, io.rows, self.1);
        let row = hits.rows(extent[0], rows);
        let w = extent[0] as usize;
        let at = |px: [u32; 2]| &row[(px[1] - rows[0]) as usize * w + px[0] as usize];
        let out = Field::from_fn(extent, rows, |px| shade(fall, px, extent, at(px), list, &f, pics));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

/// Makes its node with the features it is given; its field: the parts its hits hold, `fall`.
struct Make(u32, f32);

impl PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        Box::new(Node::<F>(self.0, self.1, PhantomData))
    }
}

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: vec![
            field::parted::<ray_query::Hits>("hits")
                .reads_with(ray_query::ORIENTATION, lights::LIGHTING)
                .reads_with(ray_query::ORIENTATION, pictures::TEXTURES)
                .reads_with(ray_query::PLACE, pictures::TEXTURES),
            camera_data::port("view"),
            materials::port("materials"),
            lights::lit::port("lights").only_with(lights::LIGHTING),
            pictures::port("pictures"),
        ],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![KnobDecl {
            name: "fall",
            default: 0.5,
            doc: "the share of the sky's colour lost from the top of the image to its bottom (0: the sky everywhere)",
            range: Some((0.0, 1.0)), ..Default::default()
        }],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtOwn },
                Read::Input { input: 2, how: Access::AtAny },
                Read::Input { input: 3, how: Access::AtAny },
                Read::Input { input: 4, how: Access::AtAny },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("colour", "hits"; [lighting, textures])),
        ],
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Design,
        ..Component::new(
            "Colour from the material, times the light on the face's side; on a miss the sky darkening towards the bottom of the image by `fall` (lossy: the reference shows the sky itself). Unlit: the material's colour, black on a miss.",
            mr_core::node_maker(|k| {
                mr_core::pick_with::<holds::Features, _>(k, Make(ray_query::held_in(k, 0), k.get("fall") as f32))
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
        let f = <Has<lights::Lit, Nil> as Set>::NONE.with::<lights::Lit>(|| lights);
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
            let got = shade(0.5, px, screen, &h, &list, &f, None);
            let want = if material == 0 {
                let g = 1.0 - 0.5 * ((px[1] as f32 + 0.5) / 9.0);
                lights.sky.map(|c| c * g)
            } else {
                materials::colour(&list, material).map(|c| c * lights.side(n))
            };
            assert_eq!(got, Rgb(want), "{px:?} {material} {n:?}");
            if material == 0 {
                assert_eq!(shade(0.0, px, screen, &h, &list, &f, None), Rgb(lights.sky));
            }
        }
    }
}
