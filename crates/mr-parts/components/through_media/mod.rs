//! The view's colours seen through the world's media (node type `medium`): per pixel the colour c
//! given, the media of the stretches the camera's ray crosses on the way to it, as the node giving
//! them says (`edges::medium_stretch`), taken from the eye on: the share of the light still seen and
//! the light gathered so far (`medium_stretch::Gathered`), at the end c times the one plus the
//! other, each step an f32 one. The stretches are found cell by cell (`ray_query::bodies`): the
//! query asked again from where the ray left the last cell plus 1/1024, that far along the camera's
//! ray, as long as the cell lets light through (`medium::Follows`) and at most `cells` times (a
//! knob). Without the feature `media` the colour as it is.
use crate::edges::{
    camera::Camera,
    medium_stretch::{Gathered, Stretches},
    ray_query::{Finds, bodies::Walk, panes::leaving},
    the_world::materials::transmission::{self, Transmission},
};
use crate::image::Rgb;
use crate::nodes::medium::{self, Follows};
use mr_core::{Component, DynNode, Io, Members, Ray};

const WGSL: &str = "
$with media
// Whether the ray goes on behind a cell of the material (0: nothing met).
fn $self.goes_on(material: u32) -> bool {
$holds view.media_between_surfaces
    return false;
$else
$holds view.transparency
    if (material == 0u || material > $count.transmission) { return false; }
    return $any.transmission(material - 1u).share > 0.0;
$else
    return false;
$end
$end
}
$end

fn $self.through(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {
    var o = vec3<f32>(c.x, c.y, c.z);
$with media
    let ray = $camera.ray(px, screen);
    let cells = max(u32($knob.cells), 1u);
    let reach = f32($knob.media_reach);
    var left = vec3<f32>(1.0);
    var gathered = vec3<f32>(0.0);
    // Where the body the ray is in began, the medium inside it, where the last cell was left and
    // how far along the ray the query is asked from.
    var open = 0.0;
    var within = 0u;
    var last = 0.0;
    var gone = 0.0;
    for (var k = 0u; k <= cells; k++) {
        // The cells counted out: what is met now is not seen, the body ends at its last cell.
        let ended = k == cells;
        // Nothing met before the media end is as nothing met at all.
        var h = $query.cast(Ray(ray.origin + ray.dir * gone, ray.dir), max(reach - gone, 0.0));
        if (gone > reach) { h.material = 0u; }
        let start = select(select(last, gone + h.t, h.t > 0.0), max(reach, last), h.material == 0u);
        if (ended || h.material == 0u || h.t > 0.0 || h.material != within) {
            // The body, then the space behind it.
            for (var i = 0u; i < 2u && !(ended && i == 1u); i++) {
                let near = select(open, last, i == 1u);
                let far = min(select(last, start, i == 1u), reach);
                if (far > near) {
                    let seen = $stretch.seen(ray, near, far - near, select(within, 0u, i == 1u), px);
                    gathered += left * seen.added;
                    left *= seen.kept;
                }
            }
            open = start;
            within = h.material;
        }
        if (ended || !$self.goes_on(h.material)) { break; }
        last = gone + h.exit;
        gone += h.exit + 0.0009765625;
    }
    o = left * o + gathered;
$end
    return Rgb(o.x, o.y, o.z);
}
";

/// The node: how it follows a ray, and the features it is made with.
pub struct Node {
    follows: Follows,
    features: mr_core::Chosen<holds::Features>,
}

impl Node {
    /// The colour `c` of pixel `px` seen along `ray` through the media crossed before the first
    /// thing `query` meets that `list` says lets no light through.
    #[inline]
    fn walked<Q: Finds + ?Sized, M: Stretches + ?Sized>(&self, px: [u32; 2], c: Rgb, ray: &Ray, query: &Q, stretch: &M, list: &[Transmission]) -> Rgb {
        let (mut walk, mut light, mut gone) = (Walk::start(self.follows.far), Gathered::EYE, 0.0);
        let mut on = |from, length, which| light.through(&stretch.seen(ray, from, length, which, px));
        let mut whole = false;
        for _ in 0..self.follows.cells {
            let h = self.follows.met(query, ray, gone);
            walk.meets(gone, &h, &mut on);
            whole = !self.follows.goes_on(list, h.material);
            if whole {
                break;
            }
            gone += leaving(&h);
        }
        if !whole {
            walk.ends(on);
        }
        light.surface(*c, [0.0; 3]);
        Rgb(light.out)
    }
}

/// `through` per pixel, for scalar code built together: the colour given seen along the camera's
/// ray through the world's media where the node is made with them (then what they do over a stretch
/// is given, and the light the
/// materials let through), else as it is; generic over the camera, the query and the media, each compiled in
/// where the build gives it as its provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn through<C: Camera + ?Sized, Q: Finds + ?Sized, M: Stretches + ?Sized, F: Members>(
    node: &Node, px: [u32; 2], extent: [u32; 2], c: &Rgb, cam: &C, query: &Q, stretch: Option<&M>, _: F,
    transmission: Option<&transmission::Value>,
) -> Rgb {
    stretch.zip(transmission).map_or(*c, |(m, list)| node.walked(px, *c, &cam.ray(px, extent), query, m, list))
}
crate::featured::featured!(through<C: Camera, Q: Finds, M: Stretches>(node: &Node, px: [u32; 2], extent: [u32; 2], c: &Rgb,
    cam: &C, query: &Q, stretch: Option<&M>) -> Rgb; [media: medium::Mediated => ref transmission: &transmission::Value]);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        medium::run(io, self.features, |px, c, ray, i| self.walked(px, c, ray, i.query, i.stretch, i.list));
    }
}

pub type Is<'s> = crate::nodes::medium::Medium<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: medium::ports(),
        outputs: vec![medium::colour()],
        knobs: vec![medium::cells_knob()],
        functions: vec![medium::function(vec!["scalar", "wgsl"])],
        code: vec![("wgsl", WGSL), ("scalar", crate::featured::featured_code!("through"; [media]))],
        meta: &[("is", "technique")],
        cases: mr_core::Cases { keeps: crate::edges::camera::AS_ROUNDED.to_vec(), ..Default::default() },
        // Its sums from the eye on in f32, the reference's towards it in f64: the more stretches,
        // the further, so most where the view has no media between surfaces and it sees them all.
        loss: mr_core::Loss::Rounding(&[("cpu", 5), ("gpu", 5)]),
        ..Component::new(
            "The colour given seen through the world's media: along the camera's ray, up to the first cell letting no light through (the first at all without transparency or with media between surfaces) or the end of the media's reach, the space around the cells and each body of touching cells of one material a stretch of its own medium, the light times what it keeps plus what it adds.",
            mr_core::node_maker(|k| Box::new(Node { follows: Follows::of(k), features: mr_core::made_with::<holds::Features>(k) })),
        )
    })
}
