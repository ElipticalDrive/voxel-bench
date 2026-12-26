//! How a component that needs time to settle is measured (`mr_core::check::settling`): over more
//! frames than its check runs, all it is fed standing still and its own earlier output fed back, so
//! that a fault of a late frame, a result settling, and an error that adds up each show in the
//! means over the ranges of frames, the worst frame named. One stating nothing is recorded as it
//! was, to the byte, and nothing of it is ever a failure. The components are planted
//! ([`mr_parts::planted::changing`]).
use mr_core::check::settling::{Course, SETTLING, Settled};
use mr_core::check::{Sampling, Score, check};
use mr_core::guard::{Records, failures};
use mr_core::{Component, Library, meta};
use mr_parts::planted::changing::{self, CALMING, EXCITED, KEPT, NEARING, STEP, SUMMED, TIRED, TIRING};

/// [`changing::library`], its component `name` stating that it settles within `frames`.
fn stating(name: &str, frames: Option<u32>) -> Library {
    let mut lib = changing::library();
    for (_, make) in lib.components_mut().iter_mut().filter(|(n, _)| *n == name) {
        let original = make.clone();
        *make = mr_core::component_maker(move || Component { settles: frames, ..original() });
    }
    lib
}

fn checked(lib: &Library, name: &str) -> Vec<Score> {
    let scores = check(lib, name, &Sampling::default());
    scores.iter().for_each(|s| assert!(s.outcome.as_ref().is_ok_and(|i| i.total > 0) || s.outcome.as_ref().is_err_and(|e| e.unreachable), "{name}: {:?}", s.outcome));
    scores
}

/// How the one output of `name` settled, measured at one of its placements.
fn settled(name: &str) -> Settled {
    let scores = checked(&changing::library(), name);
    let mut all = scores.iter().filter_map(|s| s.outcome.as_ref().ok()).flat_map(|i| &i.outputs).filter_map(|o| o.settled.clone());
    let one = all.next().unwrap_or_else(|| panic!("{name}: not measured settling"));
    assert!(all.next().is_none(), "{name}: measured more than once");
    println!("{name}: {one}");
    one
}

fn course<'a>(s: &'a Settled, of: &str) -> &'a Course {
    s.measures.iter().find(|m| m.of == of).unwrap_or_else(|| panic!("no `{of}`: {s}"))
}

/// Right as long as its ordinary check runs, wrong from its tenth frame: that check scores it
/// fully, and the range of frames 9 to 16 shows it, the first wrong frame named.
#[test]
fn a_fault_of_a_late_frame_shows_in_its_range() {
    let scores = checked(&changing::library(), TIRING);
    assert!(scores.iter().filter_map(|s| s.outcome.as_ref().ok()).all(|i| i.equal == i.total));
    let s = settled(TIRING);
    let wrong = course(&s, "differing");
    assert_eq!((s.frames, &wrong.means[..]), (128, &[0.0, 0.0, 0.0, 0.0, 0.875, 1.0, 1.0, 1.0][..]));
    assert_eq!((wrong.worst, wrong.at), (1.0, TIRED as usize));
}

/// Off by half as much each frame its readings stay: they do from the second, so its steps fall to none. Were what
/// it is fed not standing still, they would never.
#[test]
fn a_result_settling_falls_from_range_to_range() {
    let s = settled(CALMING);
    let steps = course(&s, "level");
    assert_eq!((steps.means[0], steps.worst, steps.at), (EXCITED as f64, EXCITED as f64, 1));
    assert_eq!(steps.means[..], [64.0, 64.0, 24.0, 3.75, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(course(&s, "differing").means[..], [1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0]);
    // Its reference keeps nothing, so it is settled from the second frame.
    assert!(!s.changing && course(&s, "to go level").means[4..].iter().all(|m| *m == 0.0), "{s}");
}

/// Going an eighth of the way each frame from amounts given in the first frame to others given
/// from the second: after k frames (7/8)^(k-1) of the step is left. Of a step of 8^7 that is
/// 8^(8-k) 7^(k-1), and to the eighth frame, the last, 7^7 less: 1273609, 1011465, 782089, 581385,
/// 405769, 252105, 117649, 0. It equals its reference in every frame, which has not settled by then.
#[test]
fn a_blend_of_an_eighth_nears_its_result_as_worked_by_hand() {
    assert_eq!(STEP, 2_097_152);
    let s = settled(NEARING);
    assert_eq!((s.frames, s.changing), (8, true));
    assert_eq!(course(&s, "differing").means[..], [0.0; 4]);
    let left = course(&s, "to go amount");
    // To four digits: 1273609; 1011465; (782089 + 581385) / 2; (405769 + 252105 + 117649) / 4.
    assert_eq!(left.means[..], [1_274_000.0, 1_011_000.0, 681_700.0, 193_900.0]);
    assert_eq!((left.worst, left.at), (1_011_000.0, 2));
    assert_eq!(course(&s, "to go differing").means[..], [1.0, 1.0, 1.0, 0.75]);
}

/// The shipped blend with the frame before nears its settled result from range to range, equal to
/// its reference in every frame.
#[test]
fn a_shipped_history_settles() {
    let scores = checked(&mr_parts::library(), "temporal_accumulate");
    let all: Vec<&Settled> = scores.iter().filter_map(|s| s.outcome.as_ref().ok()).flat_map(|i| &i.outputs).filter_map(|o| o.settled.as_ref()).collect();
    assert!(!all.is_empty());
    for s in all {
        println!("{s}");
        assert!(course(s, "differing").means.iter().all(|m| *m == 0.0), "{s}");
        let left = course(s, "to go differing");
        assert!(left.means[1] > 0.0 && left.means.windows(2).skip(1).all(|m| m[1] <= m[0]) && left.means[7] < left.means[1], "{s}");
    }
}

/// Exact on any two inputs its check feeds it, and wrong once its own sums, fed back, have grown:
/// seen only where its earlier output is its input, and the reference's own the reference's.
#[test]
fn an_error_of_what_is_fed_back_shows() {
    let scores = checked(&changing::library(), SUMMED);
    assert!(scores.iter().filter_map(|s| s.outcome.as_ref().ok()).all(|i| i.equal == i.total));
    let s = settled(SUMMED);
    let wrong = course(&s, "differing");
    assert_eq!((s.frames, wrong.means.len()), (32, 6));
    assert!(s.changing, "sums never settle: {s}");
    assert!(wrong.means[..4].iter().all(|m| *m == 0.0) && wrong.means[5] > 0.0, "{s}");
}

/// One stating nothing is recorded with no word of it; stating it adds its lines and their line of
/// the head, one line per API and output, and changes no other byte. The record reads back, one
/// lacking them or holding others fails nothing and says both.
#[test]
fn stating_nothing_leaves_the_record_as_it_was() {
    let recorded = |lib: &Library| {
        let mut records = Records::default();
        let judged = records.judge(lib, &checked(lib, KEPT));
        assert!(failures(&judged).is_empty());
        records.take(&judged);
        records
    };
    let lib = stating(KEPT, Some(16));
    let (plain, stated) = (recorded(&changing::library()), recorded(&lib));
    let (was, now) = (plain.text(), stated.text());
    assert!(!was.contains(SETTLING));
    let (added, rest): (Vec<&str>, Vec<&str>) = now.split_inclusive('\n').partition(|l| l.contains(SETTLING));
    assert_eq!(rest.concat(), was);
    let apis = checked(&lib, KEPT).iter().filter(|s| s.outcome.is_ok()).map(|s| s.placement.split(' ').next().unwrap().to_string()).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(added.len(), 1 + apis.len(), "{added:?}");
    assert_eq!(Records::parse(&now).unwrap(), stated);
    let orphan = format!("k vs r (x)\tout\t{SETTLING}2 frames\tdiffering=0,0 worst 0 at 1\n");
    assert!(Records::parse(&orphan).is_err_and(|e| e.contains("without its score")));
    let judged = plain.judge(&lib, &checked(&lib, KEPT));
    assert!(failures(&judged).is_empty());
    assert_eq!(judged.iter().filter(|j| j.to_string().contains("(recorded: nothing)")).count(), apis.len());
}

/// What no check can measure is refused by name: frames that are no power of two up to the most.
#[test]
fn a_time_to_settle_no_check_can_measure_is_refused() {
    let refused = |frames| meta::refused(&stating(KEPT, Some(frames))).into_iter().filter(|w| w.contains("settles within")).collect::<Vec<_>>();
    assert_eq!((refused(1), refused(128)), (vec![], vec![]));
    for frames in [0, 3, 256] {
        assert!(matches!(&refused(frames)[..], [why] if why.contains(KEPT) && why.contains("a power of two up to 128")), "{frames}: {:?}", refused(frames));
    }
}
