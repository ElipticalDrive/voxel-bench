//! What a device answers over the acceleration structures built for a shader's bindings
//! ([`Geometry`]), asked straight. Skipped where no device opens or it offers no ray queries.
use std::sync::Arc;

use super::gpu::{Binding, Geometry, Gpu, Groups, Held};

/// Per ray (origin, direction, tmax: seven floats) the committed hit: 1 + the primitive's index,
/// 0 for none, and the bits of its t.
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
    while (rayQueryProceed(&q)) {}
    let met = rayQueryGetCommittedIntersection(&q);
    if (met.kind != RAY_QUERY_INTERSECTION_TRIANGLE) { return; }
    out[2u * g.x] = 1u + met.primitive_index;
    out[2u * g.x + 1u] = bitcast<u32>(met.t);
}
";

/// The hit of each ray over `triangles`: the triangle's index and t.
fn asked(gpu: &Arc<Gpu>, triangles: &[[f32; 9]], rays: &[[f32; 7]]) -> Vec<Option<(u32, f32)>> {
    let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    let bindings = [Binding::Structure(Geometry::Triangles), Binding::Read, Binding::Write];
    let p = gpu.pipeline(SHADER, &bindings).expect("the shader builds");
    let (scene, words) = (gpu.upload(&bits(triangles.as_flattened())), 9 * triangles.len());
    let ins = gpu.upload(&bits(rays.as_flattened()));
    let out = Held::new(gpu, gpu.output(2 * rays.len()), 2 * rays.len());
    let groups = Groups::Fixed([rays.len() as u32, 1]);
    gpu.dispatch(&p, &[&scene, &ins, &out.buf], &[Some(words), None, None], groups);
    let mut read = [vec![]];
    gpu.read(&[(&out, 2 * rays.len())], &mut read);
    let hit = |&[k, t]: &[u32; 2]| (k > 0).then(|| (k - 1, f32::from_bits(t)));
    read[0].as_chunks().0.iter().map(hit).collect()
}

/// A square of two triangles at z = 5 split along x = y, a triangle of no area nearer than them
/// and one behind them: a ray up strictly inside a half meets that half at t = 5, one through the
/// diagonal either half and no gap, the flat one never. No triangles:
/// nothing met.
#[test]
fn triangles_are_met_by_the_device() {
    let gpu = match Gpu::get() {
        Ok(g) if g.ray_query => g,
        Ok(g) => {
            eprintln!("SKIPPED: nothing compared, {} offers no hardware ray queries", g.name);
            return;
        }
        Err(e) => return eprintln!("SKIPPED: nothing compared, {e}"),
    };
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
    assert_eq!(asked(&gpu, &square, &rays), [Some((1, 5.0)), Some((2, 5.0)), None, None]);
    let on = |k: i32| k as f32 / 16.0;
    let diagonal: Vec<_> = (1..64).map(|k| up(on(k), on(k), 0.0, 100.0)).collect();
    let met = asked(&gpu, &square, &diagonal);
    assert!(met.iter().all(|h| matches!(h, Some((1 | 2, 5.0)))), "{met:?}");
    assert_eq!(asked(&gpu, &[], &[up(3.0, 1.0, 0.0, 100.0)]), [None]);
    // Whether it takes a hit at an end of the range is the device's; one step inside is met.
    let rays = [up(3.0, 1.0, 5.0, 1.0), up(3.0, 1.0, 0.0, 5.0), up(3.0, 1.0, 0.0, 5f32.next_up())];
    let [start, end, inside] = asked(&gpu, &square, &rays)[..] else { unreachable!() };
    assert_eq!(inside, Some((1, 5.0)));
    println!("{}: at t = 0 {start:?}, at t = tmax {end:?}", gpu.name);
}
