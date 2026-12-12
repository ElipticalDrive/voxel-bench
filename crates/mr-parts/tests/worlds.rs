//! There is no default world: where several worlds feed an input's type and none is chosen, the
//! feeder refuses, naming the input and the worlds; with one, it is taken. The tests choose
//! their world by its settings (`mr_testing::tests_world`), so a world added, here one planted
//! that sorts before every other, changes no test's world.
use mr_parts::{Feeder, World};

/// The planted world's settings: the tests' world's and one more, so it is not taken for it.
const PLANTED: &[(&str, f64, &str)] = &[("size", 32.0, ""), ("edits", 0.0, ""), ("seed", 0.0, ""), ("planted", 0.0, "")];

/// The tests' world (name, world).
fn the_tests_world() -> (&'static str, World) {
    mr_parts::worlds().into_iter().find(|w| w.0 == mr_testing::tests_world()).unwrap()
}

/// The program's worlds and, first, one planted feeding what the tests' world feeds.
fn with_planted() -> Vec<(&'static str, World)> {
    let mut all = vec![("a_planted", World { doc: "planted", settings: PLANTED, ..the_tests_world().1 })];
    all.extend(mr_parts::worlds());
    all
}

fn inputs() -> Vec<(String, String)> {
    mr_parts::inputs_of(&mr_testing::graph("spine.graph"))
}

#[test]
fn an_input_several_worlds_feed_is_refused_unless_one_is_chosen() {
    let Err(e) = Feeder::among(&with_planted(), &inputs(), &[]) else { panic!("fed with no world chosen") };
    assert!(e.contains("`world`") && e.contains("a_planted") && e.contains(mr_testing::tests_world()), "{e}");
    // The world is chosen once for the input: each of its members is fed by it.
    let chosen = [("world".to_string(), "a_planted".to_string())];
    let fed = Feeder::among(&with_planted(), &inputs(), &chosen).unwrap();
    let members: Vec<String> = inputs().into_iter().map(|i| i.0).filter(|n| mr_parts::feed::is(n, "world")).collect();
    assert!(members.len() > 1, "{members:?}");
    assert!(members.iter().all(|m| fed.world(m) == Some("a_planted")), "{members:?}");
}

#[test]
fn the_one_world_feeding_a_type_is_taken() {
    let fed = Feeder::among(&[the_tests_world()], &inputs(), &[]).unwrap();
    for (name, _) in inputs().iter().filter(|i| fed.feeds(&i.0)) {
        assert_eq!(fed.world(name), Some(mr_testing::tests_world()));
    }
    assert!(fed.feeds("world"));
}

#[test]
fn a_world_added_changes_no_tests_world() {
    let all = with_planted();
    assert_eq!(mr_testing::tests_world_among(&all), mr_testing::tests_world());
    let chosen: Vec<(String, String)> = inputs().iter().map(|i| (i.0.clone(), mr_testing::tests_world().to_string())).collect();
    let mut planted = Feeder::among(&all, &inputs(), &chosen).unwrap();
    let mut tests = mr_testing::feeder(&inputs());
    for (name, _) in inputs().iter().filter(|i| tests.feeds(&i.0)) {
        assert_eq!(planted.world(name), Some(mr_testing::tests_world()));
    }
    let words = |f: &mut Feeder| f.values().into_iter().map(|v| (v.0, v.2)).collect::<Vec<_>>();
    assert_eq!(words(&mut planted), words(&mut tests));
}

#[test]
fn every_world_feeds_the_same_values_twice_and_something_first() {
    for (name, world) in mr_parts::worlds() {
        let values: Vec<f64> = world.settings.iter().map(|s| s.1).collect();
        let mut something = false;
        for (k, (_, port, feed)) in world.members().iter().enumerate() {
            let (mut a, mut b) = (feed(&values), feed(&values));
            let first = a();
            // An empty list is a value (a world stating no media): whole elements, perhaps none.
            let words = port.stored_form().map_or(1, |s| s.words.max(1));
            assert_eq!(first.len() % words, 0, "{name}: its feed {k} gives parts of an element first");
            something |= !first.is_empty();
            assert_eq!(b(), first, "{name}: its feed {k}'s first value");
            for f in 1..4 {
                assert_eq!(a(), b(), "{name}: its feed {k}'s value {f}");
            }
        }
        assert!(something, "{name}: its feeds give nothing first");
    }
}
