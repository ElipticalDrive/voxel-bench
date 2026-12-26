//! Triangles drawn into a frame of the size given: each triangle is met with the ray of every
//! pixel the camera bounds it to (Möller and Trumbore: the ray's barycentric coordinates, edges
//! included, decided before any division; where one is within its rounding of an edge, decided
//! exactly by [`triangles::sides`]), and the nearest hit per pixel wins by the computed t (a
//! scatter; of equal ones the first drawn in scalar code, any on the GPU, so of triangles met
//! at one distance any, as t rounds). Seen from both sides. A hit names the cell just behind
//! its point along the ray ([`ray_query::BEHIND`]) and the triangle's orientation turned
//! towards the ray. Nothing hit: `Hit::miss(gives)`.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Camera},
    camera_data,
    field,
    ray_query::{self, Held, Hit, Members, laid},
    triangles::{self, Triangle, meet},
};
use crate::nodes::triangles_hits::pixel_hit_wgsl;
use mr_core::{Access, Combine, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// The parts its hits hold.
    held: u32,
}

/// The same in WGSL, one call per triangle.
const WGSL: &str = concat!(pixel_hit_wgsl!(), "
fn $self.hits(i: u32, count: u32, screen: vec2<u32>, tri: Triangle) {
    let a = vec3<f32>(tri.ax, tri.ay, tri.az);
    let b = vec3<f32>(tri.bx, tri.by, tri.bz);
    let c = vec3<f32>(tri.cx, tri.cy, tri.cz);
    let tmax = f32($knob.view_reach);
    let r = $camera.bounds(min(a, min(b, c)), max(a, max(b, c)), screen);
    let prepared = triangle_prepare(a, b, c);
    for (var y = r.y; y < r.w; y++) {
        for (var x = r.x; x < r.z; x++) {
            let h = $self.pixel_hit(i, tri, prepared, vec2<u32>(x, y), screen, tmax);
            if (h.material == 0u) { continue; }
            $scatter.hits(y * screen.x + x, h.t, h);
        }
    }
}
");

/// Triangle `tri` drawn into the `screen`: each pixel whose ray meets it, with the distance and
/// the hit, for scalar code built together (the camera compiled in where the build gives it as
/// its provider's own value) and its node's own `call` alike.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn hits<I: Members, O: Members, C: Camera + ?Sized>(
    node: &Node,
    i: u32,
    _: u32,
    screen: [u32; 2],
    tri: &Triangle,
    cam: &C,
    hits: &mut Vec<(u32, f32, Hit<O>)>,
    (_, gives): (I, O),
) {
    let [x0, y0, x1, y1] = cam.bounds(&tri.corners, screen);
    let prepared = meet::prepare(tri);
    for y in y0..y1 {
        for x in x0..x1 {
            let ray = cam.ray([x, y], screen);
            let met = meet::meet_prepared(&prepared, ray.origin, ray.dir, node.tmax);
            if let Some((t, facing)) = met {
                let n = tri.orientation(facing);
                let cell = ray_query::cell_behind(&ray, t, n, ray_query::BEHIND);
                let hit = Hit::of(gives, t, cell, tri.material).orientation(|| n)
                .placed(&ray)
                .with::<ray_query::Weights>(|| {
                    (triangles::weights(tri.corners, ray.origin, ray.dir), i + 1).into()
                });
                hits.push((y * screen[0] + x, t, hit));
            }
        }
    }
}
ray_query::holdings!(hits<C: Camera>(node: &Node, i: u32, count: u32, screen: [u32; 2],
    tri: &Triangle, cam: &C, hits: &mut Vec<(u32, f32, Hit<O>)>); sets);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let cam: &camera::Value = io.input(1);
        let tris = &triangles::input(io, 0);
        let screen = io.extent;
        let held = Held::new(self.held);
        let (values, near) = ray_query::nearest_wins(held, io, tris.iter(), |i, count, tri, landed| {
            hits(self, i, count, screen, tri, &**cam, landed, (held, held))
        });
        io.put::<laid::Value>(0, Arc::new(laid::HitField::of(held.bits(), &values)));
        ray_query::put_distances(io, &near);
    }
}

pub type Is<'s> = crate::nodes::triangles_hits::TrianglesHits<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![triangles::port("triangles"), camera::port("camera"), camera_data::port("view")],
        outputs: vec![ray_query::casting(field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION)).gives(ray_query::WEIGHTS)],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }, Read::Input { input: 1, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Scatter(Combine::Nearest, Extent { input: 2, shape: &camera_data::PIXELS }) }],
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("hits", Domain::Items { input: 0 })
        }],
        code: vec![("wgsl", WGSL), ("scalar", ray_query::holdings_code!("hits", "hits"))],
        meta: &[("is", "technique")],
        cases: mr_core::Cases {
            // Of triangles met at one distance the one whose computed t rounds lower wins (the
            // scatter states its tie: of equal t the first drawn in scalar code, any on the GPU).
            // Edges are its own (closed), not stated as kept: camera rays meet edges too rarely
            // for the check to tell closed from open.
            keeps: [("plane", "miss")].map(|(case, mode)| mr_core::Keeps { case, mode, ..Default::default() }).to_vec(),
            ..Default::default()
        },
        // Its `t` from the reciprocal of its determinant in f32 and its orientation in f32, the
        // reference's in f64; on a GPU the camera's ray rounds otherwise too. The place within a cell
        // is what is left of a point as far off as the eye is, two to three rounding steps of one met
        // 286 cells from the eye (0.00004 cells), and is off by more the more edge-on the triangle is
        // met: the most seen, 0.0001 cells, 14 from the eye at a cosine of 0.007.
        loss: mr_core::Loss::Rounding(&[("cpu", 1600), ("gpu", 744)]),
        ..Component::new(
            "The nearest triangle hit through each pixel, triangles scattered into the screen.",
            mr_core::node_maker(|k| Box::new(Node { tmax: camera_data::far(k), held: ray_query::held_out(k, 0) })),
        )
    }
}
