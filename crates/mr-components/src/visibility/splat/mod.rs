//! Visibility `splat` (point splatting in compute): each
//! point of geometry `points` (`crate::geometry::points`) is projected and, over the screen
//! rectangle of its block, `atomicMin`s the view depth where each pixel's ray enters the
//! block (a point under 2 px also covers the pixels it misses, at its centre's depth); a
//! second pass writes the winning point id (equal depths: the block last in position
//! order, so the points' array may be in any order and hold holes), and the common deferred pass is the resolve: it
//! decodes the id (ray-boxes the pixel against the winning block) and shades. One thread
//! splats a point up to `max_splat` px on a side; larger ones go to a list that a workgroup
//! per point splats. GPU only: [`GPU_WGSL`] (the root: entries `clear`, `splat_depth`,
//! `splat_big_depth`, `splat_id`, `splat_big_id`, and the record encoding of the deferred
//! pass, entry `shade`). Its `Camera` uniform (group 0, binding 0) is the GPU executor's
//! with `count` and `max_splat` as the last two words; its buffers at group 0, bindings 8-11
//! (points, depth, ids, the large points' list: a count, then ids).

pub const GPU_WGSL: &str = include_str!("gpu.wgsl");

/// [`GPU_WGSL`] with the constants it reads (`CHUNK_BITS`) and the points it splats
/// (`point_slot`, `point_count`: the camera's `count`): every point of the array, or, through
/// a culling (`culled`: its binding in group 0), the culled set's ranges ([`culled_ranges`]).
pub fn gpu_wgsl(culled: Option<u32>) -> String {
    let slot = match culled {
        None => ALL.to_string(),
        Some(b) => format!(
            "@group(0) @binding({b}) var<storage, read> culled: array<vec4<u32>>;\n\
             fn point_slot(i: u32) -> vec2<u32> {{\n\
             \x20   var lo = 1u;\n\
             \x20   var hi = culled[0].x;\n\
             \x20   while (lo < hi) {{\n\
             \x20       let mid = (lo + hi + 1u) / 2u;\n\
             \x20       if (culled[mid].x <= i) {{ lo = mid; }} else {{ hi = mid - 1u; }}\n\
             \x20   }}\n\
             \x20   let r = culled[lo];\n\
             \x20   return vec2<u32>(r.y + i - r.x, r.w);\n\
             }}\n"
        ),
    };
    with_points(&format!("{slot}fn point_count() -> u32 {{ return cam.count; }}\n"))
}

/// [`GPU_WGSL`] over points whose number is on the device (made there: GPU discovery's face
/// set, [`crate::visibility::quadtree::POINTS_WGSL`]): every point of the array, as many as
/// word 3 of the buffer at binding `count` (group 0) says; its words 0-2 are the per-point
/// passes' indirect dispatch.
pub fn gpu_wgsl_counted(count: u32) -> String {
    with_points(&format!(
        "{ALL}@group(0) @binding({count}) var<storage, read> point_args: array<u32>;\n\
         fn point_count() -> u32 {{ return point_args[3]; }}\n"
    ))
}

/// Every point of the array, through every face direction.
const ALL: &str = "fn point_slot(i: u32) -> vec2<u32> { return vec2<u32>(i, 0x3fu); }\n";

fn with_points(points: &str) -> String {
    format!("const CHUNK_BITS: u32 = {}u;\n{points}{GPU_WGSL}", mr_core::chunk::CHUNK_BITS)
}

/// A culling's set as the splat passes read it (`point_slot` of [`gpu_wgsl`]): a header
/// `[n, 0, 0, 0]`, then per kept chunk `[first, offset, len, directions]` (its points are the
/// passes' `first..first + len`, the array's `offset..offset + len`, splatted only through a
/// face of `directions`), and the number of points in the set.
pub fn culled_ranges(
    kept: impl IntoIterator<Item = (std::ops::Range<usize>, u32)>,
) -> (Vec<[u32; 4]>, u32) {
    let mut out = vec![[0; 4]];
    let mut first = 0u32;
    for (r, dirs) in kept {
        if r.is_empty() || dirs == 0 {
            continue;
        }
        out.push([first, r.start as u32, r.len() as u32, dirs]);
        first += r.len() as u32;
    }
    out[0][0] = out.len() as u32 - 1;
    (out, first)
}

/// The points' read in [`GPU_WGSL`] with one binding.
const POINT_READ: &str = "fn point_at(i: u32) -> Point { return points[i]; }\n";

/// `own` (the splat shader) reading its points over several bindings: `points` (the first,
/// `per` points) and one more at each of `bindings` (none: `own` as it is).
pub fn paged(own: &str, bindings: &[u32], per: u64) -> String {
    if bindings.is_empty() {
        return own.to_string();
    }
    assert!(own.contains(POINT_READ), "splat's gpu.wgsl: `point_at` changed");
    let decls: String = bindings.iter().enumerate().map(|(i, b)| format!("@group(0) @binding({b}) var<storage, read> points{}: array<Point>;\n", i + 1)).collect();
    let cases: String = (1..=bindings.len()).map(|p| format!("        case {p}u: {{ return points{p}[at]; }}\n")).collect();
    let read = format!("let page = i / {per}u;\n    let at = i - page * {per}u;\n    switch page {{\n{cases}        default: {{ return points[at]; }}\n    }}");
    own.replace(POINT_READ, &format!("{decls}{}", POINT_READ.replace("return points[i];", &format!("\n    {read}\n"))))
}

/// The entry points in dispatch order: clear (per pixel), the depth splats (per point, then
/// per large point), the id splats (the same), the resolve (per pixel).
pub const ENTRIES: [&str; 6] = [
    "clear",
    "splat_depth",
    "splat_big_depth",
    "splat_id",
    "splat_big_id",
    "shade",
];

/// Workgroups of the large points' passes (each takes every `BIG_GROUPS`-th large point).
pub const BIG_GROUPS: u32 = 1024;
