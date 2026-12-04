//! Shading by material and face direction, as face_shade, the colour of a hit then blended
//! towards the lights' sky colour by its distance: the sky's share 1 - exp(-density * t). Lossy
//! against the shading type's reference, which shows a hit's colour unblended: every lit hit at
//! t > 0 differs (none with `density` 0). The sky on a miss. Without lighting there is no sky:
//! the material's colour as it is, black on a miss (the lights neither bound nor read), as the
//! reference.
use std::marker::PhantomData;
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    lights::{self, Lights},
    materials,
    ray_query::{self, Hit, Set, Orientation},
};
use mr_core::{Extent, Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, PickParts, Read, Write};
use crate::image::Rgb;

/// The material's colour as the list states it (black for none).
#[inline]
fn base<O: Set>(h: &Hit<O>, list: &[materials::Material]) -> Rgb {
    match list.len() {
        0 => [0.0; 3],
        n => list[(h.material as usize - 1).min(n - 1)].colour,
    }
}

/// The sky's share at distance `t`: 1 - exp(-density * t), and `c` blended towards `sky` by
/// it, per component c + (sky - c) * share, each step an f32 one.
#[inline]
fn fogged(density: f32, t: f32, c: Rgb, sky: Rgb) -> Rgb {
    let share = 1.0 - (-density * t).exp();
    [0, 1, 2].map(|i| c[i] + (sky[i] - c[i]) * share)
}

/// The function per pixel, made with the features `F`: lit, the sky on a miss and the colour
/// times the light on the face's side blended towards the sky by the hit's distance; unlit,
/// black and the colour as it is.
#[inline]
fn shade<O: Set, F: Set>(density: f32, h: &Hit<O>, list: &[materials::Material], f: &F) -> Rgb {
    let lit = f.get::<lights::Lit>();
    if h.material == 0 {
        return lit.map_or([0.0; 3], |l| l.sky);
    }
    let c = base(h, list);
    match lit {
        Some(l) => fogged(density, h.t, c.map(|c| c * l.side(h.part::<Orientation>())), l.sky),
        None => c,
    }
}

/// The same per pixel, in WGSL.
const WGSL: &str = "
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
$with lighting
    // The side the orientation looks most towards (Lights::side).
    let n = vec3<f32>(h.nx, h.ny, h.nz);
    let a = abs(n);
    var axis = 0;
    if (a.y > a.x) { axis = 1; }
    if (a.z > a[axis]) { axis = 2; }
    let neg = n[axis] < 0.0;
    var light = select(l.xp, l.xn, neg);
    if (axis == 1) { light = select(l.yp, l.yn, neg); }
    if (axis == 2) { light = select(l.zp, l.zn, neg); }
    if (all(n == vec3<f32>(0.0))) { light = l.yp; }
    let c = vec3<f32>(m.r * light, m.g * light, m.b * light);
    let share = 1.0 - exp(-f32($knob.density) * h.t);
    let o = c + (vec3<f32>(l.r, l.g, l.b) - c) * share;
    return Rgb(o.x, o.y, o.z);
$else
    return Rgb(m.r, m.g, m.b);
$end
}
";

/// The node, made with the features `F`; its field: the parts its hits hold, then `density`.
pub struct Node<F>(u32, f32, PhantomData<F>);

/// `colour` per pixel, for scalar code built together, its hits holding `O`, made with the
/// features `F` (given last).
#[inline]
pub fn colour<O: Set, F: Set>(node: &Node<F>, _: [u32; 2], _: [u32; 2], h: &Hit<O>, list: &materials::Value, f: F) -> Rgb {
    shade(node.1, h, list, &f)
}
ray_query::holdings!(colour<>(node: &Node<F>, px: [u32; 2], extent: [u32; 2], h: &Hit<O>, list: &materials::Value)
    -> Rgb; [lighting: lights::Lit => l: &Lights]);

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
        let density = self.1;
        let values = hits.rows(io.extent[0], io.rows).iter().map(|h| shade(density, h, list, &f)).collect();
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
    Component {
        inputs: vec![
            field::parted::<ray_query::Hits>("hits").reads_with(ray_query::ORIENTATION, lights::LIGHTING),
            camera_data::port("view"),
            materials::port("materials"),
            lights::port("lights").only_with(lights::LIGHTING),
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
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("colour", "hits"; [lighting])),
        ],
        meta: &[("is", "technique")],
        ..Component::new(
            "Colour from the material, times the light on the face's side; blended towards the sky by the hit's distance, 1 - exp(-density * t) (lossy: the reference does not blend); sky on a miss. Unlit: the material's colour, black on a miss.",
            mr_core::node_maker(|k| {
                mr_core::pick_with::<holds::Features, _>(k, Make(ray_query::held_in(k, 0), k.get("density") as f32))
            }),
        )
    }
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
        let mut next = move || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (s >> 33) as u32
        };
        for i in 0..4000 {
            let material = (next() % 6) as u16;
            let mut n = [0.0f32; 3];
            if i % 5 != 0 {
                n = [0, 1, 2].map(|_| (next() % 5) as f32 - 2.0);
            }
            let t = if i % 7 == 0 { 0.0 } else { (next() % 1000) as f32 * 0.1 };
            let h = Hit::<Full>::new(t, [0; 3], material).orientation(|| n);
            if material == 0 {
                assert_eq!(shade(0.02, &h, &list, &f), lights.sky);
                continue;
            }
            let plain = materials::colour(&list, material).map(|c| c * lights.side(n));
            assert_eq!(shade(0.0, &h, &list, &f), plain, "{material} {n:?}");
            let share = 1.0 - (-0.02f32 * t).exp();
            let want = [0, 1, 2].map(|k| plain[k] + (lights.sky[k] - plain[k]) * share);
            assert_eq!(shade(0.02, &h, &list, &f), want, "{material} {n:?} {t}");
            if t == 0.0 {
                assert_eq!(want, plain);
            }
            let far = shade(10.0, &Hit::<Full>::new(100.0, [0; 3], material).orientation(|| n), &list, &f);
            assert!((0..3).all(|k| (far[k] - lights.sky[k]).abs() < 1e-6), "{far:?}");
        }
    }
}
