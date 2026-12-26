//! Triangles drawn into the screen by the GPU's rasteriser: each triangle is drawn over the
//! pixels the camera bounds it to, every pixel's ray is met with the triangle (Möller and
//! Trumbore, edges included), and the nearest hit per pixel wins by the computed t (a scatter;
//! of equal ones any, so of triangles met at one distance any, as t rounds). Seen from both
//! sides. A hit names the cell just behind its point along the ray, the triangle's orientation
//! turned towards the ray (from its corners' cross product) and the weights of its corners.
//! Nothing hit: `Hit::MISS`.
use crate::edges::{camera, camera_data, field, ray_query, triangles};
use crate::nodes::triangles_hits::pixel_hit_wgsl;
use mr_core::{Access, Combine, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

struct Node;

/// The cover of a triangle (the pixels the camera bounds it to) and its meet at one pixel.
const WGSL: &str = concat!(pixel_hit_wgsl!(), "
fn $self.hits_cover(i: u32, count: u32, screen: vec2<u32>, tri: Triangle) -> vec4<u32> {
    let a = vec3<f32>(tri.ax, tri.ay, tri.az);
    let b = vec3<f32>(tri.bx, tri.by, tri.bz);
    let c = vec3<f32>(tri.cx, tri.cy, tri.cz);
    return $camera.bounds(min(a, min(b, c)), max(a, max(b, c)), screen);
}

fn $self.hits_at(i: u32, count: u32, screen: vec2<u32>, tri: Triangle, px: vec2<u32>) {
    let a = vec3<f32>(tri.ax, tri.ay, tri.az);
    let b = vec3<f32>(tri.bx, tri.by, tri.bz);
    let c = vec3<f32>(tri.cx, tri.cy, tri.cz);
    let h = $self.pixel_hit(i, tri, triangle_prepare(a, b, c), px, screen, f32($knob.view_reach));
    if (h.material != 0u) { $scatter.hits(px.y * screen.x + px.x, h.t, h); }
}
");

impl DynNode for Node {
    fn call(&mut self, _: usize, _: &mut Io) {
        unreachable!("its only API is wgsl")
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
            apis: vec!["wgsl"],
            ..FnDecl::new("hits", Domain::Items { input: 0 })
        }],
        code: vec![("wgsl", WGSL)],
        meta: &[("is", "technique")],
        cases: mr_core::Cases {
            // Of triangles met at one distance the one whose computed t rounds lower wins (the
            // scatter states its tie: of equal t any on the GPU). Edges are its own (closed), not
            // stated as kept: camera rays meet edges too rarely for the check to tell closed from
            // open.
            keeps: [("plane", "miss")].map(|(case, mode)| mr_core::Keeps { case, mode, ..Default::default() }).to_vec(),
            ..Default::default()
        },
        // Its `t` from the reciprocal of its determinant and its orientation in f32, the
        // reference's in f64, the camera's ray rounding otherwise on a GPU; its place in the cell the
        // farther off the farther the eye is and the more edge-on the triangle is met, as
        // `triangle_raster`'s.
        loss: mr_core::Loss::Rounding(&[("gpu", 744)]),
        ..Component::new(
            "The nearest triangle hit through each pixel, triangles drawn by the GPU's rasteriser.",
            mr_core::node_maker(|k| {
                // Read by its text: asked here, so that a change of it makes the node anew.
                camera_data::far(k);
                Box::new(Node)
            }),
        )
    }
}
