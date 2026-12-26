//! Builds on demand, cached and checked. Every build made for a program (at compilation, in
//! the background, for a knob change) is listed with what it cost; a knob change builds only
//! the code holding the knob's value, of a fused form still being built in the background or
//! checked before it runs too. Native builds are cached on disk under a key covering their
//! source and everything they are made with, built into them and checked on loading: a cached
//! file that is not the build asked for (broken, or holding another key) is never loaded but
//! compiled again, and once a library the process runs is
//! replaced on disk nothing is built against it; builds of other libraries are removed.
//! Builds for the machine and builds for any machine of its architecture are kept apart, both
//! giving the unfused structure's outputs; under a small size limit the least recently used
//! builds are removed, never one the process loaded, over all APIs' caches as one (a second
//! API planted here keeps builds too); each kept build is listed with what it is of and can
//! be removed alone, an unknown key removing nothing and a loaded build refused; cleared, the
//! cache is empty and the next run builds anew. The cache is seen across processes: the test
//! runs itself as a child process for each step. Names no component and no API of the parts.
use mr_testing::{built, frame, placed, structure};
use mr_parts::{Fed, planted};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use mr_core::{
    Access, ApiDecl, ApiFacts, BuildWhen, Builds, Cache, BuiltStructure, Component, Domain, DynNode, FnDecl, Io, BUILDS_LIMIT, Kept,
    KeptFile, KnobDecl, Library, Options, Out, Port, Program, Read, Write, remove_kept,
};

const SCREEN: [u32; 2] = [64, 48];
/// The CPU structure whose fused build the cache is tested with, and one on the GPU.
const CPU: &str = "spine";
const GPU: &str = "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu";
/// The spine lit, for a knob its shaders hold.
const LIT: &str = "spine-lit view.occlusion=1 cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu share.place=gpu openness.place=gpu shade.place=gpu";
/// Set in a child process: what it is to do.
const CHILD: &str = "MR_BUILDS_CHILD";

/// Set in a child process whose library holds the planted API too.
const PLANTED: &str = "MR_BUILDS_PLANTED";
/// Where the planted API keeps its builds, a file each, named by its key.
const PLANTED_AT: &str = concat!(env!("CARGO_TARGET_TMPDIR"), "/builds-planted");
/// The planted build its API refuses to remove, as one loaded.
const HELD: &str = "held";

fn planted_list() -> Result<Kept, String> {
    let files = fs::read_dir(PLANTED_AT)
        .into_iter()
        .flatten()
        .map(|e| {
            let e = e.unwrap();
            let m = e.metadata().unwrap();
            let key = e.file_name().into_string().unwrap();
            KeptFile { of: "planted".into(), key, bytes: m.len(), used: m.modified().unwrap() }
        })
        .collect();
    Ok(Kept { at: PLANTED_AT.into(), files })
}

fn planted_remove(key: &str) -> Result<(), String> {
    if key == HELD {
        return Err("held".into());
    }
    fs::remove_file(Path::new(PLANTED_AT).join(key)).map_err(|e| e.to_string())
}

fn planted_clear() -> Result<Kept, String> {
    let kept = planted_list()?;
    fs::remove_dir_all(PLANTED_AT).map_err(|e| e.to_string())?;
    Ok(kept)
}

/// An API that runs on no device and keeps builds.
fn planted_api() -> (&'static str, ApiDecl) {
    let api = ApiDecl {
        facts: ApiFacts { native: false, shader: false, allocates: false, fuses: false, ties: &[], repeats: &[], band: u32::MAX },
        reaches: Vec::new,
        open: mr_core::opener(|_| Err("planted: runs nowhere".into())),
        cache: Cache::Kept { list: planted_list, remove: planted_remove, clear: planted_clear },
        forms: &[],
        combines: &[],
    };
    ("planted", api)
}

/// The parts' library, with the planted API where [`PLANTED`] is set.
fn library() -> Library {
    let mut library = mr_parts::library();
    if std::env::var_os(PLANTED).is_some() {
        library.apis_mut().push(planted_api());
    }
    library
}

fn compile(structure: &BuiltStructure, options: Options) -> Result<Fed, String> {
    Program::compile_with(structure, &library(), options).map(mr_testing::fed).map_err(|e| format!("{e:?}"))
}

fn options(fuse: bool, builds: Builds) -> Options {
    Options { fuse, builds, ..Options::default() }
}

fn every_build_is_listed_with_its_cost() {
    // In the background: listed once taken in, the fused form's builds among them.
    let mut p = compile(&structure(CPU), options(true, Builds::Background)).unwrap();
    frame(&mut p, SCREEN).unwrap();
    p.finish_builds();
    frame(&mut p, SCREEN).unwrap();
    let background: Vec<_> = p.builds().iter().filter(|b| b.when == BuildWhen::Background).collect();
    assert!(!background.is_empty(), "no background build listed: {:?}", p.builds());
    for b in p.builds() {
        assert!(b.how.is_ok() && b.seconds >= 0.0, "{b}");
    }
    // Waited for: the same functions built at compilation, none in the background; built
    // once in this process, found loaded.
    let p = compile(&structure(CPU), options(true, Builds::Wait)).unwrap();
    for b in &background {
        let at = p.builds().iter().find(|c| c.function == b.function).expect("built at compilation");
        assert_eq!((at.when, at.api), (BuildWhen::Compile, b.api), "{at}");
        assert!(at.how.as_ref().unwrap().contains("already loaded"), "{at}");
    }
    assert!(p.builds().iter().all(|b| b.when == BuildWhen::Compile));
    // Unfused on a native API: nothing to build.
    let p = compile(&structure(CPU), options(false, Builds::Wait)).unwrap();
    assert!(p.builds().is_empty(), "{:?}", p.builds());

    // An API that is not native builds every function at compilation, and code holding a
    // knob's value again when it changes.
    let Ok(mut p) = compile(&structure(LIT), options(false, Builds::Wait)) else {
        eprintln!("{GPU} does not compile here (no GPU?): skipped");
        return;
    };
    let at_compile = p.builds().len();
    assert!(at_compile > 0 && p.builds().iter().all(|b| b.when == BuildWhen::Compile && b.how.is_ok()));
    p.set_knob("openness", "reach", 4.0).unwrap();
    let knob: Vec<_> = p.builds()[at_compile..].iter().collect();
    assert!(!knob.is_empty() && knob.iter().all(|b| b.when == BuildWhen::Knob && b.how.is_ok()), "{knob:?}");
    frame(&mut p, SCREEN).unwrap();
}

/// A planted part running on the API of text alone.
fn text_part(inputs: Vec<Port>, output: Port, f: FnDecl, code: &'static str) -> Component {
    struct Never;
    impl DynNode for Never {
        fn call(&mut self, _: usize, _: &mut Io) {
            unreachable!("runs on the device")
        }
    }
    let text = apis().1;
    let knobs = match code.contains("$knob.add") {
        true => vec![KnobDecl { name: "add", doc: "what it adds", ..KnobDecl::NONE }],
        false => vec![],
    };
    let (outputs, functions, code) = (vec![output], vec![FnDecl { apis: vec![text], ..f }], vec![(text, code)]);
    Component { inputs, outputs, knobs, functions, code, ..Component::new("A planted part.", mr_core::node_maker(|_| Box::new(Never))) }
}

fn apis() -> (&'static str, &'static str) {
    planted::apis(&mr_parts::library())
}

/// The library with parts whose code holds their knob `add`: `gives`, an open function giving
/// `k + add`; `adds`, over the frame its input plus `add`; and `asks`, over the frame what
/// `gives` gives at 5, with no knob of its own.
fn adding() -> Library {
    let list = |name| planted::list(name, apis());
    let table = Port::of::<planted::once::Value>;
    let over = |name, reads: &[usize]| planted::over_frame(name, reads, apis());
    let gives = move || {
        let f = FnDecl { writes: vec![Write::Output { port: 0, how: Out::Callable }], ..FnDecl::new("table", Domain::Open) };
        text_part(vec![], table("table"), f, "fn $self.table.pick(k: u32) -> u32 { return k + u32($knob.add); }")
    };
    let asks = move || {
        let f = FnDecl { reads: vec![Read::Input { input: 1, how: Access::Calls }], ..over("ask", &[]) };
        let code = "fn $self.ask(px: vec2<u32>, extent: vec2<u32>) -> u32 { return $table.pick(5u); }";
        text_part(vec![list("size"), table("table")], list("out"), f, code)
    };
    let adds = move || {
        let code = "fn $self.sum(px: vec2<u32>, extent: vec2<u32>, x: u32) -> u32 { return x + u32($knob.add); }";
        text_part(vec![list("size"), list("x")], list("out"), over("sum", &[1]), code)
    };
    let mut lib = mr_parts::library();
    lib.components_mut().extend([
        ("size", mr_core::component_maker(|| planted::size(&SCREEN, apis()))),
        ("gives", mr_core::component_maker(gives)),
        ("asks", mr_core::component_maker(asks)),
        ("adds", mr_core::component_maker(adds)),
    ]);
    lib
}

/// A knob changed while the program runs builds again only the functions whose code holds its
/// value: the node's own, one its writer's code is fused into, one calling its open function;
/// the others on the same device stay as built.
fn a_knob_builds_only_the_code_holding_it() {
    let g = built(|s| {
        let gpu = Some(s.unit(&["gpu"]));
        let size = s.node("size").named("size");
        let on = |component: &str, name: &str| placed(s.node(component).named(name), gpu);
        let ask = on("asks", "ask");
        ask.read("size", size.out("size"));
        ask.read("table", on("gives", "table").out("table"));
        let sum = |name: &str| {
            let n = on("adds", name);
            n.read("size", size.out("size"));
            n
        };
        let (first, second, apart) = (sum("first"), sum("second"), sum("apart"));
        first.read("x", ask.out("out")).apart();
        second.read("x", first.out("out")).fuse();
        apart.read("x", ask.out("out")).apart();
        s.output(second.out("out")).named("fused");
        s.output(apart.out("out")).named("apart");
    });
    // No checks, whose dynamic forms are builds of their own.
    let options = Options { swap_checks: 0, ..options(true, Builds::Wait) };
    let Some(mut p) = mr_testing::made(&g, &adding(), options) else {
        eprintln!("no device: skipped");
        return;
    };
    let gives = |fused: u32, apart: u32, p: &mut Program| {
        let words = mr_testing::stored_words(p);
        assert!(words["fused"].iter().all(|&w| w == fused) && words["apart"].iter().all(|&w| w == apart), "{words:?}");
    };
    gives(5, 5, &mut p);
    for (node, holding, fused, apart) in [("apart", "apart", 5, 15), ("first", "second", 15, 15), ("second", "second", 25, 15), ("table", "ask", 35, 25)] {
        let before = p.builds().len();
        p.set_knob(node, "add", 10.0).unwrap();
        let built: Vec<&str> = p.builds()[before..].iter().map(|b| b.function.split('.').next().unwrap()).collect();
        assert_eq!(built, [holding], "built for the knob of `{node}`");
        gives(fused, apart, &mut p);
    }
}

/// A knob changed while the fused form is being built in the background, or checked before it
/// replaces the dynamic one, begins again only the builds of that form whose code holds the
/// knob's value: `second`, which `first` is fused into, and not `fourth`, built once.
fn a_knob_changed_before_the_fused_form_runs_builds_again_only_the_code_holding_it() {
    let g = built(|s| {
        let gpu = Some(s.unit(&["gpu"]));
        let size = s.node("size").named("size");
        let on = |component: &str, name: &str| placed(s.node(component).named(name), gpu);
        let ask = on("asks", "ask");
        ask.read("size", size.out("size"));
        ask.read("table", on("gives", "table").out("table"));
        let sum = |name: &str| {
            let n = on("adds", name);
            n.read("size", size.out("size"));
            n
        };
        let (first, second, third, fourth) = (sum("first"), sum("second"), sum("third"), sum("fourth"));
        first.read("x", ask.out("out")).apart();
        second.read("x", first.out("out")).fuse();
        third.read("x", ask.out("out")).apart();
        fourth.read("x", third.out("out")).fuse();
        s.output(second.out("out")).named("one");
        s.output(fourth.out("out")).named("other");
    });
    // Changed while it is built, with no check and with one to come; and while it is checked.
    for (checks, checked) in [(0, false), (1, false), (1, true)] {
        let options = Options { swap_checks: checks, ..options(true, Builds::Background) };
        let Some(mut p) = mr_testing::made(&g, &adding(), options) else {
            eprintln!("no device: skipped");
            return;
        };
        if checked {
            p.finish_builds();
        }
        p.set_knob("first", "add", 10.0).unwrap();
        p.finish_builds();
        let apart = |node: &str| {
            let of = |b: &&mr_core::BuildCost| b.when == BuildWhen::Background && b.function.split('.').next() == Some(node);
            p.builds().iter().filter(of).count()
        };
        assert_eq!((apart("second"), apart("fourth")), (2, 1), "{checks} checks, checked: {checked}: {:?}", p.builds());
        for _ in 0..=checks {
            let words = mr_testing::stored_words(&mut p);
            assert!(words["one"].iter().all(|&w| w == 15) && words["other"].iter().all(|&w| w == 5), "{words:?}");
        }
        assert!(p.building().is_empty() && p.build_failures().is_empty(), "{:?} {:?}", p.building(), p.build_failures());
    }
}

/// Runs this test as a child process doing `what`; returns what it printed.
fn child(what: &str) -> String {
    child_limited(what, None)
}

/// [`child`] with the kept builds' size limit set to `limit` bytes, or left at its default.
fn child_limited(what: &str, limit: Option<u64>) -> String {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", mr_testing::test_name(module_path!(), "builds_listed_cached_and_checked").as_str(), "--nocapture", "--test-threads=1"])
        .env(CHILD, what)
        .env_remove(BUILDS_LIMIT)
        .env_remove(PLANTED);
    // A limited child's library holds the planted API too.
    if let Some(limit) = limit {
        command.env(BUILDS_LIMIT, limit.to_string()).env(PLANTED, "1");
    }
    let out = command.output().unwrap();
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

/// In a child: compiles the CPU structure fused, waiting for its builds, prints each build's note
/// and checks its frames against the structure unfused.
fn child_builds(for_machine: bool) {
    let mut fused = compile(&structure(CPU), Options { for_machine, ..options(true, Builds::Wait) }).unwrap();
    for b in fused.builds() {
        println!("BUILD {}", b.how.as_ref().unwrap());
    }
    let mut plain = compile(&structure(CPU), options(false, Builds::Wait)).unwrap();
    for _ in 0..3 {
        let (a, b) = (frame(&mut fused, SCREEN).unwrap(), frame(&mut plain, SCREEN).unwrap());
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
/// on disk by a copy, then asks for a build not loaded yet (the structure with its built node
/// renamed, so its source differs): refused, while the structure runs unfused.
fn child_replaced() {
    let first = compile(&structure(CPU), options(true, Builds::Wait)).unwrap();
    let node = first.builds()[0].function.split('.').next().unwrap().to_string();
    let [parts] = &mapped("libmr_parts.")[..] else { panic!("which library of parts?") };
    replace_by_copy(parts);
    let mut renamed = structure(CPU);
    let new = format!("{node}_renamed");
    let ends = renamed.edges.iter_mut().flat_map(|e| [&mut e.from, &mut e.to]);
    for end in ends.chain(renamed.outputs.iter_mut().map(|o| &mut o.1)).filter(|e| e.node == node) {
        end.node = new.clone();
    }
    mr_testing::node_mut(&mut renamed, &node).id = new;
    let Err(refused) = compile(&renamed, options(true, Builds::Wait)) else {
        panic!("built against a replaced library")
    };
    assert!(refused.contains("replaced on disk"), "{refused}");
    let mut p = compile(&renamed, options(true, Builds::Background)).unwrap();
    frame(&mut p, SCREEN).unwrap();
    p.finish_builds();
    frame(&mut p, SCREEN).unwrap();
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
        Ok("builds") => return child_builds(true),
        Ok("baseline") => return child_builds(false),
        Ok("replaced") => return child_replaced(),
        _ => {}
    }
    every_build_is_listed_with_its_cost();
    a_knob_builds_only_the_code_holding_it();
    a_knob_changed_before_the_fused_form_runs_builds_again_only_the_code_holding_it();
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
    assert!(!first.is_empty(), "the structure made no build: {out}");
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
    builds_for_any_machine_are_kept_apart(&lib);
    the_cache_stays_under_its_limit_and_is_cleared(&lib);
    // A library the process runs replaced on disk: nothing built against it.
    let out = child("replaced");
    assert!(out.contains("REFUSED"), "{out}");
}

/// The builds a child's notes name, sorted.
fn paths(out: &str) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = notes(out).iter().map(|n| cached(n)).collect();
    all.sort();
    all
}

/// The option off: builds under other keys than those for the machine (`lib` one of them),
/// cached like them, their outputs the unfused structure's too (checked in the child).
fn builds_for_any_machine_are_kept_apart(lib: &Path) {
    let machine = paths(&child("builds"));
    let out = child("baseline");
    let baseline = paths(&out);
    assert_eq!(baseline.len(), machine.len(), "{out}");
    assert!(machine.iter().any(|p| p == lib));
    assert!(baseline.iter().all(|p| !machine.contains(p) && p.is_file()), "{baseline:?} {machine:?}");
    let out = child("baseline");
    assert!(notes(&out).iter().all(|n| n.contains("loaded from the cache")), "{out}");
    assert_eq!(paths(&out), baseline);
}

fn age(path: &Path, seconds: u64) {
    let then = SystemTime::now() - Duration::from_secs(seconds);
    fs::File::options().append(true).open(path).unwrap().set_modified(then).unwrap();
}

fn used(path: &Path) -> SystemTime {
    fs::metadata(path).unwrap().modified().unwrap()
}

/// What each API that keeps builds says it keeps, after `clear` if given.
fn kept(clear: bool) -> Vec<Kept> {
    mr_parts::library()
        .apis()
        .iter()
        .filter_map(|(_, api)| match api.cache {
            Cache::None(_) => None,
            Cache::Kept { list, clear: remove_all, .. } => {
                if clear {
                    remove_all().unwrap();
                }
                Some(list().unwrap())
            }
        })
        .collect()
}

/// Every finished build under the cache `root`.
fn files(root: &Path) -> Vec<PathBuf> {
    let read = |d: &Path| fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).collect::<Vec<_>>();
    let mut all: Vec<PathBuf> =
        read(root).iter().flat_map(|d| read(d)).filter(|p| p.extension().is_some_and(|x| x == "so")).collect();
    all.sort();
    all
}

fn the_cache_stays_under_its_limit_and_is_cleared(lib: &Path) {
    let dir = lib.parent().unwrap();
    let root = dir.parent().unwrap();
    // Being asked for marks a build as used.
    age(lib, 3600);
    let before = used(lib);
    child("builds");
    assert!(used(lib) > before + Duration::from_secs(1800), "a loaded build not marked as used");
    single_builds_are_listed_and_removed(lib);
    // Builds nobody asked for in years (of 1 MB each), of two APIs, their ages interleaved,
    // the oldest of all refusing removal, and a limit with room for all but two of them:
    // adding a build removes the two least recently used of all that can be removed.
    let fake = |at: &Path, days: u64| {
        fs::File::create(at).unwrap().set_len(1_000_000).unwrap();
        age(at, days * 86_400);
    };
    let (older, newer) = (dir.join("mr_built_00000000000000a1.so"), dir.join("mr_built_00000000000000a2.so"));
    let other = Path::new(PLANTED_AT);
    let _ = fs::remove_dir_all(other);
    fs::create_dir_all(other).unwrap();
    let (held, first, third) = (other.join(HELD), other.join("first"), other.join("third"));
    for (path, days) in [(&held, 5000), (&first, 4000), (&older, 3000), (&third, 2000), (&newer, 1000)] {
        fake(path, days);
    }
    let all = files(root);
    let size: u64 = all.iter().map(|p| fs::metadata(p).unwrap().len()).sum();
    let listed = kept(false);
    assert_eq!(listed.iter().map(|k| (k.files.len(), k.bytes())).collect::<Vec<_>>(), [(all.len(), size)], "{listed:?}");
    fs::remove_file(lib).unwrap();
    let out = child_limited("builds", Some(size + 3_000_000 - 1_500_000));
    assert!(notes(&out).iter().any(|n| n.contains("compiled by rustc")), "{out}");
    assert!(!first.exists() && !older.exists(), "the least recently used builds of both kept over the limit");
    assert!(held.is_file() && third.is_file() && newer.is_file() && lib.is_file());
    assert_eq!(files(root).len(), all.len() - 1, "more removed than the limit asks");
    // A limit nothing fits under: adding a build removes every one of either API that the
    // process has not loaded and that is not held.
    fs::remove_file(lib).unwrap();
    let out = child_limited("builds", Some(1));
    let loaded = paths(&out);
    assert!(loaded.iter().any(|p| p == lib));
    let left = files(root);
    assert!(left.contains(&lib.to_path_buf()) && left.iter().all(|p| loaded.contains(p)), "{left:?} {loaded:?}");
    assert!(held.is_file() && !third.exists());
    planted_clear().unwrap();
    // Cleared: nothing kept, and the next run builds anew.
    assert!(kept(false).iter().all(|k| !k.files.is_empty()));
    let cleared = kept(true);
    assert!(!cleared.is_empty() && cleared.iter().all(|k| k.files.is_empty()), "{cleared:?}");
    assert!(!root.exists());
    let out = child("builds");
    assert!(notes(&out).iter().all(|n| n.contains("compiled by rustc") && !n.contains("unusable")), "{out}");
    assert!(lib.is_file());
}

/// Every kept build is listed under a key with what it is of; the keys given remove those
/// builds alone; an unknown key removes nothing; a build this process loaded (`lib`, by the
/// first step) is refused.
fn single_builds_are_listed_and_removed(lib: &Path) {
    let caches: Vec<(&str, Cache)> = mr_parts::library().apis().iter().map(|(name, api)| (*name, api.cache)).collect();
    // Every build of every API that keeps some: the key to type, and the build.
    let listed = || -> Vec<(String, KeptFile)> {
        caches
            .iter()
            .filter_map(|(name, cache)| match cache {
                Cache::None(_) => None,
                Cache::Kept { list, .. } => Some((name, list().unwrap())),
            })
            .flat_map(|(name, k)| k.files.into_iter().map(move |b| (format!("{name}/{}", b.key), b)))
            .collect()
    };
    let keys = || {
        let mut all: Vec<String> = listed().into_iter().map(|(k, _)| k).collect();
        all.sort();
        all
    };
    // The key of the build at `path`, which its file name ends with.
    let key = |path: &Path| {
        let stem = path.file_stem().unwrap().to_str().unwrap();
        let found: Vec<String> = listed().into_iter().filter(|(_, b)| stem.ends_with(&b.key)).map(|(k, _)| k).collect();
        let [key] = &found[..] else { panic!("{stem} listed once, found {found:?}") };
        key.clone()
    };
    let program = compile(&structure(CPU), options(true, Builds::Wait)).unwrap();
    let name = lib.file_name().unwrap().to_str().unwrap();
    let build = program.builds().iter().find(|b| b.how.as_ref().unwrap().contains("already loaded"));
    assert!(build.is_some(), "this process has loaded no build");
    let loaded = key(lib);
    let (_, shown) = listed().into_iter().find(|(k, _)| *k == loaded).unwrap();
    assert!(program.builds().iter().any(|b| shown.of.contains(&b.function)), "{name} is of {}", shown.of);
    assert_eq!(shown.bytes, fs::metadata(lib).unwrap().len());

    let dir = lib.parent().unwrap();
    let (a, b) = (dir.join("mr_built_00000000000000b1.so"), dir.join("mr_built_00000000000000b2.so"));
    fs::write(&a, b"one").unwrap();
    fs::write(&b, b"two!").unwrap();
    let before = keys();
    let (a_key, b_key) = (key(&a), key(&b));
    // Unknown keys (of no build, of no API) beside a known one: all said, nothing removed.
    let (api, _) = a_key.split_once('/').unwrap();
    let unknown = [format!("{api}/ffff"), "nothing/ffff".to_string()];
    let Err(said) = remove_kept(&caches, &[&a_key, &unknown[0], &unknown[1]]) else { panic!("removed an unknown key") };
    assert!(unknown.iter().all(|k| said.contains(k.as_str())) && !said.contains(&a_key), "{said}");
    assert_eq!(keys(), before);
    // A loaded build is refused with the reason; the other named with it goes, and it alone.
    let done = remove_kept(&caches, &[&loaded, &a_key]).unwrap();
    let [(first, _, refused), (second, 3, Ok(()))] = &done[..] else { panic!("{done:?}") };
    assert_eq!((first, second), (&loaded, &a_key));
    assert!(refused.as_ref().is_err_and(|e| e.contains("this process has loaded it")), "{done:?}");
    assert!(!a.exists() && b.is_file() && lib.is_file());
    assert_eq!(keys(), before.iter().filter(|k| **k != a_key).cloned().collect::<Vec<_>>());
    let done = remove_kept(&caches, &[&b_key]).unwrap();
    assert!(matches!(done[..], [(_, 4, Ok(()))]) && !b.exists(), "{done:?}");
}

