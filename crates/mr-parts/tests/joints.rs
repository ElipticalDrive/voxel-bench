//! The joints a pipeline is made of: each edge type an edge into a node of the shipped structures
//! carries, once per way it can travel: into a device and out of one, from one engine of a
//! device to another each way, late, and asynchronous. Each is one structure held to itself with
//! that edge travelling plainly, never to another pipeline: across engines and in time bit for
//! bit (late and asynchronous once the inputs stand still: the value arrived is the plain one),
//! across devices within the rounding its components state for them. An edge type a new part
//! brings adds its own ways; a new structure adds none unless it carries a type no other does. A
//! way no structure can take is said with why. A crossing planted to lose its value is caught.
use std::collections::BTreeMap;

use mr_core::{Builds, Component, BuiltStructure, Library, Options, Port, Program, UnitSpec, Value, check::Compared, component_maker};
use mr_testing::{compiled, frame_stored, rounding_bound, shipped};

const SIZE: [u32; 2] = [64, 40];

/// Frames a structure runs, its inputs standing still: a late or asynchronous edge's reader has the
/// value the plain edge gives by the last of them.
const FRAMES: usize = 6;

/// The unit the nodes on the device are put in.
const UNIT: &str = "joint";

/// A way an edge travels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Way {
    IntoTheDevice,
    OutOfTheDevice,
    BetweenEngines,
    BackBetweenEngines,
    Late,
    Asynchronous,
}

const WAYS: [Way; 6] = [Way::IntoTheDevice, Way::OutOfTheDevice, Way::BetweenEngines, Way::BackBetweenEngines, Way::Late, Way::Asynchronous];

/// `g` with edge `k` travelling plainly and with it travelling `way`; `engines`: the two APIs of
/// the device. Every other node is on the host. `None`: it leaves an input node, which runs
/// nowhere, and the way asks where.
fn travelling(g: &BuiltStructure, k: usize, way: Way, engines: [&str; 2]) -> Option<(BuiltStructure, BuiltStructure)> {
    let given = !g.nodes.iter().any(|n| n.id == g.edges[k].from.node);
    if given && matches!(way, Way::OutOfTheDevice | Way::BetweenEngines | Way::BackBetweenEngines) {
        return None;
    }
    let mut plain = g.clone();
    plain.topology.units.clear();
    for n in &mut plain.nodes {
        (n.unit, n.api, n.on) = (None, None, vec![]);
    }
    let (from, to) = (g.edges[k].from.node.clone(), g.edges[k].to.node.clone());
    let put = |g: &mut BuiltStructure, node: &str, api: &str| {
        if !g.topology.units.iter().any(|u| u.name == UNIT) {
            g.topology.units.push(UnitSpec::on(UNIT, &["gpu"]));
        }
        let n = mr_testing::node_mut(g, node);
        (n.unit, n.api) = (Some(UNIT.into()), Some(api.into()));
    };
    let mut there = plain.clone();
    let [a, b] = engines;
    match way {
        Way::IntoTheDevice => put(&mut there, &to, a),
        Way::OutOfTheDevice => put(&mut there, &from, a),
        Way::BetweenEngines | Way::BackBetweenEngines => {
            let (a, b) = if way == Way::BetweenEngines { (a, b) } else { (b, a) };
            for node in [&from, &to] {
                put(&mut plain, node, a);
                put(&mut there, node, a);
            }
            put(&mut there, &to, b);
        }
        Way::Late => there.edges[k].late = true,
        Way::Asynchronous => there.edges[k].asynchronous = true,
    }
    Some((plain, there))
}

fn options() -> Options {
    Options { fuse: false, deterministic: true, builds: Builds::Wait, ..Options::default() }
}

/// Why edge `k` of `g` cannot travel `way`, no code made to say so; `None`: it can.
fn refused(g: &BuiltStructure, k: usize, way: Way, lib: &Library, engines: [&str; 2]) -> Option<String> {
    let Some((plain, there)) = travelling(g, k, way, engines) else {
        return Some("an input node's value is the caller's".into());
    };
    let why = |g: &BuiltStructure| Program::refused(g, lib, options());
    [there, plain].iter().map(why).find(|e| !e.is_empty()).map(|e| mr_core::compile::said(&e))
}

/// The outputs of the last of [`FRAMES`] frames of `g`; why it is refused (`None`: a device not
/// opened here).
fn last(g: &BuiltStructure, lib: &Library) -> Result<Vec<mr_core::compile::StoredOutput>, Option<String>> {
    let program = compiled(g, lib, options()).ok_or(None)?.map_err(|e| Some(mr_core::compile::said(&e)))?;
    let mut fed = mr_testing::fed(program);
    let mut out = vec![];
    for _ in 0..FRAMES {
        out = frame_stored(&mut fed, SIZE).map_err(|f| Some(format!("a frame failed: {f}")))?;
    }
    Ok(out)
}

/// How edge `k` of `g` travelling `way` differs from it travelling plainly: `Ok(None)` not
/// beyond what is allowed; `Err`: it cannot travel so, and why.
fn differs(g: &BuiltStructure, k: usize, way: Way, lib: &Library, engines: [&str; 2]) -> Result<Option<String>, Option<String>> {
    let (plain, there) = travelling(g, k, way, engines).ok_or(Some("an input node's value is the caller's".to_string()))?;
    let (got, want) = (last(&there, lib)?, last(&plain, lib)?);
    let steps = match way {
        Way::IntoTheDevice | Way::OutOfTheDevice => rounding_bound(lib, &there),
        _ => 0,
    };
    let mut said = vec![];
    for (name, words, stored) in &want {
        let mut c = Compared::new(name, stored);
        c.add(&got.iter().find(|o| o.0 == *name).expect("the same outputs").1, words);
        if c.beyond(steps).next().is_some() || (steps == 0 && c.equal < c.total) {
            said.push(format!("{c}, {steps} steps allowed"));
        }
    }
    Ok((!said.is_empty()).then(|| said.join("; ")))
}

/// The edges into nodes of `structures` by the type their readers take, as (structure, edge), those
/// of the smallest structure first.
fn carrying(lib: &Library, structures: &[(String, BuiltStructure)]) -> BTreeMap<&'static str, Vec<(usize, usize)>> {
    let mut by: BTreeMap<&'static str, Vec<(usize, usize)>> = BTreeMap::new();
    let mut order: Vec<usize> = (0..structures.len()).collect();
    order.sort_by_key(|&i| structures[i].1.nodes.len());
    for i in order {
        let g = &structures[i].1;
        for (k, e) in g.edges.iter().enumerate().filter(|(_, e)| !e.iterated && !e.late && !e.asynchronous) {
            let Some(c) = g.nodes.iter().find(|n| n.id == e.to.node).and_then(|n| lib.component(&n.component)) else { continue };
            // Its type may take what this component has no input for (fog, the shares of the lights):
            // the edge then carries nothing.
            let Some(port) = c.inputs.iter().find(|p| mr_core::lists::enters(p, &e.to.port)) else { continue };
            by.entry(port.ty_name).or_default().push((i, k));
        }
    }
    by
}

#[test]
fn each_edge_type_travels_each_way_it_can_as_it_does_plainly() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let (lib, from, again) = mr_testing::twice();
    let structures = shipped();
    let types = carrying(&lib, &structures);
    assert!(types.len() > 4, "{:?}", types.keys());
    let jobs: Vec<_> = types.iter().flat_map(|(ty, edges)| WAYS.map(|way| (*ty, edges, way))).collect();
    // One edge of the type runs, the first that can travel so (asked of each with no code made);
    // the next only where a component refuses a value it was given, as one no camera has yet.
    let tried = mr_core::check::each_at_once(&jobs, |(ty, edges, way)| {
        let mut why = String::new();
        for &(i, k) in *edges {
            let (name, g) = &structures[i];
            if let Some(e) = refused(g, k, *way, &lib, [from, again]) {
                why = e;
                continue;
            }
            let edge = format!("`{ty}` {way:?}, {name}: {} -> {}", g.edges[k].from, g.edges[k].to);
            return match differs(g, k, *way, &lib, [from, again]) {
                Ok(found) => Ok((edge, found)),
                Err(Some(e)) if e.contains("failed: refused: ") => {
                    why = e;
                    continue;
                }
                Err(Some(e)) => Ok((edge, Some(e))),
                Err(None) => Err(format!("{edge}: a device not opened here")),
            };
        }
        Err(format!("`{ty}` {way:?}: no edge travels so: {why}"))
    });
    let (mut failed, mut ran) = (vec![], BTreeMap::<Way, usize>::new());
    for ((_, _, way), t) in jobs.iter().zip(&tried) {
        match t {
            Ok((edge, None)) => {
                println!("{edge}: as plainly");
                *ran.entry(*way).or_default() += 1;
            }
            Ok((edge, Some(how))) => failed.push(format!("{edge}: {how}")),
            Err(why) => println!("{why}"),
        }
    }
    println!("{} edge types, travelled: {ran:?}", types.len());
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    for way in [Way::Late, Way::Asynchronous] {
        assert!(ran.contains_key(&way), "no edge type travels {way:?}");
    }
}

/// A value sent into a device as nothing, planted.
fn lost(_: &Value) -> Vec<u32> {
    vec![]
}

/// `p` sending its values as [`lost`] does, whichever parts they hold.
fn lose(p: &mut Port) {
    p.stored.iter_mut().for_each(|s| s.upload = lost);
    if let Some(parts) = &mut p.parts {
        let variant = parts.variant.clone();
        parts.variant = mr_core::variant(move |held| {
            let mut p = variant(held);
            lose(&mut p);
            p
        });
    }
}

/// `lib` with every port of the type named `ty` sending its values as [`lost`] does.
fn losing(mut lib: Library, ty: &str) -> Library {
    for (_, make) in lib.components_mut().iter_mut() {
        let original = make.clone();
        let ty = ty.to_string();
        *make = component_maker(move || {
            let mut c: Component = original();
            c.inputs.iter_mut().chain(&mut c.outputs).filter(|p| p.ty_name == ty).for_each(lose);
            c
        });
    }
    lib
}

/// A value of a type sent as no words is seen by the comparison of the joint it crosses: the
/// shipped structures' first edge into a device, planted so, differs from it travelling plainly,
/// and as the library has it, does not.
#[test]
fn a_crossing_losing_its_value_is_caught() {
    let (sound, api, _) = mr_testing::twice();
    let engines = [api; 2];
    let structures = shipped();
    let types = carrying(&sound, &structures);
    let (ty, i, k) = types
        .iter()
        .flat_map(|(ty, edges)| edges.iter().map(move |&(i, k)| (*ty, i, k)))
        .find(|&(_, i, k)| {
            // Not the type of an output, which the losing library would lose in both runs.
            let g = &structures[i].1;
            let shown = |n: &str| g.outputs.iter().any(|o| o.1.node == n);
            let made = g.nodes.iter().any(|n| n.id == g.edges[k].from.node);
            made && !shown(&g.edges[k].from.node)
                && refused(g, k, Way::IntoTheDevice, &sound, engines).is_none()
                && matches!(differs(g, k, Way::IntoTheDevice, &sound, engines), Ok(None) | Err(None))
        })
        .expect("an edge into a device");
    let g = &structures[i].1;
    match differs(g, k, Way::IntoTheDevice, &losing(sound.clone(), ty), engines) {
        Err(None) => eprintln!("SKIPPED: a device not opened here"),
        Ok(Some(how)) => println!("`{ty}` lost: {how}"),
        // A reader given no element of a grid it indexes says so itself.
        Err(Some(why)) => assert!(why.starts_with("a frame failed"), "{why}"),
        Ok(None) => panic!("`{ty}` lost on its way into the device, and nothing differs"),
    }
}
