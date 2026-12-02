//! Flying a pose: the numbers of a flight ([`Flight`]) are options, the defaults stated here.
use mr_parts::flown::{Flight, Pose};

const LEVEL: Pose = Pose { eye: [0.0; 3], yaw: 0.0, pitch: 0.0 };

fn given(args: &[&str]) -> Flight {
    Flight::given(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>()).unwrap()
}

/// Half a second of every key at once, then a drag of ten pixels right and up, at the pose
/// each leaves; then the pitch a drag of any length reaches.
fn flown(f: &Flight, fast: bool) -> (Pose, Pose, f64) {
    let mut keys = LEVEL;
    f.keys(&mut keys, [1.0, 1.0], [0.0, 0.0, 1.0], fast, 0.5);
    let mut dragged = LEVEL;
    f.drag(&mut dragged, 10.0, 10.0);
    let mut up = LEVEL;
    f.drag(&mut up, 0.0, 1e9);
    (keys, dragged, up.pitch)
}

#[test]
fn without_options_the_flight_is_the_default() {
    assert_eq!(given(&["fly", "a.graph", "--cap=60"]), Flight::default());
    let (keys, dragged, up) = flown(&given(&[]), false);
    assert_eq!(keys, Pose { eye: [0.0, 5.0, 0.0], yaw: 0.75, pitch: 0.75 });
    assert_eq!(dragged, Pose { eye: [0.0; 3], yaw: 0.05, pitch: 0.05 });
    assert_eq!(up, 1.55);
    assert_eq!(flown(&given(&[]), true).0.eye, [0.0, 20.0, 0.0]);
    // A pose turned without a flight keeps the default's limit.
    let mut down = LEVEL;
    down.turn(0.0, -9.0);
    assert_eq!(down.pitch, -1.55);
}

#[test]
fn an_option_given_changes_the_flight_alone() {
    let was = (flown(&given(&[]), false), flown(&given(&[]), true));
    let with = |option| (flown(&given(&[option]), false), flown(&given(&[option]), true));
    let mut expected = was;
    (expected.0.2, expected.1.2) = (1.0, 1.0);
    assert_eq!(with("--pitch-limit=1"), expected);
    let mut expected = was;
    for f in [&mut expected.0, &mut expected.1] {
        (f.1.yaw, f.1.pitch) = (2.5, 1.55);
    }
    assert_eq!(with("--mouse=0.25"), expected);
    let mut expected = was;
    for f in [&mut expected.0, &mut expected.1] {
        (f.0.yaw, f.0.pitch) = (1.0, 1.0);
    }
    assert_eq!(with("--look=2"), expected);
    let mut expected = was;
    expected.0.0.eye[1] = 1.5;
    assert_eq!(with("--speed=3"), expected);
    let mut expected = was;
    expected.1.0.eye[1] = 50.0;
    assert_eq!(with("--fast=100"), expected);
}

#[test]
fn a_number_that_is_none_is_refused_naming_the_option() {
    for bad in ["--pitch-limit=-1", "--mouse=x", "--look=NaN", "--speed=inf", "--fast="] {
        let e = Flight::given(&[bad.to_string()]).unwrap_err();
        assert!(e.contains(bad), "{e}");
    }
}
