//! There is no default world: where several worlds feed an input's type and none is chosen, the
//! feeder refuses, naming the input and the worlds; with one, it is taken. The tests choose
//! their world by its settings (`mr_testing::tests_world`), so a world added, here one planted
//! that sorts before every other, changes no test's world. Every world of the library (each
//! directory under `worlds/`, gathered by the build script: a world added is shown with no edit
//! here) is shown by the one general program as its derived reference shows it, on the CPU and
//! on the GPU, with the features its value uses requested and those the program lacks left out,
//! said by name; transparency, which the general program lacks, by the program shading through
//! surfaces letting light through, on every world using it.
use std::collections::BTreeSet;
use std::sync::{Mutex, atomic::{AtomicUsize, Ordering}};

use mr_core::Graph;
use mr_parts::{Feeder, World};

/// The general program every world is shown by.
const PROGRAM: &str = "spine";

/// The frame size every world is shown at, and the frames.
const SIZE: [u32; 2] = [64, 40];
const FRAMES: usize = 3;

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
    mr_parts::inputs_of(&mr_testing::graph("spine"))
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

/// `g` requesting at its views each feature it supports that `uses` holds and none other it
/// supports; and the features `uses` holds that it does not support, left out.
fn requesting(g: &Graph, uses: &BTreeSet<&'static str>) -> (Graph, Vec<&'static str>) {
    let lib = mr_parts::library();
    let (_, outputs) = mr_core::features::apply(g, &lib).unwrap_or_else(|e| panic!("{}", mr_core::compile::said(&e)));
    let supported: BTreeSet<&str> = outputs.iter().flat_map(|o| o.supported.iter().copied()).collect();
    let mut made = g.clone();
    for view in outputs.iter().flat_map(|o| &o.views) {
        for f in &supported {
            mr_testing::set_field(&mut made, view, f, Some(f64::from(u8::from(uses.contains(f)))));
        }
    }
    (made, uses.iter().copied().filter(|f| !supported.contains(f)).collect())
}

/// World `name` at its small settings shown by `g`, on the CPU and on the GPU, against the
/// reference derived from it: what failed, each saying where.
fn shown(name: &str, world: &World, g: &Graph) -> Vec<String> {
    let (g, left) = requesting(g, &world.features(world.small));
    if !left.is_empty() {
        println!("{name}: {} left out, {PROGRAM} lacks it", left.join(", "));
    }
    let (_, r) = mr_testing::reference_of(PROGRAM, &g).unwrap_or_else(|e| panic!("{e}"));
    let mut gpu = g.clone();
    mr_testing::on_gpu(&mut gpu, |_| true);
    let mut failed = vec![];
    for (on, g) in [("CPU", g), ("GPU", gpu)] {
        let steps = mr_testing::rounding_bound(&mr_parts::library(), &g);
        match mr_testing::as_reference_at(&g, &r, name, world.small, SIZE, FRAMES, steps) {
            None => println!("{name} on the {on}: its devices cannot be opened here"),
            Some(Err(e)) => failed.push(format!("{name} on the {on}: {e}")),
            Some(Ok(())) => {}
        }
    }
    failed
}

#[test]
fn every_world_is_shown_by_the_general_program_as_its_reference_shows_it() {
    let _keep = mr_core::Keep::new();
    let (g, all) = (mr_testing::graph(PROGRAM), mr_parts::worlds());
    let (next, failed) = (AtomicUsize::new(0), Mutex::new(vec![]));
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(all.len());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some((name, world)) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let said = shown(name, world, &g);
                    failed.lock().unwrap_or_else(|e| e.into_inner()).extend(said);
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap_or_else(|e| e.into_inner());
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The program showing transparency, which [`PROGRAM`] lacks: shaded front to back through
/// surfaces letting light through.
const THROUGH: &str = "spine-transparency";

/// Every world using transparency is shown by [`THROUGH`] as the reference derived from it
/// shows it ([`mr_testing::reference_of`]), every frame, at its small settings and at its
/// defaults with cells edited: every pixel's colour within the rounding bound its components
/// state ([`mr_testing::rounding_bound`]; the front-to-back sums in f32 against the
/// back-to-front ones in f64).
#[test]
fn transparency_is_shown_as_its_reference_on_every_world_using_it() {
    let _keep = mr_core::Keep::new();
    let (name, r) = mr_testing::reference_of(THROUGH, &mr_testing::graph(THROUGH)).unwrap_or_else(|e| panic!("{e}"));
    let using: Vec<_> = mr_parts::worlds().into_iter().filter(|w| w.1.features(w.1.small).contains("transparency")).collect();
    assert!(!using.is_empty(), "no world uses transparency");
    for (world, w) in using {
        let mut edited = vec![("edits", 3.0), ("seed", 5.0)];
        edited.retain(|e| w.settings.iter().any(|s| s.0 == e.0));
        for settings in [w.small, &edited] {
            match mr_testing::as_reference(THROUGH, &r, world, settings, SIZE, FRAMES) {
                None => println!("{world}: its devices cannot be opened here"),
                Some(r) => r.unwrap_or_else(|e| panic!("{world} against {name} at {settings:?}: {e}")),
            }
        }
    }
}
