//! Shading by material and face direction, as face_shade, the colour of a hit then blended
//! towards the lights' sky colour by its distance: the sky's share 1 - exp(-density * t)
//! (`lights::medium` with one density in every channel). Lossy
//! against the shading type's reference, which shows a hit's colour unblended: every lit hit at
//! t > 0 differs (none with `density` 0). The sky on a miss. Without lighting there is no sky:
//! the material's colour as it is, black on a miss (the lights neither bound nor read), as the
//! reference. With the feature `textures` (pictures fed on the port `pictures`): the surface's
//! colour is the texel at the place on the side hit where its material has a picture there.
use std::marker::PhantomData;
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    lights::{self, Lights},
    materials::{self, pictures::{self, Pictures, Textured}},
    ray_query::{self, Hit, Orientation, Place, Set},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, PickParts, Read, Write};
use crate::image::Rgb;

/// The function per pixel, made with the features `F`: lit, the sky on a miss and the colour
/// times the light on the face's side blended towards the sky by the hit's distance; unlit,
/// black and the colour as it is.
#[inline]
fn shade<O: Set, F: Set>(density: f32, h: &Hit<O>, list: &[materials::Material], f: &F, pics: Option<&Pictures>) -> Rgb {
    let lit = f.get::<lights::Lit>();
    if h.material == 0 {
        return Rgb(lit.map_or([0.0; 3], |l| l.sky));
    }
    let at = || (ray_query::side(h.part::<Orientation>()), h.part::<Place>());
    let c = lights::lit::face(pictures::surface(list, pics, h.material, at), || h.part::<Orientation>(), f.get::<lights::Lit>());
    match lit {
        Some(l) => Rgb(lights::medium::through([density; 3], h.t, c, l.sky)),
        None => Rgb(c),
    }
}

/// The same per pixel, in WGSL.
const WGSL: &str = concat!("
$with textures
", pictures::texel_wgsl!(), "$end
fn $self.colour(px: vec2<u32>, screen: vec2<u32>, h: $type.hits) -> Rgb {
$with lighting
    let l = $any.lights(0u);
    if (h.material == 0u) { return Rgb(l.r, l.g, l.b); }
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
    let c = s * light;
    let o = lights_through(c, vec3<f32>(l.r, l.g, l.b), vec3<f32>(f32($knob.density)), h.t);
    return Rgb(o.x, o.y, o.z);
$else
    return Rgb(s.x, s.y, s.z);
$end
$else
$with lighting
    let n = vec3<f32>(h.nx, h.ny, h.nz);
    let light = lights_side(l, n);
    let c = vec3<f32>(m.r * light, m.g * light, m.b * light);
    let o = lights_through(c, vec3<f32>(l.r, l.g, l.b), vec3<f32>(f32($knob.density)), h.t);
    return Rgb(o.x, o.y, o.z);
$else
    return Rgb(m.r, m.g, m.b);
$end
$end
}
");

/// The node, made with the features `F`; its field: the parts its hits hold, then `density`.
pub struct Node<F>(u32, f32, PhantomData<F>);

/// `colour` per pixel, for scalar code built together, its hits holding `O`, made with the
/// features `F` (given last).
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn colour<O: Set, F: Set>(
    node: &Node<F>, _: [u32; 2], _: [u32; 2], h: &Hit<O>, list: &materials::Value, f: F, pics: Option<&pictures::Value>,
) -> Rgb {
    shade(node.1, h, list, &f, pics.map(|p| &**p))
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
        let density = self.1;
        let values = hits.rows(io.extent[0], io.rows).iter().map(|h| shade(density, h, list, &f, pics)).collect();
        let out = Field { values };
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

/// Makes its node with the features it is given; its field: the parts its hits hold, `density`.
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
            lights::medium::port("lights").only_with(lights::LIGHTING),
            pictures::port("pictures"),
        ],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![KnobDecl {
            name: "density",
            default: 0.02,
            doc: "how thick the fog is, per unit of distance (0: no fog)",
            ..Default::default()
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
            "Colour from the material, times the light on the face's side; blended towards the sky by the hit's distance, 1 - exp(-density * t) (lossy: the reference does not blend); sky on a miss. Unlit: the material's colour, black on a miss.",
            mr_core::node_maker(|k| {
                mr_core::pick_with::<holds::Features, _>(k, Make(ray_query::held_in(k, 0), k.get("density") as f32))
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
        let f = <Has<lights::Lit, Nil> as Set>::NONE.with::<lights::Lit>(|| lights);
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
                assert_eq!(shade(0.02, &h, &list, &f, None), Rgb(lights.sky));
                continue;
            }
            let plain = materials::colour(&list, material).map(|c| c * lights.side(n));
            assert_eq!(shade(0.0, &h, &list, &f, None), Rgb(plain), "{material} {n:?}");
            let share = 1.0 - (-0.02f32 * t).exp();
            let want = [0, 1, 2].map(|k| plain[k] + (lights.sky[k] - plain[k]) * share);
            assert_eq!(shade(0.02, &h, &list, &f, None), Rgb(want), "{material} {n:?} {t}");
            if t == 0.0 {
                assert_eq!(want, plain);
            }
            let far = shade(10.0, &Hit::<Full>::new(100.0, [0; 3], material).orientation(|| n), &list, &f, None);
            assert!((0..3).all(|k| (far[k] - lights.sky[k]).abs() < 1e-6), "{far:?}");
        }
    }
}
