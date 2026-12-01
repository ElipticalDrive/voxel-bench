//! Meshes with the voxels through the general model: spine-mesh.graph (the spine, a mesh from an
//! input node asked by a triangle query, the two queries joined, nearest wins) against its
//! reference graph of reference components, on the CPU and the GPU; a mesh in front of, behind
//! and inside the voxels resolved by the nearest hit, pixel by pixel; a mesh moved through its
//! input between frames moving in the image. Names no part: the graphs do.
use std::fs;

use mr_parts::{Fed, image::Image};
use mr_core::{Graph, Program};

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
        p.set_input("mesh", m.to_vec()).unwrap();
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
