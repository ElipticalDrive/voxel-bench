//! The tools' sizes are settings: the checker's `ways` (how many ways of providing one type it
//! tries) of its sampling, the sampler's size of structure. One way compares fewer
//! elements of a component with several providers of an input than the default, none more.
use mr_core::check::{Sampling, check};
use mr_core::{Library, Meaning, MetaField, NodeType, component_maker, component_of, guard, meta};
use std::collections::BTreeMap;

fn total(name: &str, ways: usize) -> usize {
    let sampling = Sampling { seeds: vec![1], frames: 1, ways };
    check(&mr_parts::library(), name, &sampling).iter().filter_map(|s| s.outcome.as_ref().ok()).map(|i| i.total).sum()
}

#[test]
fn fewer_ways_compare_fewer_elements() {
    let lib = mr_parts::library();
    let mut fewer = None;
    for (name, _) in lib.components() {
        let (one, many) = (total(name, 1), total(name, Sampling::WAYS));
        assert!(one <= many, "{name}: one way {one}, the default {many}");
        if 0 < one && one < many {
            let two = total(name, 2);
            assert!(one <= two && two <= many, "{name}: {one} {two} {many}");
            fewer = Some(name);
            break;
        }
    }
    assert!(fewer.is_some(), "no component compares fewer elements with one way than with the default");
}

/// Per key of `name`'s check in `lib`, the elements compared: which ways fed it, by what they
/// compare.
fn keyed(lib: &Library, name: &str) -> BTreeMap<String, usize> {
    let scores = check(lib, name, &Sampling { seeds: vec![1], frames: 1, ways: Sampling::WAYS });
    scores.iter().filter_map(|s| Some((guard::key(s), s.outcome.as_ref().ok()?.total))).collect()
}

/// What feeds a check is what its inputs' types list, whatever the library holds: with a node
/// type planted that gives a type many read (its reference first in the library), and a
/// generator of another type listed nowhere, a technique reading both types keeps its keys and
/// what each compares. Listed by the type, the planted generator adds its runs and no key.
#[test]
fn a_part_added_feeds_no_check_until_a_type_lists_it() {
    /// The planted node type.
    struct Planted;
    const NAME: &str = "depth_of_field";
    let lib = mr_parts::library();
    let made = lib.made();
    let consumer = lib.component(NAME).expect("listed");
    let colours = consumer.inputs.iter().position(|i| i.generators.contains(&"picked_colours")).expect("an input of colours");
    assert!(consumer.inputs.iter().any(|i| i.generators.contains(&"pixel_hits")), "an input of hits");

    let mut planted = lib.clone();
    let mut hits = made.part("pixel_rays").expect("a reference giving hits").component.clone();
    hits.inputs.retain(|i| i.name == "view");
    hits.functions.clear();
    hits.code.clear();
    planted.components_mut().insert(0, ("a_planted_reference", component_of::<Planted>(move || hits.clone())));
    planted.types_mut().push(("planted_hits", || {
        // The node type of hits of a query, taking the view alone.
        let types = mr_parts::library();
        let of = types.types().iter().find(|(n, _)| *n == "query_hits").expect("a node type").1();
        let view = *of.inputs.iter().find(|i| i.name == "view").expect("the view");
        NodeType { is: Some(std::any::TypeId::of::<Planted>()), inputs: vec![view], outputs: of.outputs, form: &[MetaField::IS_COMPARED], ..Default::default() }
    }));
    let colour = made.part("picked_colours").expect("a generator").component.clone();
    planted.components_mut().insert(0, ("a_planted_generator", component_maker(move || colour.clone())));
    assert_eq!(meta::meaning(&planted, &planted.component("a_planted_reference").unwrap()), Some(Meaning::Reference));

    let before = keyed(&lib, NAME);
    assert!(!before.is_empty());
    assert_eq!(keyed(&planted, NAME), before);

    // Listed, it is fed: the planted library does differ where a type says so.
    let mut listing = consumer.clone();
    listing.inputs[colours].generators = &["picked_colours", "random_colours", "shaded_colours", "a_planted_generator"];
    planted.components_mut().iter_mut().find(|(n, _)| *n == NAME).unwrap().1 = component_maker(move || listing.clone());
    let listed = keyed(&planted, NAME);
    assert!(listed.keys().eq(before.keys()), "{listed:?} {before:?}");
    assert!(before.iter().all(|(k, n)| listed[k] > *n), "{listed:?} {before:?}");
}

/// The sampler's size of structure is a setting: the largest structure of many seeds grows with it,
/// and the default is the one `sample` makes.
#[test]
fn the_sampler_makes_structures_of_the_size_given() {
    use mr_core::sample::{NODES, sample, sample_of};
    let lib = mr_parts::library();
    let largest = |nodes: usize| (0..60u64).map(|seed| sample_of(&lib, seed, nodes).nodes.len()).max().unwrap();
    let (small, default, large) = (largest(2), largest(NODES), largest(14));
    assert!(small < default && default < large, "{small} {default} {large}");
    for seed in 0..20 {
        assert_eq!(sample(&lib, seed), sample_of(&lib, seed, NODES));
    }
}

/// How long a window's judgement covers is a setting of its pacing: frames run at a rate wanted
/// are judged at once when it covers no time, and not within the default two seconds.
#[test]
fn a_window_judges_over_the_stretch_given() {
    use mr_parts::paced::Live;
    let judged = |stretch: f64| {
        let mut live = Live::new("g", None, Some(1000.0), None).unwrap().stretched(stretch);
        for _ in 0..5 {
            std::thread::sleep(std::time::Duration::from_millis(2));
            live.asked();
            live.given();
        }
        live.judged().len()
    };
    assert!(judged(0.0) > 0, "no stretch: nothing judged");
    assert_eq!(judged(Live::STRETCH), 0, "the default stretch judged within a few milliseconds");
}
