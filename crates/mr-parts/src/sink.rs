//! Where each output node's value goes: connections the program outside the structure makes, the
//! structure unchanged. `NAME=window` shows output `NAME` in a window, `NAME=file:PATH` writes it
//! to a file (a `.ppm` path: the image an observer makes of it; any other: its stored words, each
//! a little-endian u32), `NAME=none` drops it. Named several times, the output goes to every sink
//! named. Unconnected: an output an observer shows goes
//! to the first display when one exists, else to `NAME.ppm` in the directory given; any other
//! goes nowhere, as does what an output gave before a chain of post effects refined it
//! ([`crate::chain::bare`]).
use std::{
    fs,
    path::{Path, PathBuf},
};

use mr_core::compile::Output;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sink {
    Window,
    File(PathBuf),
    Nowhere,
}

impl Sink {
    /// `window`, `file:PATH` or `none`.
    pub fn parse(text: &str) -> Result<Sink, String> {
        match text {
            "window" => Ok(Sink::Window),
            "none" => Ok(Sink::Nowhere),
            _ => match text.strip_prefix("file:") {
                Some(path) if !path.is_empty() => Ok(Sink::File(path.into())),
                _ => Err(format!("`{text}` is no sink: window, file:PATH or none")),
            },
        }
    }
}

/// Whether a display exists to open windows on: on Linux and the other Unix systems, a Wayland
/// or X display named in the environment; elsewhere always.
pub fn display() -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        return true;
    }
    ["WAYLAND_DISPLAY", "DISPLAY"].iter().any(|v| std::env::var_os(v).is_some_and(|s| !s.is_empty()))
}

/// The connections among `args`: each `NAME=SINK` whose name has no dot (a dot names a knob or
/// a field) and does not start with `--`.
pub fn connections(args: &[String]) -> Result<Vec<(String, Sink)>, String> {
    args.iter()
        .filter(|a| !a.starts_with("--"))
        .filter_map(|a| a.split_once('='))
        .filter(|(name, _)| !name.contains('.'))
        .map(|(name, sink)| Ok((name.to_string(), Sink::parse(sink).map_err(|e| format!("{name}: {e}"))?)))
        .collect()
}

/// The sinks of each output node (name, stored type) of a structure: every one `given`, each
/// once, in that order, else the default (`display`: whether one exists; `dir`: where default files go, and relative paths
/// given when `inside`). A sink given for no output node, a window for a type no observer shows
/// or with no display, nowhere beside another sink: refused.
pub fn connect(outputs: &[(String, String)], given: &[(String, Sink)], display: bool, dir: &Path, inside: bool) -> Result<Vec<(String, Vec<Sink>)>, String> {
    if let Some((name, _)) = given.iter().find(|(n, _)| !outputs.iter().any(|(o, _)| o == n)) {
        return Err(format!("no output node `{name}` to connect"));
    }
    outputs
        .iter()
        .map(|(name, ty)| {
            let shown = crate::shown(ty);
            let bare = outputs.iter().any(|(of, _)| crate::chain::bare(of) == *name);
            let mut sinks = vec![];
            for (_, sink) in given.iter().filter(|(n, _)| n == name) {
                let sink = match sink {
                    Sink::Window if !shown => return Err(format!("output `{name}`: no window shows {ty} (no observer of it); file:PATH or none")),
                    Sink::Window if !display => return Err(format!("output `{name}`: no display to open a window on")),
                    Sink::File(p) if inside && p.is_relative() => Sink::File(dir.join(p)),
                    s => s.clone(),
                };
                if !sinks.contains(&sink) {
                    sinks.push(sink);
                }
            }
            if sinks.len() > 1 && sinks.contains(&Sink::Nowhere) {
                return Err(format!("output `{name}`: named to go nowhere and somewhere: none stands alone"));
            }
            if sinks.is_empty() {
                sinks.push(match (shown && !bare, display) {
                    (true, true) => Sink::Window,
                    (true, false) => Sink::File(dir.join(format!("{name}.ppm"))),
                    (false, _) => Sink::Nowhere,
                });
            }
            Ok((name.clone(), sinks))
        })
        .collect()
}

/// Hands `output` to a file sink (`extent`: the grid when its writer stated none, as in
/// [`crate::show`]): the path written, or `None` for any other sink (a window is the caller's).
pub fn deliver(output: &Output, sink: &Sink, extent: Option<[u32; 2]>) -> Result<Option<PathBuf>, String> {
    let Sink::File(path) = sink else {
        return Ok(None);
    };
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    if path.extension().is_some_and(|e| e == "ppm") {
        let image = crate::show(output, extent).ok_or(format!("output `{}`: no image of {} (no observer of it, or no grid); write its words to a path not ending in .ppm", output.name, output.ty))?;
        image.save_ppm(path).map_err(failed)?;
    } else {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            fs::create_dir_all(dir).map_err(failed)?;
        }
        fs::write(path, words_bytes(&output.words)).map_err(failed)?;
    }
    Ok(Some(path.clone()))
}

/// Words as the bytes a words file holds.
fn words_bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// The words a words file holds.
pub fn words_of(bytes: &[u8]) -> Vec<u32> {
    bytes.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect()
}
