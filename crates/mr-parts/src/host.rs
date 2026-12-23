//! A renderer's source built and run: a host, a small Rust project made for the source, links
//! it and the workspace's crates, instantiates its struct of the fixed name
//! ([`RENDERER`]) and serves it as a worker process ([`serve`]).
//!
//! One host per source file, under `<target>/hosts/` (`<name>-<hash of its path>/`, holding
//! `Cargo.toml` and `main.rs`), all built into one target directory of their own there
//! (`<target>/hosts/target`, apart from the workspace's, whose lock a running build or test
//! holds) by cargo, incrementally, in the profile this library was built in. The host's
//! manifest takes the workspace's patches and profiles, and its build script, so it builds as
//! the workspace's own programs do. Its files are written only where they change, so a host
//! built once is not built again until its source is.
//!
//! What cargo says of the build is read from its JSON messages: the compiler's diagnostics of
//! the host and its source each with its file, line and column ([`Diagnostic`]); a build that
//! fails is reported so, never a panic.
use std::{
    fmt, fs,
    io::{BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use cargo_metadata::{Message, diagnostic::DiagnosticLevel};
use mr_core::{
    Graph, Options, Program, Worker,
    structure::{self, Build, RENDERER, Structure},
    worker,
};

/// What the compiler (or cargo) said of a build.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    /// An error, else a warning.
    pub error: bool,
    /// The file of its primary place; `None`: cargo's own, of no file.
    pub file: Option<PathBuf>,
    /// Its line and column, from 1.
    pub line: usize,
    pub column: usize,
    /// What it says.
    pub message: String,
}

/// `FILE:LINE:COLUMN: error: MESSAGE`.
impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if let Some(file) = &self.file {
            write!(f, "{}:{}:{}: ", file.display(), self.line, self.column)?;
        }
        write!(f, "{}: {}", if self.error { "error" } else { "warning" }, self.message)
    }
}

/// A host built: its program and what the build warned of.
#[derive(Debug)]
pub struct Host {
    pub program: PathBuf,
    pub warnings: Vec<Diagnostic>,
}

/// The workspace's root, the target directory and the profile this library was built in, as
/// cargo lays out a build script's output (`<target>/<profile directory>/build/<crate>/out`).
fn workspace() -> (PathBuf, PathBuf, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("the crate lies in crates/");
    let out = Path::new(env!("OUT_DIR"));
    let built = out.ancestors().find(|p| p.file_name().is_some_and(|n| n == "build")).and_then(Path::parent);
    let built = built.expect("OUT_DIR lies in <target>/<profile>/build");
    let dir = built.file_name().and_then(|n| n.to_str()).expect("a profile's directory is named in UTF-8");
    let profile = if dir == "debug" { "dev" } else { dir };
    (root.to_path_buf(), built.parent().expect("the profile's directory lies in the target").to_path_buf(), profile.into())
}

/// A word of a package's name made of `text`: its letters and digits, the rest `-`.
fn word(text: &str) -> String {
    text.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect()
}

/// A hash of `text` that does not change between builds (FNV-1a).
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// The tables of the workspace's manifest `manifest` a host takes (patches and profiles), the
/// paths of its patches made absolute under `root`.
fn taken_tables(manifest: &str, root: &Path) -> String {
    let mut taken = String::new();
    let mut keep = false;
    for line in manifest.lines() {
        if line.starts_with('[') {
            keep = line.starts_with("[patch.") || line.starts_with("[profile.");
            taken.push('\n');
        }
        if keep {
            let line = match line.split_once("path = \"") {
                Some((before, path)) if !Path::new(path).is_absolute() => format!("{before}path = \"{}/{path}", root.display()),
                _ => line.to_string(),
            };
            taken.push_str(&line);
            taken.push('\n');
        }
    }
    taken
}

/// Writes `text` to `path` unless it holds it already.
fn write_changed(path: &Path, text: &str) -> Result<(), String> {
    if fs::read_to_string(path).is_ok_and(|t| t == text) {
        return Ok(());
    }
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// A failure of no file.
fn said(message: String) -> Vec<Diagnostic> {
    vec![Diagnostic { error: true, file: None, line: 0, column: 0, message }]
}

/// Makes the host of the renderer source `source` (a `.rs` file defining [`RENDERER`]) and
/// builds it; its program, or every diagnostic where it fails.
pub fn build(source: &Path) -> Result<Host, Vec<Diagnostic>> {
    let source = source.canonicalize().map_err(|e| said(format!("{}: {e}", source.display())))?;
    let (root, target, profile) = workspace();
    let stem = source.file_stem().and_then(|s| s.to_str()).unwrap_or("renderer");
    let name = format!("host-{}-{:016x}", word(stem), hash(&source.to_string_lossy()));
    let dir = target.join("hosts").join(&name);
    fs::create_dir_all(&dir).map_err(|e| said(format!("{}: {e}", dir.display())))?;
    let manifest = fs::read_to_string(root.join("Cargo.toml")).map_err(|e| said(format!("the workspace's manifest: {e}")))?;
    let at = |p: &str| root.join(p).display().to_string();
    let manifest = format!(
        "[package]\nname = {name:?}\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\nbuild = {:?}\n\n\
         [dependencies]\nmr-core = {{ path = {:?} }}\nmr-parts = {{ path = {:?} }}\n\n\
         # Its own workspace, not the one around it.\n[workspace]\n{}",
        at("build.rs"),
        at("crates/mr-core"),
        at("crates/mr-parts"),
        taken_tables(&manifest, &root),
    );
    let main = format!(
        "//! The host of the renderer in {0}, made by mr_parts::host: it serves its struct `{RENDERER}`.\n\
         #[path = {0:?}]\nmod renderer;\n\n\
         fn main() -> Result<(), String> {{\n    mr_parts::host::serve::<renderer::{RENDERER}>()\n}}\n",
        source.display(),
    );
    let lock = dir.join("Cargo.lock");
    let written = [(dir.join("Cargo.toml"), manifest), (dir.join("src/main.rs"), main)];
    fs::create_dir_all(dir.join("src")).map_err(|e| said(format!("{}: {e}", dir.display())))?;
    for (path, text) in &written {
        write_changed(path, text).map_err(said)?;
    }
    // The versions the workspace builds with, so the host resolves no others.
    if !lock.exists() {
        fs::copy(root.join("Cargo.lock"), &lock).map_err(|e| said(format!("{}: {e}", lock.display())))?;
    }
    let cargo = std::env::var_os("CARGO").unwrap_or("cargo".into());
    let mut child = Command::new(cargo)
        .args(["build", "--message-format=json", "--profile", &profile, "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", target.join("hosts/target"))
        .current_dir(&dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| said(format!("cargo cannot be started: {e}")))?;
    let mut stderr = child.stderr.take().expect("piped");
    let cargo_said = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    let (mut diagnostics, mut program) = (vec![], None);
    for message in Message::parse_stream(BufReader::new(child.stdout.take().expect("piped"))).flatten() {
        match message {
            Message::CompilerMessage(m) if m.target.name == name => {
                let error = match m.message.level {
                    DiagnosticLevel::Error | DiagnosticLevel::Ice => true,
                    DiagnosticLevel::Warning => false,
                    _ => continue,
                };
                let span = m.message.spans.iter().find(|s| s.is_primary);
                diagnostics.push(Diagnostic {
                    error,
                    file: span.map(|s| dir.join(&s.file_name)),
                    line: span.map_or(0, |s| s.line_start),
                    column: span.map_or(0, |s| s.column_start),
                    message: m.message.message,
                });
            }
            Message::CompilerArtifact(a) if a.target.name == name => program = a.executable.map(PathBuf::from),
            _ => {}
        }
    }
    let ended = child.wait().map_err(|e| said(format!("cargo: {e}")))?;
    let cargo_said = cargo_said.join().unwrap_or_default();
    match program {
        Some(program) if ended.success() => Ok(Host { program, warnings: diagnostics }),
        _ if diagnostics.iter().any(|d| d.error) => Err(diagnostics),
        _ => {
            let errors: Vec<&str> = cargo_said.lines().filter(|l| l.contains("error")).collect();
            let why = if errors.is_empty() { cargo_said.trim().to_string() } else { errors.join("; ") };
            Err(said(format!("the build failed ({ended}): {why}")))
        }
    }
}

/// The renderer source `source` built ([`build`]) and run in a worker process of its host.
pub fn start(source: &Path) -> Result<Worker, Vec<Diagnostic>> {
    let host = build(source)?;
    let name = source.file_stem().map_or("renderer".into(), |s| s.to_string_lossy().to_string());
    let mut command = Command::new(host.program);
    // The host finds its own libraries (its runpath, or beside it); those a caller run by cargo
    // is told of are the workspace's builds, of other symbols.
    command.env_remove("LD_LIBRARY_PATH").env_remove("DYLD_FALLBACK_LIBRARY_PATH");
    Ok(Worker::start(&name, command, ""))
}

/// The structure the renderer source `source` builds, with the places of its calls, as the
/// worker process of its host reports it; why there is none in words, each diagnostic a line.
pub fn structure(source: &Path) -> Result<Graph, String> {
    let lines = |d: Vec<Diagnostic>| d.iter().map(|d| d.to_string()).collect::<Vec<_>>().join("\n");
    let worker = start(source).map_err(lines)?;
    worker.structure().wait().map_err(|f| f.to_string())?
}

/// Serves the renderer `R` as a worker ([`worker::serve_built`]): its structure, as an instance
/// of it builds it, compiled with this library. What the host's program runs.
pub fn serve<R: Build>() -> Result<(), String> {
    let build = |_: &str| {
        let s = Structure::default();
        structure::build::<R>(&s);
        s.graph_in(&crate::library())
    };
    worker::serve_built(build, |graph| Program::compile_with(graph, &crate::library(), Options::default()))
}
