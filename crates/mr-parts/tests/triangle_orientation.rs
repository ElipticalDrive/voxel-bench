//! Why a triangle's orientation differs between APIs by many rounding steps of a component: one
//! triangle with its corners off any grid, one ray from the eye at its middle, through the
//! triangle query and primary rays on the CPU and the GPU. The normal's component near 0 is the
//! difference of two nearly equal products (26.3376 - 26.3315); the CPU rounds each product
//! (Rust never fuses), a device may fuse one product into the subtraction (WGSL code is compiled
//! with contraction allowed), rounding once. Both are within rounding steps of the products, so
//! within 2^-23 (a step of 1) of the exact orientation here, yet thousands of the small
//! component's own steps apart.
use mr_core::math::rounding_steps;
use mr_core::{Builds, Graph, Options, Program};
use mr_parts::Fed;

const TRI: [[f32; 3]; 3] = [
    [-2.778_094_3, 6.880_267, -0.090_505_6],
    [-3.964_002_6, 1.377_248_8, -7.832_108_5],
    [-1.544_271_5, 3.478_973_4, -4.876_525],
];

/// The eye 12 cells off the triangle's middle, one pixel looking at it; `gpu`: the rays and the
/// query's open function on the GPU.
fn graph(gpu: bool) -> String {
    let c = TRI;
    let m = [0, 1, 2].map(|a| (c[0][a] + c[1][a] + c[2][a]) / 3.0);
    let eye = [m[0] - 12.0, m[1] + 1.0, m[2] + 0.5];
    let (kernel, at) = if gpu { ("kernel gpu = gpu\n", " in gpu") } else { ("", "") };
    let corners: Vec<String> = ["a", "b", "c"].iter().zip(c).flat_map(|(n, p)| ["x", "y", "z"].iter().zip(p).map(move |(a, v)| format!("{n}{a}={v:?}"))).collect();
    format!(
        "{kernel}input view : View w=1 h=1 x={:?} y={:?} z={:?} tx={:?} ty={:?} tz={:?}\n\
         input mesh : Arc<Vec<Triangle>> {} material=6\n\
         node cam = pinhole_camera\nedge view -> cam.view\nnode tris = triangle_query\nnode prim = primary{at}\n\
         edge mesh -> tris.triangles\nedge cam.camera -> prim.camera\nedge tris.query -> prim.query\n\
         edge view -> prim.view\noutput hits = prim.hits\n",
        eye[0], eye[1], eye[2], m[0], m[1], m[2], corners.join(" ")
    )
}

/// The hit's orientation; `None` where the device does not open here.
fn orientation(gpu: bool) -> Option<[f32; 3]> {
    let g = Graph::parse(&graph(gpu)).unwrap();
    let p = match Program::compile_with(&g, &mr_parts::library(), Options { builds: Builds::Wait, ..Options::default() }) {
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => return None,
        Err(e) => panic!("{}", e.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")),
        Ok(p) => p,
    };
    let mut p = Fed::new(p);
    mr_parts::set_size(&mut p.program, [1, 1]).unwrap();
    let out = p.frame().unwrap_or_else(|e| panic!("{e}"));
    let w = &out.iter().find(|o| o.name == "hits").unwrap().words;
    assert_eq!(w[7], 6, "gpu {gpu}: the triangle is met");
    Some([w[4], w[5], w[6]].map(f32::from_bits))
}

#[test]
fn a_fused_product_moves_a_small_component_by_thousands_of_its_steps() {
    let c = TRI;
    let e = |i: usize| [0, 1, 2].map(|a| c[i][a] - c[0][a]);
    let (e1, e2) = (e(1), e(2));
    // The edges are exact in f32; the normal's x component, and its length, as the CPU has it.
    let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    // The rays meet it from behind the normal: the orientation is -n / |n|.
    let rounded = -n[0] / l;
    let fused = [e1[1].mul_add(e2[2], -(e1[2] * e2[1])), (-e1[2]).mul_add(e2[1], e1[1] * e2[2])].map(|x| -x / l);
    // The exact x, in f64 from the same corners.
    let d = |i: usize, a: usize| f64::from(c[i][a]) - f64::from(c[0][a]);
    let n64 = [d(1, 1) * d(2, 2) - d(1, 2) * d(2, 1), d(1, 2) * d(2, 0) - d(1, 0) * d(2, 2), d(1, 0) * d(2, 1) - d(1, 1) * d(2, 0)];
    let exact = -n64[0] / n64.iter().map(|x| x * x).sum::<f64>().sqrt();
    let cpu = orientation(false).unwrap();
    assert_eq!(cpu[0], rounded, "the CPU rounds each product");
    // Far apart in the component's steps, each within 2^-23 (a step of 1) of the exact value.
    assert!(fused.iter().all(|&f| rounding_steps(f, rounded) > 1000), "{fused:?} {rounded}");
    for x in fused.iter().chain([&rounded]) {
        assert!((f64::from(*x) - exact).abs() < f64::from(f32::EPSILON), "{x} vs {exact}");
    }
    let Some(gpu) = orientation(true) else { return };
    // The device fuses one product or none; its division and square root may round otherwise.
    let near = fused.iter().chain([&rounded]).map(|&x| rounding_steps(gpu[0], x)).min().unwrap();
    println!("cpu {cpu:?}, gpu {gpu:?}; x exact {exact:e}, rounded {rounded:e}, fused {fused:?}");
    assert!(near <= 2, "gpu {gpu:?}: x neither rounded {rounded} nor fused {fused:?}");
}
