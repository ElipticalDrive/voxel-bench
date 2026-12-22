//! The bench's command line.
mod paced;
mod readback;
mod window;

use std::{fs, path::Path, process::ExitCode, time::Instant};

use mr_core::{
    Builds, Cache, EdgeHow, Graph, Isolated, KEPT_LIMIT, Options, Program, Renderer, Unmade, Worker, compile::Output, kept_limit,
    remove_kept,
    worker,
};
use mr_parts::{
    Fed, Feeder,
    image::Image,
    sink::{self, Sink},
};

const USAGE: &str = "usage (GRAPH: a shipped renderer's name, as spine, or a graph file's path):
  multirenderer --help                         this text
  multirenderer | edit [GRAPH...]              the editor, the graphs given open in it: graphs built,
                                               edited, run and flown (MR_EDITOR_SCRIPT=FILE plays a
                                               script of its commands, MR_EDITOR_SECONDS=N closes it)
  multirenderer parts                          list the library's parts, a component with its metadata;
                                               fails on a refused part or a component reading its
                                               state unsaid, names what that check cannot cover
  multirenderer run GRAPH... [WxH] [OUT_DIR] [OUTPUT=SINK...]
                                               make one frame and hand each output node to its
                                               sink: OUTPUT=window (shown live in a window, flying
                                               the pose as fly does), OUTPUT=file:PATH (a .ppm path:
                                               the output's image; any other: its stored words,
                                               little-endian u32), OUTPUT=none; unconnected, an
                                               output shown as an image goes to the first display
                                               when there is one (a window that stays until closed
                                               or Esc: the run ends then; image=none or image=file:
                                               PATH ends it at once), else to OUT_DIR/NAME.ppm, and
                                               any other nowhere (several graphs: side by side, each on
                                               a thread of its own, files in OUT_DIR/GRAPH/; one
                                               failing leaves the others going on)
  multirenderer show GRAPH                     the graph with how each edge compiled (fused or not,
                                               why) and what each build cost
  multirenderer program GRAPH... [DIR]         each graph written as the Rust program building its
                                               structure (mr_core::structure): to DIR/NAME.rs, else
                                               printed; crates/mr-parts/programs holds the
                                               shipped ones
  multirenderer compare GRAPH REFERENCE [WxH]  the share of pixels equal to the reference's,
                                               its corner-case knobs set to the modes GRAPH's
                                               nodes state where they agree (named)
  multirenderer fly GRAPH... [WxH] [INPUT]     a window showing the outputs live, flying the pose
                                               of input node INPUT (default: the only input of a
                                               type a viewpoint steers)
                                               (several graphs: each on a thread of its own, all
                                               flown together, Tab cycles through every output;
                                               R restarts the shown one: compiled anew, the
                                               knobs set again, as a failed one needs)
  multirenderer time GRAPH [WxH] [FRAMES]      steady frame time (after 3 frames): median and best;
                                               what each build cost; with --want=FPS the run judged
                                               against that rate (one frame every period): speed,
                                               timing and consistency, per circumstance;
                                               --judge: frame time and each build's time and size
                                               judged against the record of speed (slower, same,
                                               faster beyond the recorded runs' spread, or no
                                               record), like with like only (graph text, knobs,
                                               sizes, devices, placement, machine, options);
                                               --record: judged, then recorded unless slower
                                               (records/perf/speed.txt, not committed; the
                                               directory MR_PERF_RECORDS); the noise: the wider of
                                               the pooled samples' interquartile range and the
                                               range of the runs' medians; judged only once
                                               MR_SPEED_LEAST_RUNS alike runs are recorded
                                               (default 3), before that unsettled and recorded
  multirenderer readback [GRAPH...] [WxH...]   what reading the outputs back costs (the Cost
                                               pane's row, functions timed): per graph (default
                                               spine spine-gpu) and
                                               size (default 1920x1080 640x400), camera still
                                               and turning every frame, every output asked for
                                               and only the first: medians of that part and of
                                               the whole frame, bytes downloaded and outputs
                                               read per frame; --frames=N measured (default
                                               30, after 10); a graph whose devices do not open
                                               here is said SKIPPED
  multirenderer yardstick cpu|gpu|gpu-compute [WxH] [FRAMES]
                                               the same for the spine written by hand, as an image
                                               (gpu-compute: nothing read back, one wait for all)
  multirenderer scores [record] [COMPONENT...] [--ways=N]
                                               every node check's score (of the components named,
                                               else of all) judged against the last one recorded
                                               for its key (records/node-scores/): worse ones and
                                               keys a component checked no longer gives fail;
                                               record: writes the new and better ones and drops
                                               the gone keys, in the named components' files only;
                                               N: the ways of providing a type each check tries
                                               (default 64)
  multirenderer scores remake COMPONENT... --gained=KIND | --moved=REASON
                                               records anew each worse key whose score only gains
                                               the kind of difference KIND (elements the record
                                               counted equal; every recorded kind as it was);
                                               refuses and names every other worse key; or
                                               records anew each worse key that moved for the
                                               reason REASON (said with each key's old and new
                                               score), refusing all where one failed
  multirenderer fuzz [COMPONENT...] --seconds=N | --rounds=N [--seed=N] [--level=P]
                                               the node checks (every technique with a
                                               reference, or those named) fed with seeds beyond
                                               the fixed ones, one component at one seed a round,
                                               until the limit; then each key's new scores are
                                               judged against its recorded distribution
                                               (records/fuzz-scores/): an exact key below
                                               100 % at any seed, or a set worse by the rank test
                                               (Mann-Whitney), is a finding, said and appended to
                                               records/fuzz-findings/ (one per key), and fails;
                                               every other set is counted into the distribution,
                                               each seed once; a set better by the same test
                                               replaces the recorded scores of its output, said. P: the chance of a false finding in
                                               the run, shared by its tests (default 0.01). Prints
                                               each key's count, median and 5th-95th percentile.
                                               Goes on at the seeds the record says come next
                                               unless --seed is given; a run stopped before its
                                               limit records nothing; holds between rounds while
                                               the file MR_PAUSE_FILE names exists
  multirenderer fuzz --histogram [TEXT...]     each key's recorded distribution (keys containing
                                               a TEXT, e.g. a component; none: every key) as a
                                               text histogram, with its summary and kinds
  multirenderer fuzz --replay [--level=P]      every finding checked again: still worse or not
  multirenderer builds                         every build each API keeps on disk: its key, size,
                                               last use and what it is of; all together are kept
                                               under MR_BUILDS_LIMIT (bytes, or e.g. 500MB, 2GB;
                                               default 4GB), least recently used removed first
  multirenderer builds clear [KEY...]          removes the builds of these keys only (an unknown
                                               key: nothing is removed); no key: removes all
  NODE.KNOB=VALUE (anywhere)                   set a knob before running (yardstick: world.size);
                                               a knob with named modes takes a mode's name for its
                                               number here and in graph text (an unknown name is
                                               refused naming the modes);
                                               INPUT.FIELD=VALUE sets a field of an input node's
                                               value; INPUT.SETTING=VALUE a setting of the world
                                               this program feeds an input node of world changes
                                               with (the test world: size, edits per frame, seed;
                                               e.g. world.size=48 world.edits=24)
  --world=NAME                                 the world fed to every input node of a type it
                                               feeds; needed where several worlds could feed one
  WxH                                          the frame's size, given to each input node of a
                                               type that gives a width and height (default: the
                                               graph's own)
  outputs                                      run: each output node to its sink (see run);
                                               fly: every output shown by its type's observer, the
                                               others named as not shown
  --OPTION (anywhere)                          an option the command does not have is refused,
                                               naming it and the options the command has
  --unfused (anywhere)                         compile with fusion off
  --wait-builds (anywhere)                     build fused code before the first frame (default:
                                               run at once unfused, fused code swapped in when built;
                                               `time` always waits for it before timing)
  --swap-checks=N (anywhere)                   frames on which fused code is compared with the
                                               unfused before it replaces it (default 1; 0: none)
  --baseline-builds (anywhere)                 build for any machine of this architecture
                                               (default: for this one, with its own instruction
                                               set)
  --gates-async (anywhere)                     make every gated in-frame edge asynchronous where
                                               its input takes asynchronous edges (`show` says
                                               which it changed and which it could not, and why)
  --run-unchanged (anywhere)                   run every function in every frame (default: a pure
                                               function reading what it read when it last ran is
                                               skipped, its outputs keeping their values)
  --join-on-host (anywhere)                    read each round's value back and join it on the host
                                               (default: joined on the device holding it, where its
                                               back end can)
  --write-whole (anywhere)                     upload a value sent to a device whole (default: only
                                               the words changed since it was last written)
  --time-functions (anywhere)                  measure the wall time of each function a frame runs
                                               in the process's own code (Status times)
  --deterministic (anywhere)                   run the producers of asynchronous edges in a fixed
                                               order after each run of the caller's part (default:
                                               each whenever what it needs is there)
  --cap=FPS (anywhere)                         time and fly: the next frame asked for when the last
                                               has finished and the next period of a fixed grid
                                               begins (fly: C cycles caps); time --want caps at
                                               the rate wanted unless given
  --want=FPS (anywhere)                        time and fly: judge the run against that rate
                                               (fly: against the cap when not given)
  --stretch=SECONDS (anywhere)                 fly: the seconds each judgement shown covers (default 2)
  --pitch-limit=RADIANS (anywhere)             fly: the furthest the look goes up or down (default 1.55)
  --mouse=RADIANS (anywhere)                   fly: turned per pixel the mouse is dragged (default
                                               0.005)
  --look=RADIANS (anywhere)                    fly: turned per second an arrow key is held
                                               (default 1.5)
  --speed=LENGTH (anywhere)                    fly: moved per second a move key is held (default 10)
  --fast=LENGTH (anywhere)                     fly: the same with Shift held (default 40)
  --no-check (anywhere)                        run and fly: no pipeline checked against the
                                               reference renderer (default: each renderer's
                                               checked, its outputs compared with the
                                               reference's, both fed the same values through
                                               their input nodes; the comparison printed under
                                               its name, or why it was not made; fly: the first
                                               frame after each compile and restart only)
  --reference=PATH (anywhere)                  run and fly: the reference renderer's graph (default
                                               reference)
  --reference-for=GRAPH=PATH (anywhere)        run and fly: the reference graph one pipeline is
                                               checked against, GRAPH as given on the command
                                               line (each pipeline may name its own; the others
                                               use --reference's or the default): a pipeline
                                               with ends of its own (textured with
                                               textured-reference)
  --process (anywhere)                         run and fly: each graph in a worker process of its
                                               own instead of a thread (survives any crash there,
                                               an abort or a segfault too; costs the world made
                                               again there and every frame sent over a local
                                               connection)";

/// The options each command has: the option as written (`=VALUE` where it takes one), and the
/// commands it is given to (`worker` is what `run` and `fly` start with every option given).
const OPTIONS: &[(&str, &[&str])] = &[
    ("--unfused", &["run", "show", "compare", "fly", "time", "readback", "worker"]),
    ("--wait-builds", &["run", "show", "compare", "fly", "time", "readback", "worker"]),
    ("--swap-checks=N", &["run", "show", "compare", "fly", "time", "readback", "worker"]),
    ("--baseline-builds", &["run", "show", "compare", "fly", "time", "readback", "worker"]),
    ("--gates-async", &["run", "show", "compare", "fly", "time", "readback", "worker"]),
    ("--run-unchanged", &["run", "show", "compare", "fly", "time", "readback", "worker"]),
    ("--join-on-host", &["run", "show", "compare", "fly", "time", "readback", "worker"]),
    ("--write-whole", &["run", "show", "compare", "fly", "time", "readback", "worker"]),
    ("--time-functions", &["run", "show", "compare", "fly", "time", "worker"]),
    ("--deterministic", &["run", "show", "compare", "fly", "time", "readback", "worker"]),
    ("--world=NAME", &["run", "show", "compare", "fly", "time", "readback", "worker"]),
    ("--cap=FPS", &["fly", "time", "worker"]),
    ("--want=FPS", &["fly", "time", "worker"]),
    ("--stretch=SECONDS", &["fly", "worker"]),
    ("--pitch-limit=RADIANS", &["fly", "worker"]),
    ("--mouse=RADIANS", &["fly", "worker"]),
    ("--look=RADIANS", &["fly", "worker"]),
    ("--speed=LENGTH", &["fly", "worker"]),
    ("--fast=LENGTH", &["fly", "worker"]),
    ("--no-check", &["run", "fly", "worker"]),
    ("--reference=PATH", &["run", "fly", "worker"]),
    ("--reference-for=GRAPH=PATH", &["run", "fly", "worker"]),
    ("--process", &["run", "fly"]),
    ("--judge", &["time"]),
    ("--record", &["time"]),
    ("--frames=N", &["readback"]),
    ("--ways=N", &["scores"]),
    ("--gained=KIND", &["scores"]),
    ("--moved=REASON", &["scores"]),
    ("--seconds=N", &["fuzz"]),
    ("--rounds=N", &["fuzz"]),
    ("--seed=N", &["fuzz"]),
    ("--level=P", &["fuzz"]),
    ("--histogram", &["fuzz"]),
    ("--replay", &["fuzz"]),
];

/// Refuses an option `command` does not have, naming it and the options it has.
fn check_options(command: &str, given: &[String]) -> Result<(), String> {
    let name = |o: &str| o.split(['=', ' ']).next().unwrap_or(o).to_string();
    let has: Vec<&str> = OPTIONS.iter().filter(|(_, c)| c.contains(&command)).map(|(o, _)| *o).collect();
    for a in given.iter().filter(|a| a.starts_with("--")) {
        let given = a.split('=').next().unwrap_or(a);
        if !has.iter().any(|o| name(o) == given) {
            let list = if has.is_empty() { "none".to_string() } else { has.join(", ") };
            return Err(format!("`{command}` has no option `{given}`; its options: {list}"));
        }
    }
    Ok(())
}

/// Whether `--unfused` was given.
fn unfused() -> bool {
    std::env::args().any(|a| a == "--unfused")
}

/// Whether `--gates-async` was given.
fn gates_async() -> bool {
    std::env::args().any(|a| a == "--gates-async")
}

/// Whether `flag` was given.
fn given(flag: &str) -> bool {
    std::env::args().any(|a| a == flag)
}

/// Whether `--no-check` was given.
fn no_check() -> bool {
    std::env::args().any(|a| a == "--no-check")
}

/// The reference renderer's graph for the pipeline given as `graph`: the one named for it
/// (`--reference-for=GRAPH=PATH`), else `--reference=PATH`, else the shipped one ([`mr_parts::pipeline::REFERENCE`]).
fn reference(graph: &str) -> String {
    let args: Vec<String> = std::env::args().collect();
    let named = |prefix: &str, f: &dyn Fn(&str) -> Option<String>| args.iter().find_map(|a| a.strip_prefix(prefix).and_then(f));
    named("--reference-for=", &|rest| rest.rsplit_once('=').filter(|(g, _)| *g == graph).map(|(_, p)| p.to_string()))
        .or_else(|| named("--reference=", &|p| Some(p.to_string())))
        .unwrap_or_else(|| mr_parts::pipeline::REFERENCE.to_string())
}

/// Whether `--process` was given.
fn process() -> bool {
    std::env::args().any(|a| a == "--process")
}

/// A renderer of the graph `text` read from `path`, isolated by a worker process
/// (`--process`: this program run again as `worker GRAPH` with the same options and knobs,
/// handed the text) or by a thread. Restarted, it compiles the same text. A graph that could
/// not be read is that renderer's failure, like any other.
fn isolated(path: &str, text: Result<String, String>) -> Result<Box<dyn Isolated>, String> {
    let text = match text {
        Ok(text) => text,
        Err(e) => return Ok(Box::new(Renderer::start(path, move || Err(e.clone())))),
    };
    if !process() {
        let p = path.to_string();
        return Ok(Box::new(Renderer::start(path, move || {
            compile_text(&p, &text).map(|(_, program)| program)
        })));
    }
    let me = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    let mut command = std::process::Command::new(me);
    command.arg("worker").arg(path).stdout(std::process::Stdio::null());
    // The options and knobs given here, for the worker's compilation; not the outputs'
    // connections (`OUTPUT=SINK`): the caller hands each output to its sink.
    let connection = |a: &String| sink::connections(std::slice::from_ref(a)).is_ok_and(|c| !c.is_empty());
    command.args(std::env::args().skip(1).filter(|a| (a.starts_with("--") || a.contains('=')) && a != "--process" && !connection(a)));
    Ok(Box::new(Worker::start(path, command, &text)))
}

/// Whether `--baseline-builds` was given.
fn baseline_builds() -> bool {
    std::env::args().any(|a| a == "--baseline-builds")
}

/// Lists what each API of the library keeps of its builds, removing it all first if `clear`.
fn kept_builds(clear: bool) -> Result<(), String> {
    let limit = kept_limit()?;
    let mut failed = vec![];
    for (api, decl) in mr_parts::library().apis() {
        let (list, remove) = match decl.cache {
            Cache::None(why) => {
                println!("{api}: keeps no builds ({why})");
                continue;
            }
            Cache::Kept { list, clear, .. } => (list, clear),
        };
        let say = |what: &str, k: &mr_core::Kept| {
            println!("{api}: {what} {} builds, {} bytes, in {}", k.builds.len(), k.bytes(), k.at.display());
        };
        let done = (|| {
            if clear {
                say("removed", &remove()?);
            }
            let mut kept = list()?;
            say("keeps", &kept);
            kept.builds.sort_by_key(|b| b.used);
            for b in kept.builds {
                let ago = b.used.elapsed().map_or(0, |d| d.as_secs());
                let (n, unit) = [(86_400, "d"), (3600, "h"), (60, "min")]
                    .iter()
                    .find_map(|&(s, unit)| (ago >= s).then_some((ago / s, unit)))
                    .unwrap_or((ago, "s"));
                println!("  {api}/{}  {} bytes, used {n} {unit} ago: {}", b.key, b.bytes, b.of);
            }
            Ok::<_, String>(())
        })();
        if let Err(e) = done {
            eprintln!("{api}: {e}");
            failed.push(*api);
        }
    }
    println!("size limit: {limit} bytes for all together ({KEPT_LIMIT})");
    match failed.is_empty() {
        true => Ok(()),
        false => Err(format!("failed: {}", failed.join(", "))),
    }
}

/// Removes the kept builds of `keys` (as [`kept_builds`] lists them).
fn remove_builds(keys: &[String]) -> Result<(), String> {
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    let mut refused = 0;
    for (key, bytes, done) in remove_kept(mr_parts::library().apis(), &keys)? {
        match done {
            Ok(()) => println!("removed {key}, {bytes} bytes"),
            Err(e) => {
                eprintln!("{key}: {e}");
                refused += 1;
            }
        }
    }
    match refused {
        0 => Ok(()),
        n => Err(format!("{n} builds not removed")),
    }
}

/// Whether `--wait-builds` was given.
fn wait_builds() -> bool {
    std::env::args().any(|a| a == "--wait-builds")
}

/// `--swap-checks=N`, if given.
fn swap_checks() -> Result<Option<u32>, String> {
    std::env::args()
        .find_map(|a| a.strip_prefix("--swap-checks=").map(str::to_string))
        .map(|n| n.parse().map_err(|_| format!("bad `--swap-checks={n}`")))
        .transpose()
}

/// The graph `text` says, a knob's value also written as the name of one of its modes.
fn parse_graph(text: &str) -> Result<Graph, String> {
    Graph::parse_in(text, &mr_parts::library())
}

/// The number `word` of `NODE.KNOB=word`.
fn number(node: &str, knob: &str, word: &str) -> Result<f64, String> {
    word.parse().map_err(|_| format!("bad value in `{node}.{knob}={word}`"))
}

/// The `NODE.KNOB=VALUE` arguments.
fn knobs() -> Result<Vec<(String, String, String)>, String> {
    std::env::args()
        .skip(1)
        // A name without a dot connects an output (`run`).
        .filter(|a| a.split_once('=').is_some_and(|(k, _)| k.contains('.')) && !a.starts_with("--"))
        .map(|a| {
            let (k, v) = a.split_once('=').unwrap();
            let (node, knob) = k
                .split_once('.')
                .ok_or(format!("`{a}` is not NODE.KNOB=VALUE"))?;
            Ok((node.to_string(), knob.to_string(), v.to_string()))
        })
        .collect()
}

/// Times `frame` after three unmeasured calls and prints the median and best per frame.
fn time(what: &str, frames: usize, mut frame: impl FnMut() -> Result<(), String>) -> Result<(), String> {
    for _ in 0..3 {
        frame()?;
    }
    let mut ms = vec![];
    for _ in 0..frames.max(1) {
        let t = Instant::now();
        frame()?;
        ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    ms.sort_by(f64::total_cmp);
    println!(
        "{what}: median {:.3} ms, best {:.3} ms over {} frames",
        ms[ms.len() / 2],
        ms[0],
        ms.len()
    );
    Ok(())
}

fn frames(arg: Option<&String>) -> Result<usize, String> {
    arg.map_or(Ok(100), |f| {
        f.parse().map_err(|_| format!("bad frame count `{f}`"))
    })
}

/// The graph text of the renderer at `path`: a shipped one's name, or a file.
fn read(path: &str) -> Result<String, String> {
    mr_parts::graph_text(path).map_err(|e| format!("{path}: {e}"))
}

fn compile(path: &str) -> Result<(Graph, Program), String> {
    compile_text(path, &read(path)?).map_err(|u| u.text)
}

/// The graph `text` (read from `path`) compiled with the options and knobs given.
fn compile_text(path: &str, text: &str) -> Result<(Graph, Program), Unmade> {
    let graph = parse_graph(text).map_err(|e| format!("{path}: {e}"))?;
    let program = compile_graph(path, &graph)?;
    Ok((graph, program))
}

/// `graph` (read from `path`) compiled with the options and knobs given.
fn compile_graph(path: &str, graph: &Graph) -> Result<Program, Unmade> {
    compile_graph_timed(path, graph, given("--time-functions"))
}

/// [`compile_graph`], with each function and part of a frame timed when `timed`.
fn compile_graph_timed(path: &str, graph: &Graph, timed: bool) -> Result<Program, Unmade> {
    let program = Program::compile_with(
        graph,
        &mr_parts::library(),
        Options {
            fuse: !unfused(),
            builds: if wait_builds() {
                Builds::Wait
            } else {
                Builds::Background
            },
            swap_checks: swap_checks()?.unwrap_or(Options::default().swap_checks),
            for_machine: !baseline_builds(),
            gates_async: gates_async(),
            skip_unchanged: !given("--run-unchanged"),
            join_on_device: !given("--join-on-host"),
            write_changed: !given("--write-whole"),
            time_functions: timed,
            deterministic: given("--deterministic"),
        },
    )
    .map_err(|errs| {
        let lines: Vec<String> = errs.iter().map(|e| format!("  {e}")).collect();
        Unmade::new(format!("{path} is invalid:\n{}", lines.join("\n")), errs)
    })?;
    let mut program = program;
    let inputs: Vec<String> = program.inputs().into_iter().map(|(name, _)| name).collect();
    let fed = feeder(&program.inputs())?;
    for (node, knob, v) in knobs()? {
        match (fed.feeds(&node), inputs.contains(&node)) {
            // The world's settings are the feeder's (see `feeder`).
            (true, _) => {}
            (false, true) => program.set_input_field(&node, &knob, number(&node, &knob, &v)?)?,
            (false, false) => {
                let v = program.knob_value(&node, &knob, &v).map_err(|e| format!("{node}.{knob}: {e}"))?;
                program.set_knob(&node, &knob, v)?
            }
        }
    }
    Ok(program)
}

/// The worlds fed to the input nodes `inputs` (name, type), with the settings given
/// (`INPUT.SETTING=VALUE`).
/// The world is the one `--world=NAME` names; without it, an input several worlds could feed is
/// refused (there is no default world).
fn feeder(inputs: &[(String, String)]) -> Result<Feeder, String> {
    let named = std::env::args().find_map(|a| a.strip_prefix("--world=").map(str::to_string));
    let mut fed = match named {
        Some(w) => {
            let all: Vec<&str> = mr_parts::worlds().iter().map(|w| w.0).collect();
            if !all.contains(&w.as_str()) {
                return Err(format!("no world `{w}` (there are: {})", all.join(", ")));
            }
            Feeder::of_world(inputs, &w)?
        }
        None => Feeder::new(inputs).map_err(|e| format!("{e}: choose one with --world=NAME"))?,
    };
    for (node, setting, v) in knobs()? {
        if fed.feeds(&node) {
            fed.set(&node, &setting, number(&node, &setting, &v)?)?;
        }
    }
    Ok(fed)
}

/// How an edge came out, as `show` writes it on the graph.
fn how(h: &EdgeHow) -> String {
    match h {
        EdgeHow::Fused => "fused".into(),
        EdgeHow::Stored(why) => format!("stored: {why}"),
        EdgeHow::CompiledIn => "compiled into its caller".into(),
        EdgeHow::Called(None) => "called at run time".into(),
        EdgeHow::Called(Some(why)) => format!("called at run time, not compiled in: {why}"),
        EdgeHow::Iterated => "iterated: read in the next round".into(),
        EdgeHow::Late => "late: read in the next frame".into(),
        EdgeHow::Asynchronous { waiting } => format!(
            "asynchronous: each value read in the frame it arrives, waiting={}",
            waiting.map_or("inf".into(), |n| n.to_string())
        ),
    }
}

/// The inputs of the graph at `path` given the frame's size `size` (none when `None`): each of
/// a type an edge type gives as a width and height.
fn sized(path: &str, size: Option<[u32; 2]>) -> Vec<mr_core::InputValue> {
    let (Some([w, h]), Ok(graph)) = (size, read(path).and_then(|t| parse_graph(&t))) else {
        return vec![];
    };
    mr_parts::sized(&graph, [w, h]).unwrap_or_default()
}

/// Compiles the graph at `path`, gives its size inputs `size`, and feeds its world inputs.
fn compile_sized(path: &str, size: Option<[u32; 2]>) -> Result<Fed, String> {
    sized_program(compile(path)?.1, size)
}

/// `program`, its size inputs given `size`, with what feeds its world inputs.
fn sized_program(mut program: Program, size: Option<[u32; 2]>) -> Result<Fed, String> {
    if let Some(size) = size {
        mr_parts::set_size(&mut program, size)?;
    }
    let feeder = feeder(&program.inputs())?;
    Ok(Fed::of(program, feeder))
}

/// The reference renderer's graph for the pipeline `graph` ([`reference`]), unless `--no-check`
/// was given; when it cannot be read, why is said and there is no check.
fn reference_graph(graph: &str) -> Option<Graph> {
    if no_check() {
        return None;
    }
    let path = reference(graph);
    match read(&path).and_then(|t| parse_graph(&t).map_err(|e| format!("{path}: {e}"))) {
        Ok(r) => Some(r),
        Err(e) => {
            eprintln!("pipeline check: not made: {e}");
            None
        }
    }
}

/// `graph` with the input fields given (`INPUT.FIELD=VALUE`, an input not fed a world) set on
/// its input nodes, as its program is given them: the reference's input nodes take their
/// values from it.
fn with_fields(mut graph: Graph) -> Result<Graph, String> {
    let fed = feeder(&mr_parts::inputs_of(&graph))?;
    for (node, field, v) in knobs()? {
        if let Some(i) = graph.inputs.iter_mut().find(|i| i.name == node && !fed.feeds(&node)) {
            i.fields.retain(|(f, _)| *f != field);
            i.fields.push((field.clone(), number(&node, &field, &v)?));
        }
    }
    Ok(graph)
}

/// Says how the renderer `name`'s pipeline compared with the reference renderer, or why it was
/// not checked.
fn report(name: &str, check: &Result<mr_parts::pipeline::Check, String>) {
    match check {
        Ok(c) => println!("{name}: pipeline check against {}: {}", reference(name), c.said()),
        Err(why) => eprintln!("{name}: pipeline check against {}: {why}", reference(name)),
    }
}

/// One frame of the graph at `path` (as [`frame`]), checked against the reference renderer
/// unless `--no-check` was given: the check's result printed, or why it was not made.
fn checked_frame(path: &str, size: Option<[u32; 2]>) -> Result<Vec<Output>, String> {
    let reference_graph = reference_graph(path);
    let (graph, program) = compile(path)?;
    let feeder = feeder(&program.inputs())?;
    let graph = with_fields(graph)?;
    let mut checked = mr_parts::pipeline::Checked::new(Fed::of(program, feeder), &graph, reference_graph.as_ref());
    if let Some(why) = &checked.not_checked {
        report(path, &Err(why.clone()));
    }
    if let Some(size) = size {
        checked.set_size(size)?;
    }
    let outputs = checked.frame().map_err(|f| format!("{path}: {f}"))?;
    if let Some(c) = checked.check() {
        println!("{path}: pipeline check against {}: {}", reference(path), c.said());
    }
    Ok(outputs)
}

fn frame(path: &str, mut fed: Fed, size: Option<[u32; 2]>) -> Result<Vec<(String, Image)>, String> {
    let outputs = fed.frame().map_err(|f| format!("{path}: {f}"))?;
    Ok(images(path, &outputs, size))
}

/// The outputs an observer shows, as images; names the others.
fn images(path: &str, outputs: &[Output], size: Option<[u32; 2]>) -> Vec<(String, Image)> {
    let mut shown = vec![];
    for o in outputs {
        match mr_parts::show(o, size) {
            Some(image) => shown.push((o.name.clone(), image)),
            None => eprintln!("{path}: output `{}` not shown: no observer of {} (or no grid it was written over)", o.name, o.ty),
        }
    }
    shown
}

/// Says why fused code could not be built, if it could not (the program runs on unfused).
fn failures(program: &Program) {
    for f in program.build_failures() {
        eprintln!("fused build failed, running unfused: {f}");
    }
}

/// Prints every build made for the program and what it cost, each line after `lead`.
fn builds(program: &Program, lead: &str) {
    let all = program.builds();
    let total = all.iter().fold(0.0, |t, b| t + b.seconds);
    println!("{lead}{} builds, {total:.3} s in all:", all.len());
    for b in all {
        println!("{lead}  {b}");
    }
}

/// The graphs leading `args` (every argument before the first `WxH`) and the arguments after.
fn graphs(args: &[String]) -> (&[String], &[String]) {
    let n = args
        .iter()
        .position(|a| matches!(size(Some(a)), Ok(Some(_))))
        .unwrap_or(args.len());
    args.split_at(n)
}

/// A name per graph for its outputs' directory: the file's stem, numbered where two share one.
fn stems(paths: &[String]) -> Vec<String> {
    let stem = |p: &String| {
        Path::new(p)
            .file_stem()
            .map_or(p.clone(), |s| s.to_string_lossy().into_owned())
    };
    paths
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let same = paths[..i].iter().filter(|q| stem(q) == stem(p)).count();
            match same {
                0 => stem(p),
                n => format!("{}-{}", stem(p), n + 1),
            }
        })
        .collect()
}

/// A frame's size `WxH`, if given.
fn size(arg: Option<&String>) -> Result<Option<[u32; 2]>, String> {
    let Some(s) = arg else {
        return Ok(None);
    };
    let (w, h) = s.split_once('x').ok_or(format!("`{s}` is not WxH"))?;
    Ok(Some([w.parse().map_err(|_| format!("bad width `{w}`"))?, h.parse().map_err(|_| format!("bad height `{h}`"))?]))
}

/// What the library refuses (a component of no declared node type, metadata not fitting its
/// type's form), printed; an error when there is any.
fn refused() -> Result<(), String> {
    let refused = mr_core::meta::refused(&mr_parts::library());
    for r in &refused {
        eprintln!("refused: {r}");
    }
    if refused.is_empty() { Ok(()) } else { Err(format!("the library refuses {} parts", refused.len())) }
}

/// The check of undeclared state reads over the library ([`mr_core::check::undeclared_state_reads`]):
/// what it cannot cover is named; fails where a component reads its state without declaring it.
fn state_reads() -> Result<(), String> {
    let mut found = 0;
    for (name, r) in mr_core::check::undeclared_state_reads(&mr_parts::library()) {
        match r {
            Err(why) => {
                found += 1;
                eprintln!("reads its state unsaid: {name}: {why}");
            }
            Ok(mr_core::known::StateReads::NotCovered(why)) => println!("flagged: {name}: state reads not covered: {why}"),
            Ok(_) => {}
        }
    }
    if found == 0 { Ok(()) } else { Err(format!("{found} components read their state without declaring it")) }
}

/// A Rust source of the tree this binary was built from (its `src` and `crates`, tests aside,
/// as `scripts/check.py component` judges it) changed after the binary: the newest. None where
/// the sources or the binary's time cannot be read (a binary away from its tree).
fn newer_source() -> Option<std::path::PathBuf> {
    fn newest(dir: &Path, best: &mut Option<(std::time::SystemTime, std::path::PathBuf)>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n != "tests") {
                    newest(&p, best);
                }
            } else if p.extension().is_some_and(|x| x == "rs")
                && let Ok(t) = e.metadata().and_then(|m| m.modified())
                && best.as_ref().is_none_or(|(b, _)| t > *b)
            {
                *best = Some((t, p));
            }
        }
    }
    let built = std::env::current_exe().ok()?.metadata().ok()?.modified().ok()?;
    let mut best = None;
    for d in ["src", "crates"] {
        newest(&Path::new(env!("CARGO_MANIFEST_DIR")).join(d), &mut best);
    }
    best.filter(|(t, _)| *t > built).map(|(_, p)| p)
}

/// Every node check's score judged against the record ([`mr_core::guard`]), of the components
/// `names` (none: every technique); `record`: the new and better ones written into it, the
/// gone keys dropped, only the files of the components checked written. Fails when one is
/// worse, or gone and not recorded anew. The record holds what the tests compare: written by a
/// build with the feature `planted` (`scripts/check.py component`), whose library states a
/// part more; a plain build neither judges nor drops the keys naming it. `gained`: the worse
/// keys whose score gains that kind of difference alone remade instead ([`mr_core::remake`]),
/// the other worse ones refused.
fn scores(record: bool, gained: Option<&str>, moved: Option<&str>, names: &[String]) -> Result<(), String> {
    let record = record || gained.is_some() || moved.is_some();
    if record && let Some(source) = newer_source() {
        return Err(format!("this binary is older than {}: it would record the keys of another library; build it first (`scripts/check.py component NAME` does)", source.display()));
    }
    refused()?;
    state_reads()?;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(mr_core::guard::NODE_SCORES);
    let mut records = mr_core::guard::Records::load(&path)?;
    let ways = match option::<usize>("ways")? {
        Some(0) => return Err("--ways: not a count of at least 1".into()),
        n => n.unwrap_or(mr_core::check::Sampling::WAYS),
    };
    let sampling = mr_core::check::Sampling {
        ways,
        ..mr_core::check::Sampling::default()
    };
    let lib = mr_parts::library();
    if let Some(n) = names.iter().find(|n| lib.component(n).is_none()) {
        return Err(format!("`{n}` is no component"));
    }
    // Recording, a named component the whole run does not check (by its stated meaning) is
    // not scored nor judged: said why, as no record would hold its scores.
    let asked: Vec<&str> = names.iter().map(String::as_str).collect();
    let (only, said) = if record { mr_core::guard::recordable(&lib, &asked) } else { (asked, vec![]) };
    for s in &said {
        println!("{s}");
    }
    let scores = match names {
        [] => mr_core::check::check_all(&lib, &sampling).0,
        _ => only.iter().flat_map(|n| mr_core::check::check(&lib, n, &sampling)).collect(),
    };
    // A component asked (every one, none named) that gives no score at all fails.
    let judged = match names {
        [] => records.judge_whole(&lib, &scores),
        _ => records.judge_of(&lib, &scores, &only),
    };
    for j in &judged {
        println!("{j}");
    }
    // What a technique keeps that no reference decides: flagged, so what has references is
    // tracked (neither scored nor failed).
    for s in scores.iter().filter(|s| !s.uncovered.is_empty()) {
        let u: Vec<String> = s.uncovered.iter().map(|(c, m)| format!("case {c} {m}")).collect();
        println!("flagged: {}: no reference of its type decides {}", mr_core::guard::key(s), u.join(", "));
    }
    // A key below 100 % of a component stating no loss: shown (`scripts/check.py component`
    // reads these lines).
    for u in mr_core::guard::unstated(&lib, &judged) {
        println!("{u}");
    }
    // A key worse for a stated reason (`--moved`): its record replaced by the score now, the
    // reason and both said; every other failure refuses it all.
    if let Some(reason) = moved {
        let worse = |v: &mr_core::guard::Verdict| matches!(v, mr_core::guard::Verdict::Worse(_));
        let failed: Vec<String> = judged.iter().filter(|j| matches!(j.verdict, mr_core::guard::Verdict::Failed(_))).map(ToString::to_string).collect();
        if !failed.is_empty() {
            return Err(format!("nothing remade: {} scores failed:\n{}", failed.len(), failed.join("\n")));
        }
        let mut n = 0;
        for j in judged.iter().filter(|j| worse(&j.verdict)) {
            let Some(now) = &j.now else { continue };
            println!("moved ({reason}): {j}");
            records.scores.insert(j.key.clone(), now.clone());
            n += 1;
        }
        records.take(&judged);
        records.write(&path, Some(&only[..]))?;
        println!("remade {n} keys moved: {reason}");
        return Ok(());
    }
    if let Some(kind) = gained {
        let done = mr_core::remake::remake(&mut records, &judged, kind);
        for why in &done.refused {
            println!("refused: {why}");
        }
        for (component, changes) in &done.remade {
            for (change, n) in changes {
                println!("{component}: {n} keys: {change}");
            }
        }
        let remade: usize = done.remade.values().flat_map(|c| c.values()).sum();
        records.write(&path, Some(&only[..]))?;
        println!("remade {remade}, refused {}, untouched {}", done.refused.len(), done.untouched);
        return match done.refused.len() {
            0 => Ok(()),
            n => Err(format!("{n} worse scores refused: they gain more than `{kind}`")),
        };
    }
    let dropped = |v: &mr_core::guard::Verdict| matches!(v, mr_core::guard::Verdict::Gone | mr_core::guard::Verdict::Aside);
    if record {
        let refused = mr_core::guard::unrecordable(&judged);
        if !refused.is_empty() {
            return Err(format!("nothing recorded: {} scores worse than recorded or failed:\n{}", refused.len(), refused.join("\n")));
        }
        // What recording anew claims: each new key against the aside one it replaces.
        for (key, v) in mr_core::guard::anew(&judged) {
            let said = match v {
                mr_core::guard::Verdict::Equal => "equal".to_string(),
                mr_core::guard::Verdict::Better(why) => format!("better ({why})"),
                v => format!("{v:?}"),
            };
            println!("anew: {key}: {said} against the key it replaces");
        }
        records.take(&judged);
        for j in judged.iter().filter(|j| dropped(&j.verdict)) {
            println!("dropped (recorded anew): {}", j.key);
        }
        records.write(&path, (!names.is_empty()).then_some(&only[..]))?;
        println!("recorded in {}", path.display());
    }
    let failed = |j: &&mr_core::guard::Judged| !(record && dropped(&j.verdict));
    let judged: Vec<mr_core::guard::Judged> = judged.iter().filter(failed).cloned().collect();
    match mr_core::guard::failures(&judged) {
        f if f.is_empty() => Ok(()),
        f => Err(format!("{} scores worse than recorded, failed, gone or aside", f.len())),
    }
}

/// The value of option `--NAME=VALUE`, parsed, if given.
fn option<T: std::str::FromStr>(name: &str) -> Result<Option<T>, String> {
    let lead = format!("--{name}=");
    std::env::args()
        .find_map(|a| a.strip_prefix(&lead).map(str::to_string))
        .map(|v| v.parse().map_err(|_| format!("--{name}: `{v}` is not a number")))
        .transpose()
}

/// `fuzz` (see [`mr_core::fuzz`]): rounds until the limit, `--histogram` the recorded
/// distributions, or `--replay` every finding.
fn fuzz(names: &[String]) -> Result<(), String> {
    use mr_core::fuzz::{self, scores};
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let given = |name: &str| std::env::args().any(|a| a == name);
    let distributions = root.join(scores::FUZZ_SCORES);
    if given("--histogram") {
        let record = scores::Distributions::load(&distributions)?;
        for key in record.keys.keys().filter(|k| names.is_empty() || names.iter().any(|n| k.contains(n.as_str()))) {
            println!("{key}");
            for (output, m) in record.outputs(key) {
                println!("  {output}: {}\n{}", scores::summary(&m.values()), scores::histogram(m).trim_end());
            }
            for ((output, name), m) in &record.keys[key] {
                if name != scores::EQUAL {
                    println!("  {output}: {name} at {} seeds", m.seeds.len());
                }
            }
        }
        return Ok(());
    }
    let records = mr_core::guard::Records::load(&root.join(mr_core::guard::NODE_SCORES))?;
    let lib = mr_parts::library();
    let path = root.join(fuzz::FINDINGS);
    let level = option("level")?.unwrap_or(fuzz::LEVEL);
    if given("--replay") {
        let found = fuzz::findings(&path)?;
        let record = scores::Distributions::load(&distributions)?;
        let mut worse = 0;
        for (f, r) in found.iter().zip(fuzz::replay(&lib, &record, &records, &found, level)) {
            let what = format!("{} at seeds {}: {}", f.component, scores::ranges(&f.seeds), f.key);
            match r {
                fuzz::Replayed::Worse(why) => {
                    worse += 1;
                    println!("still worse: {what}: {why}");
                }
                fuzz::Replayed::NotWorse(said) => println!("no longer worse: {what}: {said}"),
                fuzz::Replayed::Gone => println!("no longer checked: {what}"),
            }
        }
        println!("{} findings replayed, {worse} still worse", found.len());
        return if worse == 0 { Ok(()) } else { Err(format!("{worse} findings still worse")) };
    }
    let all = fuzz::checked(&lib);
    let components = match names {
        [] => all,
        _ => names
            .iter()
            .map(|n| all.iter().find(|c| *c == n).copied().ok_or(format!("`{n}` is no technique with a reference")))
            .collect::<Result<_, _>>()?,
    };
    let limit = fuzz::Limit { rounds: option("rounds")?, seconds: option("seconds")? };
    let f = fuzz::Fuzz {
        lib: &lib,
        fixed: &records,
        components,
        findings: path,
        scores: distributions,
        seed: option("seed")?,
        frames: mr_core::check::Sampling::default().frames,
        level,
    };
    let ran = fuzz::run(&f, limit, &mut |s| println!("{s}"))?;
    let reached = ran.rounds.iter().map(|(_, s)| *s).max().map_or("none".into(), |s| s.to_string());
    println!("{} rounds, highest seed {reached}, {} findings, {} reported, {} replaced, {} scores not checked", ran.rounds.len(), ran.findings.len(), ran.reported.len(), ran.replaced.len(), ran.unchecked.len());
    match ran.findings.len() {
        0 => Ok(()),
        n => Err(format!("{n} findings")),
    }
}

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        None => mr_editor::run(&[])?,
        Some("edit") => mr_editor::run(&args[1..])?,
        Some("parts") => {
            // A component's line ends with its metadata as stated (`is=technique ...`).
            let lib = mr_parts::library();
            for p in mr_parts::PARTS {
                let meta: String = lib.component(p.name).map_or(String::new(), |c| c.meta.iter().map(|(k, v)| format!(" {k}={v}")).collect());
                println!("{:?} {}{meta}", p.kind, p.name);
            }
            refused()?;
            state_reads()?;
        }
        Some("scores") => {
            let record = args.get(1).is_some_and(|a| a == "record");
            let remake = args.get(1).is_some_and(|a| a == "remake");
            let skip = 1 + (record || remake) as usize;
            let names: Vec<String> = args.iter().skip(skip).filter(|a| !a.starts_with("--")).cloned().collect();
            let gained = option::<String>("gained")?;
            let moved = option::<String>("moved")?;
            match (remake, &gained, &moved) {
                (true, None, None) => return Err("scores remake: --gained=KIND or --moved=REASON is required".into()),
                (true, Some(_), Some(_)) => return Err("scores remake: --gained or --moved, not both".into()),
                (true, _, Some(r)) if r.trim().is_empty() => return Err("scores remake: --moved needs the reason the keys moved".into()),
                (true, _, _) if names.is_empty() => return Err("scores remake: name at least one component".into()),
                (false, ..) if gained.is_some() || moved.is_some() => return Err("--gained, --moved: for `scores remake` alone".into()),
                _ => {}
            }
            scores(record, gained.as_deref(), moved.as_deref(), &names)?
        }
        Some("fuzz") => fuzz(&args[1..])?,
        Some("builds") if args.len() == 1 => kept_builds(false)?,
        Some("builds") if args.len() == 2 && args[1] == "clear" => kept_builds(true)?,
        Some("builds") if args.len() > 2 && args[1] == "clear" => remove_builds(&args[2..])?,
        Some("run") if args.len() >= 2 => {
            let (paths, rest) = graphs(&args[1..]);
            let s = size(rest.first())?;
            let out = Path::new(rest.get(1).map_or("runs", String::as_str));
            let given = sink::connections(&std::env::args().skip(1).collect::<Vec<_>>())?;
            let display = sink::display();
            // Each output handed to its sink; the names of those connected to a window.
            let deliver = |dir: &Path, outputs: &[Output], inside: bool| -> Result<Vec<String>, String> {
                let named: Vec<(String, String)> = outputs.iter().map(|o| (o.name.clone(), o.ty.clone())).collect();
                let mut windowed = vec![];
                for (o, (name, to)) in outputs.iter().zip(sink::connect(&named, &given, display, dir, inside)?) {
                    match to {
                        Sink::Window => windowed.push(name),
                        Sink::Nowhere if !mr_parts::shown(&o.ty) => eprintln!("output `{name}` goes nowhere: no observer of {}; {name}=file:PATH writes its words", o.ty),
                        _ => {
                            if let Some(path) = sink::deliver(o, &to, s)? {
                                println!("{}", path.display());
                            }
                        }
                    }
                }
                Ok(windowed)
            };
            if let ([path], false) = (paths, process()) {
                let outputs = checked_frame(path, s)?;
                let windowed = deliver(out, &outputs, false)?;
                if !windowed.is_empty() {
                    let text = read(path)?;
                    let graph = with_fields(parse_graph(&text).map_err(|e| format!("{path}: {e}"))?)?;
                    let fed = feeder(&mr_parts::inputs_of(&graph))?;
                    eprintln!("{}", window::KEYS);
                    // A renderer of its own, compiled anew: checked again.
                    let flown = vec![(graph, isolated(path, Ok(text))?, fed)];
                    window::fly(flown, s, None, Some(vec![windowed]), vec![reference_graph(path)], true)?;
                }
                return Ok(());
            }
            // Side by side (or one in a worker process): every renderer started (compiling on
            // its own thread or in its own process) before any is waited for; each checked here
            // against the reference renderer, given the values it was given.
            let references: Vec<_> = paths.iter().map(|p| reference_graph(p)).collect();
            let renderers = paths
                .iter()
                .map(|p| isolated(p, read(p)))
                .collect::<Result<Vec<_>, String>>()?;
            let mut asked = vec![];
            for p in paths {
                let mut inputs = sized(p, s);
                let graph = match read(p).and_then(|t| parse_graph(&t)) {
                    Ok(graph) => {
                        inputs.extend(feeder(&mr_parts::inputs_of(&graph))?.values());
                        with_fields(graph)?
                    }
                    // Its renderer fails for the same reason.
                    Err(_) => Graph::default(),
                };
                asked.push((graph, inputs));
            }
            let asked: Vec<_> = renderers.iter().zip(&asked).zip(&references).map(|((r, (g, i)), c)| (&**r, g, i.clone(), c.as_ref())).collect();
            let shown = mr_parts::pipeline::side_by_side_each(&asked);
            let mut failed = vec![];
            let mut windowed = vec![];
            let one = paths.len() == 1;
            for (((r, shown), stem), path) in renderers.into_iter().zip(shown).zip(stems(paths)).zip(paths) {
                if let Some(check) = &shown.check {
                    report(r.name(), check);
                }
                match shown.outputs {
                    Ok(outputs) => {
                        let dir = if one { out.to_path_buf() } else { out.join(stem) };
                        let shown = deliver(&dir, &outputs, !one)?;
                        if !shown.is_empty() {
                            let graph = with_fields(parse_graph(&read(path)?).map_err(|e| format!("{path}: {e}"))?)?;
                            let fed = feeder(&mr_parts::inputs_of(&graph))?;
                            windowed.push(((graph, r, fed), shown));
                        }
                    }
                    Err(f) => {
                        eprintln!("{}: {f}", r.name());
                        failed.push(r.name().to_string());
                    }
                }
            }
            if !windowed.is_empty() {
                let (flown, names) = windowed.into_iter().unzip();
                eprintln!("{}", window::KEYS);
                // Checked above; again after a restart.
                window::fly(flown, s, None, Some(names), references, false)?;
            }
            if !failed.is_empty() {
                return Err(format!("failed: {}", failed.join(", ")));
            }
        }
        // This program run as a worker process (`--process`): serves the graph's renderer.
        Some("worker") if args.len() == 2 && worker::asked_to_serve() => {
            let path = args[1].clone();
            worker::serve(move |text| compile_text(&path, text).map(|(_, program)| program))?;
        }
        Some("program") if args.len() >= 2 => {
            // A directory given last takes the programs.
            let (paths, dir) = match args[1..].split_last() {
                Some((dir, paths)) if Path::new(dir).is_dir() => (paths, Some(dir)),
                _ => (&args[1..], None),
            };
            for (path, name) in paths.iter().zip(stems(paths)) {
                let said = |e: String| format!("{path}: {e}");
                let read = mr_editor::doc::Content::parse(&read(path)?).map_err(said)?;
                let text = mr_core::structure::written(&read.graph, &read.description()).map_err(said)?;
                match dir {
                    Some(dir) => {
                        let to = Path::new(dir).join(name + ".rs");
                        fs::write(&to, text).map_err(|e| format!("{}: {e}", to.display()))?;
                    }
                    None => print!("{text}"),
                }
            }
        }
        Some("show") if args.len() >= 2 => {
            let text = read(&args[1])?;
            let (_, mut program) = compile(&args[1])?;
            // Edges are paired with their lines by the edge of the graph each is made from (an
            // edge the view's features leave out is made from none).
            let mut at = 0;
            for line in text.lines() {
                let code = line.split('#').next().unwrap().trim_end();
                if !code.trim_start().starts_with("edge ") {
                    println!("{line}");
                    continue;
                }
                let noted = program.edge_shown(at).map(|e| {
                    let mut said = how(&e.how);
                    if e.replaces {
                        said += &format!("; {}", mr_core::REPLACES);
                    }
                    if let Some(lockstep) = e.lockstep_said() {
                        said += &format!("; {lockstep}");
                    }
                    for f in &e.functions {
                        said += &format!("; {f}");
                    }
                    if !e.parts.is_empty() {
                        said += &format!("; holds {}", e.parts.join(", "));
                    }
                    for g in &e.gates {
                        said += &format!("; through {g}");
                    }
                    if let Some(join) = &e.joined {
                        said += &format!("; joined by the {join}");
                    }
                    match &e.forced {
                        Some(Ok(())) => said += "; made asynchronous by --gates-async",
                        Some(Err(why)) => said += &format!("; not made asynchronous: {why}"),
                        None => {}
                    }
                    said
                });
                at += 1;
                match noted {
                    None => println!("{code}  # left out: made only with a feature its view does not request"),
                    Some(noted) => println!("{code}  # {noted}"),
                }
            }
            for join in program.joins() {
                println!("# {join}");
            }
            for (name, ty) in program.inputs() {
                println!("# input node {name} : {ty}, set by the caller");
            }
            for (name, ty) in program.outputs() {
                let shown = mr_parts::shown(&ty);
                println!("# output node {name} : {ty}, {}", if shown { "shown as an image" } else { "not shown: no observer of its type" });
            }
            let list = |l: &[&str]| if l.is_empty() { "none".to_string() } else { l.join(", ") };
            for f in program.features() {
                println!(
                    "# output node {} features: supported {}; left out {}; does not apply {}; not supported {}",
                    f.output,
                    list(&f.supported),
                    list(&f.left_out),
                    list(&f.does_not_apply),
                    list(&f.unsupported)
                );
            }
            program.finish_builds();
            builds(&program, "# ");
        }
        Some("compare") if args.len() >= 3 => {
            let s = size(args.get(3))?;
            let pipeline = compile_sized(&args[1], s)?;
            let text = read(&args[2])?;
            let reference = parse_graph(&text).map_err(|e| format!("{}: {e}", args[2]))?;
            let (reference, cases) = mr_core::check::adopt(&mr_parts::library(), &pipeline.stated(), &reference);
            let reference = compile_graph(&args[2], &reference).map_err(|u| u.text)?;
            for line in cases.lines() {
                println!("corner case {line}");
            }
            let a = frame(&args[1], pipeline, s)?;
            let b = frame(&args[2], sized_program(reference, s)?, s)?;
            for ((name, x), (_, y)) in a.iter().zip(&b) {
                println!("{name}: {:.4} % of pixels equal", 100.0 * x.matching(y));
            }
        }
        Some("fly") if args.len() >= 2 => {
            let (paths, rest) = graphs(&args[1..]);
            let mut flown = vec![];
            for path in paths {
                let text = read(path)?;
                let graph = with_fields(parse_graph(&text).map_err(|e| format!("{path}: {e}"))?)?;
                let fed = feeder(&mr_parts::inputs_of(&graph))?;
                flown.push((graph, isolated(path, Ok(text))?, fed));
            }
            eprintln!("{}", window::KEYS);
            window::fly(flown, size(rest.first())?, rest.get(1).map(String::as_str), None, paths.iter().map(|p| reference_graph(p)).collect(), true)?;
        }
        Some("time") if args.len() >= 2 => {
            let mut program = compile_sized(&args[1], size(args.get(2))?)?;
            program.finish_builds();
            failures(&program);
            let mut waits = 0;
            let (times, circumstance) = paced::time(&args[1], size(args.get(2))?, frames(args.get(3))?, || {
                program.frame().map_err(|f| format!("{}: {f}", args[1]))?;
                waits = program.waits();
                Ok(())
            })?;
            println!(
                "  {waits} device waits per frame; the last frame ran: {}",
                program.ran().join(" ")
            );
            builds(&program, "  ");
            for c in program.swap_checks() {
                match &c.equal {
                    Ok(share) => println!(
                        "  fused {} against unfused before the swap: {:.4} % equal ({} frames)",
                        c.function,
                        share * 100.0,
                        c.frames
                    ),
                    Err(why) => {
                        println!("  fused {} not compared before the swap: {why}", c.function)
                    }
                }
            }
            if let Some(record) = paced::judging() {
                let mut options = vec![
                    if unfused() { "unfused" } else { "fused" },
                    if baseline_builds() { "baseline builds" } else { "builds for this machine" },
                    if gates_async() { "gates async" } else { "gates as written" },
                    if cfg!(debug_assertions) { "debug assertions on" } else { "debug assertions off" },
                ];
                // Named only when off, so runs with them on are compared with those recorded
                // before they were options.
                let off = [
                    ("--run-unchanged", "unchanged run"),
                    ("--join-on-host", "rounds joined on the host"),
                    ("--write-whole", "values written whole"),
                    ("--time-functions", "functions timed"),
                    ("--deterministic", "deterministic schedule"),
                ];
                options.extend(off.iter().filter(|(flag, _)| given(flag)).map(|o| o.1));
                let measured = paced::Measured {
                    path: &args[1],
                    text: &read(&args[1])?,
                    knobs: std::env::args().skip(1).filter(|a| a.contains('=') && !a.starts_with("--")).collect(),
                    size: size(args.get(2))?,
                    devices: program.device_names(),
                    placement: program.placement(),
                    circumstance,
                    options: options.join(", "),
                    times,
                    builds: program.builds(),
                };
                paced::judge(paced::entries(&measured), record)?;
            }
        }
        Some("readback") => readback::run(&args[1..])?,
        Some("yardstick") if args.len() >= 2 => {
            use mr_yardsticks::{GpuSpine, Grid, Pose, cpu_frame};
            let image = |c: &[[f32; 3]]| {
                mr_parts::image::Image::of(c.len() as u32, 1, c.iter().map(|&c| mr_parts::image::Rgb(c)))
            };
            let (s, n) = (size(args.get(2))?.unwrap_or([320, 200]), frames(args.get(3))?);
            let s = mr_yardsticks::Screen { w: s[0], h: s[1] };
            let mut size = 32;
            for (node, knob, v) in knobs()? {
                match (node.as_str(), knob.as_str()) {
                    ("world", "size") => size = number(&node, &knob, &v)? as i32,
                    _ => return Err(format!("the yardstick has no knob `{node}.{knob}`")),
                }
            }
            let (grid, mut colours) = (Grid::world(size), vec![]);
            match args[1].as_str() {
                "cpu" => time("yardstick cpu", n, || {
                    cpu_frame(&grid, Pose::default(), s, 1000.0, &mut colours);
                    image(&colours);
                    Ok(())
                })?,
                "gpu" => {
                    let g = GpuSpine::new(&grid, Pose::default(), s, 1000.0)?;
                    time("yardstick gpu", n, || {
                        g.frame(&mut colours);
                        image(&colours);
                        Ok(())
                    })?;
                }
                "gpu-compute" => {
                    let g = GpuSpine::new(&grid, Pose::default(), s, 1000.0)?;
                    g.compute_only(3);
                    let t = Instant::now();
                    g.compute_only(n);
                    println!(
                        "yardstick gpu-compute: mean {:.3} ms over {n} frames",
                        t.elapsed().as_secs_f64() * 1e3 / n as f64
                    );
                }
                other => return Err(format!("no yardstick `{other}`")),
            }
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    if std::env::args().skip(1).any(|a| a == "--help" || a == "-h" || a == "help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with("--") && !a.contains('='))
        .collect();
    let given: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = check_options(args.first().map_or("edit", String::as_str), &given) {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }
    let connected = sink::connections(&std::env::args().skip(1).collect::<Vec<_>>());
    if args.first().is_some_and(|c| c != "run") && connected.is_ok_and(|c| !c.is_empty()) {
        eprintln!("OUTPUT=SINK connects outputs for `run` only");
        return ExitCode::FAILURE;
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
