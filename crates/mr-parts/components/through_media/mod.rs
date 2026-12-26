//! The view's colours seen through the world's media (node type `medium`): per pixel the colour c
//! given, the camera's ray reaching as far as the query meets something (`medium::FAR` on a
//! miss), c times what the medium around the cells keeps over that stretch plus what it adds, as
//! the node giving them says (`edges::medium_stretch`), each step an f32 one. Without the feature
//! `media` the colour as it is.
use crate::edges::{
    camera::Camera,
    medium_stretch::Stretches,
    ray_query::{Finds, Plain, RayQuery},
};
use crate::image::Rgb;
use crate::nodes::medium::{self, FAR, TMAX};
use mr_core::{Component, DynNode, Io, Members, Ray};

const WGSL: &str = "
fn $self.through(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {
    var o = vec3<f32>(c.x, c.y, c.z);
$with media
    let ray = $camera.ray(px, screen);
    let h = $query.cast(ray, 1000.0);
    let seen = $stretch.seen(ray, 0.0, select(h.t, 128.0, h.material == 0u), 0u, px);
    o = o * seen.kept + seen.added;
$end
    return Rgb(o.x, o.y, o.z);
}
";

/// The colour `c` of pixel `px` seen along `ray` through the media met before what `query` meets.
#[inline]
fn walked<Q: Finds + ?Sized, M: Stretches + ?Sized>(px: [u32; 2], c: Rgb, ray: &Ray, query: &Q, stretch: &M) -> Rgb {
    let length = RayQuery::<Plain>::cast(query, ray, TMAX).map_or(FAR, |h| h.t);
    Rgb(stretch.seen(ray, 0.0, length, 0, px).of(*c))
}

/// The node, made with the features `F`.
pub struct Node(mr_core::Chosen<holds::Features>);

/// `through` per pixel, for scalar code built together: the colour given seen along the camera's
/// ray through the world's media where the node is made with them (then what they do over a stretch
/// is given), else as it is; generic over the camera, the query and the media, each compiled in
/// where the build gives it as its provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn through<C: Camera + ?Sized, Q: Finds + ?Sized, M: Stretches + ?Sized, F: Members>(
    _: &Node, px: [u32; 2], extent: [u32; 2], c: &Rgb, cam: &C, query: &Q, stretch: Option<&M>, _: F,
) -> Rgb {
    stretch.map_or(*c, |m| walked(px, *c, &cam.ray(px, extent), query, m))
}
crate::featured::featured!(through<C: Camera, Q: Finds, M: Stretches>(node: &Node, px: [u32; 2], extent: [u32; 2], c: &Rgb,
    cam: &C, query: &Q, stretch: Option<&M>) -> Rgb; [media: medium::Mediated]);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        medium::run(io, self.0, |px, c, ray, i| walked(px, c, ray, i.query, i.stretch));
    }
}

pub type Is<'s> = crate::nodes::medium::Medium<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: medium::ports(),
        outputs: vec![medium::colour()],
        functions: vec![medium::function(vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", crate::featured::featured_code!("through"; [media]))],
        meta: &[("is", "technique")],
        loss: mr_core::Loss::Rounding(&[("cpu", 2), ("gpu", 64)]),
        ..Component::new(
            "The colour given seen through the world's media along the camera's ray up to what the query meets, a far distance on a miss: times what the medium around the cells keeps over it, plus what it adds.",
            mr_core::node_maker(|k| Box::new(Node(mr_core::made_with::<holds::Features>(k)))),
        )
    })
}
