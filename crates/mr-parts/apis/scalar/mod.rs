//! Scalar Rust on the host's processor: the component's own Rust object is its code, values
//! are Rust values, open functions are trait objects called at run time.
//!
//! Code compiled together. A function whose reads are fused is built: Rust source calling the
//! components' own element functions, written for the group and compiled by `rustc` (the one
//! whose std this process runs) into a library linked against the very `mr_core` and `mr_parts`
//! libraries the process has loaded, then loaded into it. Built once per source and cached
//! next to those libraries (`mr-builds/`, a directory per key of the toolchain), keyed by the
//! source, rustc's version and the libraries' contents; the key is built in and checked on
//! loading, and a build is refused once a library the process runs was replaced on disk. The
//! first build of a process removes the builds of other libraries, which nothing that may still
//! build can load: the cache holds one build per source the libraries on disk were asked for.
//!
//! What parts state for it, as their `scalar` code (`MODULE::{name, ...}`, the module by
//! `module_path!()`, each name a `pub` `#[inline]` function there; `#[inline]` lets the build
//! compile it into its caller):
//! - a component: per function over the screen it names, `fn NAME(node: &Node, px: [u32; 2],
//!   screen: Screen, ARGS) -> E`, its node's Rust object first; ARGS one per input it reads, in
//!   input order: `&E` (the value at its own index) for a read at its own index, the carried
//!   value `&V` otherwise; `Option` of either for an input that need not be connected;
//! - an edge type: `at(&V, px: [u32; 2]) -> &E`, the value at a pixel, and `collect(screen,
//!   rows: [u32; 2], impl FnMut([u32; 2]) -> E) -> V`, a value written over rows.
use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use mr_core::{
    Access, ApiDecl, ApiFacts, Backend, Bind, Built, Domain, DynNode, Group, Invalid, Io, Need, Out, Plan, Reach,
    Read, Write,
};

struct Scalar;

/// What a build exports: the function, called with its bindings.
type Entry = for<'a, 'b> fn(&'a mut Group<'b>);

/// A loaded build's entry, and how it was found or made. Builds are never unloaded.
struct Loaded(Entry, Origin);

/// The items `code` (`MODULE::{a, b}`) names, as full paths, if it names `name`.
fn item(code: Option<&str>, name: &str) -> Option<String> {
    let (module, names) = code?.split_once("::{")?;
    let names = names.strip_suffix('}')?;
    names.split(',').map(str::trim).find(|n| *n == name).map(|n| format!("::{module}::{n}"))
}

/// The element function of function `f` of node `n`.
fn element(plan: &Plan, n: usize, f: usize) -> Result<String, String> {
    let decl = &plan.nodes[n].decl;
    let name = decl.functions[f].name;
    item(decl.code("scalar"), name).ok_or(format!("`{}` states no scalar element function", plan.name(n, f)))
}

/// Edge type function `name` (`at` or `collect`) of the type in `slot`.
fn port_fn(plan: &Plan, slot: usize, name: &str) -> Result<String, String> {
    let port = &plan.ports[slot];
    let code = port.code.iter().find(|(a, _)| *a == "scalar").map(|(_, c)| *c);
    item(code, name).ok_or(format!("type `{}` states no scalar `{name}`", port.ty_name))
}

/// Why function `f` of node `n` cannot be built together, if it cannot.
fn buildable(plan: &Plan, n: usize, f: usize) -> Result<(), String> {
    let node = &plan.nodes[n];
    let decl = &node.decl.functions[f];
    element(plan, n, f)?;
    if decl.domain != Domain::Screen || decl.writes_state() {
        return Err(format!("`{}` is not a function over the screen writing only outputs", plan.name(n, f)));
    }
    for r in &decl.reads {
        if let Read::Input { input, how: Access::AtOwn } = *r
            && let Some(slot) = node.bound[input]
        {
            port_fn(plan, slot, "at")?;
        }
    }
    Ok(())
}

/// The output function `f` of node `n` writes, if exactly one, written one value at its own index.
fn one_output(plan: &Plan, n: usize, f: usize) -> Result<usize, String> {
    match plan.nodes[n].decl.functions[f].writes[..] {
        [Write::Output { port, how: Out::One }] => Ok(port),
        _ => Err(format!("`{}` writes other than one value at its own index (not yet)", plan.name(n, f))),
    }
}

/// Rust source of the build of function `f` of node `n`, and what its bindings are bound to.
fn source(plan: &Plan, n: usize, f: usize) -> Result<(String, Vec<Bind>), String> {
    struct Gen<'p> {
        plan: &'p Plan,
        binds: Vec<Bind>,
        pre: String,
    }
    impl Gen<'_> {
        /// The variable holding what `b` binds, declared once.
        fn var(&mut self, b: Bind, optional: bool) -> String {
            let k = match self.binds.iter().position(|x| *x == b) {
                Some(k) => k,
                None => {
                    self.binds.push(b);
                    let k = self.binds.len() - 1;
                    let get = match (b, optional) {
                        (Bind::State(..), _) => "node",
                        (_, false) => "input",
                        (_, true) => "input_if",
                    };
                    writeln!(self.pre, "    let b{k} = g.{get}({k});").unwrap();
                    k
                }
            };
            format!("b{k}")
        }
        /// The expression giving function `f` of node `n`'s value at `px`.
        fn call(&mut self, n: usize, f: usize) -> Result<String, String> {
            buildable(self.plan, n, f)?;
            let plan = self.plan;
            let node = &plan.nodes[n];
            let decl = &node.decl.functions[f];
            let mut args = vec![self.var(Bind::State(n, 0), false), "px".into(), "screen".into()];
            for (input, port) in node.decl.inputs.iter().enumerate() {
                let Some(how) = decl.reads.iter().find_map(|r| match *r {
                    Read::Input { input: i, how } if i == input => Some(how),
                    _ => None,
                }) else {
                    continue;
                };
                let optional = port.need != Need::Always;
                let Some(slot) = node.bound[input] else {
                    args.push("None".into());
                    continue;
                };
                args.push(if plan.inline.contains(&(n, f, input)) {
                    let (p, g) = plan.writer[&slot];
                    let value = self.call(p, g)?;
                    if optional { format!("Some(&{value})") } else { format!("&{value}") }
                } else if how == Access::AtOwn {
                    let at = port_fn(plan, slot, "at")?;
                    let v = self.var(Bind::Input(slot), optional);
                    if optional { format!("{v}.map(|v| {at}(v, px))") } else { format!("{at}({v}, px)") }
                } else {
                    self.var(Bind::Input(slot), optional)
                });
            }
            Ok(format!("{}({})", element(plan, n, f)?, args.join(", ")))
        }
    }
    let port = one_output(plan, n, f)?;
    let slot = plan.nodes[n].slots[port];
    let collect = port_fn(plan, slot, "collect")?;
    let mut w = Gen { plan, binds: vec![], pre: String::new() };
    let value = w.call(n, f)?;
    w.binds.push(Bind::Output(slot));
    let out = w.binds.len() - 1;
    let text = format!(
        "// Built for `{}`.\n#[unsafe(no_mangle)]\npub fn mr_built(g: &mut ::mr_core::Group) {{\n    let (screen, rows) = (g.screen, g.rows);\n{}    let value = {collect}(screen, rows, |px| {value});\n    g.put({out}, value);\n}}\n",
        plan.name(n, f),
        w.pre
    );
    Ok((text, w.binds))
}

/// Shared libraries this process has loaded whose file name starts with `prefix`, with the
/// inode each was mapped from.
fn loaded(prefix: &str) -> Vec<(PathBuf, u64)> {
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
    let mut out: Vec<(PathBuf, u64)> = maps
        .lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let inode = w.nth(4)?.parse().ok()?;
            Some((PathBuf::from(w.next()?), inode))
        })
        .filter(|(p, _)| {
            p.file_name().and_then(|f| f.to_str()).is_some_and(|f| f.starts_with(prefix) && f.contains(".so"))
        })
        .collect();
    out.dedup();
    out
}

/// The inode of the file at `path` now.
fn inode(path: &Path) -> Result<u64, String> {
    let m = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    #[cfg(unix)]
    return Ok(std::os::unix::fs::MetadataExt::ino(&m));
    #[cfg(not(unix))]
    return Err(format!("cannot tell whether {} is the file loaded ({m:?})", path.display()));
}

/// A library this process runs: where, and the inode it was loaded from.
struct Lib {
    path: PathBuf,
    inode: u64,
}

impl Lib {
    /// Whether the file at its path is still the one loaded. A build is linked against the
    /// file there, so one built against a library replaced on disk (rebuilt while the process
    /// runs) would not fit the one loaded.
    fn unchanged(&self) -> Result<(), String> {
        match inode(&self.path)? == self.inode {
            true => Ok(()),
            false => Err(format!(
                "{} was replaced on disk since this process loaded it: a build linked against it \
                 would not fit (start the process anew to build)",
                self.path.display()
            )),
        }
    }
}

/// What a build is made with: rustc, the core and parts libraries this process runs, and
/// the directories holding the crates those were built with; and what keys its builds.
struct Toolchain {
    rustc: PathBuf,
    core: Lib,
    parts: Lib,
    deps: Vec<PathBuf>,
    /// A hash of everything a build depends on besides its source: rustc's version (`-vV`),
    /// the contents of the core and parts libraries this process runs, and their paths.
    key: u64,
}

/// The directories of the cargo target directory `profile` (`target/<profile>`) holding
/// compiled crates: `deps/`, and each unit's `build/<crate>/<hash>/out/`. Stale crates there
/// do no harm: rustc picks each by the hash its user recorded.
fn crate_dirs(profile: &Path) -> Vec<PathBuf> {
    let read = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let mut dirs = vec![profile.to_path_buf(), profile.join("deps")];
    for unit in read(&profile.join("build")).iter().flat_map(|c| read(c)) {
        dirs.push(unit.join("out"));
    }
    dirs.retain(|d| {
        read(d).iter().any(|f| f.extension().is_some_and(|x| x == "rlib" || x == "rmeta" || x == "so"))
    });
    dirs
}

fn toolchain() -> Result<&'static Toolchain, String> {
    static T: OnceLock<Result<Toolchain, String>> = OnceLock::new();
    T.get_or_init(|| {
        let one = |prefix: &str| {
            let found = loaded(prefix);
            match &found[..] {
                [(path, inode)] => Ok(Lib { path: path.clone(), inode: *inode }),
                _ => Err(format!("cannot tell which `{prefix}*` library this process runs (found {found:?})")),
            }
        };
        // std lives in <sysroot>/lib/rustlib/<target>/lib.
        let std = one("libstd-")?;
        let sysroot = std.path.ancestors().nth(5).ok_or("std is not in a sysroot")?;
        let rustc = sysroot.join("bin/rustc");
        let (core, parts) = (one("libmr_core.")?, one("libmr_parts.")?);
        let version = std::process::Command::new(&rustc)
            .arg("-vV")
            .output()
            .map_err(|e| format!("running {}: {e}", rustc.display()))?;
        let mut h = DefaultHasher::new();
        version.stdout.hash(&mut h);
        for lib in [&core, &parts] {
            lib.unchanged()?;
            lib.path.hash(&mut h);
            std::fs::read(&lib.path).map_err(|e| format!("{}: {e}", lib.path.display()))?.hash(&mut h);
            // Replaced while it was read: the contents hashed may not be the ones loaded.
            lib.unchanged()?;
        }
        let deps = crate_dirs(parts.path.parent().expect("a file"));
        Ok(Toolchain { rustc, core, parts, deps, key: h.finish() })
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// How a build was found or made, for its cost as shown.
#[derive(Clone)]
enum Origin {
    /// Already loaded in this process.
    Loaded,
    /// Loaded from the cache on disk.
    Disk(PathBuf),
    /// Compiled now (`.1`: why the file cached under its key was not used, if one was there).
    Compiled(PathBuf, Option<String>),
}

/// The name of the symbol a build exports its key under, checked when it is loaded.
const KEY_SYMBOL: &[u8] = b"mr_built_key";

/// Loads the build at `lib`, if it exports `key`.
fn load(lib: &Path, key: u64) -> Result<Entry, String> {
    // SAFETY: a library in the builds directory is made by this module (from a source it
    // wrote, against the very libraries loaded here: the key covers both, and is checked
    // before anything else is used); it exports `mr_built_key: u64` and `mr_built` of type
    // `Entry`, and is never unloaded.
    unsafe {
        let l = libloading::Library::new(lib).map_err(|e| format!("loading {}: {e}", lib.display()))?;
        let found: *const u64 = *l.get::<*const u64>(KEY_SYMBOL).map_err(|e| format!("{}: {e}", lib.display()))?;
        if *found != key {
            return Err(format!("{} holds the build of key {:016x}, not {key:016x}", lib.display(), *found));
        }
        let e: Entry = *l.get::<Entry>(b"mr_built").map_err(|e| format!("{}: {e}", lib.display()))?;
        std::mem::forget(l);
        Ok(e)
    }
}

/// Builds `text` (or finds it built) and loads it. Builds are cached on disk under a key
/// covering the source and everything else they depend on ([`Toolchain::key`]); the key is
/// built into the library and checked when it is loaded, so a cached file that is not the
/// build asked for (another key under its name, a broken file) is never used: it is
/// compiled again in its place.
fn build_and_load(text: &str) -> Result<(Entry, Origin), String> {
    static LOADED: Mutex<Option<HashMap<u64, Entry>>> = Mutex::new(None);
    let t = toolchain()?;
    let mut h = DefaultHasher::new();
    t.key.hash(&mut h);
    text.hash(&mut h);
    let key = h.finish();
    if let Some(e) = LOADED.lock().unwrap().get_or_insert_default().get(&key) {
        return Ok((*e, Origin::Loaded));
    }
    t.core.unchanged()?;
    t.parts.unchanged()?;
    let root = t.parts.path.parent().expect("a file").join("mr-builds");
    let dir = root.join(format!("{:016x}", t.key));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    static PRUNED: std::sync::Once = std::sync::Once::new();
    PRUNED.call_once(|| prune(&root, &dir));
    let lib = dir.join(format!("mr_built_{key:016x}.so"));
    let cached = match lib.is_file() {
        true => Some(load(&lib, key)),
        false => None,
    };
    let (entry, origin) = match cached {
        Some(Ok(entry)) => (entry, Origin::Disk(lib)),
        not => {
            let why = not.map(|r| r.map(|_| ()).expect_err("not loaded"));
            compile(t, text, &dir, &lib, key)?;
            (load(&lib, key)?, Origin::Compiled(lib, why))
        }
    };
    LOADED.lock().unwrap().get_or_insert_default().insert(key, entry);
    Ok((entry, origin))
}

/// Removes from the cache `root` everything but `kept`, the builds of this process's
/// libraries: a build against other libraries can be loaded by no process that may still
/// build (the libraries on disk are this process's, checked before every build), so the
/// cache holds only what can be used. A file that cannot be removed stays.
fn prune(root: &Path, kept: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path != kept {
            let _ = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        }
    }
}

/// Compiles `text` into `lib`, exporting `key` (through a file of its own, renamed into place
/// when done, so builds running at once never see each other's halves).
fn compile(t: &Toolchain, text: &str, dir: &Path, lib: &Path, key: u64) -> Result<(), String> {
    let tag = format!("{key:016x}.{}.{:?}", std::process::id(), std::thread::current().id()).replace(['(', ')'], "");
    let src = dir.join(format!("mr_built_{tag}.rs"));
    let tmp = dir.join(format!("mr_built_{tag}.so.part"));
    let full = format!("{text}\n#[unsafe(no_mangle)]\npub static mr_built_key: u64 = 0x{key:016x};\n");
    std::fs::write(&src, &full).map_err(|e| format!("{}: {e}", src.display()))?;
    let mut cmd = std::process::Command::new(&t.rustc);
    cmd.args(["--edition", "2024", "--crate-type", "cdylib", "--crate-name", "mr_built", "-C", "opt-level=3"])
        .args(["-C", "prefer-dynamic", "-C", "debuginfo=0", "-A", "non_upper_case_globals"]);
    for d in &t.deps {
        cmd.arg("-L").arg(format!("dependency={}", d.display()));
    }
    cmd.arg("--extern")
        .arg(format!("mr_core={}", t.core.path.display()))
        .arg("--extern")
        .arg(format!("mr_parts={}", t.parts.path.display()))
        .arg("-o")
        .arg(&tmp)
        .arg(&src);
    let out = cmd.output().map_err(|e| format!("running {}: {e}", t.rustc.display()))?;
    let _ = std::fs::remove_file(&src);
    if !out.status.success() {
        let _ = std::fs::remove_file(&tmp);
        let err = String::from_utf8_lossy(&out.stderr);
        let head: String = err.lines().take(30).collect::<Vec<_>>().join("\n");
        return Err(format!("rustc failed on the build:\n{head}\n--- source ---\n{text}"));
    }
    std::fs::rename(&tmp, lib).map_err(|e| format!("{}: {e}", lib.display()))
}

impl Backend for Scalar {
    fn call(&self, node: &mut dyn DynNode, f: usize, io: &mut Io) {
        node.call(f, io);
    }
    fn can_fuse(&self, plan: &Plan, (n, f): (usize, usize), (p, g): (usize, usize)) -> Result<(), String> {
        buildable(plan, n, f)?;
        buildable(plan, p, g)?;
        let port = one_output(plan, n, f)?;
        port_fn(plan, plan.nodes[n].slots[port], "collect").map(|_| ())
    }
    fn build(&self, plan: &Plan, n: usize, f: usize) -> Result<(Built, Vec<Bind>), Invalid> {
        let fail = |reason: String| Invalid { at: plan.name(n, f), reason };
        let (text, binds) = source(plan, n, f).map_err(fail)?;
        let (entry, origin) = build_and_load(&text).map_err(fail)?;
        Ok((Box::new(Loaded(entry, origin)), binds))
    }
    fn build_note(&self, built: &Built) -> String {
        let Loaded(_, origin) = built.downcast_ref().expect("built by this back end");
        match origin {
            Origin::Loaded => "already loaded in this process".into(),
            Origin::Disk(lib) => format!("loaded from the cache ({})", lib.display()),
            Origin::Compiled(lib, None) => format!("compiled by rustc ({})", lib.display()),
            Origin::Compiled(lib, Some(why)) => {
                format!("compiled by rustc ({}), the file cached under its key unusable: {why}", lib.display())
            }
        }
    }
    fn bakes_knobs(&self, _: &Plan, _: usize) -> bool {
        // Knobs live in the node objects the build is called with.
        false
    }
    fn call_built(&self, built: &Built, group: &mut Group) {
        let Loaded(entry, _) = built.downcast_ref().expect("built by this back end");
        entry(group);
    }
}

pub fn api() -> ApiDecl {
    ApiDecl {
        facts: ApiFacts {
            native: true,
            allocates: true,
            // Functions with fused reads are built together (module doc); the rest are called
            // as each node's own Rust object.
            fuses: true,
        },
        reaches: || {
            vec![Reach {
                device: "cpu",
                host: true,
            }]
        },
        open: |_| Ok(Box::new(Scalar)),
    }
}
