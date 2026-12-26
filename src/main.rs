//! The bench's command line.
mod paced;
mod pattern;
mod readback;
mod surface;
#[cfg(all(unix, not(target_os = "macos")))]
mod wayland;
mod window;

use std::{fs, path::Path, process::ExitCode, time::Instant};

use mr_core::{
    BUILDS_LIMIT, Cache, DATA_LIMIT, EdgeHow, BuiltStructure, Isolated, Library, Options, Program, Unmade, Worker, compile::Output, kept_limit,
    on_disk, remove_kept,
    structure::Settings, worker,
};
use mr_parts::{
    Asked, Fed, Feeder, chain,
    sink::{self, Sink},
};

const USAGE: &str = "usage (RENDERER: a shipped renderer's name, as spine; edit opens a `.rs` source's path too):
  multirenderer --help                         this text
  multirenderer | edit [RENDERER...]           the editor, the renderers given open in it: programs built,
                                               edited, run and flown (MR_EDITOR_SCRIPT=FILE plays a
                                               script of its commands, MR_EDITOR_SECONDS=N closes it)
  multirenderer parts                          list the library's parts, a component with its metadata;
                                               fails on a refused part or a component reading its
                                               state unsaid, names what that check cannot cover
  multirenderer graphs [list [WORDS...]]       the graphs kept as source (graphs/): each with what it
                                               says of itself and its kind, those having every
                                               word, as the editor's picker filters them; nothing
                                               is built (edit graphs/NAME.rs opens one, as a copy)
  multirenderer graphs index                   build them all, in one build, and write the index
                                               the list and the picker read (graphs/index.txt)
  multirenderer run RENDERER... [WxH] [OUT_DIR] [OUTPUT=SINK...]
                                               make one frame and hand each output node to its
                                               sink: OUTPUT=window (shown live in a window, flying
                                               the pose as fly does), OUTPUT=file:PATH (a .ppm path:
                                               the output's image; any other: its stored words,
                                               little-endian u32), OUTPUT=none; named several
                                               times, it goes to every sink; unconnected, an
                                               output shown as an image goes to the first display
                                               when there is one (a window that stays until closed
                                               or Esc: the run ends then; image=none or image=file:
                                               PATH ends it at once), else to OUT_DIR/NAME.ppm, and
                                               any other nowhere; each in a worker process of
                                               its own, whose crash of any kind leaves the others
                                               going on (several: side by side, files in
                                               OUT_DIR/RENDERER/; one failing leaves the others going
                                               on)
  multirenderer show RENDERER                  the Rust program building it, then how each edge
                                               compiled (fused or not, why) and what each build cost
  multirenderer program RENDERER... [DIR]      the Rust program building each, written anew
                                               from its structure (mr_core::structure): to DIR/NAME.rs,
                                               else printed; crates/mr-parts/programs holds them
  multirenderer fly RENDERER... [WxH] [INPUT]  a window showing the outputs live, flying the pose
                                               of input node INPUT (default: the only input of a
                                               type a viewpoint steers), each in a worker
                                               process of its own (several: all flown
                                               together, Tab cycles through every output; R
                                               restarts the shown one: compiled anew, the knobs
                                               set again, as a failed one needs)
  multirenderer pattern                        a window with a test pattern, by which an eye judges
                                               the display: words and steps below and above white,
                                               drawn as any picture is; what to look for is printed
                                               (--headroom=BITS as fly's)
  multirenderer time RENDERER [WxH] [FRAMES]   steady frame time (after 3 frames): median and best;
                                               what each build cost; with --want=FPS the run judged
                                               against that rate (one frame every period): speed,
                                               timing and consistency, per circumstance;
                                               --judge: frame time and each build's time and size
                                               judged against the record of speed (slower, same,
                                               faster beyond the recorded runs' spread, or no
                                               record), like with like only (program, knobs,
                                               sizes, devices, placement, machine, options);
                                               --record: judged, then recorded unless slower
                                               (records/perf/speed.txt, not committed; the
                                               directory MR_PERF_RECORDS); the noise: the wider of
                                               the pooled samples' interquartile range and the
                                               range of the runs' medians; judged only once
                                               MR_SPEED_LEAST_RUNS alike runs are recorded
                                               (default 3), before that unsettled and recorded
  multirenderer readback [RENDERER...] [WxH...]
                                               what reading the outputs back costs (the Cost
                                               pane's row, functions timed): per renderer (default
                                               spine, and spine with its walk, primary rays
                                               and shading on the GPU) and
                                               size (default 1920x1080 640x400), camera still
                                               and turning every frame, every output asked for
                                               and only the first: medians of that part and of
                                               the whole frame, bytes downloaded and outputs
                                               read per frame; --frames=N measured (default
                                               30, after 10); one whose devices do not open
                                               here is said SKIPPED
  multirenderer yardstick cpu|gpu|gpu-compute [WxH] [FRAMES]
                                               the same for the spine written by hand, as an image
                                               (gpu-compute: nothing read back, one wait for all)
  multirenderer scores [record] [COMPONENT...] [--ways=N]
                                               every node check's score (of the components named,
                                               else of all) judged against the last one recorded
                                               for its key (records/node-scores/): worse ones are
                                               said again at the end and fail nothing; failed
                                               checks, and keys, outputs and elements no longer
                                               compared, fail; record: writes the scores and
                                               drops the gone keys, in the named components'
                                               files only, unless a check failed;
                                               N: the ways of providing a type each check tries
                                               (default 64)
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
                                               default 4GB), least recently used removed first;
                                               beside them the data nodes keep (in the user's
                                               cache directory, or the one MR_DATA_DIR names),
                                               under MR_DATA_LIMIT (default 4GB) alike
  multirenderer builds clear [KEY...]          removes what these keys name only (an unknown
                                               key: nothing is removed); no key: all builds
  multirenderer builds clear data              removes all data nodes keep, and no build
  NODE.KNOB=VALUE (anywhere)                   set a knob before running (yardstick: world.size);
                                               a knob with named modes takes a mode's name for its
                                               number (an unknown name is refused naming the
                                               modes);
                                               INPUT.FIELD=VALUE sets a field of an input node's
                                               value; INPUT.SETTING=VALUE a setting of the world
                                               this program feeds an input node of world changes
                                               with (the test world: size, edits per frame, seed;
                                               e.g. world.size=48 world.edits=24)
  --world=NAME                                 the world fed to every input node of a type it
                                               feeds; needed where several worlds could feed one
  WxH                                          the frame's size, given to each input node of a
                                               type that gives a width and height (default: the
                                               renderer's own)
  outputs                                      run: each output node to its sink (see run);
                                               fly: every output shown by its type's observer, the
                                               others named as not shown
  --OPTION (anywhere)                          an option the command does not have is refused,
                                               naming it and the options the command has
@OPTIONS@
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
  --headroom=BITS (anywhere)                   run, fly and pattern: how far above white the
                                               display goes, in whole bits (2: four times white),
                                               for a window shown in HDR where the system offers
                                               it; needed where the system does not say it, 0 for
                                               SDR; a display the system says is in SDR stays so.
                                               view.headroom=BITS has the renderer give light
                                               above white, view.white=OFFSET moves white from
                                               203 cd/m2";

/// The options each command has: the option as written (`=VALUE` where it takes one), and the
/// commands it is given to (`worker` is what `run` and `fly` start with every option given).
const OPTIONS: &[(&str, &[&str])] = &[
    ("--option=NAME=VALUE", &["run", "show", "fly", "time", "readback", "worker"]),
    ("--world=NAME", &["run", "show", "fly", "time", "readback", "worker"]),
    ("--cap=FPS", &["fly", "time", "worker"]),
    ("--want=FPS", &["fly", "time", "worker"]),
    ("--stretch=SECONDS", &["fly", "worker"]),
    ("--pitch-limit=RADIANS", &["fly", "worker"]),
    ("--mouse=RADIANS", &["fly", "worker"]),
    ("--look=RADIANS", &["fly", "worker"]),
    ("--speed=LENGTH", &["fly", "worker"]),
    ("--fast=LENGTH", &["fly", "worker"]),
    ("--headroom=BITS", &["run", "fly", "pattern", "worker"]),
    ("--judge", &["time"]),
    ("--record", &["time"]),
    ("--frames=N", &["readback"]),
    ("--ways=N", &["scores"]),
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

/// The compile options given as `--option=NAME=VALUE` (each a name of [`Options::KNOBS`],
/// VALUE a number or the name of a mode, e.g. `--option=fuse=off`), the rest defaults.
fn options() -> Result<Options, String> {
    std::env::args().filter_map(|a| a.strip_prefix("--option=").map(str::to_string)).try_fold(Options::default(), |o, a| o.with_word(&a))
}

/// What the usage says of the compile options, made from [`Options::KNOBS`].
fn option_help() -> String {
    let mut text = String::from(
        "  --option=NAME=VALUE (anywhere)               a compile option, as often as there are options to\n\
         \x20                                              set (VALUE: a number, or the name of a mode); the rest\n\
         \x20                                              have their defaults:",
    );
    for d in Options::KNOBS {
        let default = d.knob.modes.iter().find(|m| m.value == d.knob.default_value()).map_or(d.knob.default_value().to_string(), |m| m.name.to_string());
        let values = d.knob.modes.iter().map(|m| m.name).collect::<Vec<_>>().join("|");
        let values = if values.is_empty() { "N".to_string() } else { values };
        text.push_str(&format!("\n    {}={values} (default {default}): {}", d.knob.name, d.knob.doc));
    }
    text
}

/// The usage, with the compile options listed.
fn usage() -> String {
    USAGE.replace("@OPTIONS@", &option_help())
}

/// The renderer named `name`, isolated by a worker process: this program run again
/// as `worker RENDERER` with the same options and knobs, whose crash of any kind (an abort or a
/// segfault too) leaves this one running. Restarted, it compiles the same structure. A name that is
/// no renderer's is that renderer's failure, like any other.
fn isolated(name: &str) -> Result<Box<dyn Isolated>, String> {
    let me = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    let mut command = std::process::Command::new(me);
    command.arg("worker").arg(name).stdout(std::process::Stdio::null());
    // The options and knobs given here, for the worker's compilation; not the outputs'
    // connections (`OUTPUT=SINK`): the caller hands each output to its sink.
    let connection = |a: &String| sink::connections(std::slice::from_ref(a)).is_ok_and(|c| !c.is_empty());
    command.args(std::env::args().skip(1).filter(|a| (a.starts_with("--") || a.contains('=')) && !connection(a)));
    Ok(Box::new(Worker::start(name, command, name)))
}

/// The name under which `builds` lists the data nodes keep, beside the APIs keeping builds.
const DATA_KEPT: &str = "data";

/// What is kept on disk: each API's builds under its name, and nodes' data.
fn caches() -> Vec<(&'static str, Cache)> {
    let builds = mr_parts::library().apis().iter().map(|(api, decl)| (*api, decl.cache)).collect::<Vec<_>>();
    builds.into_iter().chain([(DATA_KEPT, on_disk::DATA)]).collect()
}

/// Lists what each API of the library keeps of its builds and what nodes keep of their data,
/// removing first all builds if `builds`, all data if `data`.
fn kept(builds: bool, data: bool) -> Result<(), String> {
    let (limit, data_limit) = (kept_limit(BUILDS_LIMIT)?, kept_limit(DATA_LIMIT)?);
    let mut failed = vec![];
    for (name, cache) in caches() {
        let (what, clear) = if name == DATA_KEPT { ("files", data) } else { ("builds", builds) };
        let (list, remove) = match cache {
            Cache::None(why) => {
                println!("{name}: keeps no builds ({why})");
                continue;
            }
            Cache::Kept { list, clear, .. } => (list, clear),
        };
        let say = |did: &str, k: &mr_core::Kept| {
            println!("{name}: {did} {} {what}, {} bytes, in {}", k.files.len(), k.bytes(), k.at.display());
        };
        let done = (|| {
            if clear {
                say("removed", &remove()?);
            }
            let mut kept = list()?;
            say("keeps", &kept);
            kept.files.sort_by_key(|f| f.used);
            for f in kept.files {
                let ago = f.used.elapsed().map_or(0, |d| d.as_secs());
                let (n, unit) = [(86_400, "d"), (3600, "h"), (60, "min")]
                    .iter()
                    .find_map(|&(s, unit)| (ago >= s).then_some((ago / s, unit)))
                    .unwrap_or((ago, "s"));
                println!("  {name}/{}  {} bytes, used {n} {unit} ago: {}", f.key, f.bytes, f.of);
            }
            Ok::<_, String>(())
        })();
        if let Err(e) = done {
            eprintln!("{name}: {e}");
            failed.push(name);
        }
    }
    println!("size limit: {limit} bytes for all builds together ({BUILDS_LIMIT}), {data_limit} for all data ({DATA_LIMIT})");
    match failed.is_empty() {
        true => Ok(()),
        false => Err(format!("failed: {}", failed.join(", "))),
    }
}

/// Removes the kept files of `keys` (as [`kept`] lists them).
fn remove(keys: &[String]) -> Result<(), String> {
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    let mut refused = 0;
    for (key, bytes, done) in remove_kept(&caches(), &keys)? {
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
        n => Err(format!("{n} not removed")),
    }
}

/// The number `word` of `NODE.KNOB=word`.
fn number(node: &str, knob: &str, word: &str) -> Result<f64, String> {
    word.parse().map_err(|_| format!("bad value in `{node}.{knob}={word}`"))
}

/// The settings given ([`Settings`]): the one parser of `NODE=COMPONENT`, `NODE.KEY=VALUE`.
fn settings() -> Result<Settings, String> {
    Settings::given()
}

/// The `NAME.KEY=VALUE` settings given (node, key, value): those a world feeding an input reads.
fn knobs() -> Result<Vec<(String, String, String)>, String> {
    Ok(settings()?.0.into_iter().filter_map(|s| Some((s.name, s.key?, s.value))).collect())
}

/// The outputs' connections given (`OUTPUT=SINK`), the settings of the component of a node of
/// one of the renderers `paths` (`NODE=COMPONENT`) left out. Refused as a renderer is, where a
/// setting given names what it has not.
fn connections(paths: &[String]) -> Result<Vec<(String, Sink)>, String> {
    let structures = paths.iter().map(|p| structure(p)).collect::<Result<Vec<_>, _>>()?;
    let nodes: Vec<String> = structures.into_iter().flat_map(|g| g.nodes).map(|n| n.id).collect();
    let node = |a: &String| a.split_once('=').is_some_and(|(n, _)| nodes.iter().any(|m| m == n));
    sink::connections(&std::env::args().skip(1).filter(|a| !node(a)).collect::<Vec<_>>())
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

/// The shipped renderer named `name`.
fn shipped(name: &str) -> Result<mr_parts::Written, String> {
    mr_parts::program(name).ok_or_else(|| {
        let all: Vec<&str> = mr_parts::programs().iter().map(|p| p.name).collect();
        let file = if name.contains(['.', '/', '\\']) { " (a renderer is given by its name, no file is read)" } else { "" };
        format!("no renderer is named `{name}`{file}; there are: {}", all.join(", "))
    })
}

/// The structure of the shipped renderer named `name`, given the settings given, as compiled
/// ([`asked`]).
fn structure(name: &str) -> Result<BuiltStructure, String> {
    let made = shipped(name)?.assembled_with(&settings()?)?;
    Ok(asked(&made.structure, &made.library)?.0.structure)
}

/// `structure`, of `library`, as compiled ([`readied`]), fed by the worlds the arguments choose.
fn asked(structure: &BuiltStructure, library: &Library) -> Result<(Asked, Option<String>), String> {
    Ok(readied(structure, library, &feeder(&mr_parts::inputs_asking(structure))?))
}

/// `structure`, of `library`, its views asking for what the worlds of `feeder` use where they say
/// nothing ([`Feeder::asked`]), and the chain of post effects behind it ([`chain::appended`], as
/// the editor's): no effect, the step alone that brings a picture of another size to the view's.
/// It is what is compiled, and what its inputs are fed by. Where the chain is refused it stands
/// without, and why is given beside.
fn readied(structure: &BuiltStructure, library: &Library, feeder: &Feeder) -> (Asked, Option<String>) {
    let mut asked = feeder.asked(structure, library);
    match chain::appended(&asked.structure, library, &[], None, None) {
        Ok(chained) => {
            asked.structure = chained;
            (asked, None)
        }
        Err(why) => (asked, Some(why)),
    }
}

/// The structure of the renderer named `name` compiled with the options and knobs given, with the
/// library its program assembles (the components it defines added, as its host compiles it).
fn compile(name: &str) -> Result<(BuiltStructure, Program), Unmade> {
    compile_timed(name, options()?.time_functions)
}

/// [`compile`], with each function and part of a frame timed when `timed`; `name` may be
/// `NAME SETTING...`, its settings after those given. What its worlds use and what is left out of
/// it is said; refused for what they use, how to go without it too.
fn compile_timed(name: &str, timed: bool) -> Result<(BuiltStructure, Program), Unmade> {
    let mut words = name.split_whitespace();
    let mut given = settings()?;
    let at = words.next().unwrap_or_default();
    given.0.extend(Settings::parse(words)?.0);
    let made = shipped(at)?.assembled_with(&given)?;
    let (asked, unchained) = asked(&made.structure, &made.library)?;
    asked.said().iter().for_each(|l| eprintln!("{name}: {l}"));
    unchained.iter().for_each(|why| eprintln!("{name}: the chain of post effects is not shown: {why}"));
    let program = compile_in(name, &asked.structure, &made.library, timed).map_err(|u| {
        let without = asked.without(&u.invalid).map_or(String::new(), |w| format!("\n  {w}"));
        Unmade::new(u.text + &without, u.invalid)
    })?;
    Ok((asked.structure, program))
}

/// `structure`, named `path`, compiled with `library`, each function and part of a frame timed when
/// `timed`.
fn compile_in(path: &str, structure: &BuiltStructure, library: &Library, timed: bool) -> Result<Program, Unmade> {
    let program = Program::compile_with(
        structure,
        library,
        Options { time_functions: timed, ..options()? },
    )
    .map_err(|errs| {
        let lines: Vec<String> = errs.iter().map(|e| format!("  {e}")).collect();
        Unmade::new(format!("{path} is invalid:\n{}", lines.join("\n")), errs)
    })?;
    // Its inputs fed as asked: a world chosen where several could feed one, settings it has.
    feeder(&program.inputs())?;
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

/// How an edge came out, as `show` says it.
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

/// The inputs of the renderer named `path` given the frame's size `size` (none when `None`): each
/// of a type an edge type gives as a width and height.
fn sized(path: &str, size: Option<[u32; 2]>) -> Vec<mr_core::InputValue> {
    let (Some([w, h]), Ok(structure)) = (size, structure(path)) else {
        return vec![];
    };
    mr_parts::sized(&structure, [w, h]).unwrap_or_default()
}

/// Compiles the renderer named `path`, gives its size inputs `size`, and feeds its world inputs.
fn compile_sized(path: &str, size: Option<[u32; 2]>) -> Result<Fed, String> {
    sized_program(compile(path).map_err(|u| u.text)?.1, size)
}

/// `program`, its size inputs given `size`, with what feeds its world inputs.
fn sized_program(mut program: Program, size: Option<[u32; 2]>) -> Result<Fed, String> {
    if let Some(size) = size {
        mr_parts::set_size(&mut program, size)?;
    }
    let feeder = feeder(&program.inputs())?;
    Ok(Fed::of(program, feeder))
}

/// Says why fused code could not be built, if it could not (the program runs on unfused), and what
/// else there is to tell of the program for information.
fn failures(program: &Program) {
    for f in program.build_failures() {
        eprintln!("fused build failed, running unfused: {f}");
    }
    notices(program.features(), program.apart());
}

/// Tells what a program is made without, and which of its nodes' inputs expected to be of the same
/// data are not known to be: information, nothing wrong.
fn notices(features: &[mr_core::features::Supported], apart: &[mr_core::identity::Apart]) {
    features.iter().filter_map(|f| f.notice()).for_each(|n| eprintln!("{n}"));
    apart.iter().for_each(|a| eprintln!("information: {a}"));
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

/// The renderers leading `args` (every argument before the first `WxH`) and the arguments after.
fn renderers(args: &[String]) -> (&[String], &[String]) {
    let n = args
        .iter()
        .position(|a| matches!(size(Some(a)), Ok(Some(_))))
        .unwrap_or(args.len());
    args.split_at(n)
}

/// A name per renderer for its outputs' directory: the file's stem, numbered where two share one.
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
/// type's form), or refused of the worlds, printed; an error when there is any.
fn refused() -> Result<(), String> {
    let mut refused = mr_core::meta::refused(&mr_parts::library());
    refused.extend(mr_parts::refused_worlds(&mr_parts::worlds()));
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
/// `names` (none: every technique); `record`: the scores written into it, the
/// gone keys dropped, only the files of the components checked written. A worse one is said and
/// fails nothing. Fails when a check failed, or one is gone or compares less and is not
/// recorded anew. The record holds what the tests compare: written by a
/// build with the feature `planted` (as the tests are built), whose library states a
/// part more; a plain build neither judges nor drops the keys naming it.
fn scores(record: bool, names: &[String]) -> Result<(), String> {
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
    // A key below 100 % of a component stating no loss: shown.
    for u in mr_core::guard::unstated(&lib, &judged) {
        println!("{u}");
    }
    mr_core::guard::tell_worse(&judged);
    let anew = |v: &mr_core::guard::Verdict| matches!(v, mr_core::guard::Verdict::Gone | mr_core::guard::Verdict::Lost(_));
    if record {
        for key in records.record(&judged, &path, (!names.is_empty()).then_some(&only[..]))? {
            println!("dropped (recorded anew): {key}");
        }
        println!("recorded in {}", path.display());
    }
    let failed = |j: &&mr_core::guard::Judged| !(record && anew(&j.verdict));
    let judged: Vec<mr_core::guard::Judged> = judged.iter().filter(failed).cloned().collect();
    match mr_core::guard::failures(&judged) {
        f if f.is_empty() => Ok(()),
        f => Err(format!("{} scores failed, gone or comparing less than recorded", f.len())),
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
            // A component's line ends with its metadata as stated (`is=technique ...`), then the
            // corner cases of its type its checks leave untested.
            let lib = mr_parts::library();
            for p in mr_parts::PARTS {
                let c = lib.component(p.name);
                let meta: String = c.iter().flat_map(|c| c.meta).map(|(k, v)| format!(" {k}={v}")).collect();
                let untested = c.map_or(vec![], |c| mr_core::check::untested(&lib, p.name, &c));
                let mark = mr_core::check::not_fully_tested(&untested).map_or(String::new(), |m| format!(" ({m})"));
                println!("{:?} {}{meta}{mark}", p.kind, p.name);
            }
            refused()?;
            state_reads()?;
        }
        Some("graphs") => match args.get(1).map(String::as_str) {
            Some("index") if args.len() == 2 => println!("indexed {} graphs", mr_editor::graphs::set().write()?),
            None | Some("list") => {
                for e in mr_editor::graphs::set().listed(&args.get(2..).unwrap_or_default().join(" ")) {
                    println!("{}", e.text);
                    let said = e.description.lines().map(str::to_string).chain(e.no).chain([e.kinds.join(" · ")]);
                    said.filter(|l| !l.is_empty()).for_each(|l| println!("    {l}"));
                }
            }
            Some(_) => return Err("graphs: list [WORDS...], or index".into()),
        },
        Some("scores") => {
            let record = args.get(1).is_some_and(|a| a == "record");
            let skip = 1 + record as usize;
            let names: Vec<String> = args.iter().skip(skip).filter(|a| !a.starts_with("--")).cloned().collect();
            scores(record, &names)?
        }
        Some("fuzz") => fuzz(&args[1..])?,
        Some("builds") if args.len() == 1 => kept(false, false)?,
        Some("builds") if args.len() == 2 && args[1] == "clear" => kept(true, false)?,
        Some("builds") if args.len() == 3 && args[1] == "clear" && args[2] == DATA_KEPT => kept(false, true)?,
        Some("builds") if args.len() > 2 && args[1] == "clear" => remove(&args[2..])?,
        Some("run") if args.len() >= 2 => {
            let (paths, rest) = renderers(&args[1..]);
            let s = size(rest.first())?;
            let out = Path::new(rest.get(1).map_or("runs", String::as_str));
            let given = connections(paths)?;
            let display = sink::display();
            // Each output handed to its sinks; the names of those connected to a window.
            let deliver = |dir: &Path, outputs: &[Output], inside: bool| -> Result<Vec<String>, String> {
                let named: Vec<(String, String)> = outputs.iter().map(|o| (o.name.clone(), o.ty.clone())).collect();
                let mut windowed = vec![];
                let to = sink::connect(&named, &given, display, dir, inside)?;
                let each = outputs.iter().zip(&to).flat_map(|(o, (name, sinks))| sinks.iter().map(move |to| (o, name, to)));
                for (o, name, to) in each {
                    match to {
                        Sink::Window => windowed.push(name.clone()),
                        Sink::Nowhere if !mr_parts::shown(&o.ty) => eprintln!("output `{name}` goes nowhere: no observer of {}; {name}=file:PATH writes its words", o.ty),
                        _ => {
                            if let Some(path) = sink::deliver(o, to, s)? {
                                println!("{}", path.display());
                            }
                        }
                    }
                }
                Ok(windowed)
            };
            // Every renderer started (compiling in its own worker process) before any is waited for.
            let renderers = paths
                .iter()
                .map(|p| isolated(p))
                .collect::<Result<Vec<_>, String>>()?;
            let mut asked = vec![];
            for p in paths {
                let mut inputs = sized(p, s);
                // One that is none: its renderer fails for the same reason.
                if let Ok(structure) = structure(p) {
                    inputs.extend(feeder(&mr_parts::inputs_of(&structure))?.values());
                }
                asked.push(inputs);
            }
            // Every frame is asked for before any is waited for.
            let replies: Vec<_> = renderers.iter().zip(asked).map(|(r, inputs)| r.shoot_with(vec![], inputs, true)).collect();
            let mut failed = vec![];
            let mut windowed = vec![];
            let one = paths.len() == 1;
            for (((r, reply), stem), path) in renderers.into_iter().zip(replies).zip(stems(paths)).zip(paths) {
                match reply.wait().and_then(|shot| shot.outputs) {
                    Ok(outputs) => {
                        let dir = if one { out.to_path_buf() } else { out.join(stem) };
                        let shown = deliver(&dir, &outputs, !one)?;
                        let status = r.status().wait().map_err(|f| f.to_string())?;
                        notices(&status.features, &status.apart);
                        if !shown.is_empty() {
                            let structure = structure(path)?;
                            let fed = feeder(&mr_parts::inputs_of(&structure))?;
                            windowed.push(((structure, r, fed), shown));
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
                window::fly(flown, s, None, Some(names))?;
            }
            if !failed.is_empty() {
                return Err(format!("failed: {}", failed.join(", ")));
            }
        }
        // This program run as a worker process: serves the renderer of the shipped program whose
        // name it is handed (by the editor; by `run` and `fly`, the one named on its line too),
        // or a structure handed with it (as the editor changed it), compiled with the library that
        // program assembles and the options given.
        Some("worker") if args.len() <= 2 && worker::asked_to_serve() => {
            let given = |name: &str, structure: &BuiltStructure| -> Result<Program, Unmade> {
                let made = shipped(name)?.assembled().map_err(|e| format!("{name}: {e}"))?;
                Ok(Program::compile_with(structure, &made.library, options()?)?)
            };
            worker::serve_given(|name| compile(name).map(|(_, program)| program), given)?;
        }
        Some("program") if args.len() >= 2 => {
            // A directory given last takes the programs.
            let (paths, dir) = match args[1..].split_last() {
                Some((dir, paths)) if Path::new(dir).is_dir() => (paths, Some(dir)),
                _ => (&args[1..], None),
            };
            for (path, name) in paths.iter().zip(stems(paths)) {
                let text = shipped(path)?.rewritten().map_err(|e| format!("{path}: {e}"))?;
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
            let (structure, mut program) = compile(&args[1]).map_err(|u| u.text)?;
            print!("{}", shipped(&args[1])?.rewritten()?);
            println!();
            // Each edge with what is made from it (one left out: nothing).
            let library = shipped(&args[1])?.assembled()?.library;
            let (_, kept) = mr_core::meta::taken(&structure, &library);
            for (at, edge) in structure.edges.iter().enumerate() {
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
                let noted = noted.unwrap_or_else(|| match kept.contains(&at) {
                    true => "left out: made only with a feature its view does not request".into(),
                    false => format!("unread: `{}` is an input the component there does without; one having it reads the edge", edge.to),
                });
                println!("// edge {} -> {}: {noted}", edge.from, edge.to);
            }
            for join in program.joins() {
                println!("// {join}");
            }
            for (name, ty) in program.inputs() {
                println!("// input node {name} : {ty}, set by the caller");
            }
            for (name, ty) in program.outputs() {
                let shown = mr_parts::shown(&ty);
                println!("// output node {name} : {ty}, {}", if shown { "shown as an image" } else { "not shown: no observer of its type" });
            }
            let list = |l: &[&str]| if l.is_empty() { "none".to_string() } else { l.join(", ") };
            for f in program.features() {
                println!(
                    "// output node {} features: supported {}; left out {}; does not apply {}; not supported {}",
                    f.output,
                    list(&f.supported),
                    list(&f.left_out),
                    list(&f.does_not_apply),
                    list(&f.unsupported)
                );
            }
            for a in program.apart() {
                println!("// information: {a}");
            }
            program.finish_builds();
            builds(&program, "// ");
        }
        Some("fly") if args.len() >= 2 => {
            let (paths, rest) = renderers(&args[1..]);
            let mut flown = vec![];
            for path in paths {
                let structure = structure(path)?;
                let fed = feeder(&mr_parts::inputs_of(&structure))?;
                flown.push((structure, isolated(path)?, fed));
            }
            eprintln!("{}", window::KEYS);
            window::fly(flown, size(rest.first())?, rest.get(1).map(String::as_str), None)?;
        }
        Some("pattern") if args.len() == 1 => pattern::show(surface::setting()?)?,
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
                        "  fused {} against unfused before the swap: {:.4} % equal ({} runs)",
                        c.function,
                        share * 100.0,
                        c.runs
                    ),
                    Err(why) => {
                        println!("  fused {} not compared before the swap: {why}", c.function)
                    }
                }
            }
            if let Some(record) = paced::judging() {
                // Each option says what it has, those named only when changed last, so runs with
                // them at their defaults are compared with those recorded before they were options.
                let given = options()?;
                let said = |d: &mr_core::compile::OptionDecl| d.says[((d.get)(&given) != d.knob.default_value()) as usize];
                let mut options: Vec<&str> =
                    Options::KNOBS.iter().filter(|d| !d.says[0].is_empty()).map(said).collect();
                options.push(if cfg!(debug_assertions) { "debug assertions on" } else { "debug assertions off" });
                options.extend(Options::KNOBS.iter().filter(|d| d.says[0].is_empty()).map(said).filter(|w| !w.is_empty()));
                let measured = paced::Measured {
                    path: &args[1],
                    structure: &structure(&args[1])?,
                    knobs: std::env::args().skip(1).filter(|a| a.contains('=') && !a.starts_with("--")).collect(),
                    size: size(args.get(2))?,
                    devices: program.device_names(),
                    placement: program.placement(),
                    circumstance,
                    options: options.join(", "),
                    times,
                    builds: program.builds(),
                };
                paced::judge(paced::entries(&measured)?, record)?;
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
        _ => return Err(usage()),
    }
    Ok(())
}

fn main() -> ExitCode {
    if std::env::args().skip(1).any(|a| a == "--help" || a == "-h" || a == "help") {
        println!("{}", usage());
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
    // A worker's is said by the command that started it.
    if args.first().is_none_or(|c| c != "worker") {
        mr_parts::warned(&mr_parts::library(), &mr_parts::worlds()).iter().for_each(|w| eprintln!("warning: {w}"));
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program making its picture at half the view's size is compiled with the step closing the
    /// chain: the file its output is written to is of the view's size, and the picture as made
    /// stays beside it, of its own size, going nowhere unless connected.
    #[test]
    fn a_picture_of_half_the_size_is_written_at_the_views() {
        let (library, half) = mr_testing::scaled::scaled(&mr_testing::structure("spine"), 0.5);
        let feeder = Feeder::of_world(&mr_parts::inputs_asking(&half), mr_testing::tests_world()).unwrap();
        let (asked, unchained) = readied(&half, &library, &feeder);
        assert_eq!(unchained, None);
        let size = [64, 40];
        let mut program = mr_testing::made(&asked.structure, &library, Options::default()).expect("the CPU alone");
        let outputs = mr_testing::outputs_at(&mut program, size).unwrap();
        let dir = std::env::temp_dir().join(format!("mr-half-{}", std::process::id()));
        let named: Vec<(String, String)> = outputs.iter().map(|o| (o.name.clone(), o.ty.clone())).collect();
        let written = |given: &[(String, Sink)]| -> Vec<Vec<u8>> {
            let to = sink::connect(&named, given, false, &dir, false).unwrap();
            let each = outputs.iter().zip(&to).flat_map(|(o, (_, sinks))| sinks.iter().map(move |to| (o, to)));
            each.filter_map(|(o, to)| sink::deliver(o, to, Some(size)).unwrap()).map(|p| fs::read(p).unwrap()).collect()
        };
        let headed = |file: &[u8], head: &str| assert!(file.starts_with(head.as_bytes()), "{:?}", String::from_utf8_lossy(&file[..16]));
        let alone = written(&[]);
        headed(&alone[0], "P6\n64 40\n");
        assert_eq!(alone.len(), 1, "the picture as made goes nowhere");
        let both = written(&[(chain::bare(&half.outputs[0].0), Sink::File(dir.join("bare.ppm")))]);
        assert_eq!(both.len(), 2);
        headed(&both[1], "P6\n32 20\n");
        let _ = fs::remove_dir_all(&dir);

        // At the view's size there is nothing to bring, and no node.
        let whole = mr_testing::structure("spine");
        let (asked, _) = readied(&whole, &mr_parts::library(), &feeder);
        assert_eq!(asked.structure.nodes, whole.nodes);
    }
}
