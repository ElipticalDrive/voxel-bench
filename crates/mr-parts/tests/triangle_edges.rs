//! A triangle query decides its edges exactly: rays aimed through the edges and corners of
//! touching meshes (cells' contacts) with their other coordinates off any grid, on every API,
//! each hit or miss what exact arithmetic gives, at t within rounding steps (a triangle met at
//! `tmax` within them may be missed, as the computed t rounds). Rounded barycentric coordinates
//! put such points outside (before: 7 rays of 12288 on the CPU, 11 on the GPU).
use mr_testing::exact::{compare, met};
use mr_testing::{built, placed};

const SIZE: [u32; 2] = [32, 32];

/// A frame's seed, mesh (ten words a triangle) and hits (eight words each).
type Frame = (u32, Vec<[u32; 10]>, Vec<[u32; 8]>);

/// Seeds 1 to 3, four frames each, of a touching mesh asked by the triangle query along the
/// probe's aimed rays: the meshes and the hits, by frame; `None` where the device does not open.
fn run(gpu: bool) -> Option<Vec<Frame>> {
    let mut out = vec![];
    for seed in 1..=3u32 {
        let g = built(|s| {
            let gpu = gpu.then(|| s.kernel(&["gpu"]));
            let view = s.input("camera data").named("view");
            view.field("w", f64::from(SIZE[0])).field("h", f64::from(SIZE[1]));
            let m = s.node("random_triangles").named("m");
            m.knob("count", 24).knob("touch", 1).knob("seed", f64::from(seed));
            let q = s.node("triangle_query").named("q");
            q.read("triangles", m.out("triangles"));
            s.output(m.out("triangles")).named("m");
            let p = placed(s.node("query_probe").named("p"), gpu).knob("aim", 1).knob("seed", f64::from(seed));
            p.read("query", q.out("query"));
            p.read("view", view);
            s.output(p.out("hits")).named("h");
        });
        let p = match mr_testing::compile_feeding(&g, &mr_parts::library(), Default::default()) {
            Err(e) if mr_testing::unopened(&e) => return None,
            made => made,
        };
        let mut p = mr_testing::fed(p.unwrap_or_else(|e| panic!("{e:?}")));
        for _ in 0..4 {
            let frame = mr_testing::outputs_at(&mut p, SIZE).unwrap_or_else(|e| panic!("{e}"));
            let words = |n: &str| frame.iter().find(|o| o.name == n).unwrap().words.clone();
            let (mesh, hits) = (words("m"), words("h"));
            // An output holds every part its producer gives: the corners and material lead each
            // of its 24 triangles.
                        let mesh = mesh.chunks_exact(mesh.len() / 24).map(|c| <[u32; 10]>::try_from(&c[..10]).unwrap()).collect();
            out.push((seed, mesh, mr_testing::hits8(&hits, (SIZE[0] * SIZE[1]) as usize)));
        }
    }
    Some(out)
}

#[test]
fn every_hit_and_miss_through_edges_and_corners_is_exact_on_every_api() {
    for gpu in [false, true] {
        let Some(frames) = run(gpu) else { continue };
        let mut wrong = vec![];
        for (seed, mesh, hits) in frames {
            for (i, h) in hits.iter().enumerate() {
                let ray = mr_parts::random::ray(i as u32, seed, 12, true);
                let nearer = |a: (i128, i128), b: (i128, i128)| {
                    if compare(b.0, b.1, a.0, a.1).is_lt() { b } else { a }
                };
                let near = mesh.iter().filter_map(|t| met(&ray, t)).reduce(nearer);
                let exact = near.map(|(t, det)| (t as f64 / det as f64) as f32);
                let got = (h[7] != 0).then(|| f32::from_bits(h[0]));
                let steps = |a: f32, b: f32| mr_core::math::rounding_steps(a, b) <= 4;
                let fine = match (got, exact) {
                    (Some(a), Some(b)) => steps(a, b),
                    (None, None) => true,
                    (None, Some(b)) => steps(b, ray.1),
                    (Some(_), None) => false,
                };
                if !fine {
                    wrong.push(format!("seed {seed} ray {i} {ray:?}: t {got:?}, exactly {exact:?}"))
                }
            }
        }
        assert!(wrong.is_empty(), "gpu {gpu}: {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}
