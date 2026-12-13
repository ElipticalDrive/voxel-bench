//! Shading with sunlight and shadow rays through surfaces letting light through, front to back:
//! each surface met along the camera's ray is shaded as `shadow_rays` shades a hit (a miss shows
//! the sky), weighted by the share of light the surfaces before it let through and by the share
//! it does not let through itself; the share a material lets through is the texture of the
//! world's map its material names as data under `transmission` (only with textures; without,
//! every surface is opaque). Behind a surface letting light through, the query `behind` is asked
//! again from where the ray leaves it plus 1/1024, up to `layers` surfaces (a knob, 8 by default, the reference fed the same); light through the last is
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

/// The node, made with the features `F`; its fields: the parts its hits hold, the most surfaces
/// met along one ray.
pub struct Node<F>(u32, u32, PhantomData<F>);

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
    let pics = pics.map(|p| &**p);
    let behind = mr_core::holds::<F, Transparent>().then_some(query);
    let c = sunlit_shading::through(h, &cam.ray(px, extent), behind, pics, OFFSET, node.1, |h, ray| {
        sunlit_shading::shadowed(h, ray, list, l, ls, query, pics)
    });
    Rgb(c.0)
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
        sunlit_shading::run::<S, F>(io, |_, h, ray, i: &Inputs| {
            sunlit_shading::through(h, ray, i.behind, i.pics, OFFSET, layers, |h, ray| {
                sunlit_shading::shadowed(h, ray, i.list, &i.sky, i.lights, i.query, i.pics)
            })
        });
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
    crate::featured::by_view(Component {
        inputs: sunlit_shading::ports_through(sky::lit::port("sky")),
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![sunlit_shading::layers_knob()],
        functions: vec![sunlit_shading::function(vec!["scalar"])],
        code: vec![("scalar", ray_query::holdings_code!("colour", "hits", "query"; [textures, transparency]))],
        meta: &[("is", "technique"), ("light", "transparent")],
        // Rounding: its front-to-back sums in f32 differ from the reference's back-to-front ones
        // in f64, by a step on a world of panes (glass_shell), by 2 through the surfaces a cell
        // walk meets behind one another (at the default 8 layers and at 64).
        loss: mr_core::Loss::Rounding(&[("cpu", 2), ("gpu", 0)]),
        ..Component::new(
            "Shadow rays' shading front to back through surfaces letting through the share of light their material's texture `transmission` describes, the query asked again behind each; opaque without transparency.",
            mr_core::node_maker(|k| mr_core::pick_with::<holds::Features, _>(k, Make(ray_query::held_in(k, 0), sunlit_shading::layers(k)))),
        )
    })
}
