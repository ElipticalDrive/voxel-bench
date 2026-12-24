//! There is no default world: where several worlds feed an input's type and none is chosen, the
//! feeder refuses, naming the input and the worlds; with one, it is taken. The tests name their
//! world (`mr_testing::tests_world`). Every world of the library (each
//! directory under `worlds/`, gathered by the build script: a world added is shown with no edit
//! here) runs through the one general program on the CPU, giving every output, with the
//! features its value uses requested and those the program lacks left out, said by name (what an
//! edge carries to a device is tests/joints.rs').
//! Transparency, which the general program lacks, runs through the program shading through
//! surfaces letting light through, on every world using it, with textures and without.
use std::collections::BTreeSet;

use mr_core::{Builds, BuiltStructure, Options, Program};
use mr_parts::{Feeder, World};

/// The general program every world is shown by.
const PROGRAM: &str = "spine";

/// The frame size every world is shown at, and the frames.
const SIZE: [u32; 2] = [64, 40];
const FRAMES: usize = 3;

/// The tests' world (name, world).
fn the_tests_world() -> (&'static str, World) {
    mr_parts::worlds().into_iter().find(|w| w.0 == mr_testing::tests_world()).unwrap()
}

/// The program's worlds and, first, one planted feeding what the tests' world feeds.
fn with_planted() -> Vec<(&'static str, World)> {
    let mut all = vec![("a_planted", World { doc: "planted", ..the_tests_world().1 })];
    all.extend(mr_parts::worlds());
    all
}

fn inputs() -> Vec<(String, String)> {
    mr_parts::inputs_of(&mr_testing::structure("spine"))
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
fn requesting(g: &BuiltStructure, uses: &BTreeSet<&'static str>) -> (BuiltStructure, Vec<&'static str>) {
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

/// The words of the first output of each of [`FRAMES`] frames of `g` fed world `name` at
/// `settings`, every output holding something; else why not.
fn shown(name: &str, settings: &[(&str, f64)], g: &BuiltStructure) -> Result<Vec<Vec<u32>>, String> {
    let run = || -> Result<Vec<Vec<u32>>, String> {
        let options = Options { builds: Builds::Wait, ..Options::default() };
        let program = Program::compile_with(g, &mr_parts::library(), options).map_err(|e| mr_core::compile::said(&e))?;
        let mut fed = mr_parts::Fed::with(program, name)?;
        let input = mr_testing::world(g).to_string();
        for (setting, value) in settings {
            fed.feeder.set(&input, setting, *value)?;
        }
        mr_parts::set_size(&mut fed, SIZE)?;
        let mut frames = vec![];
        for f in 0..FRAMES {
            let out = fed.frame().map_err(|e| format!("frame {f}: {e}"))?;
            if let Some(o) = out.iter().find(|o| o.words.is_empty()) {
                return Err(format!("frame {f}: output `{}` holds nothing", o.name));
            }
            frames.push(out[0].words.to_vec());
        }
        Ok(frames)
    };
    run().map_err(|e| format!("{name} at {settings:?}: {e}"))
}

/// Why [`shown`] gives nothing; `None`: it does.
fn runs(name: &str, settings: &[(&str, f64)], g: &BuiltStructure) -> Option<String> {
    shown(name, settings, g).err()
}

#[test]
fn every_world_runs_through_the_general_program() {
    let (g, all) = (mr_testing::structure(PROGRAM), mr_parts::worlds());
    let failed = mr_core::check::each_at_once(&all, |(name, world)| {
        let (g, left) = requesting(&g, &world.features(world.small));
        if !left.is_empty() {
            println!("{name}: {} left out, {PROGRAM} lacks it", left.join(", "));
        }
        runs(name, world.small, &g)
    });
    let failed: Vec<String> = failed.into_iter().flatten().collect();
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The program showing transparency, which [`PROGRAM`] lacks: shaded front to back through
/// surfaces letting light through.
const THROUGH: &str = "spine-transparency";

/// Every world using transparency runs through [`THROUGH`] on the CPU (its parts have no other
/// code), at its small settings and at its defaults with cells edited.
#[test]
fn every_world_using_transparency_runs_through_the_program_showing_it() {
    let _keep = mr_core::Keep::new();
    let g = mr_testing::structure(THROUGH);
    let using: Vec<_> = mr_parts::worlds().into_iter().filter(|w| w.1.features(w.1.small).contains("transparency")).collect();
    assert!(!using.is_empty(), "no world uses transparency");
    let mut failed = vec![];
    for (world, w) in using {
        let mut edited = vec![("edits", 3.0), ("seed", 5.0)];
        edited.retain(|e| w.settings.iter().any(|s| s.0 == e.0));
        for settings in [w.small, &edited] {
            failed.extend(runs(world, settings, &g));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// Transparency needs no textures: with none requested, every world using it is still seen
/// through (its picture is not the one of every surface opaque), the share its materials'
/// number states.
#[test]
fn a_pane_without_textures_shows_what_is_behind_it() {
    let _keep = mr_core::Keep::new();
    let g = mr_testing::structure(THROUGH);
    for (world, w) in mr_parts::worlds().into_iter().filter(|w| w.1.features(w.1.small).contains("transparency")) {
        let uses = |names: &[&'static str]| shown(world, w.small, &requesting(&g, &names.iter().copied().collect()).0).unwrap_or_else(|e| panic!("{e}"));
        assert!(uses(&["lighting", "transparency"]) != uses(&["lighting"]), "{world}: opaque without textures");
    }
}
