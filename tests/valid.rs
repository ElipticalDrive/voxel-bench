//! Every valid graph executes: the valid graphs near the shipped files that `accept` takes
//! (`graph::valid_within`: one edit away by default) are run, each for a few frames on the
//! executor it belongs to, in one plan per executor. None may be refused when the plan is
//! read, the run must finish, and every renderer must run: a failure would be reported in its
//! pass (the run lives on), and each is listed here with its graph.
//!
//! Knobs: `MR_VALID_DEPTH` (edits away, default 1; 2 is ~8000 graphs), `MR_VALID_EVERY` (run
//! every n-th graph, default 1), `MR_VALID_SKIP` (start at the n-th of every `MR_VALID_EVERY`).

use std::path::{Path, PathBuf};
use std::process::Command;

use mr_components::graph::{valid_within, Graph};

fn knob(name: &str, default: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// The accepted graphs the knobs pick that run on `executor`.
fn graphs(executor: &str) -> Vec<Graph> {
    let (depth, every, skip) = (knob("MR_VALID_DEPTH", 1), knob("MR_VALID_EVERY", 1).max(1), knob("MR_VALID_SKIP", 0));
    valid_within(depth)
        .into_iter()
        .filter_map(|(g, verdict)| verdict.ok().map(|_| g))
        .enumerate()
        .filter(|(i, _)| i % every == skip % every)
        .map(|(_, g)| g)
        .filter(|g| g.runs_on() == executor)
        .collect()
}

fn report_json(dir: &Path) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(r) = report_json(&p) {
                return Some(r);
            }
        } else if p.file_name().is_some_and(|n| n == "report.json") {
            return Some(p);
        }
    }
    None
}

/// Runs every graph of [`graphs`]`(executor)` (two frames per pass mode, tiny), asserting each
/// renderer ran.
fn run_all(executor: &str) {
    let gs = graphs(executor);
    assert!(!gs.is_empty(), "no valid {executor} graph picked");
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join("valid").join(executor);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let mut plan = toml::Table::new();
    plan.insert("name".into(), "valid".into());
    let scene: toml::Table = toml::from_str(
        r#"generator = { type = "terrain", seed = 3 }
camera = { type = "orbit", center = [0, 30, 0], radius = 40, height = 20, period = 600 }"#,
    )
    .unwrap();
    plan.insert("scene".into(), scene.into());
    let run: toml::Table = toml::from_str(r#"frames = 2
warmup = 0
resolution = [32, 24]
modes = ["unlit", "lit"]
view_radius = 1"#)
    .unwrap();
    plan.insert("run".into(), run.into());
    let renderers: Vec<toml::Value> = gs
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let mut r = toml::Table::new();
            r.insert("label".into(), format!("g{i}").into());
            r.insert("graph".into(), toml::Value::try_from(g).unwrap());
            r.into()
        })
        .collect();
    plan.insert("renderer".into(), renderers.into());
    let mut out = toml::Table::new();
    out.insert("dir".into(), d.join("out").to_str().unwrap().into());
    plan.insert("output".into(), out.into());
    std::fs::write(d.join("plan.toml"), toml::to_string(&plan).unwrap()).unwrap();
    let t = std::time::Instant::now();
    let o = Command::new(env!("CARGO_BIN_EXE_multirenderer")).arg("run").arg(d.join("plan.toml")).env("RUST_LOG", "warn").output().unwrap();
    let log = String::from_utf8_lossy(&o.stderr).into_owned() + &String::from_utf8_lossy(&o.stdout);
    eprintln!("{} {executor} graphs in {:.0} s", gs.len(), t.elapsed().as_secs_f64());
    assert!(o.status.success(), "the run of {} valid {executor} graphs failed ({}):\n{}", gs.len(), d.display(), log.chars().rev().take(4000).collect::<String>().chars().rev().collect::<String>());
    let report = report_json(&d.join("out")).unwrap_or_else(|| panic!("no report.json under {}", d.display()));
    let passes: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    let mut failed = vec![];
    for (i, g) in gs.iter().enumerate() {
        let label = format!("g{i}");
        let mine: Vec<&serde_json::Value> = passes.iter().filter(|p| p["label"] == label.as_str()).collect();
        if mine.is_empty() {
            failed.push(format!("{label}: no pass reported\n{}", g.canonical().unwrap_or_default()));
        }
        for p in mine {
            if let Some(e) = p["error"].as_str() {
                failed.push(format!("{label} [{}]: {e}\n{}", p["mode"], g.canonical().unwrap_or_default()));
            }
        }
    }
    assert!(failed.is_empty(), "{} of {} valid {executor} graphs failed ({}):\n{}", failed.len(), gs.len(), d.display(), failed.join("\n"));
}

/// The valid graphs the CPU executor runs.
#[test]
fn valid_cpu_graphs_execute() {
    run_all("cpu");
}

/// The valid graphs the GPU executor runs (a second GPU slot opens the default GPU again).
/// Needs a GPU (`--ignored`).
#[test]
#[ignore = "needs a GPU"]
fn valid_gpu_graphs_execute() {
    run_all("gpu");
}
