//! The command line itself.

use std::process::Command;

/// The option choosing the tests' world, which a command running a structure needs where several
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

/// `run` ends once its outputs are handed to sinks that need no one: a file, none. (Left
/// unconnected with a display, an image goes to a window that stays until closed.)
#[test]
fn run_to_a_file_ends() {
    let out = std::env::temp_dir().join(format!("mr-cli-run-{}.ppm", std::process::id()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_multirenderer"))
        .args(["run", "columns", "320x200", "view.media=0"])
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

/// The program run with `args`; a command running a renderer also with the tests' world, its view
/// going without what that renderer lacks of what the world uses.
fn multirenderer(args: &[&str]) -> (bool, String, String) {
    let runs = ["run", "show", "fly", "time"].contains(&args[0]);
    let name = args.get(1).filter(|n| runs && mr_parts::program(n).is_some());
    let lacking = name.map_or(vec![], |n| mr_testing::asking(&mr_testing::unasked(n), &mr_testing::world_uses()).1);
    let more: Vec<String> = runs.then(world).into_iter().chain(lacking.iter().map(|f| format!("view.{f}=0"))).collect();
    bare(&args.iter().copied().chain(more.iter().map(String::as_str)).collect::<Vec<_>>())
}

/// The program run with `args` alone.
fn bare(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_multirenderer")).args(args).current_dir(env!("CARGO_MANIFEST_DIR")).output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

/// An option a command does not have is refused, naming it and the options the command has.
#[test]
fn an_unknown_option_is_refused_naming_the_options_the_command_has() {
    for (args, has) in [
        (&["show", "spine", "--bogus"][..], "--option=NAME=VALUE"),
        (&["run", "spine", "--bogus=3"], "--world=NAME"),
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
    // The test pattern's window has a headroom as a flight's has.
    let (ok, _, said) = multirenderer(&["pattern", "--headroom=x"]);
    assert!(!ok && said.contains("bad `--headroom=x`"), "{said}");
    // A flight's are fly's, a number that is none refused before any window opens.
    for option in ["--pitch-limit=-1", "--mouse=x", "--look=x", "--speed=x", "--fast=x", "--headroom=x", "--headroom=9"] {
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

/// A knob given on the command line by a mode's name is the mode's number;
/// one that is none of the modes is refused naming them. (The first shipped renderer on the
/// host alone with a node whose component has such a knob.)
#[test]
fn a_knob_takes_the_name_of_a_mode() {
    let lib = mr_parts::library();
    let moded = |n: &mr_core::structure::NodeSpec| {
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

/// `show` prints the program building the structure, then each edge with what came of it, though a
/// feature the view does not request leaves one out.
#[test]
fn show_prints_the_program_and_each_edge_with_what_came_of_it() {
    let program = mr_parts::program("spine").unwrap();
    let (ok, said, err) = multirenderer(&["show", "spine"]);
    assert!(ok, "{err}");
    // Every knob of the library as shipped states its default: a start warns of nothing.
    assert!(!err.contains("warning"), "{err}");
    assert!(said.starts_with(program.text), "{said}");
    let edges = program.built().unwrap().edges;
    let line = |said: &str, edge: &str| said.lines().find(|l| l.starts_with(&format!("// edge {edge}: "))).unwrap_or_else(|| panic!("{edge} in\n{said}")).to_string();
    edges.iter().for_each(|e| { line(&said, &format!("{} -> {}", e.from, e.to)); });
    // Each line its own edge's notes: what it holds of the view's features among them.
    assert!(line(&said, "world.value -> shade.sky").contains("`shade` reads it"), "{said}");
    let view = line(&said, "view.value -> prim.view");
    assert!(view.contains("`prim` reads it") && view.contains("holds lighting"), "{said}");
    // A feature the view does not request leaves an edge out: the line says so, the others keep
    // their notes.
    let (ok, said, err) = multirenderer(&["show", "spine", "view.lighting=0"]);
    assert!(ok, "{err}");
    assert!(line(&said, "world.value -> shade.sky").contains("left out"), "{said}");
    assert!(line(&said, "view.value -> shade.view").contains("`shade` reads it"), "{said}");
    assert!(line(&said, "view.value -> prim.view").contains("`prim` reads it") && !said.contains("holds lighting"), "{said}");
}

/// Where a node is given two storages of one world, `show` tells of it for information, naming the
/// node, both inputs, what each is of and where they part, and still shows the program; of one with
/// one storage it tells nothing.
#[test]
fn a_node_given_two_storages_is_told_of_for_information() {
    let told = |name: &str| {
        let (ok, said, why) = multirenderer(&["show", name]);
        // Its devices may not be opened on this machine.
        if !ok && why.contains("cannot be opened for") {
            return None;
        }
        assert!(ok, "{name}: {why}");
        Some(said.lines().filter_map(|l| l.strip_prefix("// information: ")).map(String::from).collect::<Vec<_>>())
    };
    assert_eq!(told("discover-incremental"), Some(vec![]));
    let Some(lines) = told("discover-incremental-gpu") else { return };
    let [line] = &lines[..] else { panic!("one node: {lines:?}") };
    for named in ["`kept`", "`hits` is of `store`", "`volume` of `kept_store`", "part at `world.geometry`"] {
        assert!(line.contains(named), "{named}: {line}");
    }
}

/// Every command takes a renderer by its name alone: a file is refused, saying so, and a name
/// that is none names those there are.
#[test]
fn a_renderer_is_given_by_its_name_alone() {
    for args in [&["show"][..], &["program"], &["time"], &["readback"], &["run"]] {
        for (given, says) in [("some/where.graph", "no file is read"), ("nobody", "there are: ")] {
            let (ok, _, said) = multirenderer(&[args, &[given]].concat());
            assert!(!ok && said.contains(&format!("no renderer is named `{given}`")) && said.contains(says), "{args:?}: {said}");
        }
    }
}

/// Without `--world`, a structure whose inputs several worlds could feed is refused, naming the
/// input and the worlds; a world that is none is refused naming those there are.
#[test]
fn a_structure_several_worlds_could_feed_needs_one_chosen() {
    if mr_parts::worlds().len() < 2 {
        return;
    }
    let out = Command::new(env!("CARGO_BIN_EXE_multirenderer")).args(["show", "spine"]).current_dir(env!("CARGO_MANIFEST_DIR")).output().unwrap();
    let why = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && why.contains("`world`") && why.contains(mr_testing::tests_world()) && why.contains("--world=NAME"), "{why}");
    let (ok, _, why) = multirenderer(&["show", "spine", "--world=none_such"]);
    assert!(!ok && why.contains("no world `none_such`"), "{why}");
}

/// A setting naming a component there is none of is refused as such, naming those there are, not
/// taken as an output's sink.
#[test]
fn an_unknown_component_is_named() {
    let (ok, _, why) = multirenderer(&["run", "spine", "walk=ddda"]);
    assert!(!ok && why.contains("no component `ddda`") && why.contains("there are:") && !why.contains("sink"), "{why}");
}

/// A run of a structure having a feature its view does not request says so.
#[test]
fn a_feature_no_view_requests_is_said() {
    let out = std::env::temp_dir().join(format!("mr-cli-left-{}.ppm", std::process::id()));
    let image = format!("image=file:{}", out.display());
    let (ok, _, why) = multirenderer(&["run", "spine-lit", "32x20", &image]);
    let _ = std::fs::remove_file(&out);
    assert!(ok && why.contains("`extent`") && why.contains("`view`"), "{why}");
}

/// A renderer lacking what its world uses is refused naming it and how to go without; told so, it
/// runs and says what is left out.
#[test]
fn what_a_world_uses_is_asked_for_and_said() {
    let lacking = mr_testing::asking(&mr_testing::unasked("spine"), &mr_testing::world_uses()).1;
    let off: Vec<String> = lacking.iter().map(|f| format!("view.{f}=0")).collect();
    assert!(!off.is_empty(), "the tests' world uses nothing the renderer lacks");
    let (ok, _, why) = bare(&["show", "spine", &world()]);
    assert!(!ok && off.iter().all(|o| why.contains(o)) && lacking.iter().all(|f| why.contains(&format!("requests `{f}`"))), "{why}");
    let world = world();
    let given: Vec<&str> = ["show", "spine", &world].into_iter().chain(off.iter().map(String::as_str)).collect();
    let (ok, _, why) = bare(&given);
    assert!(ok && lacking.iter().all(|f| why.contains(&format!("left out: {f}"))), "{why}");
}

/// The graphs kept as source are listed by the words the editor's picker finds them by, each with
/// what it says of itself.
#[test]
fn the_graphs_kept_as_source_are_listed_by_their_words() {
    let names = |out: &str| out.lines().filter(|l| !l.starts_with(' ')).count();
    let set = mr_editor::graphs::set();
    let (ok, out, why) = bare(&["graphs"]);
    assert!(ok && names(&out) == set.graphs().len(), "{why}{out}");
    let one = &set.listed("")[0];
    assert!(one.description.lines().chain([one.text.as_str()]).all(|l| out.contains(l)), "{out}");
    let (_, component) = one.facts.iter().find(|f| f.0 == "components").unwrap();
    let (ok, out, _) = bare(&["graphs", "list", component]);
    assert!(ok && names(&out) == set.listed(component).len() && out.contains(&one.text), "{out}");
    let (ok, _, why) = bare(&["graphs", "lst"]);
    assert!(!ok && why.contains("list [WORDS...]"), "{why}");
}

/// `parts` ends the line of each component whose checks leave corner cases of its node type
/// untested with those cases, named; no other line says so.
#[test]
fn parts_names_the_corner_cases_a_component_is_not_tested_at() {
    let (ok, said, why) = multirenderer(&["parts"]);
    assert!(ok, "{why}");
    let lib = mr_parts::library();
    let mut marked = 0;
    for line in said.lines().filter(|l| l.starts_with("Component ")) {
        let name = line.split(' ').nth(1).unwrap();
        match mr_core::check::not_fully_tested(&mr_core::check::untested(&lib, name, &lib.component(name).unwrap())) {
            Some(mark) => {
                marked += 1;
                assert!(line.ends_with(&format!(" ({mark})")), "{line}");
            }
            None => assert!(!line.contains("not fully tested"), "{line}"),
        }
    }
    assert!(marked > 0);
}

/// `builds` lists the data nodes keep beside the builds, each with its limit; `builds clear data`
/// removes the data and no build, `builds clear data/LABEL` one node's alone.
#[test]
fn the_data_kept_is_listed_beside_the_builds_and_cleared_alone() {
    let dir = std::env::temp_dir().join(format!("mr-cli-data-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let data = mr_core::on_disk::Data::at(&dir, 1 << 20);
    for label in ["a1", "a2", "a3"] {
        data.write(label, "planted_maker", &[1], &[1, 2, 3]).unwrap();
    }
    let builds = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_multirenderer"));
        let out = command.arg("builds").args(args).env("MR_DATA_DIR", &dir).env("MR_DATA_LIMIT", "3MB").output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    };
    let said = builds(&[]);
    assert!(said.contains("data: keeps 3 files") && said.contains("3000000 for all data (MR_DATA_LIMIT)"), "{said}");
    assert!(said.contains("data/a2") && said.contains("made by `planted_maker`"), "{said}");
    assert!(said.lines().any(|l| l.contains(": keeps") && l.contains(" builds, ")), "{said}");
    assert!(builds(&["clear", "data/a2"]).contains("removed data/a2"));
    assert_eq!(data.list().files.len(), 2);
    let said = builds(&["clear", "data"]);
    assert!(said.contains("data: removed 2 files") && said.contains("data: keeps 0 files"), "{said}");
    assert_eq!(said.matches(": removed").count(), 1, "more than the data removed: {said}");
    let _ = std::fs::remove_dir_all(&dir);
}
