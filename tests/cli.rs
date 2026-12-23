//! The command line itself.

use std::process::Command;

/// The option choosing the tests' world, which a command running a graph needs where several
/// worlds could feed its inputs.
fn world() -> String {
    format!("--world={}", mr_testing::tests_world())
}

/// Asking for help prints the usage and opens nothing, wherever the word stands.
#[test]
fn help_prints_the_usage() {
    for args in [&["--help"][..], &["-h"], &["help"], &["edit", "--help"]] {
        let out = Command::new(env!("CARGO_BIN_EXE_multirenderer")).args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}");
        let said = String::from_utf8(out.stdout).unwrap();
        assert!(said.starts_with("usage") && said.contains("multirenderer --help"), "{args:?}: {said}");
    }
}

/// `compare` sets the reference to the corner cases the graph's nodes state and says so.
#[test]
fn compare_names_the_corner_cases_set() {
    let out = Command::new(env!("CARGO_BIN_EXE_multirenderer"))
        .args(["compare", "spine", "reference", "33x21"])
        .arg(world())
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success() && said.contains("corner case contact = step (set on cells)"), "{said}");
    assert!(said.contains("image: 100.0000 % of pixels equal"), "{said}");
}

/// `run` ends once its outputs are handed to sinks that need no one: a file, none. (Left
/// unconnected with a display, an image goes to a window that stays until closed.)
#[test]
fn run_to_a_file_ends() {
    let out = std::env::temp_dir().join(format!("mr-cli-run-{}.ppm", std::process::id()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_multirenderer"))
        .args(["run", "columns", "320x200"])
        .arg(world())
        .arg(format!("image=file:{}", out.display()))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        if start.elapsed().as_secs() > 120 {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("run did not end in 120 s");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let wrote = std::fs::metadata(&out).map(|m| m.len() > 0).unwrap_or(false);
    let _ = std::fs::remove_file(&out);
    assert!(status.success() && wrote, "{status:?}, wrote: {wrote}");
}

fn multirenderer(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_multirenderer"))
        .args(args)
        .args(["run", "show", "compare", "fly", "time"].contains(&args[0]).then(world))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

/// An option a command does not have is refused, naming it and the options the command has.
#[test]
fn an_unknown_option_is_refused_naming_the_options_the_command_has() {
    for (args, has) in [
        (&["show", "spine", "--bogus"][..], "--option=NAME=VALUE"),
        (&["run", "spine", "--bogus=3"], "--reference=GRAPH"),
        (&["fuzz", "--histogram", "--bogus"], "--seconds=N"),
        (&["time", "spine", "--seconds=3"], "--judge"),
        (&["time", "spine", "--stretch=3"], "--judge"),
        (&["time", "spine", "--speed=3"], "--judge"),
        (&["parts", "--option=fuse=off"], "none"),
        (&["--bogus"], "none"),
    ] {
        let (ok, _, said) = multirenderer(args);
        let name = args.iter().rev().find(|a| a.starts_with("--")).unwrap().split('=').next().unwrap();
        assert!(!ok && said.contains(&format!("no option `{name}`")) && said.contains(has), "{args:?}: {said}");
    }
    // Options it has are not refused.
    let (_, _, said) = multirenderer(&["show", "spine", "--option=fuse=off"]);
    assert!(!said.contains("no option"), "{said}");
    // A flight's are fly's, a number that is none refused before any window opens.
    for option in ["--pitch-limit=-1", "--mouse=x", "--look=x", "--speed=x", "--fast=x"] {
        let (ok, _, said) = multirenderer(&["fly", "spine", "64x40", option]);
        assert!(!ok && said.contains(&format!("bad `{option}`")), "{option}: {said}");
    }
}

/// The checker's `--ways=N` is read by `scores` alone, a count of at least 1.
#[test]
fn the_ways_of_the_checker_are_a_setting_of_scores() {
    let (ok, _, said) = multirenderer(&["scores", "--ways=many"]);
    assert!(!ok && said.contains("--ways: `many` is not a number"), "{said}");
    let (ok, _, said) = multirenderer(&["scores", "--ways=0"]);
    assert!(!ok && said.contains("at least 1"), "{said}");
    let (ok, _, said) = multirenderer(&["fuzz", "--ways=3"]);
    assert!(!ok && said.contains("no option `--ways`"), "{said}");
}

/// Remaking records names the kind of difference the scores gain or the reason they moved:
/// without either, or with an empty reason, refused.
#[test]
fn a_remake_without_the_kind_gained_is_refused() {
    let (ok, _, said) = multirenderer(&["scores", "remake", "any"]);
    assert!(!ok && said.contains("--gained=KIND or --moved=REASON is required"), "{said}");
    let (ok, _, said) = multirenderer(&["scores", "remake", "any", "--moved="]);
    assert!(!ok && said.contains("--moved needs the reason"), "{said}");
}

/// A knob given on the command line by a mode's name is the mode's number;
/// one that is none of the modes is refused naming them. (The first shipped renderer on the
/// host alone with a node whose component has such a knob.)
#[test]
fn a_knob_takes_the_name_of_a_mode() {
    let lib = mr_parts::library();
    let moded = |n: &mr_core::graph::NodeSpec| {
        let knob = lib.component(&n.component)?.knobs.into_iter().find(|k| !k.modes.is_empty())?;
        Some((format!("{}.{}", n.id, knob.name), knob.modes))
    };
    let shipped = mr_testing::shipped();
    let hosted = shipped.iter().filter(|(_, g)| g.topology.units.is_empty());
    let (name, (knob, modes)) = hosted.flat_map(|(name, g)| g.nodes.iter().map(move |n| (name, n))).find_map(|(name, n)| Some((name, moded(n)?))).expect("a knob with modes");
    let edges = |value: &str| {
        let (ok, said, why) = multirenderer(&["show", name, &format!("{knob}={value}")]);
        assert!(ok, "{why}");
        said.lines().filter(|l| l.starts_with("// edge ")).map(str::to_string).collect::<Vec<_>>()
    };
    assert_eq!(edges(modes[0].name), edges(&modes[0].value.to_string()));
    let (ok, _, said) = multirenderer(&["show", name, &format!("{knob}=bogus")]);
    assert!(!ok && said.contains("`bogus`") && modes.iter().all(|m| said.contains(&format!("{} = {}", m.name, m.value))), "{said}");
}

/// `show` prints the program building the graph, then each edge with what came of it, though a
/// feature the view does not request leaves one out.
#[test]
fn show_prints_the_program_and_each_edge_with_what_came_of_it() {
    let program = mr_parts::program("spine").unwrap();
    let (ok, said, err) = multirenderer(&["show", "spine"]);
    assert!(ok, "{err}");
    assert!(said.starts_with(program.text), "{said}");
    let edges = program.graph().unwrap().edges;
    let line = |said: &str, edge: &str| said.lines().find(|l| l.starts_with(&format!("// edge {edge}: "))).unwrap_or_else(|| panic!("{edge} in\n{said}")).to_string();
    edges.iter().for_each(|e| { line(&said, &format!("{} -> {}", e.from, e.to)); });
    // Each line its own edge's notes: what it holds of the view's features among them.
    assert!(line(&said, "world.value -> shade.lights").contains("`shade` reads it"), "{said}");
    let view = line(&said, "view.value -> prim.view");
    assert!(view.contains("`prim` reads it") && view.contains("holds lighting"), "{said}");
    // A feature the view does not request leaves an edge out: the line says so, the others keep
    // their notes.
    let (ok, said, err) = multirenderer(&["show", "spine", "view.lighting=0"]);
    assert!(ok, "{err}");
    assert!(line(&said, "world.value -> shade.lights").contains("left out"), "{said}");
    assert!(line(&said, "view.value -> shade.view").contains("`shade` reads it"), "{said}");
    assert!(line(&said, "view.value -> prim.view").contains("`prim` reads it") && !said.contains("holds lighting"), "{said}");
}

/// Every command takes a renderer by its name alone: a file is refused, saying so, and a name
/// that is none names those there are; also where a worker process would run it.
#[test]
fn a_renderer_is_given_by_its_name_alone() {
    for args in [&["show"][..], &["program"], &["compare", "spine"], &["time"], &["readback"], &["run"], &["run", "--process", "--no-check"]] {
        for (given, says) in [("some/where.graph", "no file is read"), ("nobody", "there are: ")] {
            let (ok, _, said) = multirenderer(&[args, &[given]].concat());
            assert!(!ok && said.contains(&format!("no renderer is named `{given}`")) && said.contains(says), "{args:?}: {said}");
        }
    }
}

/// The default reference, derived from the pipeline's own nodes, is made wherever the command is
/// run from.
#[test]
fn the_default_reference_is_made_from_another_directory() {
    let out = std::env::temp_dir().join(format!("mr-cli-reference-{}.ppm", std::process::id()));
    let ran = Command::new(env!("CARGO_BIN_EXE_multirenderer"))
        .args(["run", "spine", "32x20"])
        .arg(world())
        .arg(format!("image=file:{}", out.display()))
        .current_dir(std::env::temp_dir())
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&out);
    let (said, why) = (String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
    assert!(ran.status.success() && said.contains("pipeline check against spine's derived reference:"), "{said}{why}");
}

/// Without `--world`, a graph whose inputs several worlds could feed is refused, naming the
/// input and the worlds; a world that is none is refused naming those there are.
#[test]
fn a_graph_several_worlds_could_feed_needs_one_chosen() {
    if mr_parts::worlds().len() < 2 {
        return;
    }
    let out = Command::new(env!("CARGO_BIN_EXE_multirenderer")).args(["show", "spine"]).current_dir(env!("CARGO_MANIFEST_DIR")).output().unwrap();
    let why = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && why.contains("`world`") && why.contains(mr_testing::tests_world()) && why.contains("--world=NAME"), "{why}");
    let (ok, _, why) = multirenderer(&["show", "spine", "--world=none_such"]);
    assert!(!ok && why.contains("no world `none_such`"), "{why}");
}
