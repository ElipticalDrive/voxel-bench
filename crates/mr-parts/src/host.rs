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
//! A host is built ([`build`]), then started as a worker ([`start`]) compiling with the options
//! it is handed on its command line, as the workspace's own program takes them
//! ([`option_args`]). What it was built from, its source and every file cargo says it read, is
//! listed ([`Host::sources`]), so a caller watching them knows when to build it again.
//!
//! What cargo says of the build is read from its JSON messages: the compiler's diagnostics of
//! the host and its source each with its file, line and column ([`Diagnostic`]); a build that
//! fails is reported so, never a panic.
//!
//! The components a source defines ([`mr_core::Structure::own_node`]) are added to the library
//! its host compiles with ([`crate::assembled`]), and the worker reports them ([`reported`]).
//! They meet the checks a library component meets, through the same functions, asked of the
//! host's program by its argument [`CHECK`] ([`check`]; in this process: [`checks`]); a
//! program's own component costs its own checks only.
use std::{
    fmt, fs,
    io::{BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use cargo_metadata::{Message, diagnostic::DiagnosticLevel};
use mr_core::{
    Graph, Library, Options, Program, Worker,
    check::{self, Sampling},
    guard::{self, Verdict},
    known::StateReads,
    meta,
    structure::{self, Assembled, Build, RENDERER, Settings},
    worker::{self, Declared, Reported},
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
#[derive(Clone, Debug)]
pub struct Host {
    /// The renderer's source it links.
    pub source: PathBuf,
    pub program: PathBuf,
    pub warnings: Vec<Diagnostic>,
    /// Every file the program was built from, as cargo lists them beside it (its dep-info):
    /// the source, the files it includes, the library's.
    pub sources: Vec<PathBuf>,
}

/// The files the dep-info file `path` (`TARGET: FILE FILE ...`, a space in a name escaped)
/// lists; none where it cannot be read.
fn dep_info(path: &Path) -> Vec<PathBuf> {
    let text = fs::read_to_string(path).unwrap_or_default();
    let Some((_, files)) = text.lines().next().and_then(|l| l.split_once(": ")) else { return vec![] };
    let (mut all, mut one, mut escaped) = (vec![], String::new(), false);
    for c in files.chars().chain([' ']) {
        match c {
            '\\' if !escaped => escaped = true,
            ' ' if !escaped => {
                if !one.is_empty() {
                    all.push(PathBuf::from(std::mem::take(&mut one)));
                }
            }
            c => {
                one.push(c);
                escaped = false;
            }
        }
    }
    all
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
         fn main() -> Result<(), String> {{\n    mr_parts::host::main::<renderer::{RENDERER}>()\n}}\n",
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
        Some(program) if ended.success() => {
            let sources = dep_info(&program.with_extension("d"));
            Ok(Host { source, program, warnings: diagnostics, sources })
        }
        _ if diagnostics.iter().any(|d| d.error) => Err(diagnostics),
        _ => {
            let errors: Vec<&str> = cargo_said.lines().filter(|l| l.contains("error")).collect();
            let why = if errors.is_empty() { cargo_said.trim().to_string() } else { errors.join("; ") };
            Err(said(format!("the build failed ({ended}): {why}")))
        }
    }
}

/// The argument giving a compile option, as `--option=NAME=VALUE`.
const OPTION: &str = "--option=";

/// The arguments giving each option of `options` that is not at its default, as a worker's
/// command line takes them ([`options_given`]; the workspace's program takes the same).
pub fn option_args(options: &Options) -> Vec<String> {
    options.changed().map(|(name, value)| format!("{OPTION}{name}={value}")).collect()
}

/// The options this process's command line gives ([`option_args`]), the rest defaults.
pub fn options_given() -> Result<Options, String> {
    std::env::args().filter_map(|a| a.strip_prefix(OPTION).map(str::to_string)).try_fold(Options::default(), |o, a| o.with_word(&a))
}

/// The command running the program `program` of a host, compiling with `options`.
pub fn command(program: &Path, options: &Options) -> Command {
    let mut command = Command::new(program);
    // The host finds its own libraries (its runpath, or beside it); those a caller run by cargo
    // is told of are the workspace's builds, of other symbols.
    command.env_remove("LD_LIBRARY_PATH").env_remove("DYLD_FALLBACK_LIBRARY_PATH");
    command.args(option_args(options)).stdout(Stdio::null());
    command
}

/// The host `host` ([`build`]) run in a worker process, compiling with `options`.
pub fn start(host: &Host, options: &Options) -> Worker {
    start_with(host, options, &Settings::default())
}

/// [`start`], its structure given `settings` ([`serve`]).
pub fn start_with(host: &Host, options: &Options, settings: &Settings) -> Worker {
    let name = host.source.file_stem().map_or("renderer".into(), |s| s.to_string_lossy().to_string());
    let mut command = command(&host.program, options);
    command.args(settings.words());
    Worker::start(&name, command, "")
}

/// The library a structure the worker reported ([`Reported`]) is shown and fed by in another
/// process: this crate's, the components the program defines added as declared
/// ([`Declared::added`]).
pub fn library(reported: &Reported) -> Library {
    Declared::added(crate::library(), &reported.own)
}

/// Each diagnostic a line.
fn lines(d: Vec<Diagnostic>) -> String {
    d.iter().map(|d| d.to_string()).collect::<Vec<_>>().join("\n")
}

/// The structure the renderer source `source` builds, with the places of its calls, as the
/// worker process of its host reports it; why there is none in words, each diagnostic a line.
pub fn structure(source: &Path) -> Result<Graph, String> {
    reported(source).map(|r| r.graph)
}

/// [`structure`] with the components the source defines, as the worker reports them.
pub fn reported(source: &Path) -> Result<Reported, String> {
    let worker = start(&build(source).map_err(lines)?, &Options::default());
    worker.structure().wait().map_err(|f| f.to_string())?
}

/// Serves the renderer `R` as a worker ([`worker::serve_built`]): its structure, as an instance
/// of it builds it, given the settings its command line gives ([`crate::set`]), compiled with
/// this library and the components it defines, and the options its command line gives
/// ([`options_given`]).
pub fn serve<R: Build>() -> Result<(), String> {
    let (options, settings) = (options_given()?, Settings::given()?);
    let compile = move |a: &Assembled| Program::compile_with(&a.graph, &a.library, options);
    let made = move || {
        let mut made = crate::assembled(structure::build::<R>)?;
        crate::set(&mut made, &settings)?;
        Ok(made)
    };
    worker::serve_built(made, compile)
}

/// The argument asking a host's program for the checks of the components its renderer defines
/// ([`main`]).
pub const CHECK: &str = "check";

/// What a check of a program's own components says ([`checks`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checked {
    /// What each check gave: a score, or a check not made and why.
    pub lines: Vec<String>,
    /// Each failure, in words.
    pub failures: Vec<String>,
}

/// The line of a host's program saying a failure ([`main`]).
const FAILED: &str = "failed: ";

/// The checks of the components `a`'s program defines, each as a component of the library is
/// checked: the library takes it ([`meta::refusal`]), every feature it declares can be on
/// ([`check::never_on`]), it declares the state it reads
/// ([`check::state_reads`]), and, where some reference of its type judges it, its check against
/// that reference at every placement its code offers ([`check::check`], over `sampling`), each
/// score judged by the loss the component states alone ([`guard::within`]: one not reachable on
/// this machine is no failure). One no reference judges meets the first three. The library's own
/// components are not checked again, nor scores held against the records (the library's).
pub fn checks(a: &Assembled, sampling: &Sampling) -> Checked {
    let (lib, mut out) = (&a.library, Checked::default());
    for name in &a.own {
        let c = lib.component(name).expect("assembled with the library");
        if let Some(why) = meta::refusal(lib, name, &c).or_else(|| check::never_on(name, &c).err()) {
            out.failures.push(why);
            continue;
        }
        match check::state_reads(lib, &c) {
            Err(why) => {
                out.failures.push(format!("{name}: reads its state without declaring it: {why}"));
                continue;
            }
            Ok(StateReads::NotCovered(why)) => out.lines.push(format!("{name}: state reads not covered: {why}")),
            Ok(_) => {}
        }
        if !check::has_reference(lib, &c) {
            out.lines.push(format!("{name}: no reference of its type judges it: checked by its declaration alone"));
            continue;
        }
        for s in check::check(lib, name, sampling) {
            match guard::within(lib, &s).1 {
                Verdict::Failed(why) | Verdict::Worse(why) => out.failures.push(format!("{s}: {why}")),
                _ => out.lines.push(s.to_string()),
            }
        }
    }
    out
}

/// What a host's program runs: asked [`CHECK`] (its first argument), the checks of the
/// components `R` defines ([`checks`], at the default sampling), each line said on its own
/// (a failure's led by `failed: `), an error where one fails; else it serves `R` ([`serve`]).
pub fn main<R: Build>() -> Result<(), String> {
    if std::env::args().nth(1).as_deref() != Some(CHECK) {
        return serve::<R>();
    }
    let checked = checks(&crate::assembled(structure::build::<R>)?, &Sampling::default());
    checked.lines.iter().for_each(|l| println!("{}", l.replace('\n', " ")));
    checked.failures.iter().for_each(|f| println!("{FAILED}{}", f.replace('\n', " ")));
    match checked.failures.len() {
        0 => Ok(()),
        n => Err(format!("{n} checks of its own components failed")),
    }
}

/// The checks of the components the renderer source `source` defines ([`checks`]), as the
/// program of its host, built ([`build`]), makes them when asked [`CHECK`]; the build's
/// diagnostics where it fails. A program that ends otherwise than its checks say is a failure.
pub fn check(source: &Path) -> Result<Checked, Vec<Diagnostic>> {
    let host = build(source)?;
    let mut command = Command::new(&host.program);
    command.arg(CHECK).env_remove("LD_LIBRARY_PATH").env_remove("DYLD_FALLBACK_LIBRARY_PATH");
    let ran = command.output().map_err(|e| said(format!("{}: {e}", host.program.display())))?;
    let mut checked = Checked::default();
    for line in String::from_utf8_lossy(&ran.stdout).lines() {
        match line.strip_prefix(FAILED) {
            Some(f) => checked.failures.push(f.into()),
            None => checked.lines.push(line.into()),
        }
    }
    if ran.status.success() != checked.failures.is_empty() {
        let stderr = String::from_utf8_lossy(&ran.stderr);
        checked.failures.push(format!("its checks ended so ({}): {}", ran.status, stderr.trim()));
    }
    Ok(checked)
}
