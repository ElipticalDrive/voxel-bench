//! Graphs the CPU executor runs as passes no region fused before (G45's first unfused
//! shapes): a drawer reading the geometry's faces straight (it transforms them itself), a
//! culling over another's culled set, a face source's lookup storage kept as a pass, cubes
//! drawn as their faces, a shading without a shadow site, the column march's shadow rays over
//! a heightmap of their own, CPU discovery's rays walking `incremental`. Each runs; where it computes the same image as a shipped graph,
//! its frames are that graph's, pixel for pixel.

use std::path::{Path, PathBuf};
use std::process::Command;

fn dir() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("unfused")
}

/// The terrain, the camera orbiting.
const TERRAIN: &str = r#"generator = { type = "terrain", seed = 3 }
camera = { type = "orbit", center = [0, 30, 0], radius = 40, height = 20, period = 600 }"#;

/// Runs a one-renderer plan of `edits` on `graph` with the camera orbiting, saving every
/// frame: its success and log.
fn launch(name: &str, graph: &str, edits: &str) -> (bool, String) {
    launch_in(name, graph, edits, TERRAIN, r#"["unlit", "lit"]"#)
}

/// [`launch`] in another scene (the `[scene]` table's lines) and pass modes.
fn launch_in(name: &str, graph: &str, edits: &str, scene: &str, modes: &str) -> (bool, String) {
    launch_opts(name, graph, edits, scene, modes, "{}")
}

/// [`launch_in`] with the pipeline's own knobs (`options`, an inline table).
fn launch_opts(name: &str, graph: &str, edits: &str, scene: &str, modes: &str, options: &str) -> (bool, String) {
    let d = dir().join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let plan = format!(
        r#"[scene]
{scene}
[run]
frames = 4
warmup = 0
resolution = [48, 32]
modes = {modes}
view_radius = 2
[[renderer]]
graph = "{graph}"
edits = [{edits}]
options = {options}
[output]
dir = {:?}
save = {{ every = 1 }}
compare = {{ every = 1 }}
"#,
        d.join("out").to_str().unwrap(),
    );
    std::fs::write(d.join("plan.toml"), plan).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_multirenderer")).arg("run").arg(d.join("plan.toml")).env("RUST_LOG", "warn").output().unwrap();
    (o.status.success(), String::from_utf8_lossy(&o.stderr).into_owned() + &String::from_utf8_lossy(&o.stdout))
}

/// The frames a run's renderer saved, per pass mode (by file name, in frame order).
fn images(name: &str, mode: &str) -> Vec<Vec<u8>> {
    fn all(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                all(&p, out);
            } else if p.extension().is_some_and(|e| e == "png") && !p.to_string_lossy().contains("diff") {
                out.push(p);
            }
        }
    }
    let mut paths = vec![];
    all(&dir().join(name).join("out"), &mut paths);
    // The renderer's own (the references differ by executor: the GPU's adds a pick-like one).
    paths.retain(|p| p.to_string_lossy().contains(&format!("-{mode}/")) && !p.to_string_lossy().contains("cpu-reference"));
    paths.sort();
    paths.iter().map(|p| std::fs::read(p).unwrap()).collect()
}

/// Runs `graph` with `edits` (it must run) and, for each mode in `same`, compares its frames
/// with the plain graph's (`plain_edits` on it).
fn check(graph: &str, plain_edits: &str, edits: &str, same: &[&str]) {
    // Directories by the case (the tests run in parallel, each its own plain run).
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (graph, plain_edits, edits).hash(&mut h);
    let case = h.finish();
    let plain = format!("{graph}-{case:x}-plain");
    let (ok, log) = launch(&plain, graph, plain_edits);
    assert!(ok, "{graph} [{plain_edits}]: {log}");
    let name = format!("{graph}-{case:x}");
    let (ok, log) = launch(&name, graph, edits);
    assert!(ok, "{graph} [{edits}] does not run: {log}");
    for mode in ["unlit", "lit"] {
        let (p, u) = (images(&plain, mode), images(&name, mode));
        assert!(!u.is_empty() && p.len() == u.len(), "{graph} [{edits}] {mode}: {} and {} frames saved", p.len(), u.len());
        if same.contains(&mode) {
            assert!(p == u, "{graph} [{edits}] {mode}: the frames differ from the plain graph's");
        } else {
            // Where the image is not the same (no shadow rays, lit), it shows.
            assert!(p != u, "{graph} [{edits}] {mode}: the frames are the plain graph's");
        }
    }
    // The frames show surfaces (lit and unlit tell them apart; the sky alone would not). The
    // last: a graph drawing a frame late shows the sky first.
    assert!(images(&name, "unlit").last() != images(&name, "lit").last(), "{graph} [{edits}]: unlit and lit frames are the same (no surface drawn?)");
}

const BOTH: &[&str] = &["unlit", "lit"];
const DEFERRED: &str = r#"{ node = "shading", knobs = { placement = "deferred" } }"#;

#[test]
fn raster_drawer_reads_the_geometry_straight() {
    let straight = r#"{ node = "draw", input = "faces", from = "geometry" }, { remove = "visibility" }"#;
    check("raster-cpu", "", straight, BOTH);
    check("raster-cpu", DEFERRED, &format!("{straight}, {DEFERRED}"), BOTH);
}

#[test]
fn raster_culling_over_a_culled_set() {
    let twice = r#"{ add = "cull2", role = "visibility", component = "faces" }, { node = "cull2", input = "faces", from = "visibility" }, { node = "draw", input = "faces", from = "cull2" }"#;
    check("raster-cpu", "", twice, BOTH);
}

/// raster-cpu with its culling placed on a GPU (either): the CPU executor runs it as its own
/// (it culls on the host either way, as the GPU rasteriser's does); no GPU needed.
#[test]
fn raster_culling_placed_on_a_gpu() {
    for d in ["gpu", "gpu1"] {
        check("raster-cpu", "", &format!(r#"{{ node = "visibility", device = "{d}" }}"#), BOTH);
    }
}

#[test]
fn raster_lookup_storage_kept_as_a_pass() {
    // The shadow rays' storage as the lookup, then a storage of its own (voxels, heights).
    check("raster-cpu", "", r#"{ node = "visibility", input = "storage", from = "storage" }"#, BOTH);
    for c in ["bits", "heightmap"] {
        check("raster-cpu", "", &format!(r#"{{ node = "visibility", input = "storage", from = {{ role = "storage", component = "{c}" }} }}, {{ node = "storage-2", input = "changes", from = "world" }}"#), BOTH);
    }
}

#[test]
fn raster_draws_cubes_as_their_faces() {
    // Every face of a surface block: the depth test leaves the exposed ones, as greedy's.
    check("raster-cpu", "", r#"{ node = "geometry", component = "cubes" }"#, BOTH);
}

#[test]
fn shading_without_a_shadow_site() {
    // Unlit frames need no shadow rays: the same.
    let raster = r#"{ node = "shading", unbind = "shadow" }, { remove = "kernel" }, { remove = "storage" }"#;
    check("raster-cpu", "", raster, &["unlit"]);
    check("raster-cpu", DEFERRED, &format!("{raster}, {DEFERRED}"), &["unlit"]);
    let columns = r#"{ node = "shading", unbind = "shadow" }, { remove = "kernel" }"#;
    check("columns-cpu", "", columns, &["unlit"]);
    check("columns-cpu", DEFERRED, &format!("{columns}, {DEFERRED}"), &["unlit"]);
}

#[test]
fn columns_shadow_rays_over_a_heightmap_of_their_own() {
    let own = r#"{ node = "kernel", input = "storage", from = { role = "storage", component = "heightmap" } }, { node = "storage-2", input = "changes", from = "world" }"#;
    check("columns-cpu", "", own, BOTH);
    check("columns-cpu", DEFERRED, &format!("{own}, {DEFERRED}"), BOTH);
}

#[test]
fn raster_draws_boxes_and_points_as_their_faces() {
    // The exposed block faces each stands for: naive's quads (culled), the same image.
    let plain = r#"{ node = "geometry", component = "naive" }"#;
    let straight = r#"{ node = "draw", input = "faces", from = "geometry" }, { remove = "visibility" }"#;
    for c in ["boxes", "points"] {
        check("raster-cpu", plain, &format!(r#"{{ node = "geometry", component = "{c}" }}"#), BOTH);
        check("raster-cpu", &format!("{plain}, {straight}"), &format!(r#"{{ node = "geometry", component = "{c}" }}, {straight}"#), BOTH);
    }
}

/// Run `name`'s score against the reference, over its passes (unlit, lit): the lowest median
/// PSNR and the highest median share of bad pixels (%), over the frames (the median: a run
/// with an edge timed `prev` draws a blank first frame, the hold's value before any).
fn score(name: &str) -> (f64, f64) {
    fn find(dir: &Path) -> Option<PathBuf> {
        std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find_map(|p| if p.is_dir() { find(&p) } else { (p.file_name()? == "report.json").then_some(p) })
    }
    let p = find(&dir().join(name).join("out")).expect("a report");
    let passes = serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(p).unwrap()).unwrap();
    let (mut psnr, mut bad) = (f64::MAX, 0.0f64);
    for r in passes.as_array().unwrap().iter().filter(|r| !r["label"].as_str().unwrap_or("").ends_with("(ref)")) {
        assert!(r["error"].is_null(), "{name}: {}", r["error"]);
        let q = &r["quality"];
        psnr = psnr.min(q["psnr"]["p50"].as_f64().unwrap_or_else(|| panic!("{name}: no quality score in {r}")));
        bad = bad.max(q["bad_pct"]["p50"].as_f64().unwrap_or_else(|| panic!("{name}: no bad pixels in {q}")));
    }
    (psnr, bad)
}

/// CPU discovery (`quadtree`, `cluster`) drawn by the CPU rasteriser: in the drawer's frame
/// (faces `now`), a frame late (`prev`), through a culling node, deferred. Against the
/// reference, in the drawer's frame it scores as raster-cpu's meshed faces do (measured
/// 2026-11-27: both 99 dB, 0 % bad on this world: discovery found every visible face); a frame
/// late it draws the faces found from the last frame's camera from this one's, so what came
/// into view since is missing (measured: 19-21 dB, 3-5 % bad at the orbit's 0.4 blocks a frame).
#[test]
fn raster_draws_cpu_discovery() {
    let (ok, log) = launch("discovery-meshed", "raster-cpu", "");
    assert!(ok, "{log}");
    let (meshed, meshed_bad) = score("discovery-meshed");
    for c in ["quadtree", "cluster"] {
        let found = format!(r#"{{ add = "disc", role = "visibility", component = "{c}" }}, {{ node = "disc", input = "exposure", from = "storage" }}, {{ node = "disc", input = "rays", from = "kernel" }}"#);
        let drawn = r#"{ remove = "visibility" }, { remove = "geometry" }"#;
        // Each case's allowance against the meshed score: dB below it, points of bad pixels
        // above it.
        let cases = [
            ("now", format!(r#"{found}, {{ node = "draw", input = "faces", from = "disc" }}, {drawn}"#), (1.0, 0.5)),
            ("prev", format!(r#"{found}, {{ node = "draw", input = "faces", from = "disc" }}, {{ node = "draw", input = "faces", when = "prev" }}, {drawn}"#), (90.0, 8.0)),
            ("culled", format!(r#"{found}, {{ node = "visibility", input = "faces", from = "disc" }}, {{ remove = "geometry" }}"#), (1.0, 0.5)),
            ("deferred", format!(r#"{found}, {{ node = "draw", input = "faces", from = "disc" }}, {drawn}, {DEFERRED}"#), (1.0, 0.5)),
        ];
        for (how, edits, (db, pts)) in cases {
            let name = format!("discovery-{c}-{how}");
            let (ok, log) = launch(&name, "raster-cpu", &edits);
            assert!(ok, "{c} {how}: {log}");
            let (p, bad) = score(&name);
            println!("{c} {how}: {p:.1} dB, {bad:.2} % bad (meshed {meshed:.1} dB, {meshed_bad:.2} %)");
            assert!(p > meshed - db && bad < meshed_bad + pts, "{c} {how}: {p:.1} dB, {bad:.2} % bad; meshed {meshed:.1} dB, {meshed_bad:.2} %");
            // The last frame: a frame-late graph's first may be the sky.
            assert!(images(&name, "unlit").last() != images(&name, "lit").last(), "{c} {how}: no surface drawn");
        }
    }
}

/// CPU discovery whose exposure tests read another storage than its rays walk: storages hold
/// the same blocks, so the frames are the one-storage graph's, pixel for pixel.
#[test]
fn raster_cpu_discovery_exposure_in_another_storage() {
    let found = r#"{ add = "disc", role = "visibility", component = "quadtree" }, { node = "disc", input = "rays", from = "kernel" }, { node = "draw", input = "faces", from = "disc" }, { remove = "visibility" }, { remove = "geometry" }"#;
    let one = format!(r#"{found}, {{ node = "disc", input = "exposure", from = "storage" }}"#);
    for c in ["hashed", "bits"] {
        let two = format!(r#"{found}, {{ node = "disc", input = "exposure", from = {{ role = "storage", component = "{c}" }} }}, {{ node = "storage-2", input = "changes", from = "world" }}"#);
        check("raster-cpu", &one, &two, BOTH);
    }
}

/// CPU discovery whose rays walk with `incremental` (a kernel of their own; the shadow rays
/// keep refloor): both walks find the same first cell, so the frames are refloor's, pixel for
/// pixel.
#[test]
fn raster_cpu_discovery_walks_incremental() {
    let found = r#"{ add = "disc", role = "visibility", component = "quadtree" }, { node = "disc", input = "exposure", from = "storage" }, { node = "disc", input = "rays", from = "k2" }, { node = "draw", input = "faces", from = "disc" }, { remove = "visibility" }, { remove = "geometry" }"#;
    let walk = |c: &str| format!(r#"{{ add = "k2", role = "traversal", component = "{c}" }}, {{ node = "k2", input = "storage", from = "storage" }}, {found}"#);
    check("raster-cpu", &walk("refloor"), &walk("incremental"), BOTH);
}

/// The ray caster over a heightmap's march (`heightfield` as its primary kernel), run by the
/// columns region: one ray per pixel through the same heightmap. Against the reference it
/// scores at least as columns-cpu's march does, within `CAST_DB` and `CAST_BAD` points
/// (measured 2026-11-27, the worse of unlit and lit at 48x32: the caster 26.2 dB, 5.6 % bad;
/// the column march 17.4 dB, 34.6 %; why the march scores so low here is not looked into).
#[test]
fn raycast_over_a_heightfield() {
    let (ok, log) = launch("heightfield-columns", "columns-cpu", "");
    assert!(ok, "{log}");
    let (columns, columns_bad) = score("heightfield-columns");
    for (how, edits) in [("inline", CAST.to_string()), ("deferred", format!("{CAST}, {DEFERRED}"))] {
        let name = format!("heightfield-{how}");
        let (ok, log) = launch(&name, "columns-cpu", &edits);
        assert!(ok, "{how}: {log}");
        let (p, bad) = score(&name);
        println!("raycast {how}: {p:.1} dB, {bad:.2} % bad (columns {columns:.1} dB, {columns_bad:.2} %)");
        assert!(p > columns - CAST_DB && bad < columns_bad + CAST_BAD, "{how}: {p:.1} dB, {bad:.2} % bad; columns {columns:.1} dB, {columns_bad:.2} %");
        assert!(images(&name, "unlit")[0] != images(&name, "lit")[0], "{how}: no surface drawn");
    }
}

const CAST_DB: f64 = 1.0;
const CAST_BAD: f64 = 1.0;
/// The column march's graph with the ray caster in the march's place, its primary rays the
/// heightmap's march (`kernel`, `heightfield`).
const CAST: &str = r#"{ add = "caster", role = "visibility", component = "raycast" }, { node = "caster", input = "primary", from = "kernel" }, { node = "shading", input = "hits", from = "caster" }, { remove = "visibility" }"#;

/// GPU: the ray caster over a heightmap's march, run by the GPU columns region (one ray per
/// pixel through the heightmap's `hm_trace`), inline and deferred. Against the reference it
/// scores as the CPU's caster over the same graph does (the same walk; the GPU's float
/// arithmetic differs), within `CAST_DB` and `CAST_BAD` points. Needs a GPU (`--ignored`).
#[test]
#[ignore = "needs a GPU"]
fn gpu_raycast_over_a_heightfield() {
    for (how, edits) in [("inline", CAST.to_string()), ("deferred", format!("{CAST}, {DEFERRED}"))] {
        let (cpu, gpu) = (format!("gpu-heightfield-{how}-cpu"), format!("gpu-heightfield-{how}"));
        let (ok, log) = launch(&cpu, "columns-cpu", &edits);
        assert!(ok, "cpu {how}: {log}");
        let (ok, log) = launch(&gpu, "columns-gpu", &edits);
        assert!(ok, "gpu {how}: {log}");
        let ((c, c_bad), (g, g_bad)) = (score(&cpu), score(&gpu));
        println!("gpu raycast {how}: {g:.1} dB, {g_bad:.2} % bad (cpu {c:.1} dB, {c_bad:.2} %)");
        assert!(g > c - CAST_DB && g_bad < c_bad + CAST_BAD, "{how}: {g:.1} dB, {g_bad:.2} % bad; cpu {c:.1} dB, {c_bad:.2} %");
        assert!(images(&gpu, "unlit")[0] != images(&gpu, "lit")[0], "{how}: no surface drawn");
    }
}

/// GPU: the drawer reads the geometry's faces straight (no culling node): every chunk's faces
/// drawn, the same image as culled (the culling only leaves out what the depth test and the
/// hardware's back-face culling would). Needs a GPU (`--ignored`).
#[test]
#[ignore = "needs a GPU"]
fn gpu_drawer_reads_the_geometry_straight() {
    let straight = r#"{ node = "draw", input = "faces", from = "geometry" }, { remove = "visibility" }"#;
    check("raster-gpu", "", straight, BOTH);
    let gbuffer = r#"{ node = "draw", component = "gbuffer" }"#;
    check("raster-gpu", gbuffer, &format!("{straight}, {gbuffer}"), BOTH);
    let naive = r#"{ node = "geometry", component = "naive" }"#;
    check("raster-gpu", naive, &format!("{straight}, {naive}"), BOTH);
}

/// GPU: the rasteriser's culling placed on the CPU (cross-device: its culled draws cross to the
/// GPU drawer). The culling culls on the host in either place, so the frames are the shipped
/// graph's, with its drawers and with two cullings, one on each device.
#[test]
#[ignore = "needs a GPU"]
fn gpu_raster_culling_on_the_cpu() {
    let cpu = r#"{ node = "visibility", device = "cpu" }"#;
    check("raster-gpu", "", cpu, BOTH);
    let gbuffer = r#"{ node = "draw", component = "gbuffer" }"#;
    check("raster-gpu", gbuffer, &format!("{cpu}, {gbuffer}"), BOTH);
    let twice = r#"{ add = "cull2", role = "visibility", component = "faces" }, { node = "cull2", input = "faces", from = "visibility" }, { node = "draw", input = "faces", from = "cull2" }"#;
    check("raster-gpu", "", &format!("{twice}, {cpu}"), BOTH);
}

/// GPU drawers whose shading runs on the CPU (a graph cut at the shading's hits: the drawer's
/// records read back and shaded by the CPU's deferred pass, its shadow rays walking a CPU
/// storage): raster-cpu with a GPU drawer (run by the GPU executor), raster-gpu with its
/// shading and shadow site moved to the CPU, forward (drawn as records) and deferred, and
/// discover-cpu's drawer shaded on the CPU (its own shadow storage, or discovery's). Each
/// scores against the reference as the all-GPU deferred graph does (the same records, the
/// same lighting model), within `DB` dB and `PTS` points of bad pixels; lit frames show
/// shadows (they differ from `shadows = "none"`).
#[test]
#[ignore = "needs a GPU"]
fn gpu_records_shaded_on_the_cpu() {
    const DB: f64 = 1.0;
    const PTS: f64 = 0.5;
    let gbuffer = r#"{ remove = "meshes" }, { node = "draw", component = "gbuffer" }"#;
    let (ok, log) = launch("host-gpu-shaded", "raster-gpu", gbuffer);
    assert!(ok, "{log}");
    let (gpu, gpu_bad) = score("host-gpu-shaded");
    let on_cpu = r#"{ node = "shading", device = "cpu" }, { node = "storage", device = "cpu" }, { node = "kernel", device = "cpu" }"#;
    let cases = [
        ("raster-cpu", "gbuffer", r#"{ node = "draw", component = "gbuffer" }"#.to_string()),
        ("raster-cpu", "visbuffer", r#"{ node = "draw", component = "visbuffer" }"#.to_string()),
        ("raster-gpu", "gbuffer", format!("{gbuffer}, {on_cpu}")),
        ("raster-gpu", "forward", format!(r#"{{ remove = "meshes" }}, {on_cpu}"#)),
        ("discover-cpu", "gbuffer", r#"{ node = "draw", component = "gbuffer" }, { node = "shading", device = "cpu" }, { node = "shadow.storage", device = "cpu" }, { node = "shadow.kernel", device = "cpu" }"#.to_string()),
        ("discover-cpu", "shared", r#"{ node = "shading", device = "cpu" }, { node = "shading", input = "shadow", from = "kernel" }, { remove = "shadow.kernel" }, { remove = "shadow.storage" }"#.to_string()),
    ];
    for (graph, how, edits) in cases {
        let name = format!("host-{graph}-{how}");
        let (ok, log) = launch(&name, graph, &edits);
        assert!(ok, "{graph} {how}: {log}");
        let (p, bad) = score(&name);
        println!("{graph} {how}: {p:.1} dB, {bad:.2} % bad (GPU-shaded {gpu:.1} dB, {gpu_bad:.2} %)");
        assert!(p > gpu - DB && bad < gpu_bad + PTS, "{graph} {how}: {p:.1} dB, {bad:.2} % bad; GPU-shaded {gpu:.1} dB, {gpu_bad:.2} %");
        let unshadowed = format!("{name}-none");
        let (ok, log) = launch(&unshadowed, graph, &format!(r#"{edits}, {{ node = "shading", knobs = {{ shadows = "none" }} }}"#));
        assert!(ok, "{graph} {how} unshadowed: {log}");
        assert!(images(&name, "unlit") == images(&unshadowed, "unlit"), "{graph} {how}: unlit frames depend on shadows");
        assert!(images(&name, "lit") != images(&unshadowed, "lit"), "{graph} {how}: lit frames show no shadows");
    }
}

/// The CPU rasteriser's frame shaded on a GPU (a graph cut at the shading's hits, the other
/// way: the CPU draws hit records, uploaded each frame to the shading's edge on the GPU, whose
/// deferred pass shades them): raster-cpu with its shading and shadow site moved to the GPU,
/// over meshed faces and over CPU discovery a frame late, and with no shadow site; path
/// tracing over the records runs. The GPU shades what the CPU's deferred pass shades, so the
/// frames are the all-CPU graph's, pixel for pixel.
#[test]
#[ignore = "needs a GPU"]
fn gpu_shading_of_cpu_records() {
    let on_gpu = r#"{ node = "shading", device = "gpu" }, { node = "storage", device = "gpu" }, { node = "kernel", device = "gpu" }"#;
    check("raster-cpu", DEFERRED, &format!("{DEFERRED}, {on_gpu}"), BOTH);
    // CPU discovery drawn a frame late (its rays walk a CPU storage of their own).
    let found = r#"{ add = "disc", role = "visibility", component = "quadtree" }, { node = "disc", input = "exposure", from = { role = "storage", component = "bricks" } }, { node = "storage-2", input = "changes", from = "world" }, { add = "k2", role = "traversal", component = "refloor" }, { node = "k2", input = "storage", from = "storage-2" }, { node = "disc", input = "rays", from = "k2" }, { node = "draw", input = "faces", from = "disc" }, { node = "draw", input = "faces", when = "prev" }, { remove = "visibility" }, { remove = "geometry" }"#;
    check("raster-cpu", &format!("{found}, {DEFERRED}"), &format!("{found}, {DEFERRED}, {on_gpu}"), BOTH);
    // No shadow site: unlit frames the same, lit ones without shadows.
    let unshadowed = r#"{ node = "shading", unbind = "shadow" }, { remove = "kernel" }, { remove = "storage" }"#;
    check("raster-cpu", DEFERRED, &format!(r#"{DEFERRED}, {unshadowed}, {{ node = "shading", device = "gpu" }}"#), &["unlit"]);
    // Path tracing over the CPU's records: it runs and draws.
    let (ok, log) = launch("drawn-raster-cpu-pathtrace", "raster-cpu", &format!(r#"{on_gpu}, {{ node = "shading", component = "pathtrace" }}, {{ node = "shading", input = "bounce", from = "kernel" }}"#));
    assert!(ok, "pathtrace: {log}");
    assert!(images("drawn-raster-cpu-pathtrace", "unlit")[0] != images("drawn-raster-cpu-pathtrace", "lit")[0], "pathtrace: no surface drawn");
}

/// GPU ray queries through a culling: they trace its culled set (the chunks in view, the face
/// directions turned to the camera), so the primary rays see what the shipped graph's do
/// (unlit frames the same) and the shadow rays miss the casters culled away (lit frames
/// differ), over quads and over boxes, on either device's culling.
#[test]
#[ignore = "needs a GPU"]
fn gpu_ray_queries_trace_a_culled_set() {
    let culled = r#"{ add = "cull", role = "visibility", component = "faces" }, { node = "cull", input = "faces", from = "geometry" }, { node = "kernel", input = "geometry", from = "cull" }"#;
    check("rayquery-gpu", "", culled, &["unlit"]);
    let boxes = r#"{ node = "geometry", component = "boxes" }"#;
    check("rayquery-gpu", boxes, &format!("{boxes}, {culled}"), &["unlit"]);
    let cpu = r#"{ node = "cull", device = "cpu" }"#;
    check("rayquery-gpu", "", &format!("{culled}, {cpu}"), &["unlit"]);
}

/// GPU splats through a culling: they splat its culled set (the points of the chunks in view,
/// through the face directions turned to the camera), which holds every point a pixel shows,
/// so the frames are the shipped graph's (the shadow rays walk the storage, not the points),
/// over points and over quads as their blocks, on either device's culling, with or without
/// the culling's lookup storage (read by nothing here).
#[test]
#[ignore = "needs a GPU"]
fn gpu_splats_splat_a_culled_set() {
    let culled = r#"{ add = "cull", role = "visibility", component = "faces" }, { node = "cull", input = "faces", from = "geometry" }, { node = "visibility", input = "points", from = "cull" }"#;
    check("splat-gpu", "", culled, BOTH);
    let greedy = r#"{ node = "geometry", component = "greedy" }"#;
    check("splat-gpu", greedy, &format!("{greedy}, {culled}"), BOTH);
    let cpu = r#"{ node = "cull", device = "cpu" }"#;
    check("splat-gpu", "", &format!("{culled}, {cpu}"), BOTH);
    let lookup = r#"{ node = "cull", input = "storage", from = "storage" }"#;
    check("splat-gpu", "", &format!("{culled}, {lookup}"), BOTH);
}

/// GPU splats of CPU discovery's face set (`quadtree`, `cluster`): a point per block with a
/// discovered face, splatted through those faces (or, `through = "exposed"`, through every
/// exposed face of the block, as a geometry's points). Discovered for the frame's camera, the
/// set holds every block a pixel shows, and a splat's depth is where the pixel's ray enters
/// its block, so the frames are splat-gpu's (all exposed blocks) pixel for pixel where
/// discovery is complete; scored against the reference, they score as splat-gpu does.
#[test]
#[ignore = "needs a GPU"]
fn gpu_splats_cpu_discovery() {
    let (ok, log) = launch("splat-all", "splat-gpu", "");
    assert!(ok, "{log}");
    let (all, all_bad) = score("splat-all");
    // Through the set's faces (the default) and through every exposed face of a block.
    for (c, through) in [("quadtree", "set"), ("cluster", "set"), ("quadtree", "exposed"), ("cluster", "exposed")] {
        let splat = format!(r#"{{ node = "visibility", component = "{c}" }}, {{ add = "splat", role = "visibility", component = "splat" }}, {{ node = "splat", input = "points", from = "visibility" }}, {{ node = "splat", knobs = {{ through = "{through}" }} }}, {{ node = "shading", input = "hits", from = "splat" }}, {{ remove = "draw" }}"#);
        let name = if through == "set" { format!("splat-discovery-{c}") } else { format!("splat-discovery-{c}-{through}") };
        let c = format!("{c} through {through}");
        let (ok, log) = launch(&name, "discover-cpu", &splat);
        assert!(ok, "{c}: {log}");
        let (p, bad) = score(&name);
        println!("{c}: {p:.1} dB, {bad:.2} % bad (all points {all:.1} dB, {all_bad:.2} %)");
        assert!(p > all - 1.0 && bad < all_bad + 0.5, "{c}: {p:.1} dB, {bad:.2} % bad; all points {all:.1} dB, {all_bad:.2} %");
        assert!(images(&name, "unlit")[0] != images(&name, "lit")[0], "{c}: no surface drawn");
    }
    // The quadtree's frames are splat-gpu's, pixel for pixel, through either faces.
    for mode in ["unlit", "lit"] {
        for name in ["splat-discovery-quadtree", "splat-discovery-quadtree-exposed"] {
            assert!(images("splat-all", mode) == images(name, mode), "{name} {mode}: the frames differ from splat-gpu's");
        }
        let same = images("splat-discovery-cluster", mode) == images("splat-discovery-cluster-exposed", mode);
        println!("cluster {mode}: set and exposed {}", if same { "pixel-equal" } else { "differ" });
    }
}

/// GPU discovery's face set splatted on the device (the list turned into points there, a
/// point per block with a face in the set; no read-back), through the set's faces and every
/// exposed face of the block: scores as splat-gpu over every exposed block, and the two are
/// one another's frames where the set covers what is seen; also with the shading on a second
/// GPU (the ids decoded into records there): the one-GPU frames.
#[test]
#[ignore = "needs a GPU"]
fn gpu_splats_gpu_discovery() {
    let (ok, log) = launch("gpu-splat-all", "splat-gpu", "");
    assert!(ok, "{log}");
    let (all, all_bad) = score("gpu-splat-all");
    let splat = |through: &str| format!(r#"{{ add = "splat", role = "visibility", component = "splat" }}, {{ node = "splat", input = "points", from = "visibility" }}, {{ node = "splat", knobs = {{ through = "{through}" }} }}, {{ node = "shading", input = "hits", from = "splat" }}, {{ remove = "draw" }}"#);
    for through in ["set", "exposed"] {
        let name = format!("gpu-splat-discovery-{through}");
        let (ok, log) = launch(&name, "discover-gpu", &splat(through));
        assert!(ok, "{through}: {log}");
        let (p, bad) = score(&name);
        println!("through {through}: {p:.1} dB, {bad:.2} % bad (all points {all:.1} dB, {all_bad:.2} %)");
        assert!(p > all - 1.0 && bad < all_bad + 0.5, "{through}: {p:.1} dB, {bad:.2} % bad; all points {all:.1} dB, {all_bad:.2} %");
        assert!(images(&name, "unlit")[0] != images(&name, "lit")[0], "{through}: no surface drawn");
        // Frame by frame splat-gpu's but where discovery's first frame misses a face (a pixel
        // or so: 1 of 1536 at this size on terrain).
        for mode in ["unlit", "lit"] {
            let (a, b) = (images("gpu-splat-all", mode), images(&name, mode));
            let differ = a.iter().zip(&b).filter(|(x, y)| x != y).count();
            println!("through {through} {mode}: {differ} of {} frames differ from splat-gpu's", a.len());
            assert!(a.len() == b.len() && differ * 4 <= a.len(), "{through} {mode}: {differ} of {} frames differ from splat-gpu's", a.len());
        }
    }
    // Through either faces the splats meet the same blocks.
    for mode in ["unlit", "lit"] {
        assert!(images("gpu-splat-discovery-set", mode) == images("gpu-splat-discovery-exposed", mode), "{mode}: set and exposed differ");
    }
    // The shading on a second GPU (its shadow rays' walk its own there): the same frames.
    let own = format!(r#"{}, {{ add = "shadow.storage", role = "storage", component = "bricks" }}, {{ node = "shadow.storage", input = "changes", from = "world" }}, {{ add = "shadow.kernel", role = "traversal", component = "refloor" }}, {{ node = "shadow.kernel", input = "storage", from = "shadow.storage" }}, {{ node = "shading", input = "shadow", from = "shadow.kernel" }}"#, splat("set"));
    check("discover-gpu", &own, &format!(r#"{own}, {{ node = "shading", device = "gpu1" }}, {{ node = "shadow.storage", device = "gpu1" }}, {{ node = "shadow.kernel", device = "gpu1" }}"#), BOTH);
}

/// CPU discovery's shadow rays ray-queried against discovery's own face set (one unit quad per
/// discovered face, per chunk): read within the frame beside the pipelined drawer (the set is
/// discovered for the frame's camera, then drawn the frame after), and beside a drawer within
/// the frame. Unlit frames are discover-cpu's; lit, the set casts shadows (the frames differ
/// from those without shadow rays) and only faces in view do (no shadow from what is out of
/// view), so it scores no better than discover-cpu's walked shadows over the whole world.
#[test]
#[ignore = "needs a GPU"]
fn gpu_ray_queries_over_cpu_discovery() {
    let rq = r#"{ node = "shading", input = "shadow", from = { role = "traversal", component = "rayquery" } }, { node = "traversal", input = "geometry", from = "visibility" }, { remove = "shadow.kernel" }, { remove = "shadow.storage" }"#;
    let none = r#"{ node = "shading", unbind = "shadow" }, { remove = "shadow.kernel" }, { remove = "shadow.storage" }"#;
    let now = r#"{ node = "draw", input = "faces", when = "now" }"#;
    for (case, timing) in [("pipelined", ""), ("now", now)] {
        let join = |a: &str| if timing.is_empty() { a.to_string() } else { format!("{a}, {timing}") };
        check("discover-cpu", &join(none), &join(rq), &["unlit"]);
        let exposed = format!(r#"{rq}, {{ node = "traversal", knobs = {{ through = "exposed" }} }}"#);
        check("discover-cpu", &join(none), &join(&exposed), &["unlit"]);
        let names = ["walked", "set", "exposed", "none"].map(|n| format!("rq-{n}-{case}"));
        for (name, edits) in names.iter().zip([timing.to_string(), join(rq), join(&exposed), join(none)]) {
            let (ok, log) = launch(name, "discover-cpu", &edits);
            assert!(ok, "{log}");
        }
        let [(w, w_bad), (s, s_bad), (e, e_bad), (n, n_bad)] = names.each_ref().map(|n| score(n));
        println!("{case}: set {s:.1} dB, {s_bad:.2} % bad; exposed {e:.1} dB, {e_bad:.2} %; walked {w:.1} dB, {w_bad:.2} %; none {n:.1} dB, {n_bad:.2} %");
        // Every shadow the set casts is one the world casts, and the set's blocks' exposed faces
        // cast those and more: none <= set <= exposed <= walked.
        assert!(e <= w + 0.5 && s <= e + 0.5, "{case}: set {s:.1} dB, exposed {e:.1}, whole world {w:.1}");
        assert!(s > n + 3.0 && e > n + 3.0 && s_bad < n_bad && e_bad < n_bad, "{case}: set {s:.1} dB ({s_bad:.2} %), exposed {e:.1} ({e_bad:.2} %), no better than none's {n:.1} ({n_bad:.2} %)");
    }
}

/// Ray queries over GPU discovery's face set (discover-gpu's shadow rays traced into its set
/// read back after discovery, as unit quads): unlit, discover-gpu's frames; lit, between no
/// shadow rays and the walked ones, the set's blocks' exposed faces at least the set's.
#[test]
#[ignore = "needs a GPU"]
fn gpu_ray_queries_over_gpu_discovery() {
    let rq = r#"{ node = "shading", input = "shadow", from = { role = "traversal", component = "rayquery" } }, { node = "traversal", input = "geometry", from = "visibility" }"#;
    // No shadow rays (an unbound shadow site here follows discovery's rays: the walked).
    let none = r#"{ node = "shading", knobs = { shadows = "none" } }"#;
    check("discover-gpu", "", rq, &["unlit"]);
    let exposed = format!(r#"{rq}, {{ node = "traversal", knobs = {{ through = "exposed" }} }}"#);
    check("discover-gpu", "", &exposed, &["unlit"]);
    let names = ["walked", "set", "exposed", "none"].map(|n| format!("gpu-rq-{n}"));
    for (name, edits) in names.iter().zip(["", rq, &exposed, none]) {
        let (ok, log) = launch(name, "discover-gpu", edits);
        assert!(ok, "{log}");
    }
    let [(w, w_bad), (s, s_bad), (e, e_bad), (n, n_bad)] = names.each_ref().map(|n| score(n));
    println!("set {s:.1} dB, {s_bad:.2} % bad; exposed {e:.1} dB, {e_bad:.2} %; walked {w:.1} dB, {w_bad:.2} %; none {n:.1} dB, {n_bad:.2} %");
    assert!(e <= w + 0.5 && s <= e + 0.5, "set {s:.1} dB, exposed {e:.1}, whole world {w:.1}");
    assert!(s > n + 3.0 && e > n + 3.0 && s_bad < n_bad && e_bad < n_bad, "set {s:.1} dB ({s_bad:.2} %), exposed {e:.1} ({e_bad:.2} %), no better than none's {n:.1} ({n_bad:.2} %)");
}

/// CPU discovery's face set through a `faces` culling (on the GPU or the CPU) into the GPU
/// drawer, a frame late as discover-cpu draws it: every face of the set was discovered in
/// view, so the culling passes it on whole and the frames are discover-cpu's, pixel for pixel.
#[test]
#[ignore = "needs a GPU"]
fn gpu_culling_over_cpu_discovery() {
    let cull = r#"{ add = "cull", role = "visibility", component = "faces" }, { node = "cull", input = "faces", from = "visibility" }, { node = "draw", input = "faces", from = "cull" }, { node = "draw", input = "faces", when = "prev" }"#;
    check("discover-cpu", "", cull, BOTH);
    check("discover-cpu", "", &format!(r#"{cull}, {{ node = "cull", device = "cpu" }}"#), BOTH);
}

/// GPU: a culling over another's culled set (both for this frame's camera: the same set).
#[test]
#[ignore = "needs a GPU"]
fn gpu_culling_over_a_culled_set() {
    let twice = r#"{ add = "cull2", role = "visibility", component = "faces" }, { node = "cull2", input = "faces", from = "visibility" }, { node = "draw", input = "faces", from = "cull2" }"#;
    check("raster-gpu", "", twice, BOTH);
}

/// GPU: the rasteriser with no storage at all, its shadow rays ray queries into the drawn
/// geometry's acceleration structure (no walk): the same image, lit too (both find the same
/// blocks).
#[test]
#[ignore = "needs a GPU"]
fn gpu_raster_without_a_storage() {
    let rq = r#"{ remove = "meshes" }, { node = "shading", input = "shadow", from = { role = "traversal", component = "rayquery" } }, { node = "traversal", input = "geometry", from = "geometry" }, { remove = "kernel" }, { remove = "storage" }"#;
    check("raster-gpu", r#"{ remove = "meshes" }"#, rq, BOTH);
}

/// GPU-drawn CPU discovery (`discover-cpu`) whose exposure tests read another CPU storage than
/// its rays walk: the same blocks, the same frames.
#[test]
#[ignore = "needs a GPU"]
fn gpu_drawn_discovery_exposure_in_another_storage() {
    for c in ["hashed", "bits"] {
        let two = format!(r#"{{ node = "visibility", input = "exposure", from = {{ role = "storage", component = "{c}" }} }}, {{ node = "storage-2", device = "cpu" }}, {{ node = "storage-2", input = "changes", from = "world" }}"#);
        check("discover-cpu", "", &two, BOTH);
    }
}

/// GPU-drawn CPU discovery (`discover-cpu`) whose rays walk with `incremental`: the same
/// first cells as refloor's, the same frames.
#[test]
#[ignore = "needs a GPU"]
fn gpu_drawn_discovery_walks_incremental() {
    check("discover-cpu", "", r#"{ node = "kernel", component = "incremental" }"#, BOTH);
}

/// GPU discovery's face set through a `faces` culling (every face of it discovered in view:
/// passed on whole), with and without meshes: the frames are the drawer reading the set
/// itself, pixel for pixel.
#[test]
#[ignore = "needs a GPU"]
fn gpu_culling_over_discovery() {
    let cull = r#"{ add = "cull", role = "visibility", component = "faces" }, { node = "cull", input = "faces", from = "visibility" }, { node = "draw", input = "faces", from = "cull" }"#;
    check("discover-gpu", "", cull, BOTH);
    let meshes = r#"{ add = "meshes", role = "meshes", component = "depth" }, { node = "meshes", input = "changes", from = "world" }, { node = "meshes", input = "shadow", from = "kernel" }, { node = "draw", input = "meshes", from = "meshes" }"#;
    check("discover-gpu", meshes, &format!("{meshes}, {cull}"), BOTH);
}

/// GPU: boxes and points drawn by the GPU rasteriser as the exposed block faces each stands
/// for (naive's culled quads, the same image), through the culling and straight.
#[test]
#[ignore = "needs a GPU"]
fn gpu_raster_draws_boxes_and_points_as_their_faces() {
    let plain = r#"{ node = "geometry", component = "naive" }"#;
    let straight = r#"{ node = "draw", input = "faces", from = "geometry" }, { remove = "visibility" }"#;
    for c in ["boxes", "points"] {
        check("raster-gpu", plain, &format!(r#"{{ node = "geometry", component = "{c}" }}"#), BOTH);
        check("raster-gpu", &format!("{plain}, {straight}"), &format!(r#"{{ node = "geometry", component = "{c}" }}, {straight}"#), BOTH);
    }
}

/// The meshes plan's room, its meshes animated (`plans/meshes.toml`, lit by its lights).
const MESH_ROOM: &str = r#"generator = { type = "room", size = 48 }
camera = { type = "static", position = [24, 24, 85], target = [24, 20, 20] }
environment = { no_sun = true, ambient = [0.03, 0.03, 0.03] }
lights = [{ type = "point", position = [24, 44, 24], color = [1.0, 0.95, 0.85], intensity = 400.0, radius = 70.0 }]
meshes = [
    { shape = "torus", position = [30, 30, 30], scale = 7, detail = 48, animate = [{ type = "spin", axis = [1, 1, 0], period = 160 }] },
    { shape = "box", position = [17, 9, 40], scale = 1.5, count = 12, spread = [6, 3, 4], seed = 2, animate = [{ type = "bob", amplitude = 1, period = 50 }] },
]"#;

/// GPU: the ray-query caster with meshes (`composite`: their records rasterised first, the
/// primary queries ending at them), inline and deferred. Against the reference it scores as
/// the walk with the same meshes does, within `CAST_DB` and `CAST_BAD` points (measured
/// 2026-11-28 at 48x32: both 84.8 dB, 0 % bad; at 320x180 81.1 dB unlit, 76.6 dB lit), and the meshes show (the
/// frames differ from the caster's without them).
#[test]
#[ignore = "needs a GPU"]
fn gpu_rayquery_with_meshes() {
    const MODES: &str = r#"["unlit+meshes", "lit+meshes"]"#;
    let meshes = r#"{ add = "meshes", role = "meshes", component = "composite" }, { node = "visibility", input = "meshes", from = "meshes" }"#;
    let (ok, log) = launch_in("meshes-walk", "raycast-gpu", "", MESH_ROOM, MODES);
    assert!(ok, "{log}");
    let (walk, walk_bad) = score("meshes-walk");
    let (ok, log) = launch_in("meshes-rq-none", "rayquery-gpu", "", MESH_ROOM, MODES);
    assert!(ok, "{log}");
    for (how, edits) in [("inline", meshes.to_string()), ("deferred", format!("{meshes}, {DEFERRED}"))] {
        let name = format!("meshes-rq-{how}");
        let (ok, log) = launch_in(&name, "rayquery-gpu", &edits, MESH_ROOM, MODES);
        assert!(ok, "{how}: {log}");
        let (p, bad) = score(&name);
        println!("rayquery + meshes {how}: {p:.1} dB, {bad:.2} % bad (walk {walk:.1} dB, {walk_bad:.2} %)");
        assert!(p > walk - CAST_DB && bad < walk_bad + CAST_BAD, "{how}: {p:.1} dB, {bad:.2} % bad; walk {walk:.1} dB, {walk_bad:.2} %");
        for mode in ["unlit+meshes", "lit+meshes"] {
            assert!(images(&name, mode) != images("meshes-rq-none", mode), "{how} {mode}: the frames are the caster's without meshes");
        }
    }
}

/// GPU: `composite` and `depth` are one another's alias where a region draws the other (user,
/// 2026-11-28: the same image, so accepted): a ray caster's meshes named `depth`, a drawer's
/// named `composite`, each pixel-equal to the name the region draws by.
#[test]
#[ignore = "needs a GPU"]
fn gpu_meshes_aliases_draw_the_same() {
    const MODES: &str = r#"["unlit+meshes", "lit+meshes"]"#;
    let rq = r#"{ add = "meshes", role = "meshes", component = "composite" }, { node = "visibility", input = "meshes", from = "meshes" }"#;
    let cases = [
        ("raycast-gpu", String::new(), r#"{ node = "meshes", component = "depth" }"#.to_string()),
        ("rayquery-gpu", rq.to_string(), rq.replace("composite", "depth")),
        ("raster-gpu", String::new(), r#"{ node = "meshes", component = "composite" }"#.to_string()),
        ("raster-gpu", r#"{ node = "draw", component = "gbuffer" }"#.to_string(), r#"{ node = "draw", component = "gbuffer" }, { node = "meshes", component = "composite" }"#.to_string()),
    ];
    for (i, (graph, plain, alias)) in cases.iter().enumerate() {
        let (a, b) = (format!("alias-{i}-plain"), format!("alias-{i}"));
        let (ok, log) = launch_in(&a, graph, plain, MESH_ROOM, MODES);
        assert!(ok, "{graph} [{plain}]: {log}");
        let (ok, log) = launch_in(&b, graph, alias, MESH_ROOM, MODES);
        assert!(ok, "{graph} [{alias}] does not run: {log}");
        for mode in ["unlit+meshes", "lit+meshes"] {
            let (p, q) = (images(&a, mode), images(&b, mode));
            assert!(!p.is_empty() && p == q, "{graph} [{alias}] {mode}: the frames differ from [{plain}]'s ({} and {} saved)", p.len(), q.len());
        }
    }
}

/// GPU discovery with meshes in its drawer's depth (`depth`, and its alias `composite`):
/// forward, gbuffer, and with hole detection (whose face raster is its own: only its sky mask
/// sees the meshes). Against the reference it scores at least as raster-gpu's meshed faces
/// with the same meshes do, within `CAST_DB` and `CAST_BAD` points (measured 2026-11-28 at
/// 48x32: raster-gpu 27.6 dB, its faces losing 4 pixels here with or without meshes;
/// discovery 36.9 dB forward and with hole detection, whose lit mesh fragments' rays see
/// voxels only, 84.8 dB gbuffer = the walk's); the meshes show (the frames differ from
/// discovery's without them), and `composite` draws pixel-equal to `depth`.
#[test]
#[ignore = "needs a GPU"]
fn gpu_discovery_with_meshes() {
    const MODES: &str = r#"["unlit+meshes", "lit+meshes"]"#;
    const MESHES: &str = r#"{ add = "meshes", role = "meshes", component = "depth" }, { node = "meshes", input = "changes", from = "world" }, { node = "meshes", input = "shadow", from = "kernel" }, { node = "draw", input = "meshes", from = "meshes" }"#;
    const HOLES: &str = r#"{ add = "holes", role = "holes", component = "coverage" }, { node = "draw", input = "faces", when = { iterate = 2 } }, { node = "holes", input = "covered", from = "draw" }, { node = "holes", input = "sky", from = "draw" }, { node = "holes", input = "sky", when = "prev" }, { node = "visibility", input = "where", from = "holes" }"#;
    const GBUFFER: &str = r#"{ node = "draw", component = "gbuffer" }"#;
    let (ok, log) = launch_in("disc-meshes-raster", "raster-gpu", "", MESH_ROOM, MODES);
    assert!(ok, "{log}");
    let (raster, raster_bad) = score("disc-meshes-raster");
    let (ok, log) = launch_in("meshes-walk-disc", "raycast-gpu", "", MESH_ROOM, MODES);
    assert!(ok, "{log}");
    let walk = score("meshes-walk-disc");
    let (ok, log) = launch_in("disc-meshes-none", "discover-gpu", "", MESH_ROOM, MODES);
    assert!(ok, "{log}");
    for (how, edits) in [("forward", MESHES.to_string()), ("gbuffer", format!("{MESHES}, {GBUFFER}")), ("holes", format!("{MESHES}, {HOLES}"))] {
        let name = format!("disc-meshes-{how}");
        let (ok, log) = launch_in(&name, "discover-gpu", &edits, MESH_ROOM, MODES);
        assert!(ok, "{how}: {log}");
        let (p, bad) = score(&name);
        println!("discover-gpu + meshes {how}: {p:.1} dB, {bad:.2} % bad (raster-gpu {raster:.1} dB, {raster_bad:.2} %)");
        assert!(p > raster - CAST_DB && bad < raster_bad + CAST_BAD, "{how}: {p:.1} dB, {bad:.2} % bad; raster-gpu {raster:.1} dB, {raster_bad:.2} %");
        if how == "gbuffer" {
            // Deferred, its rays meet the triangles: as the walk.
            assert!(p > walk.0 - CAST_DB && bad < walk.1 + CAST_BAD, "{how}: {p:.1} dB, {bad:.2} % bad; walk {:.1} dB, {:.2} %", walk.0, walk.1);
        }
        if how != "holes" {
            // Hole detection's first frame differs by design; the drawn ones are compared.
            for mode in ["unlit+meshes", "lit+meshes"] {
                assert!(images(&name, mode) != images("disc-meshes-none", mode), "{how} {mode}: the frames are discovery's without meshes");
            }
        }
    }
    let (ok, log) = launch_in("disc-meshes-composite", "discover-gpu", &MESHES.replace("\"depth\"", "\"composite\""), MESH_ROOM, MODES);
    assert!(ok, "composite: {log}");
    for mode in ["unlit+meshes", "lit+meshes"] {
        let (p, q) = (images("disc-meshes-forward", mode), images("disc-meshes-composite", mode));
        assert!(!p.is_empty() && p == q, "composite {mode}: the frames differ from depth's");
    }
}

/// GPU: shadings without a shadow site (the `shadow` port unbound: no shadow rays, as on the
/// CPU) in the column march, the plane sweep, point splatting, the rasteriser (its meshes'
/// own shadow site kept, then none at all) and CPU discovery's GPU drawer: each frame the
/// shipped graph's with shadow rays switched off (`shadows = "none"`), lit too. Needs a GPU
/// (`--ignored`).
#[test]
#[ignore = "needs a GPU"]
fn gpu_shading_without_a_shadow_site() {
    const NONE: &str = r#"{ node = "shading", knobs = { shadows = "none" } }"#;
    let unbound = r#"{ node = "shading", unbind = "shadow" }"#;
    let walk = format!("{unbound}, {{ remove = \"kernel\" }}, {{ remove = \"storage\" }}");
    for (graph, edits) in [
        ("columns-gpu", format!("{unbound}, {{ remove = \"kernel\" }}")),
        ("slices-gpu", format!("{unbound}, {{ remove = \"kernel\" }}")),
        ("splat-gpu", walk.clone()),
        ("raster-gpu", unbound.to_string()),
        ("raster-gpu", format!("{{ remove = \"meshes\" }}, {walk}")),
        ("discover-cpu", format!("{unbound}, {{ remove = \"shadow.kernel\" }}, {{ remove = \"shadow.storage\" }}")),
    ] {
        let plain = if edits.contains("meshes") { format!("{{ remove = \"meshes\" }}, {NONE}") } else { NONE.to_string() };
        check(graph, &plain, &edits, BOTH);
        if graph == "columns-gpu" {
            // One knobs table (an edit's `knobs` replaces the node's).
            let both = r#"{ node = "shading", knobs = { shadows = "none", placement = "deferred" } }"#;
            check(graph, both, &format!("{edits}, {DEFERRED}"), BOTH);
        }
    }
    // Where the strategy casts rays of its own, an unbound `shadow` follows them (GPU
    // discovery's rays' walk): the shipped graph.
    check("discover-gpu", "", unbound, BOTH);
}

/// GPU: the rasteriser's meshes read a frame late are the meshes taking the world's changes
/// (their moves) a frame late: their value is the world's alone, the same from every camera.
/// Every frame pixel-equal to that graph's, and the animated meshes differ from the run
/// reading them this frame.
#[test]
#[ignore = "needs a GPU"]
fn gpu_raster_meshes_read_a_frame_late() {
    const MODES: &str = r#"["unlit+meshes", "lit+meshes"]"#;
    let runs = [
        ("raster-meshes-now", ""),
        ("raster-meshes-changes-late", r#"{ node = "meshes", input = "changes", when = "prev" }"#),
        ("raster-meshes-read-late", r#"{ node = "draw", input = "meshes", when = "prev" }"#),
    ];
    for (name, edits) in &runs {
        let (ok, log) = launch_in(name, "raster-gpu", edits, MESH_ROOM, MODES);
        assert!(ok, "raster-gpu with {edits}: {log}");
    }
    let mut differs = false;
    for mode in ["unlit+meshes", "lit+meshes"] {
        let [now, changes, read] = runs.each_ref().map(|(name, _)| images(name, mode));
        assert!(now.len() >= 4 && changes == read, "{mode}: the meshes read late are not the meshes taking the changes late");
        differs |= now != read;
    }
    assert!(differs, "the meshes read late draw what the run reading them now draws (nothing late)");
}

/// GPU: the splats over any drawn geometry, as the blocks it exposes (one point each: the
/// points `points` gives, the same image), with walked shadow rays, and with the shadow rays
/// ray queries into that geometry's acceleration structure (no storage; the same image as
/// walked, as on the rasteriser).
#[test]
#[ignore = "needs a GPU"]
fn gpu_splat_over_any_geometry() {
    for c in ["greedy", "naive", "boxes", "cubes"] {
        check("splat-gpu", "", &format!(r#"{{ node = "geometry", component = "{c}" }}"#), BOTH);
    }
    for c in ["greedy", "naive", "boxes"] {
        let rq = format!(
            r#"{{ node = "geometry", component = "{c}" }}, {{ node = "shading", input = "shadow", from = {{ role = "traversal", component = "rayquery" }} }}, {{ node = "traversal", input = "geometry", from = "geometry" }}, {{ remove = "kernel" }}, {{ remove = "storage" }}"#
        );
        check("splat-gpu", "", &rq, BOTH);
    }
}

/// GPU: the column march's shadow (and bounce) rays over a heightmap node of their own (a GPU
/// copy each, kept alike): the same image, inline and deferred. Needs a GPU (`--ignored`).
#[test]
#[ignore = "needs a GPU"]
fn gpu_columns_shadow_rays_over_a_heightmap_of_their_own() {
    let own = r#"{ node = "kernel", input = "storage", from = { role = "storage", component = "heightmap" } }, { node = "storage-2", input = "changes", from = "world" }"#;
    check("columns-gpu", "", own, BOTH);
    check("columns-gpu", DEFERRED, &format!("{own}, {DEFERRED}"), BOTH);
}

/// GPU: the rasteriser's face source with a lookup storage: a voxel storage (compiled in for
/// the merged faces' blocks), or a heightmap (a pass of its own on the CPU, read by nothing:
/// greedy merges only faces of one block). The same image. Needs a GPU (`--ignored`).
#[test]
#[ignore = "needs a GPU"]
fn gpu_raster_lookup_storage_kept_as_a_pass() {
    check("raster-gpu", "", r#"{ node = "visibility", input = "storage", from = "storage" }"#, BOTH);
    check("raster-gpu", "", r#"{ node = "visibility", input = "storage", from = { role = "storage", component = "heightmap" } }, { node = "storage-2", input = "changes", from = "world" }"#, BOTH);
}

/// GPU: the rasteriser's meshes lit through ray queries into the drawn geometry's
/// acceleration structure (the meshes' shadow site) instead of walks: the same image (both
/// find the same blocks), forward and deferred, in sunlit hills with boxes scattered over
/// them (the hills shadow some: without the meshes' shadow rays the frames differ). Needs a
/// GPU (`--ignored`).
#[test]
#[ignore = "needs a GPU"]
fn gpu_raster_meshes_shadow_rays_ray_queried() {
    const MODES: &str = r#"["unlit+meshes", "lit+meshes"]"#;
    const HILLS: &str = r#"generator = { type = "terrain", seed = 3 }
camera = { type = "orbit", center = [0, 30, 0], radius = 40, height = 20, period = 600 }
environment = { sun_direction = [1.0, -0.15, 0.3] }
meshes = [{ shape = "box", position = [0, 26, 0], scale = 2, count = 80, spread = [30, 8, 30], seed = 2 }]"#;
    let rq = r#"{ node = "meshes", input = "shadow", from = { role = "traversal", component = "rayquery" } }, { node = "traversal", input = "geometry", from = "geometry" }"#;
    let gbuffer = r#"{ node = "draw", component = "gbuffer" }"#;
    // The ray queries over a geometry node of their own (greedy, as the drawn one: the same
    // blocks, the same image).
    let own = r#"{ node = "meshes", input = "shadow", from = { role = "traversal", component = "rayquery" } }, { node = "traversal", input = "geometry", from = { role = "geometry", component = "greedy" } }"#;
    for (i, (plain, edits)) in [(String::new(), rq.to_string()), (gbuffer.to_string(), format!("{rq}, {gbuffer}")), (String::new(), own.to_string())].iter().enumerate() {
        let (a, b) = (format!("meshes-rq-shadow-{i}-plain"), format!("meshes-rq-shadow-{i}"));
        let (ok, log) = launch_in(&a, "raster-gpu", plain, HILLS, MODES);
        assert!(ok, "[{plain}]: {log}");
        let (ok, log) = launch_in(&b, "raster-gpu", edits, HILLS, MODES);
        assert!(ok, "[{edits}] does not run: {log}");
        for mode in ["unlit+meshes", "lit+meshes"] {
            let (p, q) = (images(&a, mode), images(&b, mode));
            assert!(!p.is_empty() && p == q, "[{edits}] {mode}: the frames differ from [{plain}]'s ({} and {} saved)", p.len(), q.len());
        }
    }
}

/// The CPU rasteriser's records shaded on a GPU with meshes (`depth`, and its alias
/// `composite`) in the drawer's depth: their records rasterised on the shading's GPU and kept
/// where nearer than the CPU's, the culling on either device. Against the reference it scores
/// at least as raster-gpu's deferred drawer (`gbuffer`) with the same meshes does, within
/// `CAST_DB` and `CAST_BAD` points, and the meshes show (the frames differ from the graph's
/// without them).
#[test]
#[ignore = "needs a GPU"]
fn gpu_shading_of_cpu_records_with_meshes() {
    const MODES: &str = r#"["unlit+meshes", "lit+meshes"]"#;
    let (ok, log) = launch_in("drawn-meshes-gbuffer", "raster-gpu", r#"{ node = "draw", component = "gbuffer" }"#, MESH_ROOM, MODES);
    assert!(ok, "{log}");
    let (gbuffer, gbuffer_bad) = score("drawn-meshes-gbuffer");
    let cpu = r#"{ node = "draw", device = "cpu" }"#;
    let (ok, log) = launch_in("drawn-meshes-none", "raster-gpu", &format!(r#"{{ remove = "meshes" }}, {cpu}"#), MESH_ROOM, MODES);
    assert!(ok, "{log}");
    for (how, edits) in [
        ("depth", cpu.to_string()),
        ("composite", format!(r#"{cpu}, {{ node = "meshes", component = "composite" }}"#)),
        ("culled-on-cpu", format!(r#"{cpu}, {{ node = "visibility", device = "cpu" }}"#)),
    ] {
        let name = format!("drawn-meshes-{how}");
        let (ok, log) = launch_in(&name, "raster-gpu", &edits, MESH_ROOM, MODES);
        assert!(ok, "{how}: {log}");
        let (p, bad) = score(&name);
        println!("CPU records + meshes {how}: {p:.1} dB, {bad:.2} % bad (raster-gpu gbuffer {gbuffer:.1} dB, {gbuffer_bad:.2} %)");
        assert!(p > gbuffer - CAST_DB && bad < gbuffer_bad + CAST_BAD, "{how}: {p:.1} dB, {bad:.2} % bad; gbuffer {gbuffer:.1} dB, {gbuffer_bad:.2} %");
        for mode in ["unlit+meshes", "lit+meshes"] {
            assert!(images(&name, mode) != images("drawn-meshes-none", mode), "{how} {mode}: the frames are the graph's without meshes");
        }
    }
}

/// GPU graphs over two GPUs (both slots the default adapter here): the rasteriser's culling
/// placed on the second GPU (it culls on the host in either place: its draws are uploaded to
/// the drawer's GPU), the drawer on the second GPU with its culling and meshes left on the
/// first beside the shading (the records cross back; the meshes are kept on both), and
/// discover-cpu with its forward drawer or its shading on the second GPU (the drawer draws
/// records as `gbuffer`, which cross). Each frame is the one-GPU graph's, pixel for pixel.
#[test]
#[ignore = "needs a GPU"]
fn gpu_graphs_split_over_two_gpus() {
    check("raster-gpu", "", r#"{ node = "visibility", device = "gpu1" }"#, BOTH);
    check("raster-gpu", "", r#"{ node = "draw", device = "gpu1" }"#, BOTH);
    check("discover-cpu", "", r#"{ node = "draw", device = "gpu1" }"#, BOTH);
    check("discover-cpu", "", r#"{ node = "shading", device = "gpu1" }, { node = "shadow.storage", device = "gpu1" }, { node = "shadow.kernel", device = "gpu1" }"#, BOTH);
}

/// GPU: raster-gpu's drawer on a second GPU in the meshes room: its meshes go into the records
/// as mesh records, decoded on the shading's GPU by its own copy of the meshes. The frames are
/// the one-GPU graph's, forward and gbuffer, pixel for pixel, and the meshes show (they differ
/// from the split graph's without meshes).
#[test]
#[ignore = "needs a GPU"]
fn gpu_raster_meshes_split_over_two_gpus() {
    const MODES: &str = r#"["unlit+meshes", "lit+meshes"]"#;
    let split = r#"{ node = "draw", device = "gpu1" }"#;
    let gbuffer = r#"{ node = "draw", component = "gbuffer" }"#;
    let runs = [
        ("split-meshes-plain", String::new()),
        ("split-meshes", split.to_string()),
        ("split-meshes-gbuffer-plain", gbuffer.to_string()),
        ("split-meshes-gbuffer", format!("{gbuffer}, {split}")),
        ("split-meshes-none", format!(r#"{split}, {{ node = "draw", unbind = "meshes" }}, {{ remove = "meshes" }}"#)),
    ];
    for (name, edits) in &runs {
        let (ok, log) = launch_in(name, "raster-gpu", edits, MESH_ROOM, MODES);
        assert!(ok, "raster-gpu with {edits}: {log}");
    }
    for mode in ["unlit+meshes", "lit+meshes"] {
        let im = |n| images(n, mode);
        assert!(im("split-meshes").len() >= 4, "{mode}: frames saved");
        assert!(im("split-meshes-gbuffer") == im("split-meshes-gbuffer-plain"), "{mode}: gbuffer split differs from one GPU");
        // A forward drawer split off its shading draws as `gbuffer` (its mesh fragments decoded
        // from records, not shaded forward).
        assert!(im("split-meshes") == im("split-meshes-gbuffer-plain"), "{mode}: forward split differs from the one-GPU gbuffer");
        assert!(im("split-meshes") != im("split-meshes-none"), "{mode}: the meshes do not show");
    }
    // GPU discovery's drawer with meshes, its shading on a second GPU (a shadow walk of its
    // own there, also in the one-GPU graph).
    let meshes = r#"{ add = "meshes", role = "meshes", component = "depth" }, { node = "meshes", input = "changes", from = "world" }, { node = "meshes", input = "shadow", from = "kernel" }, { node = "draw", input = "meshes", from = "meshes" }, { add = "s.storage", role = "storage", component = "bricks" }, { node = "s.storage", input = "changes", from = "world" }, { add = "s.kernel", role = "traversal", component = "refloor" }, { node = "s.kernel", input = "storage", from = "s.storage" }, { node = "shading", input = "shadow", from = "s.kernel" }"#;
    for draw in ["gbuffer", "raster"] {
        let plain = format!(r#"{meshes}, {{ node = "draw", component = "{draw}" }}"#);
        let (a, b) = (format!("split-disc-{draw}-plain"), format!("split-disc-{draw}"));
        let (ok, log) = launch_in(&a, "discover-gpu", &plain, MESH_ROOM, MODES);
        assert!(ok, "{plain}: {log}");
        let edits = format!(r#"{plain}, {{ node = "shading", device = "gpu1" }}"#);
        let (ok, log) = launch_in(&b, "discover-gpu", &edits, MESH_ROOM, MODES);
        assert!(ok, "{edits}: {log}");
        for mode in ["unlit+meshes", "lit+meshes"] {
            let (p, q) = (images("split-disc-gbuffer-plain", mode), images(&b, mode));
            assert!(!q.is_empty() && p == q, "discover-gpu {draw} {mode}: the split frames differ from the one-GPU gbuffer's");
        }
    }
}

/// Hole detection (`coverage`) at CPU discovery's `where`: the faces drawn last pass are
/// rasterised at discovery's camera and discovery looks only where they leave holes, an
/// occlusion edge can open, or a refresh turn falls. Orbiting (the camera translates every
/// frame), it scores as discover-cpu does (measured 2026-11-28 at 320x200: 52.5 vs 52.9 dB
/// unlit, half the tiles, 0.33 vs 0.45 rays a pixel); still, only the refresh's share of
/// tiles is discovered once the set is complete, as many pixels right.
#[test]
#[ignore = "needs a GPU"]
fn gpu_coverage_beside_cpu_discovery() {
    const COVER: &str = r#"{ add = "holes", role = "holes", component = "coverage" }, { node = "holes", input = "covered", from = "draw" }, { node = "holes", input = "sky", from = "draw" }, { node = "holes", input = "changes", from = "world" }, { node = "visibility", input = "where", from = "holes" }, { node = "holes", knobs = { keep_unseen = 2 } }"#;
    // (Faces in view kept 2 passes unconfirmed: the image stands on the seen faces.)
    let run = |name: &str, camera: &str, edits: &str| -> serde_json::Value {
        let d = dir().join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let plan = format!(
            r#"[scene]
generator = {{ type = "terrain", seed = 3 }}
camera = {camera}
[run]
frames = 16
warmup = 0
resolution = [160, 96]
modes = ["unlit"]
view_radius = 2
[[renderer]]
graph = "discover-cpu"
edits = [{edits}]
[output]
dir = {:?}
compare = {{ every = 1 }}
"#,
            d.join("out").to_str().unwrap()
        );
        std::fs::write(d.join("plan.toml"), plan).unwrap();
        let o = Command::new(env!("CARGO_BIN_EXE_multirenderer")).arg("run").arg(d.join("plan.toml")).env("RUST_LOG", "warn").output().unwrap();
        assert!(o.status.success(), "{name}: {}", String::from_utf8_lossy(&o.stderr));
        fn find(dir: &Path) -> Option<PathBuf> {
            std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find_map(|p| if p.is_dir() { find(&p) } else { (p.file_name()? == "report.json").then_some(p) })
        }
        let passes: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(find(&d.join("out")).unwrap()).unwrap()).unwrap();
        passes.as_array().unwrap().iter().find(|r| !r["label"].as_str().unwrap_or("").ends_with("(ref)")).unwrap().clone()
    };
    let counter = |r: &serde_json::Value, name: &str| -> Vec<f64> {
        r["per_frame"].as_array().unwrap().iter().map(|f| f["counters"].as_array().unwrap().iter().find(|c| c[0] == name).map_or(f64::NAN, |c| c[1].as_f64().unwrap())).collect()
    };
    let psnr = |r: &serde_json::Value| r["quality"]["psnr"]["p50"].as_f64().unwrap();
    let bad = |r: &serde_json::Value| r["quality"]["bad_pct"]["p50"].as_f64().unwrap();
    const ORBIT: &str = r#"{ type = "orbit", center = [0, 30, 0], radius = 40, height = 20, period = 600 }"#;
    let (plain, cover) = (run("cover-plain", ORBIT, ""), run("cover-orbit", ORBIT, COVER));
    let needed = counter(&cover, "tiles_needed_pct");
    println!("orbit: {:.1} dB (plain {:.1}), tiles needed {needed:?}", psnr(&cover), psnr(&plain));
    assert!(psnr(&cover) > psnr(&plain) - 1.5, "orbit: {:.1} dB, discover-cpu {:.1}", psnr(&cover), psnr(&plain));
    // Every tile while the world loads (its changes), then about half.
    assert!(needed[0] == 100.0 && needed[3..].iter().all(|&p| p < 80.0), "orbit: tiles needed {needed:?}");
    const STILL: &str = r#"{ type = "static", pitch_deg = -10 }"#;
    let (plain, still) = (run("cover-still-plain", STILL, ""), run("cover-still", STILL, COVER));
    let needed = counter(&still, "tiles_needed_pct");
    println!("still: {:.1} dB (plain {:.1}), tiles needed {needed:?}", psnr(&still), psnr(&plain));
    // A pixel or two at the sky's edge that discover-cpu's jittered passes find in a few
    // frames waits for the tile's refresh turn (measured: 42.2 vs 45.6 dB, both 0.04 % bad).
    assert!(bad(&still) < bad(&plain) + 0.1, "still: {:.2} % bad, discover-cpu {:.2} %", bad(&still), bad(&plain));
    assert!(needed[4..].iter().all(|&p| p < 12.0), "still: tiles needed {needed:?}");
}

/// The frames of a run's settled pass (frames held still; a pipeline with a late edge) or
/// its plain one, per pass mode.
fn frames_of(name: &str, mode: &str, settled: bool) -> Vec<Vec<u8>> {
    let mut paths: Vec<PathBuf> = vec![];
    for run in std::fs::read_dir(dir().join(name).join("out")).into_iter().flatten().flatten() {
        for d in std::fs::read_dir(run.path().join("frames")).into_iter().flatten().flatten() {
            let n = d.file_name().to_string_lossy().into_owned();
            if n.starts_with("cpu-reference") || !n.ends_with(&format!("-{mode}")) || n.contains("settled") != settled {
                continue;
            }
            paths.extend(std::fs::read_dir(d.path()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| !p.to_string_lossy().contains("diff")));
        }
    }
    paths.sort();
    paths.iter().map(|p| std::fs::read(p).unwrap()).collect()
}

/// GPU discovery whose face set leaves its region, read back each frame: drawn on another GPU
/// than discovery's (either way round; in the drawer's frame or a frame late) as CPU
/// discovery's set is, or by the CPU rasteriser (its frame shaded on the GPU). The set is
/// discovery's own, so drawn on another GPU in the drawer's frame the frames are the one-GPU
/// graph's, pixel for pixel; a frame late they are once settled (the camera held still), and
/// the first frame is the sky (nothing found yet; the one-GPU graph's first two are); drawn by
/// the CPU rasteriser it scores as the GPU's drawing of it does.
#[test]
#[ignore = "needs a GPU"]
fn gpu_discovery_set_read_back() {
    let gbuffer = r#"{ node = "draw", component = "gbuffer" }"#;
    // The drawer on the second GPU (a forward drawer split off its shading draws as `gbuffer`).
    check("discover-gpu", gbuffer, r#"{ node = "draw", device = "gpu1" }"#, BOTH);
    // Discovery and its storage on the second GPU, drawn on the first (the shading's walk its
    // own there).
    let shadow = r#"{ add = "s.storage", role = "storage", component = "bricks" }, { node = "s.storage", input = "changes", from = "world" }, { add = "s.kernel", role = "traversal", component = "refloor" }, { node = "s.kernel", input = "storage", from = "s.storage" }, { node = "shading", input = "shadow", from = "s.kernel" }"#;
    let moved = r#"{ node = "visibility", device = "gpu1" }, { node = "storage", device = "gpu1" }, { node = "kernel", device = "gpu1" }"#;
    check("discover-gpu", &format!("{shadow}, {gbuffer}"), &format!("{shadow}, {moved}"), BOTH);
    // The same a frame late, the camera not predicted.
    let late = format!(r#"{shadow}, {{ node = "draw", input = "faces", when = "prev" }}"#);
    let moved_late = format!("{late}, {moved}");
    for (name, edits, options) in [("read-back-late-plain", late.as_str(), "{}"), ("read-back-late", moved_late.as_str(), "{ predict = false }")] {
        let (ok, log) = launch_opts(name, "discover-gpu", edits, TERRAIN, r#"["unlit", "lit"]"#, options);
        assert!(ok, "{edits}: {log}");
    }
    for mode in BOTH {
        let (p, q) = (frames_of("read-back-late-plain", mode, false), frames_of("read-back-late", mode, false));
        assert!(q.len() == 4 && q[0] == p[0], "discovery on the second GPU, drawn a frame late, {mode}: the first frame is not the sky");
        let (p, q) = (frames_of("read-back-late-plain", mode, true), frames_of("read-back-late", mode, true));
        assert!(q.len() == 4 && p[1..] == q[1..], "discovery on the second GPU, drawn a frame late, {mode}: the settled frames differ from the one-GPU graph's");
        assert!(q[3] != frames_of("read-back-late", mode, false)[0], "{mode}: no surface drawn");
    }
    // Drawn by the CPU rasteriser, shaded on the GPU: as the CPU rasteriser's meshed faces
    // shaded there score (measured 2026-11-28: both 99.0 dB, 0 % bad; the GPU's drawing of the
    // set 35.9 dB, its rasteriser's precision).
    let on_gpu = r#"{ node = "shading", device = "gpu" }, { node = "storage", device = "gpu" }, { node = "kernel", device = "gpu" }"#;
    let runs = [("read-back-meshed", "raster-cpu", format!("{DEFERRED}, {on_gpu}")), ("read-back-gpu", "discover-gpu", gbuffer.to_string()), ("read-back-cpu", "discover-gpu", r#"{ node = "draw", device = "cpu" }"#.to_string())];
    for (name, graph, edits) in &runs {
        let (ok, log) = launch(name, graph, edits);
        assert!(ok, "{edits}: {log}");
    }
    let [(m, m_bad), (g, g_bad), (c, c_bad)] = runs.each_ref().map(|r| score(r.0));
    println!("drawn by the CPU {c:.1} dB, {c_bad:.2} % bad; meshed faces {m:.1} dB, {m_bad:.2} %; drawn on the GPU {g:.1} dB, {g_bad:.2} %");
    assert!(c > m - 1.0 && c_bad < m_bad + 0.5, "drawn by the CPU {c:.1} dB ({c_bad:.2} %), meshed faces {m:.1} ({m_bad:.2} %)");
    assert!(images("read-back-cpu", "unlit").last() != images("read-back-cpu", "lit").last(), "drawn by the CPU: no surface drawn");
}
