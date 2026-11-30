//! Builds on demand, cached and checked. Every build made for a program (at compilation, in
//! the background, for a knob change) is listed with what it cost. Native builds are cached on
//! disk under a key covering their source and everything they are made with, built into them
//! and checked on loading: a cached file that is not the build asked for (broken, or holding
//! another key) is never loaded but compiled again, and once a library the process runs is
//! replaced on disk nothing is built against it; builds of other libraries are removed. The
//! cache is seen across processes: the
//! test runs itself as a child process for each step. Names no component and no API.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use mr_core::{BuildWhen, Builds, Graph, Options, Program, Screen};

const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
const SCREEN: Screen = Screen { w: 64, h: 48 };
/// The CPU graph whose fused build the cache is tested with, and one on the GPU.
const CPU: &str = "spine.graph";
const GPU: &str = "spine-all-gpu.graph";
/// Set in a child process: what it is to do.
const CHILD: &str = "MR_BUILDS_CHILD";

fn text(name: &str) -> String {
    fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()
}

fn compile(text: &str, options: Options) -> Result<Program, String> {
    let graph = Graph::parse(text).unwrap();
    Program::compile_with(&graph, &mr_parts::library(), options).map_err(|e| format!("{e:?}"))
}

fn options(fuse: bool, builds: Builds) -> Options {
    Options { fuse, builds, ..Options::default() }
}

fn every_build_is_listed_with_its_cost() {
    // In the background: listed once taken in, the fused form's builds among them.
    let mut p = compile(&text(CPU), options(true, Builds::Background)).unwrap();
    p.frame(SCREEN).unwrap();
    p.finish_builds();
    p.frame(SCREEN).unwrap();
    let background: Vec<_> = p.builds().iter().filter(|b| b.when == BuildWhen::Background).collect();
    assert!(!background.is_empty(), "no background build listed: {:?}", p.builds());
    for b in p.builds() {
        assert!(b.how.is_ok() && b.seconds >= 0.0, "{b}");
    }
    // Waited for: the same functions built at compilation, none in the background; built
    // once in this process, found loaded.
    let p = compile(&text(CPU), options(true, Builds::Wait)).unwrap();
    for b in &background {
        let at = p.builds().iter().find(|c| c.function == b.function).expect("built at compilation");
        assert_eq!((at.when, at.api), (BuildWhen::Compile, b.api), "{at}");
        assert!(at.how.as_ref().unwrap().contains("already loaded"), "{at}");
    }
    assert!(p.builds().iter().all(|b| b.when == BuildWhen::Compile));
    // Unfused on a native API: nothing to build.
    let p = compile(&text(CPU), options(false, Builds::Wait)).unwrap();
    assert!(p.builds().is_empty(), "{:?}", p.builds());

    // An API that is not native builds every function at compilation, and code holding a
    // knob's value again when it changes.
    let Ok(mut p) = compile(&text(GPU), options(false, Builds::Wait)) else {
        eprintln!("{GPU} does not compile here (no GPU?): skipped");
        return;
    };
    let at_compile = p.builds().len();
    assert!(at_compile > 0 && p.builds().iter().all(|b| b.when == BuildWhen::Compile && b.how.is_ok()));
    p.set_knob("world", "size", 24.0).unwrap();
    let knob: Vec<_> = p.builds()[at_compile..].iter().collect();
    assert!(!knob.is_empty() && knob.iter().all(|b| b.when == BuildWhen::Knob && b.how.is_ok()), "{knob:?}");
    p.frame(SCREEN).unwrap();
}

/// Runs this test as a child process doing `what`; returns what it printed.
fn child(what: &str) -> String {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "builds_listed_cached_and_checked", "--nocapture", "--test-threads=1"])
        .env(CHILD, what)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "child `{what}` failed:\n{text}");
    text
}

/// The notes of the builds a child printed (`BUILD how`).
fn notes(out: &str) -> Vec<&str> {
    // A line may follow the harness's `test NAME ... ` on the same line.
    out.lines().filter_map(|l| l.split_once("BUILD ").map(|(_, n)| n)).collect()
}

/// The cached library a note names.
fn cached(note: &str) -> PathBuf {
    let start = note.find('/').expect("a path");
    let end = note[start..].find(".so").expect("a library") + start + 3;
    PathBuf::from(&note[start..end])
}

/// In a child: compiles the CPU graph fused, waiting for its builds, prints each build's note
/// and checks its frames against the graph unfused.
fn child_builds() {
    let mut fused = compile(&text(CPU), options(true, Builds::Wait)).unwrap();
    for b in fused.builds() {
        println!("BUILD {}", b.how.as_ref().unwrap());
    }
    let mut plain = compile(&text(CPU), options(false, Builds::Wait)).unwrap();
    for _ in 0..3 {
        let (a, b) = (fused.frame(SCREEN).unwrap(), plain.frame(SCREEN).unwrap());
        for ((name, x), (_, y)) in a.iter().zip(&b) {
            assert_eq!(x.matching(y), 1.0, "{name}: fused differs from unfused");
        }
    }
}

/// The libraries of this process whose file names start with `prefix`.
fn mapped(prefix: &str) -> Vec<PathBuf> {
    let maps = fs::read_to_string("/proc/self/maps").unwrap_or_default();
    let mut out: Vec<PathBuf> = maps
        .lines()
        .filter_map(|l| l.split_whitespace().nth(5))
        .map(PathBuf::from)
        .filter(|p| p.file_name().and_then(|f| f.to_str()).is_some_and(|f| f.starts_with(prefix) && f.contains(".so")))
        .collect();
    out.dedup();
    out
}

/// Replaces `lib` on disk by a copy of itself (the same bytes and time, another file), as a
/// rebuild replaces it while a process runs.
fn replace_by_copy(lib: &Path) {
    let tmp = lib.with_extension("so.copy");
    fs::copy(lib, &tmp).unwrap();
    let modified = fs::metadata(lib).unwrap().modified().unwrap();
    fs::File::options().write(true).open(&tmp).unwrap().set_modified(modified).unwrap();
    fs::rename(&tmp, lib).unwrap();
}

/// In a child: builds once (so the toolchain is known and fits), replaces the library of parts
/// on disk by a copy, then asks for a build not loaded yet (the graph with its built node
/// renamed, so its source differs): refused, while the graph runs unfused.
fn child_replaced() {
    let first = compile(&text(CPU), options(true, Builds::Wait)).unwrap();
    let node = first.builds()[0].function.split('.').next().unwrap().to_string();
    let [parts] = &mapped("libmr_parts.")[..] else { panic!("which library of parts?") };
    replace_by_copy(parts);
    let renamed = text(CPU)
        .lines()
        .map(|l| {
            l.split(' ')
                .map(|w| match w.split_once('.') {
                    Some((n, rest)) if n == node => format!("{node}_renamed.{rest}"),
                    _ if w == node => format!("{node}_renamed"),
                    _ => w.to_string(),
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let Err(refused) = compile(&renamed, options(true, Builds::Wait)) else {
        panic!("built against a replaced library")
    };
    assert!(refused.contains("replaced on disk"), "{refused}");
    let mut p = compile(&renamed, options(true, Builds::Background)).unwrap();
    p.frame(SCREEN).unwrap();
    p.finish_builds();
    p.frame(SCREEN).unwrap();
    let failed = p.build_failures();
    assert!(!failed.is_empty() && failed[0].reason.contains("replaced on disk"), "{failed:?}");
    println!("REFUSED {}", failed[0].reason.lines().next().unwrap());
}

/// Puts `bytes` at `path` as another file renamed into place: a library loaded by a process
/// (this one, by the other test) is never written in place, which would pull its mapped pages
/// from under that process (SIGBUS).
fn put(path: &Path, bytes: &[u8]) {
    let tmp = path.with_extension("so.put");
    fs::write(&tmp, bytes).unwrap();
    fs::rename(&tmp, path).unwrap();
}

/// One test, so its steps run in order: the last replaces the library of parts on disk, after
/// which this process could build nothing new.
#[test]
fn builds_listed_cached_and_checked() {
    match std::env::var(CHILD).as_deref() {
        Ok("builds") => return child_builds(),
        Ok("replaced") => return child_replaced(),
        _ => {}
    }
    every_build_is_listed_with_its_cost();
    a_stale_build_is_never_loaded();
}

fn a_stale_build_is_never_loaded() {
    if !Path::new("/proc/self/maps").is_file() {
        eprintln!("no /proc/self/maps: native builds are not made here, skipped");
        return;
    }
    // First: compiled, or found in the cache from an earlier run.
    let out = child("builds");
    let first = notes(&out);
    assert!(!first.is_empty(), "the graph made no build: {out}");
    let lib = cached(first[0]);
    // Then: found in the cache, in a process of its own.
    let out = child("builds");
    assert!(notes(&out).iter().all(|n| n.contains("loaded from the cache")), "{out}");
    // A broken file under its key: not loaded, compiled again in its place.
    put(&lib, b"not a library");
    let out = child("builds");
    let n = notes(&out)[0];
    assert!(n.contains("compiled by rustc") && n.contains("unusable"), "{out}");
    assert_eq!(cached(n), lib);
    // A build holding another key under this one's name: not loaded, compiled again.
    let key = u64::from_str_radix(
        lib.file_stem().unwrap().to_str().unwrap().strip_prefix("mr_built_").unwrap(),
        16,
    )
    .unwrap();
    let mut bytes = fs::read(&lib).unwrap();
    let at: Vec<usize> = bytes.windows(8).enumerate().filter(|(_, w)| *w == key.to_le_bytes()).map(|(i, _)| i).collect();
    let [at] = at[..] else { panic!("the key is in the build once, found {at:?}") };
    bytes[at..at + 8].copy_from_slice(&(key ^ 1).to_le_bytes());
    put(&lib, &bytes);
    let out = child("builds");
    let n = notes(&out)[0];
    assert!(n.contains("compiled by rustc") && n.contains(&format!("{:016x}, not", key ^ 1)), "{out}");
    // Rebuilt: found in the cache again.
    let out = child("builds");
    assert!(notes(&out).iter().all(|n| n.contains("loaded from the cache")), "{out}");
    // Builds of other libraries (another key's directory, a file of no key's) are removed by
    // a process's first build; this one's stay.
    let root = lib.parent().unwrap().parent().unwrap();
    assert!(root.ends_with("mr-builds"), "{}", root.display());
    let (stale_dir, stale_file) = (root.join("0123456789abcdef"), root.join("mr_built_0123456789abcdef.so"));
    fs::create_dir_all(&stale_dir).unwrap();
    fs::write(stale_dir.join("mr_built_0.so"), b"stale").unwrap();
    fs::write(&stale_file, b"stale").unwrap();
    let out = child("builds");
    assert!(notes(&out).iter().all(|n| n.contains("loaded from the cache")), "{out}");
    assert!(!stale_dir.exists() && !stale_file.exists(), "stale builds kept");
    assert!(lib.is_file());
    // A library the process runs replaced on disk: nothing built against it.
    let out = child("replaced");
    assert!(out.contains("REFUSED"), "{out}");
}
