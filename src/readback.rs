//! `readback`: what reading a frame's outputs back costs, per renderer and frame size, with the
//! camera still and moving, every output asked for and only the shown one (the structure's first).
//! Times are the Cost pane's: a shot taken as a renderer takes it
//! ([`mr_core::renderer::shoot`], functions timed), its part "read the outputs back" and the
//! whole shot ([`Program::parts`], [`Program::shot_time`]); counted beside them are the bytes
//! downloaded, the outputs read and the words copied into what is handed out per frame
//! ([`Program::downloaded`], [`Program::outputs_read`], [`Program::words_copied`]).
use std::time::Duration;

use mr_core::{Program, compile::unreachable, renderer::shoot};
use mr_parts::flown::{Given, Pose, steered};

/// The renderers and sizes measured when none are given.
const RENDERERS: &[&str] = &["spine", "spine walk.place=gpu prim.place=gpu shade.place=gpu"];
const SIZES: &[[u32; 2]] = &[[1920, 1080], [640, 400]];
/// The part of a shot the Cost pane calls reading the outputs back.
const READ_BACK: &str = "read the outputs back";
/// Frames run before measuring, and measured when `--frames=N` is not given.
const WARM: usize = 10;
const FRAMES: usize = 30;
/// Turned per frame (radians) while the camera moves.
const TURN: f64 = 0.01;

/// Runs the command: `args` are renderers and sizes (`WxH`) in any order.
pub fn run(args: &[String]) -> Result<(), String> {
    // A setting is no renderer: it is given every one ([`super::compile_timed`]).
    let args = args.iter().filter(|a| !a.contains('='));
    let (sizes, renderers): (Vec<&String>, Vec<&String>) = args.partition(|a| is_size(a));
    let sizes: Vec<[u32; 2]> = match sizes.is_empty() {
        true => SIZES.to_vec(),
        false => {
            let given = sizes.into_iter().map(|s| super::size(Some(s)).map(|s| s.expect("given")));
            given.collect::<Result<_, _>>()?
        }
    };
    let renderers: Vec<String> = match renderers.is_empty() {
        true => RENDERERS.iter().map(|g| g.to_string()).collect(),
        false => renderers.into_iter().cloned().collect(),
    };
    let frames = std::env::args()
        .find_map(|a| a.strip_prefix("--frames=").map(str::to_string))
        .map_or(Ok(FRAMES), |n| n.parse().map_err(|_| format!("bad `--frames={n}`")))?
        .max(1);
    println!(
        "renderer size camera asked: read back median, whole frame median, bytes downloaded, \
         outputs read, words copied (per frame, {frames} frames after {WARM})"
    );
    for path in &renderers {
        for &size in &sizes {
            measure(path, size, frames)?;
        }
    }
    Ok(())
}

/// Whether `a` is a size `WxH`.
fn is_size(a: &str) -> bool {
    let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    a.split_once('x').is_some_and(|(w, h)| number(w) && number(h))
}

/// Prints the four cases of the renderer named `path` at `size`; says why it is skipped where its
/// devices do not open here.
fn measure(path: &str, size: [u32; 2], frames: usize) -> Result<(), String> {
    let (structure, program) = match super::compile_timed(path, true) {
        Ok(made) => made,
        Err(u) if unreachable(&u.invalid) => {
            println!("SKIPPED {path}: {}", u.text);
            return Ok(());
        }
        Err(u) => return Err(u.text),
    };
    let mut fed = super::sized_program(program, Some(size))?;
    fed.program.finish_builds();
    let shown = structure.outputs.first().map(|o| o.0.clone()).ok_or(format!("{path} has no output"))?;
    let lib = mr_parts::library();
    let mut poses: Vec<_> = steered(&structure, &lib)
        .into_iter()
        .map(|(name, steer)| Ok((Pose::of(&structure, &lib, &name, &steer)?, name, steer)))
        .collect::<Result<_, String>>()?;
    let given = Given::of(&structure, &lib)?;
    let sizes = mr_parts::dimensioned(&mr_parts::inputs_of(&structure));
    let said = format!("{path} {}x{}", size[0], size[1]);
    for asked in [None, Some(vec![shown.clone()])] {
        let names: Option<Vec<&str>> =
            asked.as_ref().map(|n| n.iter().map(String::as_str).collect());
        fed.program.want_outputs(names.as_deref())?;
        let asked = asked.map_or("all".to_string(), |n| n.join(","));
        for moving in [false, true] {
            if moving && poses.is_empty() {
                println!("{said} moving {asked}: no input a viewpoint steers");
                continue;
            }
            let mut taken = vec![];
            for i in 0..WARM + frames {
                // The frame's number, where an input holds it, given with the values.
                let mut fields = given.numbered(i as u32 + 1);
                if moving {
                    for (pose, name, steer) in &mut poses {
                        pose.turn(TURN, 0.0);
                        let (eye, target) = pose.look();
                        fields.push((name.clone(), steer.set(eye, target)));
                    }
                    fields.extend(sizes.iter().map(|(name, d)| (name.clone(), d.set(size))));
                }
                let mut inputs = given.words(fields)?;
                fed.feeder.restart_inputs(&fed.program.restarted());
                inputs.extend(fed.feeder.values());
                let shot = shoot(&mut fed.program, vec![], inputs, true);
                shot.outputs.map_err(|f| format!("{said}: {f}"))?;
                if i >= WARM {
                    taken.push(of(&fed.program));
                }
            }
            let camera = if moving { "moving" } else { "still" };
            let median = |f: &dyn Fn(&Taken) -> f64| {
                let mut v: Vec<f64> = taken.iter().map(f).collect();
                v.sort_by(f64::total_cmp);
                v[v.len() / 2]
            };
            println!(
                "{said} {camera} {asked}: read back {:.3} ms, whole {:.3} ms, {} bytes, {} outputs, {} words copied",
                median(&|t| t.read_back.as_secs_f64() * 1e3),
                median(&|t| t.whole.as_secs_f64() * 1e3),
                median(&|t| t.downloaded as f64),
                median(&|t| t.outputs_read as f64),
                median(&|t| t.words_copied as f64),
            );
        }
    }
    Ok(())
}

/// What one shot took and counted.
struct Taken {
    read_back: Duration,
    whole: Duration,
    downloaded: usize,
    outputs_read: usize,
    words_copied: usize,
}

/// The last shot's measures on `program` (functions timed).
fn of(program: &Program) -> Taken {
    let read_back = program.parts().into_iter().filter(|p| p.0 == READ_BACK).map(|p| p.1).sum();
    Taken {
        read_back,
        whole: program.shot_time().unwrap_or_default(),
        downloaded: program.downloaded(),
        outputs_read: program.outputs_read(),
        words_copied: program.words_copied(),
    }
}
