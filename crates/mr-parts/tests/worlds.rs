//! There is no default world: where several worlds feed an input's type and none is chosen, the
//! feeder refuses, naming the input and the worlds; with one, it is taken. The tests name their
//! world (`mr_testing::tests_world`). Every world of the library (each
//! directory under `worlds/`, gathered by the build script: a world added is shown with no edit
//! here) runs through the one general program on the CPU, giving every output, with the
//! features its value uses requested and those the program lacks left out, said by name (what an
//! edge carries to a device is tests/joints.rs').
//! Transparency, which the general program lacks, runs through the program shading through
//! surfaces letting light through, on every world using it, with textures and without.
//!
//! A view asks for what the worlds fed use where it says nothing ([`Feeder::asked`]): a program
//! lacking one is refused, naming it, until its view says it does without.
use mr_core::{Builds, BuiltStructure, Options, Program};
use mr_parts::{Feeder, World};
use mr_testing::{asking, set_field};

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

/// A world declaring two settings of one name is refused where it is taken, by that name; beside
/// the one chosen it is in nobody's way.
#[test]
fn a_world_with_two_settings_of_one_name_is_refused_where_it_is_taken() {
    let (_, one) = the_tests_world();
    let twice: Vec<mr_core::KnobDecl> = one.settings.iter().chain(&one.settings[..1]).copied().collect();
    let all = [("doubled", World { settings: Box::leak(twice.into()), ..one }), the_tests_world()];
    let taking = |world: &str| Feeder::among(&all, &inputs(), &[("world".to_string(), world.to_string())]).map(|_| ());
    let refused = taking("doubled").expect_err("two settings of one name");
    assert_eq!([refused], mr_parts::refused_worlds(&all)[..]);
    assert_eq!(taking(mr_testing::tests_world()), Ok(()));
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
        let values: Vec<f64> = world.defaults();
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
    let (g, all) = (mr_testing::unasked(PROGRAM), mr_parts::worlds());
    let failed = mr_core::check::each_at_once(&all, |(name, world)| {
        let (g, left) = asking(&g, &world.features(world.small));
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
/// code), at its small settings and at its defaults with cells edited; what else it uses that
/// [`THROUGH`] lacks is left out, said by name (a lake's medium: reaches.rs shows it behind panes).
#[test]
fn every_world_using_transparency_runs_through_the_program_showing_it() {
    let _keep = mr_core::Keep::new();
    let g = mr_testing::unasked(THROUGH);
    let using: Vec<_> = mr_parts::worlds().into_iter().filter(|w| w.1.features(w.1.small).contains("transparency")).collect();
    assert!(!using.is_empty(), "no world uses transparency");
    let mut failed = vec![];
    for (world, w) in using {
        let mut edited = vec![("edits", 3.0), ("seed", 5.0)];
        edited.retain(|e| w.settings.iter().any(|s| s.name == e.0));
        for settings in [w.small, &edited] {
            let (g, left) = asking(&g, &w.features(settings));
            assert!(!left.contains(&"transparency"), "{world}: {THROUGH} lacks {left:?}");
            if !left.is_empty() {
                println!("{world}: {} left out, {THROUGH} lacks it", left.join(", "));
            }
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
    let g = mr_testing::unasked(THROUGH);
    for (world, w) in mr_parts::worlds().into_iter().filter(|w| w.1.features(w.1.small).contains("transparency")) {
        let uses = |names: &[&'static str]| shown(world, w.small, &asking(&g, &names.iter().copied().collect()).0).unwrap_or_else(|e| panic!("{e}"));
        assert!(uses(&["lighting", "transparency"]) != uses(&["lighting"]), "{world}: opaque without textures");
    }
}

/// Every refusal of `g`, in words, a device that cannot be opened here aside.
fn refusals(g: &BuiltStructure) -> String {
    let mut why = Program::refused(g, &mr_parts::library(), Options::default());
    why.retain(|e| !mr_testing::unopened(std::slice::from_ref(e)));
    mr_core::compile::said(&why)
}

/// What the views of `g` ask for fed world `world` at its default settings.
fn asked(g: &BuiltStructure, world: &str) -> mr_parts::Asked {
    Feeder::of_world(&mr_parts::inputs_asking(g), world).unwrap().asked(g, &mr_parts::library())
}

/// Every world fed to the general program, whose view says nothing of features: refused naming
/// each the world uses that the program lacks, and only then; with each said 0 it is taken, and
/// what was left out is named. What the view says is never changed.
#[test]
fn what_a_world_uses_is_asked_for_until_the_view_says_no() {
    let g = mr_testing::unasked(PROGRAM);
    let view = mr_testing::input_of(&g, "camera data").to_string();
    let mut lacking = std::collections::BTreeSet::new();
    for (world, w) in mr_parts::worlds() {
        let uses = w.features(&[]);
        let left = asking(&g, &uses).1;
        let (made, said) = (asked(&g, world), refusals(&asked(&g, world).structure));
        assert_eq!(said.is_empty(), left.is_empty(), "{world}: {left:?}, {said}");
        let mut off = g.clone();
        for f in &left {
            assert!(said.contains(&format!("requests `{f}`")), "{world}: {f}: {said}");
            set_field(&mut off, &view, f, Some(0.0));
        }
        let requested: Vec<&str> = made.requested.iter().map(|r| r.1).collect();
        assert!(requested.len() == uses.len() && uses.iter().all(|f| requested.contains(f)), "{world}: {requested:?} of {uses:?}");
        let off = asked(&off, world);
        let out: Vec<&str> = off.left_out.iter().map(|l| l.1).collect();
        assert!(refusals(&off.structure).is_empty() && out.len() == left.len() && left.iter().all(|f| out.contains(f)), "{world}: {out:?} of {left:?}");
        assert!(left.iter().all(|f| off.said().iter().any(|l| l.contains("left out") && l.contains(f))), "{:?}", off.said());
        lacking.extend(left);
    }
    assert!(lacking.contains("transparency"), "{lacking:?}");
}

/// A feature a view asks for or not stays as said, whatever the world uses.
#[test]
fn what_a_view_says_of_a_feature_is_never_changed() {
    let mut g = mr_testing::unasked(PROGRAM);
    let view = mr_testing::input_of(&g, "camera data").to_string();
    set_field(&mut g, &view, "lighting", Some(0.0));
    set_field(&mut g, &view, "textures", Some(1.0));
    let made = asked(&g, mr_testing::tests_world());
    let of = |f: &str| made.structure.inputs.iter().find(|i| i.name == view).unwrap().fields.iter().filter(|g| g.0 == f).map(|g| g.1).collect::<Vec<_>>();
    assert_eq!((of("lighting"), of("textures"), of("transparency")), (vec![0.0], vec![1.0], vec![0.0]));
    assert_eq!(made.left_out, [(view, "lighting")]);
}

/// A world whose pictures only repeat its materials' colours uses no textures, one stating its
/// own does.
#[test]
fn pictures_made_of_the_colours_use_no_textures() {
    for (name, uses) in [(mr_testing::tests_world(), false), (mr_testing::pictured_by_side(), true)] {
        let world = mr_parts::worlds().into_iter().find(|w| w.0 == name).unwrap().1;
        assert_eq!(world.features(&[]).contains("textures"), uses, "{name}");
    }
}

/// A world input read only for what a feature brings is found though no view asks for the feature
/// yet: it is what says that the view is to ask.
#[test]
fn a_world_read_for_a_feature_alone_is_asked() {
    let mut g = mr_testing::unasked(PROGRAM);
    let (view, world) = (mr_testing::input_of(&g, "camera data").to_string(), mr_testing::world(&g).to_string());
    // The sky's light from a world input of its own.
    let mut light = g.inputs.iter().find(|i| i.name == world).unwrap().clone();
    light.name = "light".into();
    g.inputs.push(light);
    for e in g.edges.iter_mut().filter(|e| e.from.node == world && e.to.port == "sky") {
        e.from.node = "light".into();
    }
    let read = |inputs: &[(String, String)]| inputs.iter().any(|i| i.0.split('.').next() == Some("light"));
    assert!(!read(&mr_parts::inputs_of(&g)), "read though its feature is not asked for");
    assert!(read(&mr_parts::inputs_asking(&g)));
    let made = asked(&g, mr_testing::tests_world());
    assert!(made.requested.contains(&(view, "lighting")), "{:?}", made.requested);
}
