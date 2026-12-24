//! Triangles seen through a camera: the hit of each sample of a view.
use crate::edges::{camera, camera_data, ray_query, triangles};
use mr_core::{EdgeOf, MetaField, NodeType};

/// The WGSL of one triangle met with one pixel's ray, for `concat!`: `fn $self.pixel_hit(i, tri,
/// prepared, px, screen, tmax) -> $type.hits`, the hit of triangle `i` (`prepared` from its
/// corners, `triangle_prepare`) along the ray the port `camera` gives pixel `px` of `screen`,
/// within `[0, tmax]`; its material 0 where missed (a triangle's never is).
macro_rules! pixel_hit_wgsl {
    () => {
        concat!(
            "
fn $self.pixel_hit(i: u32, tri: Triangle, prepared: TrianglePrepared, px: vec2<u32>,
    screen: vec2<u32>, tmax: f32) -> $type.hits {
    var h: $type.hits;
    let ray = $camera.ray(px, screen);
    let o = ray.origin;
    let d = ray.dir;
    let met = triangle_meet_prepared(prepared, o, d, tmax);
    if (met.x < 0.0) { return h; }
    let t = met.x;
    // The edge type's cell of a hit: the point 1/1024 past it.
    let behind = (1.0 / 1024.0) / sqrt(d.x * d.x + d.y * d.y + d.z * d.z);
    let cell = vec3<i32>(floor(o + d * t + d * behind));
    h.t = t; h.cx = cell.x; h.cy = cell.y; h.cz = cell.z; h.material = tri.material;
$holds hits.orientation
    let n = triangle_cross(prepared.e1, prepared.e2);
    let l = sqrt(n.x * n.x + n.y * n.y + n.z * n.z);
    let m = n / select(-l, l, met.y > 0.0);
    h.nx = m.x; h.ny = m.y; h.nz = m.z;
$end
$holds hits.weights
    let w = triangle_weights(prepared.a, prepared.b, prepared.c, o, d);
    h.w1 = w.x; h.w2 = w.y; h.id = i + 1u;
$end
", $crate::edges::ray_query::placed_wgsl!("h"), "
    return h;
}
"
        )
    };
}
pub(crate) use pixel_hit_wgsl;

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Triangles seen through a camera: the hit of each sample of a view.",
        inputs: vec![EdgeOf::of::<triangles::Value>(), EdgeOf::of::<camera::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<ray_query::laid::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}
