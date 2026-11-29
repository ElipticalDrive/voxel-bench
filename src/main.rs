//! The bench's command line.
mod window;

use std::{fs, path::Path, process::ExitCode};

use mr_core::{Graph, Image, Options, Program, Screen};

const USAGE: &str = "usage:
  multirenderer parts                          list the library's components and edge types
  multirenderer run GRAPH [WxH] [OUT_DIR]      make one frame, save each output as OUT_DIR/NAME.ppm
  multirenderer compare GRAPH REFERENCE [WxH]  the share of pixels equal to the reference's
  multirenderer fly GRAPH [WxH] [NODE]         a window showing the outputs live, flying NODE's pose
  --unfused (anywhere)                         compile with fusion off";

/// Whether `--unfused` was given.
fn unfused() -> bool {
    std::env::args().any(|a| a == "--unfused")
}

fn compile(path: &str) -> Result<(Graph, Program), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let graph = Graph::parse(&text).map_err(|e| format!("{path}: {e}"))?;
    let program = Program::compile_with(&graph, &mr_parts::library(), Options { fuse: !unfused() }).map_err(|errs| {
        format!(
            "{path} is invalid:\n{}",
            errs.iter()
                .map(|e| format!("  {e}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    })?;
    Ok((graph, program))
}

fn frame(path: &str, screen: Screen) -> Result<Vec<(String, Image)>, String> {
    Ok(compile(path)?.1.frame(screen))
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
            window::fly(&graph, program, screen(args.get(2))?, args.get(3).map(String::as_str))?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).filter(|a| a != "--unfused").collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
