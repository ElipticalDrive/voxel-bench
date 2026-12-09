//! Shading with sunlight and shadow rays through surfaces letting light through, front to back:
//! each surface met along the camera's ray is shaded as `shadow_rays` shades a hit (a miss shows
//! the sky), weighted by the share of light the surfaces before it let through and by the share
//! it does not let through itself; the share a material lets through is the texture of the
//! world's map its material names as data under `transmission` (only with textures; without,
//! every surface is opaque). Behind a surface letting light through, the query `behind` is asked
//! again from where the ray leaves it plus 1/1024, up to 8 surfaces; light through the eighth is
//! lost. Shadow rays meet every surface as opaque. With the feature transparency off (the view
//! not requesting it): `shadow_rays`' frame exactly. Scalar, by its node object.
use std::marker::PhantomData;

use crate::edges::{field, the_world::lighting::sky};
use crate::image::Rgb;
use crate::nodes::sunlit_shading::{self, Inputs};
use mr_core::{Component, DynNode, Io, PickParts, Set};

/// How far past where the ray leaves a surface the query behind it starts.
const OFFSET: f32 = 1.0 / 1024.0;
/// The most surfaces met along one ray.
const LAYERS: u32 = 8;

/// The node, made with the features `F`; its field: the parts its hits hold.
pub struct Node<F>(u32, PhantomData<F>);

impl<F: Set> DynNode for Node<F> {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.0;
        crate::edges::ray_query::run(self, held, io)
    }
}

impl<F: Set> crate::edges::ray_query::Holding for Node<F> {
    fn run<S: Set>(&mut self, io: &mut Io) {
        sunlit_shading::run::<S, F>(io, |_, h, ray, i: &Inputs| {
            sunlit_shading::through(h, ray, i.behind, i.pics, OFFSET, LAYERS, |h, ray| {
                sunlit_shading::shadowed(h, ray, i.list, &i.sky, i.lights, i.query, i.pics)
            })
        });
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
type Features = mr_core::Has<crate::edges::the_world::materials::pictures::Textured, mr_core::Has<sunlit_shading::Transparent, mr_core::Nil>>;

pub fn component() -> Component {
    let mut inputs = sunlit_shading::ports(sunlit_shading::hits_through(), sky::lit::port("sky"));
    inputs.push(sunlit_shading::behind());
    crate::featured::by_view(Component {
        inputs,
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![sunlit_shading::function_of(vec!["scalar"], true)],
        meta: &[("is", "technique"), ("light", "transparent")],
        ..Component::new(
            "Shadow rays' shading front to back through surfaces letting through the share of light their material's texture `transmission` describes, the query asked again behind each; opaque without transparency.",
            mr_core::node_maker(|k| mr_core::pick_with::<Features, _>(k, Make(crate::edges::ray_query::held_in(k, 0)))),
        )
    })
}
