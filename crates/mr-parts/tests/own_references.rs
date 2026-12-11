//! Shipped graphs checked against the shipped reference graph with their ends, where the plain
//! reference renderer's are not theirs, as a user names one: on each world feeding pictures,
//! each graph reading pictures (on the CPU and on the GPU) gives every frame the image of the
//! reference graph reading pictures, every pixel within the rounding bound its components state
//! for their devices (`mr_testing::rounding_bound`; none stated: exact), with the check on.
use mr_testing::{as_reference, references_at_the_ends_of, shipped};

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
    let on_gpu = |g: &mr_core::Graph| !g.kernels.is_empty();
    assert!(pipelines.iter().any(|p| on_gpu(&p.1)) && pipelines.iter().any(|p| !on_gpu(&p.1)), "{:?}", pipelines.iter().map(|p| &p.0).collect::<Vec<_>>());
    let ty = mr_core::input::stored_type(&lib, PICTURES).expect("pictures").ty;
    let worlds: Vec<&str> = mr_parts::worlds().into_iter().filter(|w| w.1.member_of(ty).is_some()).map(|w| w.0).collect();
    assert!(!worlds.is_empty(), "no world feeds pictures");
    let mut ran = 0;
    let mut failed = vec![];
    for ((name, g), world) in pipelines.iter().flat_map(|p| worlds.iter().map(move |w| (p, *w))) {
        let references = references_at_the_ends_of(g);
        if references.is_empty() {
            failed.push(format!("{name} on {world}: no shipped reference graph has its ends"));
        }
        let device = if on_gpu(g) { "gpu" } else { "cpu" };
        for (r_name, r) in references {
            match as_reference(name, &r, world, &[], SIZE, FRAMES) {
                None => eprintln!("SKIPPED: {name}: its devices cannot be opened here"),
                Some(Ok(())) => ran += 1,
                Some(Err(e)) => {
                    let head = e.lines().next().unwrap_or_default().to_string();
                    eprintln!("{name} against {r_name} on {world} ({device}): {e}");
                    failed.push(format!("{name} against {r_name} on {world} ({device}): {head}"));
                }
            }
        }
    }
    assert!(failed.is_empty(), "{} failed:\n{}", failed.len(), failed.join("\n"));
    assert!(ran >= 1, "none ran");
}
