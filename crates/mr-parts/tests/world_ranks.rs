//! The work of each walk of a volume on each world: calls of the volume per ray. Every walk
//! (a component reading a voxel volume and giving a ray query) over every storage (reading
//! world changes and giving a voxel volume) renders the hits of one camera on every world, the
//! storage's volume led through a planted pass-through that counts each call of it (its port
//! the storage's own, so it offers what the storage offers and the walk picks the same code).
//! Printed: a table world x walk and storage (calls per ray; storages giving a walk the same
//! counts on every world in one row), the share of calls that were `empty` answering yes, and
//! for each world the pairs of rows whose order differs from the tests' world's. Long: ignored
//! by default (`cargo test --test world_ranks -- --ignored --nocapture`).
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use mr_core::{Access, Component, Cursor, Domain, DynNode, FnDecl, Graph, Io, Library, Options};
use mr_core::{Out, Port, Program, Read, Stored, Write};
use mr_parts::edges::{ray_query, voxel_volume::{self, VoxelVolume}, world_changes};

/// The camera's grid: one ray per pixel.
const SCREEN: [u32; 2] = [64, 40];
/// The world every ranking is compared with.
const BASE: &str = "test_world";

/// Calls of a volume, by function.
#[derive(Default)]
struct Counts {
    bounds: AtomicU64,
    material: AtomicU64,
    empty: AtomicU64,
    empty_yes: AtomicU64,
}

impl Counts {
    fn reset(&self) {
        for c in [&self.bounds, &self.material, &self.empty, &self.empty_yes] {
            c.store(0, Ordering::SeqCst);
        }
    }

    /// Every call, the calls of `empty`, those answering yes.
    fn read(&self) -> (u64, u64, u64) {
        let get = |c: &AtomicU64| c.load(Ordering::SeqCst);
        let empty = get(&self.empty);
        (get(&self.bounds) + get(&self.material) + empty, empty, get(&self.empty_yes))
    }
}

/// A volume whose every call is counted, then asked of the volume it holds.
struct Counted(voxel_volume::Value, Arc<Counts>);

impl Counted {
    fn tick(c: &AtomicU64) {
        c.fetch_add(1, Ordering::Relaxed);
    }

    fn emptied(&self, yes: bool) -> bool {
        Counted::tick(&self.1.empty);
        if yes {
            Counted::tick(&self.1.empty_yes);
        }
        yes
    }
}

impl VoxelVolume for Counted {
    fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        Counted::tick(&self.1.bounds);
        self.0.bounds()
    }
    fn material(&self, cell: [i32; 3]) -> u16 {
        Counted::tick(&self.1.material);
        self.0.material(cell)
    }
    fn empty(&self, lo: [i32; 3], hi: [i32; 3]) -> bool {
        self.emptied(self.0.empty(lo, hi))
    }
    fn material_at(&self, cell: [i32; 3], at: &mut Cursor) -> u16 {
        Counted::tick(&self.1.material);
        self.0.material_at(cell, at)
    }
    fn empty_at(&self, lo: [i32; 3], hi: [i32; 3], at: &mut Cursor) -> bool {
        self.emptied(self.0.empty_at(lo, hi, at))
    }
}

/// The planted pass-through's node: hands its input on, counted.
struct Pass(Arc<Counts>);

impl DynNode for Pass {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: voxel_volume::Value = io.input::<voxel_volume::Value>(0).clone();
        io.put::<voxel_volume::Value>(0, Arc::new(Counted(volume, self.0.clone())));
    }
}

/// The planted counting pass-through: input `in`, output `out`, both of the storage's output
/// port `ty` (its offers too).
fn pass(ty: Port, counts: Arc<Counts>) -> Component {
    let port = |name| Port { name, within: vec![], carries: vec![], ..ty.clone() };
    Component {
        inputs: vec![port("in")],
        outputs: vec![port("out")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis: vec!["scalar"],
            ..FnDecl::new("pass", Domain::Open)
        }],
        ..Component::new(
            "Passes its volume on, each call counted.",
            mr_core::node_maker(move |_| Box::new(Pass(counts.clone()))),
        )
    }
}

/// A part's ports of the edge types `input` and `output`, if it has both.
fn ports(c: &Component, input: &Port, output: &Port) -> Option<(Port, Port)> {
    let i = c.inputs.iter().find(|p| p.ty == input.ty)?;
    let o = c.outputs.iter().find(|p| p.ty == output.ty)?;
    Some((i.clone(), o.clone()))
}

/// A storage: its name, its input's name and its output.
type Store = (&'static str, &'static str, Port);
/// A walk: its name, its input's name and its output's.
type Walk = (&'static str, &'static str, &'static str);

/// The library with a counting pass-through `counted_K` for the K-th storage, counting in
/// `counts`; the storages (parts reading world changes and giving a voxel volume), the walks
/// (parts reading a voxel volume and giving a ray query).
fn planted(counts: &Arc<Counts>) -> (Library, Vec<Store>, Vec<Walk>) {
    let mut lib = mr_parts::library();
    let volume = voxel_volume::port("v");
    let (query, changes) = (ray_query::port("q"), world_changes::port("c"));
    let mut stores = vec![];
    let mut walks = vec![];
    for (name, _) in &lib.components {
        let c = lib.component(name).unwrap();
        if let Some((i, o)) = ports(&c, &changes, &volume) {
            stores.push((*name, i.name, o));
        }
        if let Some((i, o)) = ports(&c, &volume, &query) {
            walks.push((*name, i.name, o.name));
        }
    }
    for (k, (_, _, o)) in stores.iter().enumerate() {
        let (o, counts) = (o.clone(), counts.clone());
        let name: &'static str = Box::leak(format!("counted_{k}").into_boxed_str());
        let make = mr_core::component_maker(move || pass(o.clone(), counts.clone()));
        lib.components.push((name, make));
    }
    (lib, stores, walks)
}

/// The hits of `walk` over `store`, through the pass-through `counted` (if any).
fn graph(store: (&str, &str, &str), walk: (&str, &str, &str), counted: Option<&str>) -> Graph {
    let [w, h] = SCREEN;
    let text = format!(
        "input view : View w={w} h={h}
node cam = pinhole_camera
edge view -> cam.view
input world : Arc<Vec<Change>>
node store = {}
node count = {{counted}}
node walk = {}
node prim = primary
edge world -> store.{}
edge store.{} -> count.in
edge count.out -> walk.{}
edge cam.camera -> prim.camera
edge walk.{} -> prim.query
edge view -> prim.view
output hits = prim.hits
",
        store.0, walk.0, store.1, store.2, walk.1, walk.2
    );
    let text = match counted {
        Some(c) => text.replace("{counted}", c),
        None => {
            let direct = format!("edge store.{} -> walk.{}\n", store.2, walk.1);
            let lines = text.lines().filter(|l| !l.contains("count")).map(|l| format!("{l}\n"));
            lines.collect::<String>() + &direct
        }
    };
    Graph::parse(&text).unwrap()
}

/// What one walk over one storage did on one world: calls, `empty` calls, of them yes; the
/// rays hitting.
type Work = (u64, u64, u64, u64);

/// The hits of the first frame of `g` on `world`, each part called through its dynamic form.
fn hits(g: &Graph, lib: &Library, world: &str) -> Result<(Vec<u32>, Stored), String> {
    let options = Options { fuse: false, ..Options::default() };
    let p = Program::compile_with(g, lib, options).map_err(|e| format!("{e:?}"))?;
    let mut p = mr_parts::Fed::with(p, world)?;
    mr_parts::set_size(&mut p.program, SCREEN)?;
    let out = p.frame_stored().map_err(|f| f.to_string())?;
    let (_, words, stored) = out.into_iter().find(|(n, ..)| n == "hits").ok_or("no hits")?;
    Ok((words, stored))
}

/// The first frame of `g` on `world`, counted.
fn run(g: &Graph, lib: &Library, world: &str, counts: &Counts) -> Result<Work, String> {
    counts.reset();
    let (words, stored) = hits(g, lib, world)?;
    let (calls, empty, yes) = counts.read();
    let material = stored.fields.iter().find(|f| f.name == "material");
    let m = material.ok_or("hits have no material")?.word;
    let n = words.len() / stored.words;
    let hit = (0..n).filter(|k| words[k * stored.words + m] != 0).count();
    Ok((calls, empty, yes, hit as u64))
}

/// The pass-through counts calls and changes no hit: a walk's hits through it are its hits
/// without it.
#[test]
fn the_counted_volume_answers_as_the_volume() {
    let counts = Arc::new(Counts::default());
    let (lib, stores, walks) = planted(&counts);
    let k = stores.iter().position(|s| s.0 == "dense_grid").expect("dense_grid stores");
    let walk = *walks.iter().find(|w| w.0 == "dda").expect("dda walks");
    let store = (stores[k].0, stores[k].1, stores[k].2.name);
    let world = mr_testing::tests_world();
    let direct = hits(&graph(store, walk, None), &lib, world).unwrap().0;
    counts.reset();
    let through = hits(&graph(store, walk, Some(&format!("counted_{k}"))), &lib, world).unwrap().0;
    assert!(counts.read().0 > 0, "calls counted");
    assert!(direct.iter().any(|&w| w != 0) && direct == through, "the same hits");
}

#[test]
#[ignore = "long: every walk over every storage on every world"]
fn calls_of_the_volume_per_ray_by_world() {
    let counts = Arc::new(Counts::default());
    let (lib, stores, walks) = planted(&counts);
    let mut worlds: Vec<&str> = mr_parts::worlds().iter().map(|(n, _)| *n).collect();
    worlds.sort_by_key(|w| *w != BASE);
    let rays = f64::from(SCREEN[0] * SCREEN[1]);
    // Per walk and storage, the work on each world.
    let mut work: BTreeMap<(&str, &str), Vec<Work>> = BTreeMap::new();
    let mut refused = vec![];
    for walk in &walks {
        for (k, store) in stores.iter().enumerate() {
            let counted = format!("counted_{k}");
            let g = graph((store.0, store.1, store.2.name), *walk, Some(&counted));
            match worlds.iter().map(|w| run(&g, &lib, w, &counts)).collect() {
                Ok(w) => drop(work.insert((walk.0, store.0), w)),
                Err(e) => {
                    let why = e.lines().next().unwrap_or("").to_string();
                    refused.push(format!("{} over {}: {why}", walk.0, store.0));
                }
            }
        }
    }
    for r in &refused {
        println!("not run: {r}");
    }
    // The rays hitting on each world as most pairs find them; a pair finding others answers
    // for another world and is left out of the rankings.
    let mut tally: BTreeMap<Vec<u64>, usize> = BTreeMap::new();
    for w in work.values() {
        *tally.entry(w.iter().map(|w| w.3).collect()).or_default() += 1;
    }
    let usual = tally.into_iter().max_by_key(|t| t.1).map(|t| t.0).unwrap_or_default();
    let exact = |w: &Vec<Work>| w.iter().map(|w| w.3).eq(usual.iter().copied());
    // Rows: per walk, the storages giving it the same work on every world.
    let mut rows: Vec<(String, &Vec<Work>)> = vec![];
    for walk in &walks {
        let mut groups: BTreeMap<Vec<u64>, (Vec<&str>, &Vec<Work>)> = BTreeMap::new();
        for ((_, s), w) in work.iter().filter(|((n, _), _)| *n == walk.0) {
            let key = w.iter().flat_map(|w| [w.0, w.2, w.3]).collect();
            groups.entry(key).or_insert_with(|| (vec![], w)).0.push(s);
        }
        let mut groups: Vec<_> = groups.into_values().collect();
        groups.sort_by_key(|g| g.1[0].0);
        for (names, w) in groups {
            let n = names.len();
            let more = if n > 1 { format!(" +{}", n - 1) } else { String::new() };
            let other = if exact(w) { "" } else { " (other hits)" };
            rows.push((format!("{} / {}{more}{other}", walk.0, names[0]), w));
            println!("{} / {}: {}", walk.0, names[0], names.join(" "));
        }
    }
    let width = rows.iter().map(|r| r.0.len()).max().unwrap_or(0);
    let mut head = format!("{:width$}", "walk / storage");
    let mut hits = format!("{:width$}", "rays hitting");
    for (w, h) in worlds.iter().zip(&usual) {
        head += &format!(" {w:>11}");
        hits += &format!(" {:>10.0}%", *h as f64 / rays * 100.0);
    }
    println!("{head}\n{hits}");
    for (name, work) in &rows {
        let mut line = format!("{name:width$}");
        for w in work.iter() {
            let yes = w.2 as f64 / w.0 as f64 * 100.0;
            let skipped = if w.1 > 0 { format!("{yes:>3.0}") } else { "  -".into() };
            line += &format!(" {:>7.1} {skipped}", w.0 as f64 / rays);
        }
        println!("{line}");
    }
    // Per world, the pairs of walks ordered otherwise than on the tests' world over the same
    // storage (fewer calls there, more here), with the storages they flip over.
    for (k, w) in worlds.iter().enumerate().skip(1) {
        let mut flips: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
        for (&(a, s), x) in work.iter().filter(|(_, x)| exact(x)) {
            let beside = work.iter().filter(|((b, t), y)| *t == s && *b != a && exact(y));
            for (&(b, _), y) in beside {
                if x[0].0 < y[0].0 && x[k].0 > y[k].0 {
                    flips.entry((a, b)).or_default().push(s);
                }
            }
        }
        println!("{w}: {} pairs of walks flip", flips.len());
        for ((a, b), s) in &flips {
            let n = s.len();
            println!("  {a} < {b} on {BASE}, > on {w}, over {n} storages: {}", s.join(" "));
        }
    }
    assert!(!rows.is_empty(), "some walk ran over some storage");
}
