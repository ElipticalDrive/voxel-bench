//! The reference of shading through surfaces letting light through, back to front in f64: the
//! surfaces met along the camera's ray are listed first (the query `behind` asked again from
//! where the ray leaves each surface letting light through plus 1/1024, until a surface lets
//! nothing through or the sky, at most 1024), each shaded as `shadow_reference` shades a hit
//! (a miss shows the sky); then, from the last, the colour so far is the surface's colour times
//! the share it does not let through plus the colour behind it times the share it lets through,
//! each step an f64 one. The share is the texture `transmission` of the world's map, used as
//! data, its material names (only with textures; without, every surface is opaque). Shadow rays
//! meet every surface as opaque. What `transparent_shadows` promises against it: the same up to
//! the rounding of its f32 sums front to back, where fewer than 9 surfaces are met; light through
//! an eighth surface it loses. With transparency off: `shadow_reference`'s frame exactly.
mod known;

use std::marker::PhantomData;

use crate::edges::{field, ray_query::{Full, Hit}, the_world::materials::pictures::Textured};
use crate::image::Rgb;
use crate::nodes::sunlit_shading::{self, Inputs, Transparent};
use mr_core::{Component, DynNode, Io, PickParts, Ray, Set};

/// The most surfaces met along one ray.
const LAYERS: usize = 1024;

/// The node, made with the features `F`; its field: the parts its hits hold.
pub struct Node<F>(u32, PhantomData<F>);

/// The colour of the pixel whose camera ray is `ray` and first hit `h`.
fn colour<S: Set>(h: &Hit<S>, ray: &Ray, i: &Inputs) -> Rgb {
    let shade = |h: &Hit<Full>, ray: &Ray| sunlit_shading::shadowed_plainly(h, ray, i.list, &i.sky, i.lights, i.query, i.pics);
    let Some(behind) = i.behind else { return shade(&h.to(), ray) };
    let mut met = vec![(h.to::<Full>(), *ray)];
    while met.len() < LAYERS {
        let (h, ray) = met[met.len() - 1];
        if h.material == 0 || sunlit_shading::share(&h, i.pics) == [0.0; 3] {
            break;
        }
        let past = sunlit_shading::past(&h, &ray, sunlit_shading::OFFSET);
        met.push((sunlit_shading::behind_hit(behind, &past), past));
    }
    let mut out = [0.0f64; 3];
    for (k, (h, ray)) in met.iter().rev().enumerate() {
        let c = shade(h, ray);
        let s = if k == 0 { [0.0; 3] } else { sunlit_shading::share(h, i.pics) };
        (0..3).for_each(|j| out[j] = c[j] as f64 * (1.0 - s[j] as f64) + out[j] * s[j] as f64);
    }
    Rgb(out.map(|x| x as f32))
}

impl<F: Set> DynNode for Node<F> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        crate::edges::ray_query::run(self, held, io)
    }
}

impl<F: Set> crate::edges::ray_query::Holding for Node<F> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        sunlit_shading::run::<S, F>(io, |_, h, ray, i: &Inputs| colour(h, ray, i));
    }
}

/// Makes its node with the features it is given; its field: the parts its hits hold.
struct Make(u32);

impl PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        Box::new(Node::<F>(self.0, PhantomData))
    }
}

/// The features its node is made with.
type Features = mr_core::Has<Textured, mr_core::Has<Transparent, mr_core::Nil>>;

pub fn component() -> Component {
    let sky = crate::edges::the_world::port("sky").reads("lighting.sky");
    let mut inputs = sunlit_shading::ports(sunlit_shading::hits_through(), sky);
    inputs.push(sunlit_shading::behind());
    crate::featured::by_view(Component {
        inputs,
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![sunlit_shading::function_of(vec!["scalar"], true)],
        meta: &[("is", "reference"), ("light", "transparent")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the surfaces along the ray listed through those letting light through, then composited back to front in f64, each shaded as the shadow reference shades a hit; opaque without transparency.",
            mr_core::node_maker(|k| mr_core::pick_with::<Features, _>(k, Make(crate::edges::ray_query::held_in(k, 0)))),
        )
    })
}
