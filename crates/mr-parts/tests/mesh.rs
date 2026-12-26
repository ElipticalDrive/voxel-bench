//! Meshes with the voxels through the general model: spine-mesh (the spine, a mesh from an
//! input node asked by a triangle query, the two queries joined, nearest wins) on the GPU as on
//! the CPU; a mesh in front of, behind
//! and inside the voxels resolved by the nearest hit, pixel by pixel; a mesh moved through its
//! input between frames moving in the image; a mesh alone asked by the device's hardware ray
//! queries. These name no part: the structures do. Two crowded
//! meshes' queries joined: where the CPU and the GPU differ, the triangles are met, exactly, at
//! one distance.

use mr_testing::exact::{compare, met};
use mr_testing::unopened;
use mr_parts::{Fed, image::Image};
use mr_core::{BuiltStructure, Ray};
use mr_testing::{built, placed};

const SCREEN: [u32; 2] = [160, 100];
/// The material of the test's meshes, which the world (materials 1 to 5) never has.
const MESH: u32 = 7;

/// Structure `name`, its primary hits also given as output `hits`; `gpu`: its walk, join, rays and
/// shading in a unit on the GPU (the triangle query's open function compiled into them with
/// its state).
fn structure(name: &str, gpu: bool) -> BuiltStructure {
    let mut g = mr_testing::structure(name);
    if gpu {
        mr_testing::on_gpu(&mut g, |n| ["walk", "join", "prim", "shade"].contains(&n.id.as_str()));
    }
    mr_testing::show(&mut g, "hits", "prim.hits");
    g
}

/// The program of `g`, or `None` where its devices cannot be opened. Its world input, if any, fed the test world.
fn program(g: &BuiltStructure) -> Option<Fed> {
    match mr_testing::compile_feeding(g, &mr_parts::library(), Default::default()).map(mr_testing::fed) {
        Ok(p) => Some(p),
        Err(e) if unopened(&e) => {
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
        let element = p.input_element("mesh").unwrap().clone();
        p.set_input("mesh", &element, m.to_vec()).unwrap();
    }
    mr_parts::set_size(p, SCREEN).unwrap();
    let out = p.frame().unwrap_or_else(|e| panic!("{e:?}"));
    let image = mr_parts::images(&out, Some(SCREEN)).into_iter().find(|(n, _)| n == "image").unwrap().1;
    let hits = out.iter().find(|o| o.name == "hits").unwrap();
    (image, mr_testing::hits8(&hits.words, (SCREEN[0] * SCREEN[1]) as usize))
}

/// Two frames of structure `name` (the world arrives on the first) with `mesh` and the view's
/// fields `view`; `None` where its devices cannot be opened.
fn frames(name: &str, gpu: bool, mesh: &[u32], view: &[(&str, f64)]) -> Option<Vec<(Image, Vec<[u32; 8]>)>> {
    let mut p = program(&structure(name, gpu))?;
    for (field, v) in view {
        p.set_input_field("view", field, *v).unwrap();
    }
    Some((0..2).map(|_| frame(&mut p, Some(mesh))).collect())
}

const LOW: &[(&str, f64)] = &[("x", 30.0), ("y", 2.5), ("z", -6.0), ("ty", 6.0)];

/// The mesh structure's image on the GPU (the walk, the join, the rays and the shading there) is
/// the one it gives on the CPU, for the voxels alone and boxes in front of and behind the ball, two
/// views.
#[test]
fn the_mesh_structure_gives_the_same_image_on_cpu_and_gpu() {
    let meshes = [vec![], around([9.3, 10.2, 8.6], 1.7), around([23.4, 9.1, 24.2], 3.1)];
    for (m, mesh) in meshes.iter().enumerate() {
        for view in [&[][..], LOW] {
            let here = frames("spine-mesh", false, mesh, view).unwrap();
            let Some(there) = frames("spine-mesh", true, mesh, view) else { return };
            for (f, ((a, _), (b, _))) in there.iter().zip(&here).enumerate() {
                let share = a.matching(b);
                assert_eq!(share, 1.0, "mesh {m}, view {view:?}, frame {f}: {:.3} % equal", 100.0 * share);
            }
        }
    }
}

/// The mesh alone asked by the device's own ray queries, the rays and the shading there, gives the
/// image and the hits' cells, orientations and materials that every triangle tried on the CPU does,
/// for boxes near and far, two views; skipped only where no device offers such queries.
#[test]
fn a_mesh_met_by_hardware_ray_queries_gives_the_same_image() {
    let meshes = [around([9.3, 10.2, 8.6], 1.7), [around([23.4, 9.1, 24.2], 3.1), around([12.1, 5.3, 9.7], 2.3)].concat()];
    for (m, mesh) in meshes.iter().enumerate() {
        for view in [&[][..], LOW] {
            let Some(there) = frames("mesh tris=hardware_triangle_query prim.place=gpu shade.place=gpu", false, mesh, view) else { return };
            let here = frames("mesh", false, mesh, view).unwrap();
            for (f, ((a, hits), (b, known))) in there.iter().zip(&here).enumerate() {
                assert!(known.iter().any(|h| h[7] == MESH), "mesh {m}, view {view:?}: nothing met");
                let other = hits.iter().zip(known).filter(|(h, k)| h[1..] != k[1..]).count();
                assert_eq!((a.matching(b), other), (1.0, 0), "mesh {m}, view {view:?}, frame {f}: the image's share equal, the hits not");
            }
        }
    }
}

/// The structure's own mesh (one triangle given in its text) shows: its image differs from the
/// voxels alone.
#[test]
fn the_structures_own_triangle_shows() {
    let mut ours = program(&structure("spine-mesh", false)).unwrap();
    let (a, _) = frame(&mut ours, None);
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
            let Some(both) = frames("spine-mesh", gpu, mesh, &[]) else { return };
            let voxels = frames("spine-mesh", gpu, &[], &[]).unwrap();
            let alone = frames("mesh", gpu, mesh, &[]).unwrap();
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
        let Some(mut p) = program(&structure("spine-mesh", gpu)) else { return };
        let (first, _) = frame(&mut p, Some(&here));
        let (moved, _) = frame(&mut p, Some(&there));
        let (back, _) = frame(&mut p, Some(&here));
        let mut fresh = program(&structure("spine-mesh", gpu)).unwrap();
        let (expected, _) = frame(&mut fresh, Some(&there));
        assert!(first.matching(&moved) < 0.99, "gpu {gpu}: the mesh moved in the image");
        assert_eq!(moved.matching(&expected), 1.0, "gpu {gpu}: moved = placed there from the start");
        assert_eq!(back.matching(&first), 1.0, "gpu {gpu}: moved back");
    }
}

/// A box one cell thick at x = 20000, where `f32` places are 1/512 apart, seen from either side
/// (its face at 20000 from below, the one at 20001 from above): every pixel names the cell of the
/// box behind the face it sees, through a query and drawn into the screen. CPU and GPU.
#[test]
fn a_mesh_far_from_the_origin_is_hit_in_the_cell_behind_its_face() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let plate = cuboid([20000.0, -40.0, -40.0], [20001.0, 40.0, 40.0]);
    let mut wrong = vec![];
    for on_gpu in [false, true] {
        let g = built(|s| {
            let gpu = on_gpu.then(|| s.unit(&["gpu"]));
            let view = s.input("camera data").named("view");
            view.field("w", f64::from(SCREEN[0])).field("h", f64::from(SCREEN[1]));
            let mesh = s.input("triangles").named("mesh");
            let cam = s.node("pinhole_camera").named("cam");
            cam.read("view", view);
            let q = s.node("triangle_query").named("q");
            q.read("triangles", mesh);
            let asked = placed(s.node("primary").named("asked"), gpu);
            asked.read("query", q.out("query"));
            let drawn = placed(s.node("triangle_raster").named("drawn"), gpu);
            drawn.read("triangles", mesh);
            for n in [asked, drawn] {
                n.read("camera", cam.out("camera"));
                n.read("view", view);
            }
            s.output(asked.out("hits")).named("asked");
            s.output(drawn.out("hits")).named("drawn");
        });
        let Some(mut p) = program(&g) else { continue };
        let element = p.input_element("mesh").unwrap().clone();
        p.set_input("mesh", &element, plate.clone()).unwrap();
        for (eye, towards) in [(19990.0, 20000.0), (20011.0, 20001.0)] {
            for (field, v) in [("x", eye), ("y", 0.3), ("z", 0.3), ("tx", towards), ("ty", 0.3), ("tz", 0.3)] {
                p.set_input_field("view", field, v).unwrap();
            }
            let out = mr_testing::outputs_at(&mut p, SCREEN).unwrap_or_else(|e| panic!("{e}"));
            for name in ["asked", "drawn"] {
                let words = &out.iter().find(|o| o.name == name).unwrap().words;
                let hits = mr_testing::hits8(words, (SCREEN[0] * SCREEN[1]) as usize);
                let off = hits.iter().filter(|h| h[7] != MESH || h[1] != 20000).count();
                if off > 0 {
                    wrong.push(format!("{name}, gpu {on_gpu}, from x = {eye}: {off} of {} pixels", hits.len()));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "not hit in cell x = 20000: {wrong:#?}");
}

/// The rays of `query_probe` (its `seed`, 64x64, in the box of 12 cells, not aimed), as the
/// probe makes them.
fn rays(seed: u32) -> Vec<(Ray, f32)> {
    (0..64 * 64).map(|i| mr_parts::random::ray(i, seed, 12, false)).collect()
}

/// Two crowded meshes of squares of 1 to 4 cells, each asked by a triangle query, the two joined,
/// on the CPU and the GPU. Each API's join is the nearer of its own two hits, the first's of equal
/// ones, to the bit; each hit is of a triangle met nearest, exactly, at t within a few rounding
/// steps (a triangle met at `tmax` within them may be missed). Where the two APIs' joins differ, the triangles they hit are met at one distance:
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
    let structure = |gpu: bool, seed: u32| {
        built(|s| {
            let gpu = gpu.then(|| s.unit(&["gpu"]));
            let view = s.input("camera data").named("view").field("w", 64).field("h", 64);
            let q = [0, 1].map(|k| {
                let m = s.node("random_triangles").named(&format!("m{k}"));
                m.knob("count", 24).knob("touch", 1).knob("range", 2).knob("seed", f64::from(seed + 100 * k));
                let q = s.node("triangle_query").named(&format!("q{k}"));
                q.read("triangles", m.out("triangles"));
                s.output(m.out("triangles")).named(&format!("m{k}"));
                q
            });
            let j = placed(s.node("query_join").named("j"), gpu);
            j.read("first", q[0].out("query"));
            j.read("second", q[1].out("query"));
            for (n, q) in [q[0], q[1], j].into_iter().enumerate() {
                let p = placed(s.node("query_probe").named(&format!("p{n}")), gpu).knob("seed", f64::from(seed));
                p.read("query", q.out("query"));
                p.read("view", view);
                s.output(p.out("hits")).named(&format!("h{n}"));
            }
        })
    };
    let t_of = |h: &[u32; 8]| f32::from_bits(h[0]);
    // A hit's cell and material, as the measure of hits compares.
    let what = |h: &[u32; 8]| [h[1], h[2], h[3], h[7]];
    let (mut threes, mut tied, mut within, mut between) = (0, 0, 0, 0);
    for seed in 1..=40 {
        // Per API the meshes and the hits of the two and of their join.
        let run = |gpu| {
            let out = program(&structure(gpu, seed))?.frame().unwrap_or_else(|e| panic!("{e:?}"));
            let words = |n: &str| out.iter().find(|o| o.name == n).unwrap().words.clone();
            // An output holds every part its producer gives: the corners and material lead each
            // of its 24 triangles.
                        let lead = |c: &[u32]| <[u32; 10]>::try_from(&c[..10]).unwrap();
            let meshes = ["m0", "m1"].map(|n| words(n).chunks_exact(words(n).len() / 24).map(lead).collect::<Vec<_>>());
            Some((meshes, ["h0", "h1", "h2"].map(|n| mr_testing::hits8(&words(n), 64 * 64))))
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
                let best = all.iter().map(|a| a.0).reduce(|a, b| if compare(b.0, b.1, a.0, a.1).is_lt() { b } else { a })?;
                let nearest: Vec<_> = all.iter().filter(|((t, det), _)| compare(*t, *det, best.0, best.1).is_eq()).collect();
                Some((best, nearest.iter().map(|a| a.1).collect::<Vec<_>>(), nearest.iter().map(|a| a.0.1).collect::<Vec<_>>()))
            });
            let one = matches!(&near, [Some(a), Some(b)] if compare(a.0.0, a.0.1, b.0.0, b.0.1).is_eq());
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
                    let exact = (at.0 as f64 / at.1 as f64) as f32;
                    // Met at `tmax` within rounding: kept or not as the computed t rounds.
                    if h[7] == 0 && mr_core::math::rounding_steps(exact, ray.1) <= 4 {
                        continue;
                    }
                    let steps = mr_core::math::rounding_steps(t_of(h), exact);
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
                let dets: Vec<f64> = near.iter().flatten().flat_map(|n| n.2.iter().map(|&d| d as f64)).collect();
                let alike = |a: f64, b: f64| (a / b).log2().fract() == 0.0;
                assert!(dets.iter().any(|&d| !alike(d, dets[0])), "seed {seed}, ray {i}: t rounds alike, {dets:?}");
            }
        }
    }
    println!("{threes} triangles with a side of 3; {tied} rays meet both meshes at one distance; joins differ on {within} within a mesh, {between} between them");
    assert!(threes > 0 && tied > 0);
}
