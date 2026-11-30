//! The fixes the workspace's patched naga carries (vendor/README.md), checked without a GPU:
//! a shader that the released naga refuses is accepted and translated to SPIR-V.
use naga::valid::{Capabilities, ValidationFlags, Validator};

/// The ray's hit distance given to `rayQueryGenerateIntersection` as an expression (`e.x`),
/// not a named value: naga 30.0.2 refused it as used before being brought into scope.
#[test]
fn an_expression_given_to_generate_intersection_is_in_scope() {
    let src = "
enable wgpu_ray_query;
@group(0) @binding(0) var scene: acceleration_structure;
fn enter(o: vec3<f32>) -> vec2<f32> { return vec2<f32>(o.x, 0.0); }
@compute @workgroup_size(1) fn main() {
    var q: ray_query;
    rayQueryInitialize(&q, scene, RayDesc(0u, 0xFFu, 0.0, 10.0, vec3<f32>(0.0), vec3<f32>(1.0, 0.0, 0.0)));
    while (rayQueryProceed(&q)) {
        let e = enter(vec3<f32>(1.0));
        rayQueryGenerateIntersection(&q, e.x);
    }
}
";
    let module = naga::front::wgsl::parse_str(src).unwrap();
    let info = Validator::new(ValidationFlags::all(), Capabilities::all())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
    let words = naga::back::spv::write_vec(&module, &info, &Default::default(), None).unwrap();
    assert!(!words.is_empty());
}
