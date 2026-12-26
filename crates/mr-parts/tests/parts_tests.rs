//! The integration tests of mr-parts as one test target, so that a change builds one test crate
//! here, not one per file: each file of `tests/` is a module of it, kept where it is (a module
//! shared by several loaded once here); the guard below holds that each is listed, here and
//! in every crate so tested. A test starting this binary again names
//! its child test by its module path (`mr_testing::test_name`); `scripts/check.py` runs each
//! module in processes of its own.

// Shared by several modules, loaded once.
#[path = "naming/mod.rs"] mod naming;

#[path = "added_parts.rs"] mod added_parts;
#[path = "anisotropic.rs"] mod anisotropic;
#[path = "area_light.rs"] mod area_light;
#[path = "asked_outputs.rs"] mod asked_outputs;
#[path = "asynchronous.rs"] mod asynchronous;
#[path = "behind_blocks.rs"] mod behind_blocks;
#[path = "binding.rs"] mod binding;
#[path = "boundary.rs"] mod boundary;
#[path = "builds.rs"] mod builds;
#[path = "camera_axes.rs"] mod camera_axes;
#[path = "cases.rs"] mod cases;
#[path = "categories.rs"] mod categories;
#[path = "chain.rs"] mod chain;
#[path = "closes.rs"] mod closes;
#[path = "columns.rs"] mod columns;
#[path = "component.rs"] mod component;
#[path = "contract.rs"] mod contract;
#[path = "cursors.rs"] mod cursors;
#[path = "day.rs"] mod day;
#[path = "discover.rs"] mod discover;
#[path = "discover_incremental.rs"] mod discover_incremental;
#[path = "display.rs"] mod display;
#[path = "edits.rs"] mod edits;
#[path = "elements_once.rs"] mod elements_once;
#[path = "extent.rs"] mod extent;
#[path = "failure.rs"] mod failure;
#[path = "faintest_light.rs"] mod faintest_light;
#[path = "reaches.rs"] mod reaches;
#[path = "far.rs"] mod far;
#[path = "features.rs"] mod features;
#[path = "first_frame_rounds.rs"] mod first_frame_rounds;
#[path = "flown.rs"] mod flown;
#[path = "filled.rs"] mod filled;
#[path = "folding.rs"] mod folding;
#[path = "footprint.rs"] mod footprint;
#[path = "form.rs"] mod form;
#[path = "frame_number.rs"] mod frame_number;
#[path = "fuzz.rs"] mod fuzz;
#[path = "gates.rs"] mod gates;
#[path = "given_parts.rs"] mod given_parts;
#[path = "groups.rs"] mod groups;
#[path = "guard.rs"] mod guard;
#[path = "host.rs"] mod host;
#[path = "identity.rs"] mod identity;
#[path = "input_kinds.rs"] mod input_kinds;
#[path = "jittered_shading.rs"] mod jittered_shading;
#[path = "joints.rs"] mod joints;
#[path = "kept.rs"] mod kept;
#[path = "knob_grids.rs"] mod knob_grids;
#[path = "knob_ranges.rs"] mod knob_ranges;
#[path = "late.rs"] mod late;
#[path = "light_share.rs"] mod light_share;
#[path = "linked.rs"] mod linked;
#[path = "lists.rs"] mod lists;
#[path = "lockstep.rs"] mod lockstep;
#[path = "made.rs"] mod made;
#[path = "make_once.rs"] mod make_once;
#[path = "measures.rs"] mod measures;
#[path = "member_ports.rs"] mod member_ports;
#[path = "mesh.rs"] mod mesh;
#[path = "mip_levels.rs"] mod mip_levels;
#[path = "needed_parts.rs"] mod needed_parts;
#[path = "observe.rs"] mod observe;
#[path = "one_library.rs"] mod one_library;
#[path = "open_compiled.rs"] mod open_compiled;
#[path = "optional.rs"] mod optional;
#[path = "orientation.rs"] mod orientation;
#[path = "parts.rs"] mod parts;
#[path = "picture_files.rs"] mod picture_files;
#[path = "pictures_sheet.rs"] mod pictures_sheet;
#[path = "place_on_gpu.rs"] mod place_on_gpu;
#[path = "process.rs"] mod process;
#[path = "programs.rs"] mod programs;
#[path = "ray_direction.rs"] mod ray_direction;
#[path = "recompiling.rs"] mod recompiling;
#[path = "refed.rs"] mod refed;
#[path = "references.rs"] mod references;
#[path = "rounds.rs"] mod rounds;
#[path = "rounds_on_device.rs"] mod rounds_on_device;
#[path = "sampled.rs"] mod sampled;
#[path = "scalar_calls.rs"] mod scalar_calls;
#[path = "schedule.rs"] mod schedule;
#[path = "settings.rs"] mod settings;
#[path = "settling.rs"] mod settling;
#[path = "shapes.rs"] mod shapes;
#[path = "shares.rs"] mod shares;
#[path = "side_by_side.rs"] mod side_by_side;
#[path = "speed.rs"] mod speed;
#[path = "spine.rs"] mod spine;
#[path = "split.rs"] mod split;
#[path = "split_type.rs"] mod split_type;
#[path = "state_reads.rs"] mod state_reads;
#[path = "swaps.rs"] mod swaps;
#[path = "streams.rs"] mod streams;
#[path = "switching.rs"] mod switching;
#[path = "textured_shading.rs"] mod textured_shading;
#[path = "textures.rs"] mod textures;
#[path = "topology.rs"] mod topology;
#[path = "triangle_edges.rs"] mod triangle_edges;
#[path = "triangle_orientation.rs"] mod triangle_orientation;
#[path = "truth.rs"] mod truth;
#[path = "uploads.rs"] mod uploads;
#[path = "view_features.rs"] mod view_features;
#[path = "ways.rs"] mod ways;
#[path = "world_parts.rs"] mod world_parts;
#[path = "world_pictures.rs"] mod world_pictures;
#[path = "worlds.rs"] mod worlds;
#[path = "written_form.rs"] mod written_form;


use std::{fs, path::Path};

/// The files `NAME.rs` of `dir` but `root` (a test crate's root there) that `root` does not hold
/// as the module `#[path = "NAME.rs"] mod NAME;`, by name.
fn unlisted(dir: &Path, root: &str) -> Vec<String> {
    let text = fs::read_to_string(dir.join(root)).expect("the test crate's root");
    let mut out: Vec<String> = fs::read_dir(dir)
        .expect("the tests' directory")
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".rs").map(str::to_owned))
        .filter(|n| format!("{n}.rs") != root && !text.lines().any(|l| l.trim() == format!("#[path = \"{n}.rs\"] mod {n};")))
        .collect();
    out.sort();
    out
}

/// Every crate whose integration tests are one target (its manifest saying `autotests = false`,
/// the target's root the path of its `[[test]]`) holds each other file of its `tests/` as a
/// module, or that file's tests would run nowhere; a file planted beside a copy of a root is
/// named so.
#[test]
fn every_test_file_is_a_module() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut roots = vec![];
    for e in fs::read_dir(&crates).unwrap().flatten() {
        let manifest = fs::read_to_string(e.path().join("Cargo.toml")).unwrap_or_default();
        if !manifest.lines().any(|l| l.trim() == "autotests = false") {
            continue;
        }
        let test = manifest.split("[[test]]").nth(1).unwrap_or_default();
        let root = test.lines().find_map(|l| l.trim().strip_prefix("path = \"tests/")?.strip_suffix('"'));
        let root = root.unwrap_or_else(|| panic!("{}: autotests off and no `[[test]]` path", e.path().display()));
        roots.push((e.path().join("tests"), root.to_owned()));
    }
    assert!(roots.iter().any(|(_, r)| r == "parts_tests.rs"), "this crate's own root not found: {roots:?}");
    for (dir, root) in &roots {
        let missing = unlisted(dir, root);
        assert!(missing.is_empty(), "files of {} not listed in {root} as `#[path = \"NAME.rs\"] mod NAME;`: {missing:?}", dir.display());
    }
    let planted = std::env::temp_dir().join(format!("unlisted-{}", std::process::id()));
    let _ = fs::remove_dir_all(&planted);
    fs::create_dir_all(&planted).unwrap();
    fs::copy(roots[0].0.join(&roots[0].1), planted.join(&roots[0].1)).unwrap();
    fs::write(planted.join("planted_file.rs"), "").unwrap();
    let named = unlisted(&planted, &roots[0].1);
    fs::remove_dir_all(&planted).unwrap();
    assert_eq!(named, ["planted_file"], "a planted file left unlisted is named");
}
