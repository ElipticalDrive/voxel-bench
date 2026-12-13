//! Rendering, not a post effect (it reads the world's lights): fog thinning with height over the
//! shaded colours, each pixel's colour seen through it towards the lights' sky colour along its
//! ray (`sky::seen_through::seen`). The fog's density at height y is `density` exp(-`falloff` (y -
//! `base`)), heights counted up from where the ray starts (the hits tell a ray's direction, not
//! its start). Along a ray of direction d met at t (its length L = t |d|, its rise r = t d_y)
//! the optical depth is tau = `density` L exp(`falloff` `base`) g(`falloff` r),
//! g(x) = (1 - exp(-x)) / x (g(0) = 1), here g(x) = `sky::seen_through::share`(x) / x for x > 0 and
//! exp(-x) share(-x) / (-x) for x < 0, the exponents joined into one exp; the colour becomes
//! c + (sky - c) (1 - exp(-tau)), the factor the smaller of the share and the part kept (no
//! cancellation where the colour or the sky is 0). A miss (material 0), `density` 0 or a hit at
//! t 0 gives the colour back. Each step an f32 one, alike in scalar code and WGSL but for exp, which WGSL need
//! not round correctly; against the reference (f64, rounded once) within a few tens of rounding
//! steps (the f32 exps and share's series, carried through the blend).
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    the_world::lighting::sky::{self, Lights},
    ray_query::{self, Direction, Hit, Set},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

pub struct Node {
    density: f32,
    base: f32,
    falloff: f32,
    /// The parts its input's hits hold.
    held: u32,
}

/// The optical depth along the ray of hit `h` (0 on a miss).
#[inline]
fn depth<S: Set>(node: &Node, h: &Hit<S>) -> f32 {
    let d = h.part::<Direction>();
    let length = h.t * (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if h.material == 0 || node.density <= 0.0 || length == 0.0 {
        return 0.0;
    }
    let x = node.falloff * (h.t * d[1]);
    let e = node.falloff * node.base;
    let g = if x > 0.0 {
        e.exp() * (sky::seen_through::share(x) / x)
    } else if x < 0.0 {
        (e - x).exp() * (sky::seen_through::share(-x) / -x)
    } else {
        e.exp()
    };
    node.density * length * g
}

/// Colour `c` of the pixel of hit `h` seen through the fog towards `sky`.
#[inline]
fn fog<S: Set>(node: &Node, c: Rgb, h: &Hit<S>, sky: Rgb) -> Rgb {
    let tau = depth(node, h);
    if tau == 0.0 {
        return c;
    }
    Rgb(sky::seen_through::seen([tau; 3], *c, *sky))
}

const WGSL: &str = "
fn $self.fogged(px: vec2<u32>, screen: vec2<u32>, c: Rgb, h: $type.hits) -> Rgb {
    let density = f32($knob.density);
    let falloff = f32($knob.falloff);
    let d = vec3<f32>(h.dx, h.dy, h.dz);
    let length = h.t * sqrt(d.x * d.x + d.y * d.y + d.z * d.z);
    if (h.material == 0u || density <= 0.0 || length == 0.0) {
        return c;
    }
    let x = falloff * (h.t * d.y);
    let e = falloff * f32($knob.base);
    var g = exp(e);
    if (x > 0.0) {
        g = exp(e) * (lights_share(x) / x);
    } else if (x < 0.0) {
        g = exp(e - x) * (lights_share(-x) / -x);
    }
    let tau = density * length * g;
    if (tau == 0.0) {
        return c;
    }
    let l = $any.lights(0u);
    let o = lights_seen(vec3<f32>(c.x, c.y, c.z), vec3<f32>(l.r, l.g, l.b), vec3<f32>(tau));
    return Rgb(o.x, o.y, o.z);
}
";

/// `fog` per pixel, for scalar code built together, its hits holding `S`.
#[inline]
pub fn fogged<S: Set>(node: &Node, _: [u32; 2], _: [u32; 2], c: &Rgb, h: &Hit<S>, l: &Lights) -> Rgb {
    fog(node, *c, h, Rgb(l.sky))
}
ray_query::holdings!(fogged<>(node: &Node, px: [u32; 2], size: [u32; 2], c: &Rgb, h: &Hit<O>, l: &Lights) -> Rgb);

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let colours: field::Value<Rgb> = io.input::<field::Value<Rgb>>(0).clone();
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(1).clone();
        let sky = io.input::<Lights>(2).sky;
        let size = io.extent;
        let out = Field::from_fn(size, io.rows, |px| {
            let i = (px[1] * size[0] + px[0]) as usize;
            let h = hits.values.get(i).copied().unwrap_or(Hit::MISS);
            fog(self, colours.values.get(i).copied().unwrap_or(Rgb([0.0; 3])), &h, Rgb(sky))
        });
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![
            field::port::<Rgb>("colour"),
            field::parted::<ray_query::Hits>("hits").reads(ray_query::DIRECTION),
            sky::seen_through::port("lights"),
            camera_data::port("view"),
        ],
        outputs: vec![field::port::<Rgb>("fogged").carries("colour")],
        knobs: sky::seen_through::HEIGHT_KNOBS.to_vec(),
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtOwn },
                Read::Input { input: 1, how: Access::AtOwn },
                Read::Input { input: 2, how: Access::AtAny },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("fogged", Domain::Grid(Extent { input: 3, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", ray_query::holdings_code!("fogged", "hits"))],
        meta: &[("is", "technique"), ("effect", "height fog")],
        // Rounding on a GPU: 67 steps seen on NVIDIA, 98 on llvmpipe.
        loss: mr_core::Loss::Rounding(&[("cpu", 22), ("gpu", 98)]),
        ..Component::new(
            "Height fog: each pixel seen through fog of density density exp(-falloff (height - base)) along its ray, heights from the ray's start, towards the sky's colour; f32 steps.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    density: k.get("density") as f32,
                    base: k.get("base") as f32,
                    falloff: k.get("falloff") as f32,
                    held: ray_query::held_in(k, 1),
                })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Node, depth};
    use crate::edges::the_world::lighting::sky::seen_through::height_depth;
    use crate::edges::ray_query::{Direction, Full, Hit};
    use crate::same_bits::Made;

    /// The optical depth against the reference's integral in f64, over made rays and knobs:
    /// within a few parts in 2^20 of it (the exps and the series of share in f32), or both past
    /// what leaves anything of the colour (some infinite); 0 on a miss.
    #[test]
    fn the_depth_is_the_integral_of_the_density_along_the_ray() {
        let mut m = Made::new(41);
        for _ in 0..20_000 {
            let node = Node {
                density: m.point(0.0, 1.0)[0],
                base: m.point(-8.0, 8.0)[0],
                falloff: [0.0, 0.25, m.point(0.0, 2.0)[0]][m.below(3) as usize],
                held: 0,
            };
            let d = m.point(-1.0, 1.0);
            let t = m.point(0.0, 200.0)[0];
            let h = Hit::<Full>::new(t, [0; 3], 1 + m.below(3) as u16).with::<Direction>(|| d);
            let knobs = [node.density, node.base, node.falloff].map(f64::from);
            let want = height_depth(knobs, f64::from(t), d.map(f64::from));
            let got = f64::from(depth(&node, &h));
            // Past 88 nothing of the colour is left in f32 (exp(-88) < 2^-126): any depth there.
            let near = (got - want).abs() <= want * 4e-6 + 1e-30 || (want > 88.0 && got > 88.0);
            assert!(near, "{got} {want} {d:?} {t}");
            assert_eq!(depth(&node, &Hit::<Full>::MISS.with::<Direction>(|| d)), 0.0);
        }
    }
}
