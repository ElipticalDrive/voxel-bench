//! Shipped graphs checked against the shipped reference graph with their ends, where the plain
//! reference renderer's are not theirs, as a user names one: on each world feeding pictures,
//! each graph reading pictures (on the CPU and on the GPU) gives every frame the image of the
//! reference graph reading pictures, every pixel, with the check on.
use mr_testing::{as_reference, references_at_the_ends_of, shipped};

const SIZE: [u32; 2] = [64, 40];
const FRAMES: usize = 3;
const PICTURES: &str = "Arc<Pictures>";

#[test]
fn graphs_reading_pictures_give_their_references_image() {
    let _keep = mr_core::Keep::new();
    let reads = |g: &mr_core::Graph| g.inputs.iter().any(|i| i.ty == PICTURES);
    let lib = mr_parts::library();
    let reference = |c: &str| lib.component(c).and_then(|c| mr_core::meta::meaning(&lib, &c)) == Some(mr_core::Meaning::Reference);
    let pipelines: Vec<_> = shipped().into_iter().filter(|(_, g)| reads(g) && !g.nodes.iter().all(|n| reference(&n.component))).collect();
    let on_gpu = |g: &mr_core::Graph| !g.kernels.is_empty();
    assert!(pipelines.iter().any(|p| on_gpu(&p.1)) && pipelines.iter().any(|p| !on_gpu(&p.1)), "{:?}", pipelines.iter().map(|p| &p.0).collect::<Vec<_>>());
    let ty = mr_core::input::stored_type(&lib, PICTURES).expect("pictures").ty;
    let worlds: Vec<&str> = mr_parts::worlds().into_iter().filter(|w| w.1.feeds.iter().any(|f| f.0 == ty)).map(|w| w.0).collect();
    assert!(!worlds.is_empty(), "no world feeds pictures");
    let mut ran = 0;
    for ((name, g), world) in pipelines.iter().flat_map(|p| worlds.iter().map(move |w| (p, *w))) {
        let references = references_at_the_ends_of(g);
        assert!(!references.is_empty(), "{name}: no shipped reference graph has its ends");
        for (r_name, r) in references {
            match as_reference(name, &r, world, &[], SIZE, FRAMES) {
                None => eprintln!("SKIPPED: {name}: its devices cannot be opened here"),
                Some(Ok(())) => ran += 1,
                Some(Err(e)) => panic!("{name} against {r_name} on {world}: {e}"),
            }
        }
    }
    assert!(ran >= 1, "none ran");
}
