//! The bench's command line.
mod window;

use std::{fs, path::Path, process::ExitCode, time::Instant};

use mr_core::{Builds, EdgeHow, Graph, Image, Options, Program, Screen};

const USAGE: &str = "usage:
  multirenderer parts                          list the library's components and edge types
  multirenderer run GRAPH [WxH] [OUT_DIR]      make one frame, save each output as OUT_DIR/NAME.ppm
  multirenderer show GRAPH                     the graph with how each edge compiled (fused or not, why)
  multirenderer compare GRAPH REFERENCE [WxH]  the share of pixels equal to the reference's
  multirenderer fly GRAPH [WxH] [NODE]         a window showing the outputs live, flying NODE's pose
  multirenderer time GRAPH [WxH] [FRAMES]      steady frame time (after 3 frames): median and best
  multirenderer yardstick cpu|gpu|gpu-compute [WxH] [FRAMES]
                                               the same for the spine written by hand, as an image
                                               (gpu-compute: nothing read back, one wait for all)
  NODE.KNOB=VALUE (anywhere)                   set a knob before running (yardstick: world.size)
  --unfused (anywhere)                         compile with fusion off
  --wait-builds (anywhere)                     build fused code before the first frame (default:
                                               run at once unfused, fused code swapped in when built;
                                               `time` always waits for it before timing)
  --swap-checks=N (anywhere)                   frames on which fused code is compared with the
                                               unfused before it replaces it (default 1; 0: none)";

/// Whether `--unfused` was given.
fn unfused() -> bool {
    std::env::args().any(|a| a == "--unfused")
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

/// The `NODE.KNOB=VALUE` arguments.
fn knobs() -> Result<Vec<(String, String, f64)>, String> {
    std::env::args()
        .skip(1)
        .filter(|a| a.contains('=') && !a.starts_with("--"))
        .map(|a| {
            let (k, v) = a.split_once('=').unwrap();
            let (node, knob) = k
                .split_once('.')
                .ok_or(format!("`{a}` is not NODE.KNOB=VALUE"))?;
            let v = v.parse().map_err(|_| format!("bad value in `{a}`"))?;
            Ok((node.to_string(), knob.to_string(), v))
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

fn compile(path: &str) -> Result<(Graph, Program), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let graph = Graph::parse(&text).map_err(|e| format!("{path}: {e}"))?;
    let program = Program::compile_with(
        &graph,
        &mr_parts::library(),
        Options {
            fuse: !unfused(),
            builds: if wait_builds() {
                Builds::Wait
            } else {
                Builds::Background
            },
            swap_checks: swap_checks()?.unwrap_or(Options::default().swap_checks),
        },
    )
    .map_err(|errs| {
        format!(
            "{path} is invalid:\n{}",
            errs.iter()
                .map(|e| format!("  {e}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    })?;
    let mut program = program;
    for (node, knob, v) in knobs()? {
        program.set_knob(&node, &knob, v)?;
    }
    Ok((graph, program))
}

/// How an edge came out, as `show` writes it on the graph.
fn how(h: &EdgeHow) -> String {
    match h {
        EdgeHow::Fused => "fused".into(),
        EdgeHow::Stored(why) => format!("stored: {why}"),
        EdgeHow::CompiledIn => "compiled into its caller".into(),
        EdgeHow::Called => "called at run time".into(),
        EdgeHow::Iterated => "iterated: read in the next round".into(),
    }
}

fn frame(path: &str, screen: Screen) -> Result<Vec<(String, Image)>, String> {
    compile(path)?.1.frame(screen).map_err(|f| format!("{path}: {f}"))
}

/// Says why fused code could not be built, if it could not (the program runs on unfused).
fn failures(program: &Program) {
    for f in program.build_failures() {
        eprintln!("fused build failed, running unfused: {f}");
    }
}

fn screen(arg: Option<&String>) -> Result<Screen, String> {
    let Some(s) = arg else {
        return Ok(Screen { w: 320, h: 200 });
    };
    let (w, h) = s.split_once('x').ok_or(format!("`{s}` is not WxH"))?;
    Ok(Screen {
        w: w.parse().map_err(|_| format!("bad width `{w}`"))?,
        h: h.parse().map_err(|_| format!("bad height `{h}`"))?,
    })
}

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("parts") => {
            for p in mr_parts::PARTS {
                println!("{:?} {}", p.kind, p.name);
            }
        }
        Some("run") if args.len() >= 2 => {
            let out = Path::new(args.get(3).map_or("runs", String::as_str));
            for (name, image) in frame(&args[1], screen(args.get(2))?)? {
                let path = out.join(format!("{name}.ppm"));
                image
                    .save_ppm(&path)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                println!("{}", path.display());
            }
        }
        Some("show") if args.len() >= 2 => {
            let text = fs::read_to_string(&args[1]).map_err(|e| format!("{}: {e}", args[1]))?;
            let (_, program) = compile(&args[1])?;
            let mut edges = program.edges().iter().peekable();
            for line in text.lines() {
                let code = line.split('#').next().unwrap().trim_end();
                match edges.next_if(|_| code.trim_start().starts_with("edge ")) {
                    Some(e) => println!("{code}  # {}", how(&e.how)),
                    None => println!("{line}"),
                }
            }
        }
        Some("compare") if args.len() >= 3 => {
            let s = screen(args.get(3))?;
            let (a, b) = (frame(&args[1], s)?, frame(&args[2], s)?);
            for ((name, x), (_, y)) in a.iter().zip(&b) {
                println!("{name}: {:.4} % of pixels equal", 100.0 * x.matching(y));
            }
        }
        Some("fly") if args.len() >= 2 => {
            let (graph, program) = compile(&args[1])?;
            eprintln!("{}", window::KEYS);
            window::fly(
                &graph,
                program,
                screen(args.get(2))?,
                args.get(3).map(String::as_str),
            )?;
        }
        Some("time") if args.len() >= 2 => {
            let s = screen(args.get(2))?;
            let (_, mut program) = compile(&args[1])?;
            program.finish_builds();
            failures(&program);
            let mut waits = 0;
            time(&args[1], frames(args.get(3))?, || {
                program.frame(s).map_err(|f| format!("{}: {f}", args[1]))?;
                waits = program.waits();
                Ok(())
            })?;
            println!(
                "  {waits} device waits per frame; calls: {}",
                program.calls().join(" ")
            );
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
        }
        Some("yardstick") if args.len() >= 2 => {
            use mr_yardsticks::{GpuSpine, Grid, Pose, cpu_frame, image};
            let (s, n) = (screen(args.get(2))?, frames(args.get(3))?);
            let mut size = 32;
            for (node, knob, v) in knobs()? {
                match (node.as_str(), knob.as_str()) {
                    ("world", "size") => size = v as i32,
                    _ => return Err(format!("the yardstick has no knob `{node}.{knob}`")),
                }
            }
            let (grid, mut colours) = (Grid::world(size), vec![]);
            match args[1].as_str() {
                "cpu" => time("yardstick cpu", n, || {
                    cpu_frame(&grid, Pose::default(), s, 1000.0, &mut colours);
                    image(s, &colours);
                    Ok(())
                })?,
                "gpu" => {
                    let g = GpuSpine::new(&grid, Pose::default(), s, 1000.0)?;
                    time("yardstick gpu", n, || {
                        g.frame(&mut colours);
                        image(s, &colours);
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
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with("--") && !a.contains('='))
        .collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
