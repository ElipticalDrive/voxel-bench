//! Shading with sunlight and shadow rays through surfaces letting light through, front to back:
//! each surface met along the camera's ray is shaded as `shadow_rays` shades a hit (a miss shows
//! the sky), weighted by the share of light the surfaces before it let through and by the share
//! it does not let through itself; the share a material lets through is the texture of the
//! world's map its material names as data under `transmission` (only with textures; without,
//! every surface is opaque). Behind a surface letting light through, the query `behind` is asked
//! again from where the ray leaves it plus 1/1024, up to 8 surfaces; light through the eighth is
//! lost. Shadow rays meet every surface as opaque. With the feature transparency off (the view
//! not requesting it): `shadow_rays`' frame exactly. Scalar, by its node object and built
//! together by its element function (per holding of its hits and of its query).
use std::marker::PhantomData;

use crate::edges::{
    camera::Camera,
    field,
    ray_query::{self, Hit, RayQuery},
    the_world::lighting::{lights, sky::{self, Lights}},
    the_world::materials::{self, pictures::{self, Textured}},
};
use crate::image::Rgb;
use crate::nodes::sunlit_shading::{self, Inputs, Transparent};
use mr_core::{Component, DynNode, Io, Set};

/// How far past where the ray leaves a surface the query behind it starts.
const OFFSET: f32 = 1.0 / 1024.0;
/// The most surfaces met along one ray.
const LAYERS: u32 = 8;

/// The node, made with the features `F`; its field: the parts its hits hold.
pub struct Node<F, const H: u32>(u32, PhantomData<F>);

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
/// With transparency the query is asked again behind a surface, its hits then holding where
/// the ray leaves it.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Set, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized, F: Set, const H: u32>(
    _: &Node<F, H>,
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
    let pics = pics.map(|p| &**p);
    let behind = mr_core::holds::<F, Transparent>().then_some(query);
    let c = sunlit_shading::through(h, &cam.ray(px, extent), behind, pics, OFFSET, LAYERS, |h, ray| {
        sunlit_shading::shadowed(h, ray, list, l, ls, query, pics)
    });
    Rgb::at::<H>(c.0)
}
ray_query::holdings!(colour<C: Camera, Q: RayQuery<I>>(node: &Node<F, headroom>, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, ls: &lights::Value, cam: &C, query: &Q) -> Rgb;
    [textures: Textured => ref pics: Option<&pictures::Value>, transparency: Transparent]; const [headroom]);

impl<F: Set, const H: u32> DynNode for Node<F, H> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        ray_query::run(self, held, io)
    }
}

impl<F: Set, const H: u32> ray_query::Holding for Node<F, H> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        sunlit_shading::run::<S, F, H>(io, |_, h, ray, i: &Inputs| {
            sunlit_shading::through(h, ray, i.behind, i.pics, OFFSET, LAYERS, |h, ray| {
                sunlit_shading::shadowed(h, ray, i.list, &i.sky, i.lights, i.query, i.pics)
            })
        });
    }
}

/// Makes its node with the features it is given; its field: the parts its hits hold.
struct Make(u32);

impl crate::image::PickFormed for Make {
    type Out = Box<dyn DynNode>;
    fn make<F: Set, const H: u32>(self) -> Box<dyn DynNode> {
        Box::new(Node::<F, H>(self.0, PhantomData))
    }
}


pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: sunlit_shading::ports_through(sky::lit::port("sky")),
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![sunlit_shading::function(vec!["scalar"])],
        code: vec![("scalar", ray_query::holdings_code!("colour", "hits", "query"; [textures, transparency]; const [headroom]))],
        meta: &[("is", "technique"), ("light", "transparent")],
        // Its own inputs show no difference; on a world of panes (glass_shell) its front-to-back
        // sums in f32 differ from the reference's back-to-front ones in f64 by a step.
        loss: mr_core::Loss::Rounding(&[("cpu", 1), ("gpu", 0)]),
        ..Component::new(
            "Shadow rays' shading front to back through surfaces letting through the share of light their material's texture `transmission` describes, the query asked again behind each; opaque without transparency.",
            mr_core::node_maker(|k| crate::image::pick_formed::<holds::Features, _>(k, Make(ray_query::held_in(k, 0)))),
        )
    })
}
