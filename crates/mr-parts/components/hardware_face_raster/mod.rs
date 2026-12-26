//! Faces drawn into the screen by the GPU's rasteriser: each face is drawn over the pixels the
//! camera bounds it to, every pixel's ray is met with the face exactly, and the nearest hit per
//! pixel wins (a scatter). Back faces are skipped. Nothing hit: `Hit::MISS`.
use crate::edges::{camera, faces, camera_data, field, ray_query};
use mr_core::{Extent, Access, Combine, Component, Domain, DynNode, FnDecl, Io, Out, Read, Write};

struct Node;

/// The cover of a face (pixels the camera bounds it to) and its exact meet at one pixel.
const WGSL: &str = concat!("
fn $self.plane(face: Face) -> vec4<f32> {
    let normal = vec3<i32>(face.nx, face.ny, face.nz);
    var a = 0u;
    if (normal.y != 0) { a = 1u; } else if (normal.z != 0) { a = 2u; }
    let n = f32(normal[a]);
    return vec4<f32>(f32(a), n, f32(vec3<i32>(face.cx, face.cy, face.cz)[a] + select(0, 1, n > 0.0)), 0.0);
}

fn $self.hits_cover(i: u32, count: u32, screen: vec2<u32>, face: Face) -> vec4<u32> {
    let p = $self.plane(face);
    let a = u32(p.x);
    var lo = vec3<f32>(vec3<i32>(face.cx, face.cy, face.cz));
    var hi = lo + vec3<f32>(1.0);
    lo[a] = p.z;
    hi[a] = p.z;
    return $camera.bounds(lo, hi, screen);
}

fn $self.hits_at(i: u32, count: u32, screen: vec2<u32>, face: Face, px: vec2<u32>) {
    let cell = vec3<i32>(face.cx, face.cy, face.cz);
    let p = $self.plane(face);
    let a = u32(p.x);
    let b = (a + 1u) % 3u;
    let c = (a + 2u) % 3u;
    let n = p.y;
    let plane = p.z;
    let lo = vec3<f32>(cell);
    let ray = $camera.ray(px, screen);
    let d = ray.dir[a];
    if (d * n >= 0.0) { return; }
    let t = (plane - ray.origin[a]) / d;
    if (!(t >= 0.0 && t <= f32($knob.view_reach))) { return; }
    // Within the square, by products (the edge type's test, its sign known: -n).
    let w = -n * (plane - ray.origin[a]);
    let pb = w * ray.dir[b];
    let pc = w * ray.dir[c];
    let e = -n * d;
    if (!(pb >= (lo[b] - ray.origin[b]) * e && pb <= (lo[b] + 1.0 - ray.origin[b]) * e)) { return; }
    if (!(pc >= (lo[c] - ray.origin[c]) * e && pc <= (lo[c] + 1.0 - ray.origin[c]) * e)) { return; }
    var h: $type.hits;
    h.t = t; h.cx = cell.x; h.cy = cell.y; h.cz = cell.z; h.material = face.material;
$holds hits.orientation
    h.nx = f32(face.nx); h.ny = f32(face.ny); h.nz = f32(face.nz);
$end
", ray_query::placed_wgsl!("h"), "
    $scatter.hits(px.y * screen.x + px.x, t, h);
}
");

impl DynNode for Node {
    fn call(&mut self, _: usize, _: &mut Io) {
        unreachable!("its only API is wgsl")
    }
}

pub type Is<'s> = crate::nodes::face_hits::FaceHits<'s>;

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), faces::port("faces"), camera_data::port("view")],
        outputs: vec![ray_query::casting(field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION))],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::Scatter(Combine::Nearest, Extent { input: 2, shape: &camera_data::PIXELS }) }],
            apis: vec!["wgsl"],
            ..FnDecl::new("hits", Domain::Items { input: 1 })
        }],
        code: vec![("wgsl", WGSL)],
        meta: &[("is", "technique")],
        // A GPU rounds the camera's ray, so one meeting an edge exactly falls on either side of it.
        cases: mr_core::Cases { keeps: vec![mr_core::Keeps { case: "edge", mode: "any", ..Default::default() }], ..Default::default() },
        loss: ray_query::CAST_ON_DEVICE,
        ..Component::new(
            "The nearest front face hit through each pixel, faces drawn by the GPU's rasteriser.",
            mr_core::node_maker(|k| {
                // Read by its text: asked here, so that a change of it makes the node anew.
                camera_data::far(k);
                Box::new(Node)
            }),
        )
    }
}
