//! Shipped graphs checked against their reference graph by declared facts
//! (`mr_testing::reference_of`), where the plain reference renderer's ends are not theirs: on one
//! world, the one feeding pictures whose pictures hold the most words at its default settings
//! (the first such in the library's order), each graph reading pictures (on the CPU, fed the reference's camera, and on the GPU, by its
//! own) gives every frame the image of the reference graph reading pictures, every pixel within
//! the rounding bound its components state for their devices (`mr_testing::rounding_bound`; none stated: exact), with the check on.
//! One world, not every one: each world's own tests check what it feeds (its `tests.rs`;
//! world_pictures.rs: a picture for each material in use), so a new world adds no run here.
use mr_testing::{as_reference_at, graph, reference_of, rounding_bound, shipped, with_the_camera_of};

const SIZE: [u32; 2] = [64, 40];
const FRAMES: usize = 3;
const PICTURES: &str = "pictures";

#[test]
fn graphs_reading_pictures_give_their_references_image() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let reads = |g: &mr_core::Graph| mr_testing::reads_part(&lib, g, PICTURES);
    let reference = |c: &str| lib.component(c).and_then(|c| mr_core::meta::meaning(&lib, &c)) == Some(mr_core::Meaning::Reference);
    let pipelines: Vec<_> = shipped().into_iter().filter(|(_, g)| reads(g) && !g.nodes.iter().all(|n| reference(&n.component))).collect();
    let on_gpu = |g: &mr_core::Graph| !g.topology.units.is_empty();
    assert!(pipelines.iter().any(|p| on_gpu(&p.1)) && pipelines.iter().any(|p| !on_gpu(&p.1)), "{:?}", pipelines.iter().map(|p| &p.0).collect::<Vec<_>>());
    let ty = mr_core::input::stored_type(&lib, PICTURES).expect("pictures").ty;
    let words = |w: &mr_parts::World| {
        let defaults: Vec<f64> = w.settings.iter().map(|s| s.1).collect();
        w.member_of(ty).map(|f| f(&defaults)().len())
    };
    let world = mr_parts::worlds().into_iter().filter_map(|(n, w)| words(&w).map(|k| (n, k))).rev().max_by_key(|w| w.1).map(|w| w.0).expect("no world feeds pictures");
    let mut ran = 0;
    let mut failed = vec![];
    for (name, g) in &pipelines {
        let (r_name, r) = match reference_of(name, g) {
            Ok(r) => r,
            Err(e) => {
                failed.push(format!("{e} (on {world})"));
                continue;
            }
        };
        let device = if on_gpu(g) { "gpu" } else { "cpu" };
        // Both fed the reference's camera: what is compared is the technique, within the bound
        // its own components state given equal inputs. On the GPU the graph keeps its own: a
        // reference has scalar code alone, and a unit calls the camera in its own API.
        let fed = if on_gpu(g) { g.clone() } else { with_the_camera_of(&graph(name), &r) };
        match as_reference_at(&fed, &r, world, &[], SIZE, FRAMES, rounding_bound(&lib, &fed)) {
            None => eprintln!("SKIPPED: {name}: its devices cannot be opened here"),
            Some(Ok(())) => ran += 1,
            Some(Err(e)) => {
                let head = e.lines().next().unwrap_or_default().to_string();
                eprintln!("{name} against {r_name} on {world} ({device}): {e}");
                failed.push(format!("{name} against {r_name} on {world} ({device}): {head}"));
            }
        }
    }
    println!("{ran} of {} graphs reading pictures ran on {world}", pipelines.len());
    assert!(failed.is_empty(), "{} failed:\n{}", failed.len(), failed.join("\n"));
    assert!(ran >= 1, "none ran");
}
