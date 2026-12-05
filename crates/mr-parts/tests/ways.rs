//! The tools' sizes are settings: the checker's `ways` (how many ways of providing one type it
//! tries) of its sampling, the sampler's size of graph. One way compares fewer
//! elements of a component with several providers of an input than the default, none more.
use mr_core::check::{Sampling, check};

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

/// The sampler's size of graph is a setting: the largest graph of many seeds grows with it, and
/// the default is the one `sample` makes.
#[test]
fn the_sampler_makes_graphs_of_the_size_given() {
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
