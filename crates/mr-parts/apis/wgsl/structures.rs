//! What a device answers over the acceleration structures built for a shader's bindings
//! ([`Geometry`]), asked straight. Skipped where no device opens or it offers no ray queries.
use std::sync::Arc;

use super::gpu::{Binding, Geometry, Gpu, Groups, Held};

/// Per ray (origin, direction, tmax: seven floats) the committed hit of a triangle, else the last
/// box the device offers: 1 + the primitive's index, 0 for none, and the bits of a triangle's t.
const SHADER: &str = "enable wgpu_ray_query;
@group(0) @binding(0) var scene: acceleration_structure;
@group(0) @binding(1) var<storage, read> rays: array<f32>;
@group(0) @binding(2) var<storage, read_write> out: array<u32>;
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) g: vec3<u32>) {
    let r = 7u * g.x;
    var q: ray_query;
    let o = vec3<f32>(rays[r], rays[r + 1u], rays[r + 2u]);
    let d = vec3<f32>(rays[r + 3u], rays[r + 4u], rays[r + 5u]);
    rayQueryInitialize(&q, scene, RayDesc(0u, 0xFFu, 0.0, rays[r + 6u], o, d));
    while (rayQueryProceed(&q)) {
        let c = rayQueryGetCandidateIntersection(&q);
        if (c.kind == RAY_QUERY_INTERSECTION_AABB) { out[2u * g.x] = 1u + c.primitive_index; }
    }
    let met = rayQueryGetCommittedIntersection(&q);
    if (met.kind != RAY_QUERY_INTERSECTION_TRIANGLE) { return; }
    out[2u * g.x] = 1u + met.primitive_index;
    out[2u * g.x + 1u] = bitcast<u32>(met.t);
}
";

/// What each ray meets over `primitives` of `geometry` ([`SHADER`]): its index and t.
fn asked<const N: usize>(gpu: &Arc<Gpu>, geometry: Geometry, primitives: &[[f32; N]], rays: &[[f32; 7]]) -> Vec<Option<(u32, f32)>> {
    let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    let bindings = [Binding::Structure(geometry), Binding::Read, Binding::Write];
    let p = gpu.pipeline(SHADER, &bindings).expect("the shader builds");
    let (scene, words) = (gpu.upload(&bits(primitives.as_flattened())), N * primitives.len());
    let ins = gpu.upload(&bits(rays.as_flattened()));
    let out = Held::new(gpu, gpu.output(2 * rays.len()), 2 * rays.len());
    let groups = Groups::Fixed([rays.len() as u32, 1]);
    gpu.dispatch(&p, &[&scene, &ins, &out.buf], &[Some(words), None, None], groups);
    let mut read = [vec![]];
    gpu.read(&[(&out, 2 * rays.len())], &mut read, None);
    let hit = |&[k, t]: &[u32; 2]| (k > 0).then(|| (k - 1, f32::from_bits(t)));
    read[0].as_chunks().0.iter().map(hit).collect()
}

/// The device, where it offers ray queries; else says that nothing is compared.
fn tracing() -> Option<Arc<Gpu>> {
    match Gpu::get(super::gpu::FIRST) {
        Ok(g) if g.ray_query => return Some(g),
        Ok(g) => eprintln!("SKIPPED: nothing compared, {} offers no hardware ray queries", g.name),
        Err(e) => eprintln!("SKIPPED: nothing compared, {e}"),
    }
    None
}

/// A square of two triangles at z = 5 split along x = y, a triangle of no area nearer than them
/// and one behind them: a ray up strictly inside a half meets that half at t = 5, one through the
/// diagonal either half and no gap, the flat one never. No triangles:
/// nothing met.
#[test]
fn triangles_are_met_by_the_device() {
    let Some(gpu) = tracing() else { return };
    let square = [
        [0.0, 0.0, 3.0, 4.0, 4.0, 3.0, 4.0, 4.0, 3.0],
        [0.0, 0.0, 5.0, 4.0, 0.0, 5.0, 4.0, 4.0, 5.0],
        [0.0, 0.0, 5.0, 4.0, 4.0, 5.0, 0.0, 4.0, 5.0],
        [0.0, 0.0, 7.0, 4.0, 0.0, 7.0, 4.0, 4.0, 7.0],
    ];
    let up = |x: f32, y: f32, z: f32, tmax: f32| [x, y, z, 0.0, 0.0, 1.0, tmax];
    let rays = [
        up(3.0, 1.0, 0.0, 100.0),
        up(1.0, 3.0, 0.0, 100.0),
        up(5.0, 1.0, 0.0, 100.0),
        up(3.0, 1.0, 0.0, 4.5),
    ];
    assert_eq!(asked(&gpu, Geometry::Triangles, &square, &rays), [Some((1, 5.0)), Some((2, 5.0)), None, None]);
    let on = |k: i32| k as f32 / 16.0;
    let diagonal: Vec<_> = (1..64).map(|k| up(on(k), on(k), 0.0, 100.0)).collect();
    let met = asked(&gpu, Geometry::Triangles, &square, &diagonal);
    assert!(met.iter().all(|h| matches!(h, Some((1 | 2, 5.0)))), "{met:?}");
    assert_eq!(asked::<9>(&gpu, Geometry::Triangles, &[], &[up(3.0, 1.0, 0.0, 100.0)]), [None]);
    // Whether it takes a hit at an end of the range is the device's; one step inside is met.
    let rays = [up(3.0, 1.0, 5.0, 1.0), up(3.0, 1.0, 0.0, 5.0), up(3.0, 1.0, 0.0, 5f32.next_up())];
    let [start, end, inside] = asked(&gpu, Geometry::Triangles, &square, &rays)[..] else { unreachable!() };
    assert_eq!(inside, Some((1, 5.0)));
    println!("{}: at t = 0 {start:?}, at t = tmax {end:?}", gpu.name);
}

/// A box from z = 1 to 2 is offered to every ray up at it asked a little past where it meets the
/// box (`ray_query_past`), whatever its start and length, and to none ending well before. Whether
/// it is to one asked up to exactly there is the device's: Vulkan counts the end in, and NVIDIA's
/// offers the box to all of these, but Mesa's lavapipe takes a box entered before the end alone:
/// the ray from z = -2 along (0, 0, 1) up to 3 is offered none. So a query over boxes asks past
/// its end.
#[test]
fn a_box_met_at_the_end_is_offered_to_a_ray_asked_past_it() {
    let Some(gpu) = tracing() else { return };
    let lengths = |z: i32| (1..64).map(move |d| (-z as f32, d as f32));
    let ways: Vec<(f32, f32)> = (0..8).flat_map(lengths).collect();
    let offered = |to: f32| {
        let rays: Vec<_> = ways.iter().map(|&(z, d)| [0.5, 0.5, z, 0.0, 0.0, d, (1.0 - z) / d * to]).collect();
        asked(&gpu, Geometry::Boxes, &[[0.0, 0.0, 1.0, 1.0, 1.0, 2.0]], &rays).iter().flatten().count()
    };
    assert_eq!([0.5, 1.0 + 1.0 / 65536.0].map(offered), [0, ways.len()]);
    println!("{}: asked up to exactly the box, {} of {} rays are offered it", gpu.name, offered(1.0), ways.len());
}
