//! Meshes with the voxels through the general model: spine-mesh.graph (the spine, a mesh from an
//! input node asked by a triangle query, the two queries joined, nearest wins) against its
//! reference graph of reference components, on the CPU and the GPU; a mesh in front of, behind
//! and inside the voxels resolved by the nearest hit, pixel by pixel; a mesh moved through its
//! input between frames moving in the image. These name no part: the graphs do. Two crowded
//! meshes' queries joined: where the CPU and the GPU differ, the triangles are met, exactly, at
//! one distance.
use std::fs;

use mr_parts::{Fed, image::Image};
use mr_core::{Graph, InputElement, Program};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: [u32; 2] = [160, 100];
/// The material of the test's meshes, which the world (materials 1 to 5) never has.
const MESH: u32 = 7;

/// Graph `name`, its primary hits also given as output `hits`; `gpu`: its walk, join, rays and
/// shading in a kernel on the GPU (the triangle query's open function compiled into them with
/// its state).
fn graph(name: &str, gpu: bool) -> Graph {
    let mut text = fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap();
    if gpu {
        let on: Vec<String> = text
            .lines()
            .map(|l| match l.split_whitespace().nth(1) {
                Some("walk" | "join" | "prim" | "shade") if l.starts_with("node ") => format!("{l} in gpu"),
                _ => l.to_string(),
            })
            .collect();
        text = format!("kernel gpu = gpu\n{}\n", on.join("\n"));
    }
    text.push_str("output hits = prim.hits\n");
    Graph::parse(&text).unwrap()
}

/// The program of `g`, or `None` where its devices cannot be opened. Its world input, if any, fed the test world.
fn program(g: &Graph) -> Option<Fed> {
    match Program::compile(g, &mr_parts::library()).map(Fed::new) {
        Ok(p) => Some(p),
        Err(e) if e.iter().all(|e| e.reason.contains("cannot be opened")) => {
            eprintln!("SKIPPED: {e:?}");
            None
        }
        Err(e) => panic!("{e:?}"),
    }
}

/// The words of a box's twelve triangles, corners `lo` to `hi`, of material [`MESH`]: the
/// stored form of a mesh, ten words a triangle (three corners x y z, the material).
fn cuboid(lo: [f32; 3], hi: [f32; 3]) -> Vec<u32> {
    let corner = |i: usize| [0, 1, 2].map(|a| if i >> a & 1 == 1 { hi[a] } else { lo[a] });
    // Each face as two triangles of its four corners (by index bits x, y, z).
    let faces = [[0, 2, 6, 4], [1, 3, 7, 5], [0, 1, 5, 4], [2, 3, 7, 6], [0, 1, 3, 2], [4, 5, 7, 6]];
    let mut out = vec![];
    for f in faces {
        for tri in [[f[0], f[1], f[2]], [f[0], f[2], f[3]]] {
            out.extend(tri.iter().flat_map(|&i| corner(i)).map(f32::to_bits));
            out.push(MESH);
        }
    }
    out
}

/// A box around `centre`, `r` each side.
fn around(centre: [f32; 3], r: f32) -> Vec<u32> {
    cuboid(centre.map(|c| c - r), centre.map(|c| c + r))
}

/// One frame of `p` with its mesh set to `mesh`: the image and the hits (eight words each:
/// t, cell, normal, material).
fn frame(p: &mut Fed, mesh: Option<&[u32]>) -> (Image, Vec<[u32; 8]>) {
    if let Some(m) = mesh {
        p.set_input("mesh", &InputElement::of("Arc<Vec<Triangle>>", &[]), m.to_vec()).unwrap();
    }
    mr_parts::set_size(p, SCREEN).unwrap();
    let out = p.frame().unwrap_or_else(|e| panic!("{e:?}"));
    let image = mr_parts::images(&out, Some(SCREEN)).into_iter().find(|(n, _)| n == "image").unwrap().1;
    let hits = out.iter().find(|o| o.name == "hits").unwrap();
    (image, hits.words.as_chunks::<8>().0.to_vec())
}

/// Two frames of graph `name` (the world arrives on the first) with `mesh` and the view's
/// fields `view`; `None` where its devices cannot be opened.
fn frames(name: &str, gpu: bool, mesh: &[u32], view: &[(&str, f64)]) -> Option<Vec<(Image, Vec<[u32; 8]>)>> {
    let mut p = program(&graph(name, gpu))?;
    for (field, v) in view {
        p.set_input_field("view", field, *v).unwrap();
    }
    Some((0..2).map(|_| frame(&mut p, Some(mesh))).collect())
}

const LOW: &[(&str, f64)] = &[("x", 30.0), ("y", 2.5), ("z", -6.0), ("ty", 6.0)];

/// The mesh graph's image equals its reference graph's (the walk, the triangle query, the join,
/// rays and shading all references), on the CPU and the GPU, for the triangle the graph gives,
/// boxes in front of and behind the ball, two views.
#[test]
fn the_mesh_graph_equals_its_reference_on_cpu_and_gpu() {
    let given: Vec<u32> = vec![];
    let meshes = [given, around([9.3, 10.2, 8.6], 1.7), around([23.4, 9.1, 24.2], 3.1)];
    for (m, mesh) in meshes.iter().enumerate() {
        for view in [&[][..], LOW] {
            // An empty mesh set by the caller leaves the graph's own triangle out: the voxels only.
            let reference = frames("spine-mesh-reference.graph", false, mesh, view).unwrap();
            for gpu in [false, true] {
                let Some(ours) = frames("spine-mesh.graph", gpu, mesh, view) else { continue };
                for (f, ((a, _), (b, _))) in ours.iter().zip(&reference).enumerate() {
                    let share = a.matching(b);
                    assert_eq!(share, 1.0, "mesh {m}, view {view:?}, gpu {gpu}, frame {f}: {:.3} % equal", 100.0 * share);
                }
            }
        }
    }
}

/// The graph's own mesh (one triangle given in its text) shows: its image differs from the
/// voxels alone and equals the reference's.
#[test]
fn the_graphs_own_triangle_shows() {
    let mut ours = program(&graph("spine-mesh.graph", false)).unwrap();
    let mut reference = program(&graph("spine-mesh-reference.graph", false)).unwrap();
    let (a, _) = frame(&mut ours, None);
    let (b, _) = frame(&mut reference, None);
    assert_eq!(a.matching(&b), 1.0);
    let (voxels, _) = frame(&mut ours, Some(&[]));
    assert!(a.matching(&voxels) < 0.99, "the triangle covers some pixels");
}

/// A box in front of the ball, one behind it and one inside it: every pixel's hit with the mesh
/// is the nearer of the voxels' alone and the mesh's alone (the voxels' when equally near): in
/// front the mesh shows, behind it shows only where the ball does not hide it, inside not at
/// all. CPU and GPU.
#[test]
fn a_mesh_in_front_behind_or_inside_resolves_by_nearest_hit() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let cases = [("in front", around([3.3, 14.6, 2.8], 1.1)), ("behind", around([23.4, 9.1, 24.2], 3.1)), ("inside", around([16.2, 9.3, 15.8], 2.1))];
    for gpu in [false, true] {
        for (what, mesh) in &cases {
            let Some(both) = frames("spine-mesh.graph", gpu, mesh, &[]) else { return };
            let voxels = frames("spine-mesh.graph", gpu, &[], &[]).unwrap();
            let alone = frames("mesh.graph", gpu, mesh, &[]).unwrap();
            let (both, voxels, alone) = (&both[1].1, &voxels[1].1, &alone[1].1);
            let t = |h: &[u32; 8]| f32::from_bits(h[0]);
            for (i, ((b, v), m)) in both.iter().zip(voxels).zip(alone).enumerate() {
                let nearer = if m[7] != 0 && (v[7] == 0 || t(m) < t(v)) { m } else { v };
                assert_eq!(b, nearer, "{what}, gpu {gpu}, pixel {i}: voxels {v:?}, mesh {m:?}");
            }
            // Pixels where both are hit: the mesh nearer, the voxels nearer.
            let met = || both.iter().zip(voxels).zip(alone).filter(|((_, v), m)| v[7] != 0 && m[7] != 0);
            let front = met().filter(|((b, _), _)| b[7] == MESH).count();
            let hidden = met().filter(|((b, _), _)| b[7] != MESH).count();
            let shown = both.iter().filter(|h| h[7] == MESH).count();
            let whole = alone.iter().filter(|h| h[7] == MESH).count();
            assert!(whole > 0, "{what}: the mesh alone is seen");
            let ok = match *what {
                "in front" => front > 0 && hidden == 0,
                "behind" => hidden > 0 && shown < whole,
                _ => shown == 0 && hidden == whole,
            };
            assert!(ok, "{what}, gpu {gpu}: before voxels {front}, behind voxels {hidden}, shown {shown} of {whole}");
        }
    }
}

/// Moving the mesh through its input between frames moves it in the image: the frame after
/// the move equals a fresh program's with the mesh there, and moving it back gives the first
/// image again. CPU and GPU.
#[test]
fn moving_the_mesh_through_its_input_moves_it_in_the_image() {
    let (here, there) = (around([9.3, 10.2, 8.6], 1.7), around([11.8, 10.2, 7.1], 1.7));
    for gpu in [false, true] {
        let Some(mut p) = program(&graph("spine-mesh.graph", gpu)) else { return };
        let (first, _) = frame(&mut p, Some(&here));
        let (moved, _) = frame(&mut p, Some(&there));
        let (back, _) = frame(&mut p, Some(&here));
        let mut fresh = program(&graph("spine-mesh.graph", gpu)).unwrap();
        let (expected, _) = frame(&mut fresh, Some(&there));
        assert!(first.matching(&moved) < 0.99, "gpu {gpu}: the mesh moved in the image");
        assert_eq!(moved.matching(&expected), 1.0, "gpu {gpu}: moved = placed there from the start");
        assert_eq!(back.matching(&first), 1.0, "gpu {gpu}: moved back");
    }
}

/// The rays of `query_probe` (its `seed`, 64x64, in the box of 12 cells, not aimed): origin,
/// direction, `tmax`.
fn rays(seed: u32) -> Vec<([f64; 3], [f64; 3], f64)> {
    let hash = |mut x: u32| {
        x ^= x >> 16;
        x = x.wrapping_mul(0x7feb_352d);
        x ^= x >> 15;
        x = x.wrapping_mul(0x846c_a68b);
        x ^ x >> 16
    };
    let ray = |i: u32| {
        let r = |k: u32| hash(hash(seed) ^ (8 * i + k));
        let point = |k: u32| [0, 1, 2].map(|a| f64::from(r(k + a) % 1536) / 64.0 - 12.0);
        let (origin, target) = (point(0), point(3));
        let mut dir = [0, 1, 2].map(|a| target[a] - origin[a]);
        if r(6).is_multiple_of(8) {
            dir[(r(6) / 8 % 3) as usize] = 0.0;
        }
        if dir == [0.0; 3] {
            dir[1] = 1.0;
        }
        let tmax = if r(7).is_multiple_of(4) { f64::from(r(7) / 4 % 768) / 64.0 } else { 1000.0 };
        (origin, dir, tmax)
    };
    (0..64 * 64).map(ray).collect()
}

/// Where the ray meets the triangle (ten words), as a numerator and a denominator above 0: exact,
/// its numbers being whole 64ths of few digits. Edges included, its plane not.
fn met((o, d, tmax): &([f64; 3], [f64; 3], f64), tri: &[u32; 10]) -> Option<(f64, f64)> {
    let corner = |c: usize| [0, 1, 2].map(|a| f64::from(f32::from_bits(tri[3 * c + a])));
    let sub = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|k| a[k] - b[k]);
    let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (e1, e2, s) = (sub(corner(1), corner(0)), sub(corner(2), corner(0)), sub(*o, corner(0)));
    let (p, q) = (cross(*d, e2), cross(s, e1));
    let det = dot(e1, p);
    let side = det.signum();
    let (u, v, t, det) = (dot(s, p) * side, dot(*d, q) * side, dot(e2, q) * side, det.abs());
    (det > 0.0 && u >= 0.0 && v >= 0.0 && u + v <= det && t >= 0.0 && t <= tmax * det).then_some((t, det))
}

/// Two crowded meshes of squares of 1 to 4 cells, each asked by a triangle query, the two joined,
/// on the CPU and the GPU. Each API's join is the nearer of its own two hits, the first's of equal
/// ones, to the bit; each hit is of a triangle met nearest, exactly, at t within a few rounding
/// steps. Where the two APIs' joins differ, the triangles they hit are met at one distance:
/// t is `dot * (1 / det)` in `f32`, rounded otherwise on the device, and alike for both triangles
/// only where one's determinant is a power of two times the other's: not of a side of 3 cells and
/// one of 1, 2 or 4 in a plane, nor of any two planes. Within one mesh that is the triangle
/// query's stated overlap `any`; between the meshes the join decides the two t it is given as it
/// states. So sides of 3 are no region to check the join's tie in: where the reference is given
/// one t twice, the device is not.
#[test]
fn joined_meshes_differ_between_apis_only_where_their_triangles_are_met_at_one_distance() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let text = |gpu: bool, seed: u32| {
        let on = if gpu { " in gpu" } else { "" };
        let mut t = if gpu { "kernel gpu = gpu\n" } else { "" }.to_string() + "input view : View w=64 h=64\n";
        for k in 0..2 {
            t += &format!("node m{k} = random_triangles touch=1 range=2 seed={}\nnode q{k} = triangle_query\n", seed + 100 * k);
            t += &format!("edge m{k}.triangles -> q{k}.triangles\noutput m{k} = m{k}.triangles\n");
        }
        t += &format!("node j = query_join{on}\nedge q0.query -> j.first\nedge q1.query -> j.second\n");
        for (n, q) in ["q0", "q1", "j"].iter().enumerate() {
            t += &format!("node p{n} = query_probe{on} seed={seed}\nedge {q}.query -> p{n}.query\nedge view -> p{n}.view\noutput h{n} = p{n}.hits\n");
        }
        Graph::parse(&t).unwrap()
    };
    let t_of = |h: &[u32; 8]| f32::from_bits(h[0]);
    // A hit's cell and material, as the measure of hits compares.
    let what = |h: &[u32; 8]| [h[1], h[2], h[3], h[7]];
    let (mut threes, mut tied, mut within, mut between) = (0, 0, 0, 0);
    for seed in 1..=40 {
        // Per API the meshes and the hits of the two and of their join.
        let run = |gpu| {
            let out = program(&text(gpu, seed))?.frame().unwrap_or_else(|e| panic!("{e:?}"));
            let words = |n: &str| out.iter().find(|o| o.name == n).unwrap().words.clone();
            let meshes = ["m0", "m1"].map(|n| words(n).as_chunks::<10>().0.to_vec());
            Some((meshes, ["h0", "h1", "h2"].map(|n| words(n).as_chunks::<8>().0.to_vec())))
        };
        let (meshes, cpu) = run(false).unwrap();
        let gpu = run(true);
        if let Some((m, _)) = &gpu {
            assert_eq!(*m, meshes);
        }
        let three = |t: &[u32; 10]| (0..3).any(|a| (f32::from_bits(t[3 + a]) - f32::from_bits(t[a])).abs() == 3.0);
        threes += meshes.iter().flatten().filter(|t| three(t)).count();
        for (i, ray) in rays(seed).iter().enumerate() {
            // Where each mesh's nearest triangles are met, their materials and determinants.
            let near = [0, 1].map(|m| {
                let all: Vec<_> = meshes[m].iter().filter_map(|t| Some((met(ray, t)?, t[9]))).collect();
                let best = all.iter().map(|a| a.0).reduce(|a, b| if b.0 * a.1 < a.0 * b.1 { b } else { a })?;
                let nearest: Vec<_> = all.iter().filter(|((t, det), _)| t * best.1 == best.0 * det).collect();
                Some((best, nearest.iter().map(|a| a.1).collect::<Vec<_>>(), nearest.iter().map(|a| a.0.1).collect::<Vec<_>>()))
            });
            let one = matches!(&near, [Some(a), Some(b)] if a.0.0 * b.0.1 == b.0.0 * a.0.1);
            tied += usize::from(one);
            for hits in std::iter::once(&cpu).chain(gpu.iter().map(|g| &g.1)) {
                let [a, b, j] = [0, 1, 2].map(|n| hits[n][i]);
                let second = b[7] != 0 && (a[7] == 0 || t_of(&b) < t_of(&a));
                assert_eq!(j, if second { b } else { a }, "seed {seed}, ray {i}");
                for (h, near) in [a, b].iter().zip(&near) {
                    let Some((at, materials, _)) = near else {
                        assert_eq!(h[7], 0, "seed {seed}, ray {i}: {:?}", t_of(h));
                        continue;
                    };
                    let steps = mr_core::math::rounding_steps(t_of(h), (at.0 / at.1) as f32);
                    assert!(materials.contains(&h[7]) && steps <= 4, "seed {seed}, ray {i}: {h:?}, {steps} steps, of {materials:?}");
                }
            }
            let Some((_, gpu)) = &gpu else { continue };
            if what(&cpu[2][i]) == what(&gpu[2][i]) {
                continue;
            }
            let mesh = |hits: &[Vec<[u32; 8]>; 3]| usize::from(hits[2][i] != hits[0][i]);
            let (c, g) = (mesh(&cpu), mesh(gpu));
            assert_eq!(cpu[2][i][1..4], gpu[2][i][1..4], "seed {seed}, ray {i}: another cell");
            if c == g {
                within += 1;
                assert!(near[c].as_ref().unwrap().1.len() > 1, "seed {seed}, ray {i}: one triangle");
            } else {
                between += 1;
                assert!(one, "seed {seed}, ray {i}: met at two distances");
                let dets: Vec<f64> = near.iter().flatten().flat_map(|n| n.2.clone()).collect();
                let alike = |a: f64, b: f64| (a / b).log2().fract() == 0.0;
                assert!(dets.iter().any(|&d| !alike(d, dets[0])), "seed {seed}, ray {i}: t rounds alike, {dets:?}");
            }
        }
    }
    println!("{threes} triangles with a side of 3; {tied} rays meet both meshes at one distance; joins differ on {within} within a mesh, {between} between them");
    assert!(threes > 0 && tied > 0);
}
