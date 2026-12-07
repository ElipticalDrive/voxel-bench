//! Shading with sunlight from the sun's disc (subtype `light` `soft`): as `lights::sun::shade`
//! states it, the sun seen from the hit point being the share of `rays` shadow rays meeting
//! nothing up to t = 1000 in units of their direction: ray i towards d + radius (x u + y v),
//! d the sun's direction, (u, v) its `lights::sun::basis`, (x, y) the pixel's place i on the
//! unit disc (`lights::sun::place`, divided by 2048), each step an f32 one; the share k / rays
//! correctly rounded (in WGSL by `field::map::quotient_wgsl!`). Radius 0: one ray along d, the
//! shading of one shadow ray bit for bit. Scalar by its node object (its query read as one of
//! plain hits) and built together by its element function (per holding of its hits and of its
//! query); WGSL calling the query as primary rays do.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field::{self, Field},
    lights::{self, sun, Lights},
    materials,
    ray_query::{self, Hit, Orientation, Plain, RayQuery, Set},
    sunlight::{self, Sunlight},
};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Ray, Read, Write};
use crate::image::Rgb;

/// The most rays per hit.
const MOST: u32 = 16;
/// The largest radius.
const WIDEST: f32 = 1.0;

/// The colour of hit `h`, met along `ray` at pixel `px`, by a query of hits holding `I` (none
/// of its parts read).
#[allow(clippy::too_many_arguments)]
fn shade<S: Set, I: Set, Q: RayQuery<I> + ?Sized>(h: &Hit<S>, ray: &Ray, px: [u32; 2], node: &Node, list: &[materials::Material], l: &Lights, sun: &Sunlight, query: &Q) -> Rgb {
    let d = sun.toward;
    if h.material == 0 {
        return l.sky;
    }
    let n = h.part::<Orientation>();
    sun::shade(materials::colour(list, h.material), n, h.t, ray, l, sun.toward, sun.strength, |origin| {
        if node.radius == 0.0 {
            return if query.cast(&Ray { origin, dir: d }, sun::TMAX).is_none() { 1.0 } else { 0.0 };
        }
        let (u, v) = sun::basis(d);
        let free = (0..node.rays)
            .filter(|&i| {
                let [a, b] = sun::place(px, i);
                let (x, y) = (a as f32 * (1.0 / sun::HALF as f32), b as f32 * (1.0 / sun::HALF as f32));
                let dir = [0, 1, 2].map(|k| d[k] + node.radius * (x * u[k] + y * v[k]));
                query.cast(&Ray { origin, dir }, sun::TMAX).is_none()
            })
            .count();
        free as f32 / node.rays as f32
    })
}

/// The same per pixel, in WGSL.
const WGSL: &str = concat!(
    crate::random::hash_wgsl!(),
    lights::sun::place_wgsl!(),
    field::map::quotient_wgsl!(),
    "
fn $self.colour(px: vec2<u32>, screen: vec2<u32>, h: $type.hits) -> Rgb {
    let l = $any.lights(0u);
    if (h.material == 0u) { return Rgb(l.r, l.g, l.b); }
    let count = $count.materials;
    if (count == 0u) { return Rgb(0.0, 0.0, 0.0); }
    let m = $any.materials(min(h.material - 1u, count - 1u));
    let n = vec3<f32>(h.nx, h.ny, h.nz);
    let side = lights_side(l, n);
    let s = $any.sun(0u);
    let d = vec3<f32>(s.dx, s.dy, s.dz);
    let facing = n.x * d.x + n.y * d.y + n.z * d.z;
    var direct = 0.0;
    if (facing > 0.0) {
        let r = $camera.ray(px, screen);
        let origin = r.origin + r.dir * h.t + n * (1.0 / 1024.0);
        let radius = clamp(f32($knob.radius), 0.0, 1.0);
        if (radius == 0.0) {
            let q = $query.cast(Ray(origin, d), 1000.0);
            if (q.material == 0u) { direct = facing; }
        } else {
            let rays = clamp(u32($knob.rays), 1u, 16u);
            let sg = select(-1.0, 1.0, d.z >= 0.0);
            let a = -1.0 / (sg + d.z);
            let b = d.x * d.y * a;
            let u = vec3<f32>(1.0 + sg * d.x * d.x * a, sg * b, -sg * d.x);
            let v = vec3<f32>(b, sg + d.y * d.y * a, -d.y);
            var free = 0;
            for (var i = 0u; i < rays; i++) {
                let p = $self.place(px, i);
                let x = f32(p.x) * (1.0 / 2048.0);
                let y = f32(p.y) * (1.0 / 2048.0);
                let dir = d + radius * (x * u + y * v);
                let q = $query.cast(Ray(origin, dir), 1000.0);
                if (q.material == 0u) { free += 1; }
            }
            direct = facing * $self.quotient(free, i32(rays));
        }
    }
    return Rgb(m.r * side + m.r * s.r * direct, m.g * side + m.g * s.g * direct, m.b * side + m.b * s.b * direct);
}
"
);

/// The node: the parts its hits hold, its rays per hit and the disc's radius.
pub struct Node {
    held: u32,
    rays: u32,
    radius: f32,
}

/// `colour` per pixel, for scalar code built together (one function per holding of its hits
/// and of the query it calls, so the build names the types: [`holds`]); generic over the camera
/// and the query, so either is compiled in where the build gives it as its provider's own value.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn colour<O: Set, I: Set, C: Camera + ?Sized, Q: RayQuery<I> + ?Sized>(
    node: &Node,
    px: [u32; 2],
    extent: [u32; 2],
    h: &Hit<O>,
    list: &materials::Value,
    l: &Lights,
    sun: &Sunlight,
    cam: &C,
    query: &Q,
) -> Rgb {
    shade(h, &cam.ray(px, extent), px, node, list, l, sun, query)
}
ray_query::holdings!(colour<C: Camera, Q: RayQuery<I>>(node: &Node, px: [u32; 2], extent: [u32; 2],
    h: &Hit<O>, list: &materials::Value, l: &Lights, sun: &Sunlight, cam: &C, query: &Q) -> Rgb);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
    }
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(0).clone();
        let list: &materials::Value = io.input(2);
        let l: Lights = *io.input::<Lights>(3);
        let sun: Sunlight = *io.input::<Sunlight>(4);
        let cam: &camera::Value = io.input(5);
        let query = ray_query::input::<Plain>(io, 6);
        let (extent, rows) = (io.extent, io.rows);
        let row = hits.rows(extent[0], rows);
        let at = |px: [u32; 2]| &row[(px[1] - rows[0]) as usize * extent[0] as usize + px[0] as usize];
        let node = &*self;
        let out = Field::from_fn(extent, rows, |px| shade(at(px), &cam.ray(px, extent), px, node, list, &l, &sun, &*query));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![
            field::parted::<ray_query::Hits>("hits").reads(ray_query::ORIENTATION),
            camera_data::port("view"),
            materials::port("materials"),
            lights::lit::port("lights"),
            sunlight::port("sun"),
            camera::port("camera"),
            ray_query::port("query"),
        ],
        outputs: vec![field::port::<Rgb>("colour")],
        knobs: vec![
            KnobDecl { name: "radius", default: 0.0625, doc: "the sun disc's radius at distance 1 across its direction, 0 to 1 (its angular radius atan of it); 0 one ray, the hard shadow", ..Default::default() },
            KnobDecl { name: "rays", default: 8.0, doc: "how many shadow rays per hit towards places on the disc, 1 to 16 (whole)", ..Default::default() },
        ],
        functions: vec![FnDecl {
            reads: vec![
                Read::Input { input: 0, how: Access::AtOwn },
                Read::Input { input: 2, how: Access::AtAny },
                Read::Input { input: 3, how: Access::AtAny },
                Read::Input { input: 4, how: Access::AtAny },
                Read::Input { input: 5, how: Access::Calls },
                Read::Input { input: 6, how: Access::Calls },
            ],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("colour", Domain::Grid(Extent { input: 1, shape: camera_data::pixels }))
        }],
        code: vec![
            ("wgsl", WGSL),
            ("scalar", ray_query::holdings_code!("colour", "hits", "query")),
        ],
        meta: &[("is", "technique"), ("light", "soft")],
        loss: mr_core::Loss::Rounding,
        ..Component::new(
            "The material's colour times the side's light, plus times the sun's strength, n . toward and the share of shadow rays towards places on the sun's disc meeting nothing; sky on a miss.",
            mr_core::node_maker(|k| {
                let radius = (k.get("radius") as f32).clamp(0.0, WIDEST);
                Box::new(Node { held: ray_query::held_in(k, 0), rays: (k.get("rays") as u32).clamp(1, MOST), radius })
            }),
        )
    }
}

#[cfg(test)]
mod tests;
