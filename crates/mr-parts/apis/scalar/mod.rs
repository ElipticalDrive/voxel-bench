//! Scalar Rust on the host's processor: the component's own Rust object is its code, values
//! are Rust values, open functions are trait objects called at run time.
//!
//! Code compiled together. A function whose reads are fused is built: Rust source calling the
//! components' own element functions, written for the group and compiled by `rustc` (the one
//! whose std this process runs) into a library linked against the very `mr_core` and `mr_parts`
//! libraries the process has loaded, then loaded into it. Built once per source, kept next to
//! those libraries (`mr-builds/`).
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

/// A loaded build's entry. Builds are never unloaded.
struct Loaded(Entry);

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

/// Paths of shared libraries this process has loaded whose file name starts with `prefix`.
fn loaded(prefix: &str) -> Vec<PathBuf> {
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
    let mut out: Vec<PathBuf> = maps
        .lines()
        .filter_map(|l| l.split_whitespace().nth(5))
        .map(PathBuf::from)
        .filter(|p| p.file_name().and_then(|f| f.to_str()).is_some_and(|f| f.starts_with(prefix) && f.contains(".so")))
        .collect();
    out.dedup();
    out
}

/// What a build is made with: rustc, the core and parts libraries this process runs, and
/// the directories holding the crates those were built with.
struct Toolchain {
    rustc: PathBuf,
    core: PathBuf,
    parts: PathBuf,
    deps: Vec<PathBuf>,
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
                [p] => Ok(p.clone()),
                _ => Err(format!("cannot tell which `{prefix}*` library this process runs (found {found:?})")),
            }
        };
        // std lives in <sysroot>/lib/rustlib/<target>/lib.
        let std = one("libstd-")?;
        let sysroot = std.ancestors().nth(5).ok_or("std is not in a sysroot")?;
        let parts = one("libmr_parts.")?;
        let deps = crate_dirs(parts.parent().expect("a file"));
        Ok(Toolchain { rustc: sysroot.join("bin/rustc"), core: one("libmr_core.")?, parts, deps })
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// Builds `text` (or finds it built) and loads it.
fn build_and_load(text: &str) -> Result<Entry, String> {
    static LOADED: Mutex<Option<HashMap<u64, Entry>>> = Mutex::new(None);
    let t = toolchain()?;
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    for p in [&t.rustc, &t.core, &t.parts] {
        p.hash(&mut h);
        let m = std::fs::metadata(p).map_err(|e| format!("{}: {e}", p.display()))?;
        (m.len(), m.modified().ok()).hash(&mut h);
    }
    let key = h.finish();
    if let Some(e) = LOADED.lock().unwrap().get_or_insert_default().get(&key) {
        return Ok(*e);
    }
    let dir = t.parts.parent().expect("a file").join("mr-builds");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let lib = dir.join(format!("mr_built_{key:016x}.so"));
    if !lib.is_file() {
        compile(t, text, &dir, &lib, key)?;
    }
    // SAFETY: the library is built by this module from the source above, against the very
    // libraries loaded here, and exports `mr_built` of type `Entry`; it is never unloaded.
    let entry = unsafe {
        let l = libloading::Library::new(&lib).map_err(|e| format!("loading {}: {e}", lib.display()))?;
        let e: Entry = *l.get::<Entry>(b"mr_built").map_err(|e| format!("{}: {e}", lib.display()))?;
        std::mem::forget(l);
        e
    };
    LOADED.lock().unwrap().get_or_insert_default().insert(key, entry);
    Ok(entry)
}

/// Compiles `text` into `lib` (through a file of its own, renamed into place when done, so
/// builds running at once never see each other's halves).
fn compile(t: &Toolchain, text: &str, dir: &Path, lib: &Path, key: u64) -> Result<(), String> {
    let tag = format!("{key:016x}.{}.{:?}", std::process::id(), std::thread::current().id()).replace(['(', ')'], "");
    let src = dir.join(format!("mr_built_{tag}.rs"));
    let tmp = dir.join(format!("mr_built_{tag}.so.part"));
    std::fs::write(&src, text).map_err(|e| format!("{}: {e}", src.display()))?;
    let mut cmd = std::process::Command::new(&t.rustc);
    cmd.args(["--edition", "2024", "--crate-type", "cdylib", "--crate-name", "mr_built", "-C", "opt-level=3"])
        .args(["-C", "prefer-dynamic", "-C", "debuginfo=0"]);
    for d in &t.deps {
        cmd.arg("-L").arg(format!("dependency={}", d.display()));
    }
    cmd.arg("--extern")
        .arg(format!("mr_core={}", t.core.display()))
        .arg("--extern")
        .arg(format!("mr_parts={}", t.parts.display()))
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
        let entry = build_and_load(&text).map_err(fail)?;
        Ok((Box::new(Loaded(entry)), binds))
    }
    fn bakes_knobs(&self, _: &Plan, _: usize) -> bool {
        // Knobs live in the node objects the build is called with.
        false
    }
    fn call_built(&self, built: &Built, group: &mut Group) {
        let Loaded(entry) = built.downcast_ref().expect("built by this back end");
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
