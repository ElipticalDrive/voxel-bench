// GPU discovery's face set as splat points (a root over `quadtree::set`, for visibility
// `splat` reading a GPU `quadtree`): what CPU discovery's set becomes on the host
// (`geometry::points::of_faces`), made on the device from this frame's list. Entry `i` of the
// list gives point `i`: a point for the block of the first of its faces in the set (by face
// index), its mask the block's faces in the set (shader def `EXPOSED`: every exposed face of
// the block); the block's other entries give holes (mask 0: the splats skip them). Then the
// splats' indirect dispatch and point count (`set_points_args`).

@group(0) @binding(28) var<storage, read_write> points: array<vec4<u32>>;
// The splat passes' per-point dispatch (workgroups of 64) and, in word 3, the points.
@group(0) @binding(29) var<storage, read_write> point_args: array<u32>;

@compute @workgroup_size(256)
fn set_points(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) li: u32) {
    let i = tid(wg, nwg, li);
    if (i >= min(atomicLoad(&lcount[pr.parity]), pr.list_cap)) { return; }
    let e = list[i];
    let face = e.x & 7u;
    let base = e.x & ~7u;
    var mask = 0u;
    for (var f = 0u; f < 6u; f++) {
        if (f == face || set_contains(base | f)) {
            if (f < face) {
                points[i] = vec4<u32>(0u);
                return;
            }
            mask |= 1u << f;
        }
    }
    let l = (e.x >> 3u) & 32767u;
    let a = cpos[e.x >> 18u].xyz * 32 + vec3<i32>(i32(l & 31u), i32((l >> 5u) & 31u), i32(l >> 10u));
#ifdef EXPOSED
    mask = 0u;
    for (var f = 0u; f < 6u; f++) {
        if (exposed(a, f) != 0u) { mask |= 1u << f; }
    }
#endif
    points[i] = vec4<u32>(bitcast<vec3<u32>>(a), (e.z & 0xffffu) | (mask << 16u));
}

@compute @workgroup_size(1)
fn set_points_args() {
    let n = min(atomicLoad(&lcount[pr.parity]), pr.list_cap);
    let g = (n + 63u) / 64u;
    point_args[0] = min(g, 65535u);
    point_args[1] = max(1u, (g + 65534u) / 65535u);
    point_args[2] = 1u;
    point_args[3] = n;
}
