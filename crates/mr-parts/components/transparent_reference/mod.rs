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
//! Scalar, by its node object and built together by its element function (per holding of its
//! hits and of its query).
mod known;

use std::marker::PhantomData;

use crate::edges::{
    camera::Camera,
    field,
    ray_query::{self, Full, Hit, RayQuery},
    the_world::lighting::{lights::{self, Light}, sky::Lights},
    the_world::materials::{self, pictures::{self, Textures, Textured}},
};
use crate::image::Rgb;
use crate::nodes::sunlit_shading::{self, Inputs, Transparent};
use mr_core::{Component, DynNode, Io, Ray, Set};

/// The node, made with the features `F`; its fields: the parts its hits hold, the most surfaces
/// met along one ray (`layers`).
pub struct Node<F>(u32, u32, PhantomData<F>);

/// The colour of the pixel whose camera ray is `ray` and first hit `h`: shadow rays cast by
/// `query`, the surfaces behind one letting light through met by `behind` (none: opaque).
#[allow(clippy::too_many_arguments)]
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized>(
    h: &Hit<S>, ray: &Ray, list: &[materials::Material], l: &Lights, ls: &[Light], query: &Q,
    pics: Option<&Textures>, behind: Option<&B>, layers: u32,
) -> Rgb {
    let shade = |h: &Hit<Full>, ray: &Ray| sunlit_shading::shadowed_plainly(h, ray, list, l, ls, query, pics);
    let Some(behind) = behind else { return shade(&h.to(), ray) };
    let mut met = vec![(h.to::<Full>(), *ray)];
    while met.len() < layers as usize {
        let (h, ray) = met[met.len() - 1];
        if h.material == 0 || sunlit_shading::share(&h, pics) == [0.0; 3] {
            break;
        }
        let past = sunlit_shading::past(&h, &ray, sunlit_shading::OFFSET);
        met.push((sunlit_shading::behind_hit(behind, &past), past));
    }
    let mut out = [0.0f64; 3];
    // Each surface weighted by the share it does not let through: the light let through the
    // last met is lost (a miss and an opaque surface let none through).
    for (h, ray) in met.iter().rev() {
        let c = shade(h, ray);
        let s = sunlit_shading::share(h, pics);
        (0..3).for_each(|j| out[j] = c[j] as f64 * (1.0 - s[j] as f64) + out[j] * s[j] as f64);
    }
    Rgb(out.map(|x| x as f32))
}

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
/// With transparency the query is asked again behind a surface, its hits then holding where
/// the ray leaves it.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Set, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized, F: Set>(
    node: &Node<F>,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: &Lights,
    ls: &lights::Value,
    cam: &C,
    query: &Q,
    _: F,
    pics: Option<&pictures::Value>,
) -> Rgb {
    let behind = mr_core::holds::<F, Transparent>().then_some(query);
    Rgb(shade(h, &cam.ray(px, extent), list, l, ls, query, pics.map(|p| &**p), behind, node.1).0)
}
ray_query::holdings!(colour<C: Camera, Q: RayQuery<I>>(node: &Node<F>, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    [textures: Textured => ref pics: Option<&pictures::Value>, transparency: Transparent]);

impl<F: Set> DynNode for Node<F> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

impl<F: Set> ray_query::Holding for Node<F> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let layers = self.1;
        sunlit_shading::run::<S, F>(io, |_, h, ray, i: &Inputs| shade(h, ray, i.list, &i.sky, i.lights, i.query, i.pics, i.behind, layers));
    }
}

/// Makes its node with the features it is given; its field: the parts its hits hold.
struct Make(u32, u32);

impl mr_core::PickParts for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set>(self) -> Box<dyn DynNode> {
        Box::new(Node::<F>(self.0, self.1, PhantomData))
    }
}


pub fn component() -> Component {
    let sky = crate::edges::the_world::port("sky").reads("lighting.sky");
    crate::featured::by_view(Component {
        inputs: sunlit_shading::ports_through(sky),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![sunlit_shading::layers_knob()],
        functions: vec![sunlit_shading::function(vec!["scalar"])],
        code: vec![("scalar", ray_query::holdings_code!("colour", "hits", "query"; [textures, transparency]))],
        meta: &[("is", "reference"), ("light", "transparent")],
        known: mr_core::known_maker(known::answers),
        ..Component::new(
            "Reference: the surfaces along the ray listed through those letting light through, then composited back to front in f64, each shaded as the shadow reference shades a hit; opaque without transparency.",
            mr_core::node_maker(|k| mr_core::pick_with::<holds::Features, _>(k, Make(ray_query::held_in(k, 0), sunlit_shading::layers(k)))),
        )
    })
}
