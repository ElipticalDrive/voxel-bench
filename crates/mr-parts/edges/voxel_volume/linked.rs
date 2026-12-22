//! The work of each walk of a volume on each world: calls of the volume per ray. Every walk
//! (a part reading a voxel volume and giving what the spine's walk gives) over every storage
//! (reading what the spine's storage reads and giving a voxel volume) renders the hits of the
//! spine's camera and rays on every world, the storage's volume led through a planted
//! pass-through that counts each call of it (its port the storage's own, so it offers what the
//! storage offers and the walk picks the same code). Parts are found by the spine's shape and
//! their ports' types, never by name. Printed: a table world x walk and storage (calls per ray;
//! storages giving a walk the same counts on every world in one row), the share of calls that
//! were `empty` answering yes, a table world x world of how many pairs of walks flip order
//! between the two, and for each world the pairs of walks whose order differs from the tests'
//! world's. Long: ignored by default
//! (`cargo test -p mr-parts --test linked voxel_volume -- --ignored --nocapture`). Linked
//! against the library as other crates link it (`tests/linked.rs`): it reaches mr-testing,
//! which the unit tests may not (`tests/one_library.rs`).
use std::collections::{BTreeMap, BTreeSet};
use std::any::TypeId;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use mr_core::graph::{EdgeSpec, End, NodeSpec};
use mr_core::{Access, Component, Cursor, Domain, DynNode, FnDecl, Graph, Io, Library, Options};
use mr_core::{Out, Port, Program, Read, Stored, Write};

use mr_parts::edges::voxel_volume::{Value, VoxelVolume};

/// The camera's grid: one ray per pixel.
const SCREEN: [u32; 2] = [64, 40];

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
struct Counted(Value, Arc<Counts>);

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
        let volume: Value = io.input::<Value>(0).clone();
        io.put::<Value>(0, Arc::new(Counted(volume, self.0.clone())));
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

/// The spine's graph cut to its hits (camera, storage, walk, rays), output `hits`; the ids of
/// its storage and walk.
struct Spine {
    g: Graph,
    store: String,
    walk: String,
}

/// A storage: its name, its input's name and its output.
type Store = (&'static str, &'static str, Port);
/// A walk: its name, its input's name and its output's.
type Walk = (&'static str, &'static str, &'static str);
/// A part as a graph names it: its name, its input's name and its output's.
type Named<'a> = (&'a str, &'a str, &'a str);

/// The spine's hits by its shape (camera, storage, walk, rays found as the tests find them).
fn spine() -> Spine {
    let full = mr_testing::graph("spine");
    let (cam, store) = (mr_testing::unfed(&full), mr_testing::storage(&full));
    let ids = [cam, store, mr_testing::walk(&full), mr_testing::rays(&full)];
    let kept: Vec<String> = ids.iter().map(|n| n.id.clone()).collect();
    let rays = &kept[3];
    let read = full.edges.iter().find(|e| &e.from.node == rays).expect("the rays feed a reader");
    let inputs: Vec<&String> = full.inputs.iter().map(|i| &i.name).collect();
    let mut g = full.clone();
    g.nodes.retain(|n| kept.contains(&n.id));
    let fed = |e: &&EdgeSpec| inputs.contains(&&e.from.node) || kept.contains(&e.from.node);
    let into = full.edges.iter().filter(|e| kept.contains(&e.to.node));
    g.edges = into.filter(fed).cloned().collect();
    g.inputs.retain(|i| g.edges.iter().any(|e| e.from.node == i.name));
    // Cut before what reads the features its inputs request (the shading): it requests none.
    let lib = mr_parts::library();
    for i in &mut g.inputs {
        let port = mr_core::input::stored_type(&lib, &i.ty).ok();
        let stated = port.and_then(|p| p.parts).map_or(&[][..], |p| p.stated);
        i.fields.retain(|(f, _)| !stated.contains(&f.as_str()));
    }
    g.outputs = vec![("hits".into(), read.from.clone())];
    Spine { g, store: kept[1].clone(), walk: kept[2].clone() }
}

impl Spine {
    /// The type of node `id`'s port an edge of the graph reaches: its input if `to`, else its
    /// output.
    fn ty(&self, lib: &Library, id: &str, to: bool) -> TypeId {
        let node = self.g.nodes.iter().find(|n| n.id == id).unwrap();
        let c = lib.component(&node.component).unwrap();
        let end = |e: &EdgeSpec| if to { e.to.clone() } else { e.from.clone() };
        let port = end(self.g.edges.iter().find(|e| end(e).node == id).unwrap()).port;
        let ports = if to { &c.inputs } else { &c.outputs };
        ports.iter().find(|p| p.name == port).unwrap().ty
    }

    /// The hits of `walk` over `store`, through the pass-through `counted` (if any).
    fn graph(&self, store: Named, walk: Named, counted: Option<&str>) -> Graph {
        let mut g = self.g.clone();
        for n in &mut g.nodes {
            if n.id == self.store || n.id == self.walk {
                n.component = if n.id == self.store { store.0 } else { walk.0 }.into();
                n.knobs.clear();
            }
        }
        for e in &mut g.edges {
            if e.to.node == self.store {
                e.to.port = store.1.into();
            }
            if e.from.node == self.store {
                e.from.port = store.2.into();
            }
            if e.to.node == self.walk {
                e.to.port = walk.1.into();
            }
            if e.from.node == self.walk {
                e.from.port = walk.2.into();
            }
        }
        if let Some(c) = counted {
            let between = |e: &&mut EdgeSpec| e.from.node == self.store && e.to.node == self.walk;
            let e = g.edges.iter_mut().find(between).expect("the storage feeds the walk");
            let mut out = e.clone();
            out.from = End { node: "count".into(), port: "out".into() };
            e.to = End { node: "count".into(), port: "in".into() };
            g.edges.push(out);
            g.nodes.push(NodeSpec {
                id: "count".into(),
                component: c.into(),
                knobs: vec![],
                unit: None,
                api: None,
                on: vec![],
                places: Default::default(),
            });
        }
        g
    }
}

/// The library with a counting pass-through `counted_K` for the K-th storage, counting in
/// `counts`; the storages (parts reading what the spine's storage reads and giving a voxel
/// volume), the walks (parts reading a voxel volume and giving what the spine's walk gives).
fn planted(spine: &Spine, counts: &Arc<Counts>) -> (Library, Vec<Store>, Vec<Walk>) {
    let mut lib = mr_parts::library();
    let volume = TypeId::of::<Value>();
    let changes = spine.ty(&lib, &spine.store, true);
    let query = spine.ty(&lib, &spine.walk, false);
    let mut stores = vec![];
    let mut walks = vec![];
    for (name, _) in lib.components() {
        let c = lib.component(name).unwrap();
        let input = |ty| c.inputs.iter().find(|p| p.ty == ty);
        let output = |ty| c.outputs.iter().find(|p| p.ty == ty);
        if let (Some(i), Some(o)) = (input(changes), output(volume)) {
            stores.push((*name, i.name, o.clone()));
        }
        if let (Some(i), Some(o)) = (input(volume), output(query)) {
            walks.push((*name, i.name, o.name));
        }
    }
    for (k, (_, _, o)) in stores.iter().enumerate() {
        let (o, counts) = (o.clone(), counts.clone());
        let name: &'static str = Box::leak(format!("counted_{k}").into_boxed_str());
        let make = mr_core::component_maker(move || pass(o.clone(), counts.clone()));
        lib.components_mut().push((name, make));
    }
    (lib, stores, walks)
}

/// What one walk over one storage did on one world: calls, `empty` calls, of them yes; the
/// rays hitting.
type Work = (u64, u64, u64, u64);

/// The hits of the first frame of `g` on `world`, each part called through its dynamic form.
fn hits(g: &Graph, lib: &Library, world: &str) -> Result<(std::sync::Arc<[u32]>, Stored), String> {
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

/// The pass-through counts calls and changes no hit: the spine's walk's hits over its storage
/// through it are its hits without it.
#[test]
fn the_counted_volume_answers_as_the_volume() {
    let (spine, counts) = (spine(), Arc::new(Counts::default()));
    let (lib, stores, walks) = planted(&spine, &counts);
    let node = |id: &str| spine.g.nodes.iter().find(|n| n.id == id).unwrap().component.clone();
    let k = stores.iter().position(|s| s.0 == node(&spine.store)).expect("the spine's storage");
    let walk = *walks.iter().find(|w| w.0 == node(&spine.walk)).expect("the spine's walk");
    let store = (stores[k].0, stores[k].1, stores[k].2.name);
    let world = mr_testing::tests_world();
    let direct = hits(&spine.graph(store, walk, None), &lib, world).unwrap().0;
    counts.reset();
    let counted = format!("counted_{k}");
    let through = hits(&spine.graph(store, walk, Some(&counted)), &lib, world).unwrap().0;
    assert!(counts.read().0 > 0, "calls counted");
    assert!(direct.iter().any(|&w| w != 0) && direct == through, "the same hits");
}

#[test]
#[ignore = "long: every walk over every storage on every world"]
fn calls_of_the_volume_per_ray_by_world() {
    let (spine, counts) = (spine(), Arc::new(Counts::default()));
    let (lib, stores, walks) = planted(&spine, &counts);
    let base = mr_testing::tests_world();
    let mut worlds: Vec<&str> = mr_parts::worlds().iter().map(|(n, _)| *n).collect();
    worlds.sort_by_key(|w| *w != base);
    let rays = f64::from(SCREEN[0] * SCREEN[1]);
    // Per walk and storage, the work on each world.
    let mut work: BTreeMap<(&str, &str), Vec<Work>> = BTreeMap::new();
    let mut refused = vec![];
    for walk in &walks {
        for (k, store) in stores.iter().enumerate() {
            let counted = format!("counted_{k}");
            let g = spine.graph((store.0, store.1, store.2.name), *walk, Some(&counted));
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
    // The pairs of walks ordered otherwise on world `i` than on world `j` over the same storage
    // (fewer calls on one, more on the other), with the storages they flip over.
    let flips = |i: usize, j: usize| {
        let mut flips: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
        for (&(a, s), x) in work.iter().filter(|(_, x)| exact(x)) {
            let beside = work.iter().filter(|((b, t), y)| *t == s && *b != a && exact(y));
            for (&(b, _), y) in beside {
                if x[i].0 < y[i].0 && x[j].0 > y[j].0 {
                    flips.entry((a, b)).or_default().push(s);
                }
            }
        }
        flips
    };
    // Between every two worlds, how many pairs of walks flip (either way).
    let width = worlds.iter().map(|w| w.len()).max().unwrap_or(0).max(10);
    let mut head = format!("{:width$}", "flips");
    worlds.iter().for_each(|w| head += &format!(" {w:>width$}"));
    println!("{head}");
    for i in 0..worlds.len() {
        let mut line = format!("{:width$}", worlds[i]);
        for j in 0..worlds.len() {
            let pairs: BTreeSet<_> = flips(i, j).into_keys().map(|(a, b)| (a.min(b), a.max(b))).collect();
            line += &format!(" {:>width$}", pairs.len());
        }
        println!("{line}");
    }
    // Per world, the pairs against the tests' world.
    for (k, w) in worlds.iter().enumerate().skip(1) {
        let flips = flips(0, k);
        println!("{w}: {} pairs of walks flip against {base}", flips.len());
        for ((a, b), s) in &flips {
            let n = s.len();
            println!("  {a} < {b} on {base}, > on {w}, over {n} storages: {}", s.join(" "));
        }
    }
    assert!(!rows.is_empty(), "some walk ran over some storage");
}
