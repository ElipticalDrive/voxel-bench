//! A triangle query decides its edges exactly: rays aimed through the edges and corners of
//! touching meshes (cells' contacts) with their other coordinates off any grid, on every API,
//! each hit or miss what exact arithmetic gives, at t within rounding steps (a triangle met at
//! `tmax` within them may be missed, as the computed t rounds). Rounded barycentric coordinates
//! put such points outside (before: 7 rays of 12288 on the CPU, 11 on the GPU).
use mr_core::Graph;
use mr_testing::exact::{compare, met};

const SIZE: [u32; 2] = [32, 32];

/// A frame's seed, mesh (ten words a triangle) and hits (eight words each).
type Frame = (u32, Vec<[u32; 10]>, Vec<[u32; 8]>);

/// Seeds 1 to 3, four frames each, of a touching mesh asked by the triangle query along the
/// probe's aimed rays: the meshes and the hits, by frame; `None` where the device does not open.
fn run(gpu: bool) -> Option<Vec<Frame>> {
    let mut out = vec![];
    for seed in 1..=3 {
        let (kernel, on) = if gpu { ("kernel gpu = gpu\n", " in gpu") } else { ("", "") };
        let text = format!(
            "{kernel}input view : camera data w={} h={}\nnode m = random_triangles count=24 touch=1 seed={seed}\n\
             node q = triangle_query\nedge m.triangles -> q.triangles\noutput m = m.triangles\n\
             node p = query_probe{on} aim=1 seed={seed}\n\
             edge q.query -> p.query\nedge view -> p.view\noutput h = p.hits\n",
            SIZE[0], SIZE[1]
        );
        let g = Graph::parse(&text).unwrap();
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
