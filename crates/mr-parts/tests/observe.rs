//! Observing any edge. Every edge of spine (also all on the GPU), faces and discover observed in
//! turn (the world changing cells every frame): the frames are unchanged, the edge report
//! shows the edge as before (a fused edge stays fused) and names the observation, and the
//! observed stored value equals the same value taken by an output node in the unfused run;
//! the iterated edge's is the value joined after the rounds. Late, asynchronous and gated
//! edges observed: the previous frame's value, a value the producer finished (or none), the
//! value after the gate, each with the grid its writer wrote it over; a late edge carrying open
//! functions hands out a handle on which a probe of its type gives what it gave on the edge in
//! time the frame before (the type's empty value in the first frame). An edge a producer reads
//! observed: the values the producer's runs saw reach the frame's caller in order, the
//! frame never holding the producer, also observed on a running program (the producer
//! compiled anew on its thread goes on); open functions a producer reads observed, as compiled
//! or on a running program, hand out a handle on the functions as the producer's run left
//! them (the type's empty value in a frame in which none arrived), the frame unchanged. An
//! open edge observed hands out a handle where its node runs in a
//! native API (else says why): a probe of its type called on it outside the program agrees
//! with the same probe bound to the edge in the structure. Observing on and off on a running
//! program keeps its frames (state, late values) going as before. Probes are found by their
//! meaning to the checks and their type; no part is named.

use mr_testing::{compiled, structure};
use mr_core::structure::{End, GateSpec};
use mr_core::compile::Output;
use mr_core::{Builds, BuiltStructure, Invalid, Library, Options, Value};
use mr_parts::Fed;
use mr_parts::planted::within;

const SIZE: [u32; 2] = [48, 32];
const FRAMES: usize = 3;
const NAMES: [&str; 4] = ["spine", "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu", "faces.rs", "discover"];
const SEEN: &str = "seen";

/// `g` compiled, its world input fed the test world with `edits` cells changed a frame.
fn compile(g: &BuiltStructure, fuse: bool, edits: f64) -> Option<Result<Fed, Vec<Invalid>>> {
    let options = Options { fuse, builds: Builds::Wait, ..Options::default() };
    let edited = |mut p: Fed| {
        p.feeder.set("world", "edits", edits).unwrap();
        p
    };
    compiled(g, &mr_parts::library(), options).map(|made| made.map(mr_testing::fed).map(edited))
}

fn frame(p: &mut Fed) -> Vec<Output> {
    let _ = mr_parts::set_size(p, SIZE);
    p.frame().unwrap_or_else(|f| panic!("{f}"))
}

/// A frame of `p` whose world inputs hold what the frame before fed: a producer runs on the same
/// value however late (fed anew each frame, one it did not come to is gone).
fn frame_on(p: &mut Fed) -> Vec<Output> {
    p.program.next_values().unwrap_or_else(|f| panic!("{f}"))
}

fn run(p: &mut Fed, n: usize) -> Vec<Vec<Output>> {
    (0..n).map(|_| frame(p)).collect()
}

/// Whether `held` is `name` or, for a type of members, a member held under `name.PART`.
fn held(held: &str, name: &str) -> bool {
    held.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// The output held under `name` (its first member's, for a type of members).
fn named<'a>(outputs: &'a [Output], name: &str) -> Option<&'a Output> {
    outputs.iter().find(|o| held(&o.name, name))
}

fn shown(e: &mr_core::structure::EdgeSpec) -> String {
    format!("{} -> {}", e.from, e.to)
}

/// The outputs but the observed one equal the plain frame's.
fn same_frames(got: &[Output], plain: &[Output], at: &str) {
    let rest: Vec<&Output> = got.iter().filter(|o| !held(&o.name, SEEN)).collect();
    assert_eq!(rest, plain.iter().collect::<Vec<_>>(), "{at}: frames changed");
}

/// The frames of `g` with its edge's source `from` also an output node, `SEEN`, unfused.
fn as_output(g: &BuiltStructure, from: &End, n: usize, edits: f64) -> Vec<Vec<Output>> {
    let mut want = g.clone();
    want.outputs.push((SEEN.into(), from.clone()));
    run(&mut compile(&want, false, edits).unwrap().unwrap_or_else(|e| panic!("{e:?}")), n)
}

#[test]
fn every_edge_observed_in_turn() {
    for name in NAMES {
        let edits = 24.0;
        let g = structure(name);
        let Some(plain) = compile(&g, true, edits) else {
            eprintln!("SKIPPED: {name}");
            continue;
        };
        let mut plain = plain.unwrap();
        let before: Vec<_> = (0..g.edges.len()).map(|k| plain.edge_shown(k).cloned()).collect();
        let plain = run(&mut plain, FRAMES);
        let (mut stored, mut handles, mut why_not, mut fused) = (0, 0, 0, 0);
        for k in 0..g.edges.len() {
            let edge = shown(&g.edges[k]);
            let mut obs = g.clone();
            obs.edges[k].observe = Some(SEEN.into());
            let mut p = compile(&obs, true, edits).unwrap().unwrap_or_else(|e| panic!("{name}, {edge} observed: {e:?}"));
            let report = p.edge_shown(k).unwrap().clone();
            let was = before[k].as_ref().unwrap();
            assert_eq!(report.how, was.how, "{name}, {edge}: observing changed how it came out");
            assert!(report.observed.as_deref().is_some_and(|o| held(o, SEEN)), "{report}");
            assert!(report.to_string().contains("observed as `seen"), "{report}");
            fused += usize::from(report.how == mr_core::EdgeHow::Fused);
            let open = p.handles().into_iter().find(|(n, _)| held(n, SEEN)).map(|(_, h)| h);
            let want = open.is_none().then(|| as_output(&g, &g.edges[k].from, FRAMES, edits));
            for i in 0..FRAMES {
                let got = frame(&mut p);
                let at = format!("{name}, {edge} observed, frame {i}");
                same_frames(&got, &plain[i], &at);
                match (&open, &want) {
                    (Some(Ok(())), _) => assert!(p.handle(SEEN).is_ok(), "{at}"),
                    (Some(Err(why)), _) => {
                        assert_eq!(p.handle(SEEN).err().as_ref(), Some(why));
                        assert!(why.contains("holds words") || why.contains("no code to rebuild its state there"), "{at}: {why}");
                    }
                    (None, Some(want)) => {
                        assert_eq!(named(&got, SEEN), named(&want[i], SEEN), "{at}: observed differs from the output node's");
                    }
                    (None, None) => unreachable!(),
                }
            }
            match open {
                Some(Ok(())) => handles += 1,
                Some(Err(_)) => why_not += 1,
                None => stored += 1,
            }
        }
        assert!(fused > 0 || !before.iter().flatten().any(|e| e.how == mr_core::EdgeHow::Fused), "{name}: no fused edge observed");
        println!("{name}: {} edges observed: {stored} stored ({fused} of them fused for their reader), {handles} open with a handle, {why_not} open without (said why)", g.edges.len());
    }
}

#[test]
fn observed_with_every_timing() {
    within(std::time::Duration::from_secs(60), || (), || {
        let edits = 24.0;
        let g = structure("spine");
        let lib = mr_parts::library();
        let (mut late, mut late_open, mut gated) = (0, 0, 0);
        for k in 0..g.edges.len() {
            let edge = shown(&g.edges[k]);
            // Late: the value its source held at the end of the frame before.
            let mut obs = g.clone();
            obs.edges[k].late = true;
            obs.edges[k].observe = Some(SEEN.into());
            if open(&lib, &g, &g.edges[k].from) {
                // Open functions: a handle, the source's functions over its state as the frame
                // before ended (the empty value in the first frame), or refused as a mismatch
                // (a type stating no empty value).
                if let Some(n) = late_handle(&lib, &g, k, edits) {
                    late_open += n;
                }
                continue;
            }
            match compile(&obs, true, edits).unwrap() {
                Err(e) => panic!("{edge} late: {e:?}"),
                Ok(mut p) => {
                    let want = as_output(&g, &g.edges[k].from, FRAMES, edits);
                    let got = run(&mut p, FRAMES);
                    for i in 1..FRAMES {
                        assert_eq!(named(&got[i], SEEN), named(&want[i - 1], SEEN), "{edge} late, frame {i}");
                    }
                    late += 1;
                }
            }
            // Gated: the value after the gate.
            let mut obs = g.clone();
            obs.edges[k].gates = vec![GateSpec { knobs: vec![("latency".into(), 0.0)], ..Default::default() }];
            obs.edges[k].observe = Some(SEEN.into());
            match compile(&obs, true, edits).unwrap() {
                Err(e) => assert!(e.iter().all(|e| e.reason.starts_with("mismatched types: a gate")), "{edge} gated: {e:?}"),
                Ok(mut p) => {
                    let report = p.edge_shown(k).unwrap();
                    assert!(report.observed.as_deref().is_some_and(|o| held(o, SEEN)), "{report}");
                    assert_eq!(report.gates.len(), 1);
                    let want = as_output(&g, &g.edges[k].from, FRAMES, edits);
                    let got = run(&mut p, FRAMES);
                    for i in 0..FRAMES {
                        assert_eq!(named(&got[i], SEEN), named(&want[i], SEEN), "{edge} gated, frame {i}");
                    }
                    gated += 1;
                }
            }
        }
        // Asynchronous (the world unchanging after its first frame): each frame the value that
        // arrived, one the source gave, or the empty value.
        let edits = 0.0;
        let g = structure("spine");
        let mut streamed = 0;
        for k in 0..g.edges.len() {
            let edge = shown(&g.edges[k]);
            let mut obs = g.clone();
            obs.edges[k].asynchronous = true;
            obs.edges[k].observe = Some(SEEN.into());
            let Ok(mut p) = compile(&obs, true, edits).unwrap() else { continue };
            let want = as_output(&g, &g.edges[k].from, FRAMES, edits);
            let (mut arrived, mut i) = (0, 0);
            let start = std::time::Instant::now();
            while arrived == 0 || i < 8 {
                assert!(start.elapsed().as_secs() < 30, "{edge} async: nothing arrived");
                let got = if i == 0 { frame(&mut p) } else { frame_on(&mut p) };
                let seen = named(&got, SEEN).unwrap_or_else(|| panic!("{edge} async: not observed"));
                if !seen.words.is_empty() {
                    assert!(want.iter().any(|w| named(w, SEEN) == Some(seen)), "{edge} async, frame {i}: a value the source never gave");
                    arrived += 1;
                }
                i += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            streamed += 1;
        }
        assert!(late > 0 && late_open > 0 && gated > 0 && streamed > 0, "late {late} ({late_open} open), gated {gated}, async {streamed}");
        println!("spine: observed late {late} stored, {late_open} open, gated {gated}, async {streamed} of {} edges", g.edges.len());
    });
}

/// Edge `k` of `g`, carrying open functions, observed late: with a probe of its type (its
/// other inputs bound to edges of their types, observed), the probe called outside on the
/// handle in each frame gives what it gives on the handle of the same edge observed in time
/// the frame before, and on its type's empty value in the first. `None` where the type states
/// no empty value (a mismatch, said so) or no probe fits; else the number of probes agreeing.
fn late_handle(lib: &Library, g: &BuiltStructure, k: usize, edits: f64) -> Option<usize> {
    let edge = shown(&g.edges[k]);
    let ty = carried(lib, g, &g.edges[k].to)?;
    let mut agreed = 0;
    for p in &lib.made().parts {
        let (probe_name, probe) = (&p.name, &p.component);
        if p.meaning != Some(mr_core::Meaning::Probe) || probe.inputs.iter().filter(|p| p.ty == ty).count() != 1 {
            continue;
        }
        // Each other input observed on an edge of its type (never edge `k`).
        let mut base = g.clone();
        base.edges[k].observe = Some(SEEN.into());
        let mut args = vec![];
        for (j, inp) in probe.inputs.iter().enumerate() {
            if inp.ty == ty {
                args.push(None);
                continue;
            }
            let e = (0..g.edges.len()).find(|&e| e != k && carried(lib, g, &g.edges[e].to) == Some(inp.ty))?;
            base.edges[e].observe = Some(format!("arg{j}"));
            args.push(Some(format!("arg{j}")));
        }
        let mut late = base.clone();
        late.edges[k].late = true;
        let mut p = match compile(&late, true, edits)? {
            Ok(p) => p,
            Err(e) => {
                assert!(e.iter().all(|e| e.reason.starts_with("mismatched types:") && e.reason.contains("states no empty value")), "{edge} late: {e:?}");
                return None;
            }
        };
        let mut plain = compile(&base, true, edits)?.unwrap_or_else(|e| panic!("{edge}: {e:?}"));
        // Called alone, the probe's ports hold every part (`known::call`): its values, stored
        // forms and empty values are those of the whole component.
        let whole = mr_core::known::whole(probe);
        let at = probe.inputs.iter().position(|p| p.ty == ty).expect("one input of the type");
        let empty = whole.inputs[at].empty.expect("compiled late: an empty value");
        let empty = (empty.native)();
        let probed = |got: &[Output], open: &Value| -> Vec<u32> {
            let stored: Vec<Option<Value>> = whole
                .inputs
                .iter()
                .zip(&args)
                .map(|(inp, a)| {
                    let s = inp.stored?;
                    Some((s.download)(&named(got, a.as_deref()?)?.words, None, s.held))
                })
                .collect();
            let inputs: Vec<Option<&Value>> = stored.iter().map(|s| s.as_ref().or(Some(open))).collect();
            let out = mr_core::known::call(probe, &inputs).unwrap_or_else(|e| panic!("{edge}: {e}"));
            (whole.outputs[0].stored.unwrap().upload)(out[0].as_ref().unwrap())
        };
        let mut before: Option<Vec<u32>> = None;
        for i in 0..FRAMES {
            let got = frame(&mut p);
            let now = probed(&got, p.handle(SEEN).unwrap_or_else(|e| panic!("{edge} late: {e}")));
            let want = match &before {
                Some(w) => w.clone(),
                None => probed(&got, &empty),
            };
            assert_eq!(now, want, "{edge} late, frame {i}: {probe_name} on the handle differs from the frame before's");
            let got = frame(&mut plain);
            before = Some(probed(&got, plain.handle(SEEN).unwrap_or_else(|e| panic!("{edge}: {e}"))));
        }
        agreed += 1;
    }
    (agreed > 0).then_some(agreed)
}

/// The type an edge carries: its input's port type, per the library.
fn carried(lib: &Library, g: &BuiltStructure, e: &End) -> Option<std::any::TypeId> {
    let node = g.nodes.iter().find(|n| n.id == e.node)?;
    lib.component(&node.component)?.inputs.iter().find(|p| p.name == e.port).map(|p| p.ty)
}

/// Whether output `e` carries an open function, per the library.
fn open(lib: &Library, g: &BuiltStructure, e: &End) -> bool {
    let Some(node) = g.nodes.iter().find(|n| n.id == e.node) else { return false };
    let Some(c) = lib.component(&node.component) else { return false };
    let Some(port) = c.outputs.iter().position(|p| p.name == e.port) else { return false };
    c.functions.iter().any(|f| f.writes.contains(&mr_core::Write::Output { port, how: mr_core::Out::Callable }))
}

#[test]
fn an_open_edge_is_called_from_outside() {
    let lib = mr_parts::library();
    let mut agreed = 0;
    for name in ["spine", "faces.rs", "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu"] {
        let edits = 24.0;
        let g = structure(name);
        for k in 0..g.edges.len() {
            let edge = shown(&g.edges[k]);
            let Some(ty) = carried(&lib, &g, &g.edges[k].to) else { continue };
            if !open(&lib, &g, &g.edges[k].from) {
                continue;
            }
            for p in &lib.made().parts {
                let (probe_name, probe) = (&p.name, &p.component);
                if p.meaning != Some(mr_core::Meaning::Probe) || !probe.inputs.iter().any(|p| p.ty == ty) {
                    continue;
                }
                // The probe bound to the edge's source, its other inputs to sources of their
                // types in the structure, each of those edges observed too.
                let mut h = g.clone();
                h.edges[k].observe = Some(SEEN.into());
                h.nodes.push(mr_core::structure::NodeSpec {
                    id: "q".into(),
                    component: probe_name.to_string(),
                    knobs: vec![],
                    unit: None,
                    api: None,
                    on: vec![],
                    by: None,
                    of: None,
                    places: Default::default(),
                });
                let mut args = vec![];
                for (j, inp) in probe.inputs.iter().enumerate() {
                    let Some(e) = (0..g.edges.len()).find(|&e| carried(&lib, &g, &g.edges[e].to) == Some(inp.ty)) else {
                        args.push(None);
                        continue;
                    };
                    let mut bound = h.edges[e].clone();
                    bound.to = End { node: "q".into(), port: inp.name.into() };
                    bound.observe = None;
                    bound.fuse = None;
                    if h.edges[e].observe.is_none() {
                        h.edges[e].observe = Some(format!("arg{j}"));
                    }
                    args.push(h.edges[e].observe.clone());
                    h.edges.push(bound);
                }
                if args.iter().any(Option::is_none) {
                    continue;
                }
                h.outputs.push(("probed".into(), End { node: "q".into(), port: probe.outputs[0].name.into() }));
                let Some(made) = compile(&h, true, edits) else { continue };
                let mut p = match made {
                    Ok(p) => p,
                    Err(e) => panic!("{name}, {edge} with probe {probe_name}: {e:?}"),
                };
                if let Some((_, Err(why))) = p.handles().into_iter().find(|(n, _)| held(n, SEEN)) {
                    println!("{name}, {edge}: no handle: {why}");
                    continue;
                }
                // Called alone, the probe's ports hold every part, as the structure's output shows them.
                let whole = mr_core::known::whole(probe);
                for i in 0..FRAMES {
                    let got = frame(&mut p);
                    let stored: Vec<Option<Value>> = whole
                        .inputs
                        .iter()
                        .zip(&args)
                        .map(|(inp, a)| {
                            let o = named(&got, a.as_deref()?)?;
                            inp.stored.map(|s| (s.download)(&o.words, None, s.held))
                        })
                        .collect();
                    let inputs: Vec<Option<&Value>> = args
                        .iter()
                        .zip(&stored)
                        .map(|(a, s)| s.as_ref().or_else(|| p.handle(a.as_deref()?).ok()))
                        .collect();
                    let outside = mr_core::known::call(probe, &inputs).unwrap_or_else(|e| panic!("{name}, {edge}: {e}"));
                    let words = (whole.outputs[0].stored.unwrap().upload)(outside[0].as_ref().unwrap());
                    assert_eq!(words, *named(&got, "probed").unwrap().words, "{name}, {edge}, frame {i}: called from outside, {probe_name} differs from its node");
                }
                agreed += 1;
            }
        }
    }
    assert!(agreed > 0, "no open edge was called from outside");
    println!("{agreed} open edges called from outside, each agreeing with its probe's node");
}

#[test]
fn observing_on_and_off_while_running() {
    let of = [("spine", "prim"), ("spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu", "prim"), ("reference", "rays"), ("spine-mesh", "prim")];
    // Without lighting nothing reads the hits' orientation: observed, they hold it from then
    // on, and what gives it is made anew with its state (a world's cells, a mesh).
    for ((name, from), lit) in of.into_iter().flat_map(|g| [(g, true), (g, false)]) {
        let edits = 24.0;
        let mut g = structure(name);
        if !lit {
            // Lighting not requested by the view.
            let view = g.inputs.iter_mut().find(|i| i.name == "view").expect("a view");
            view.fields.retain(|(f, _)| f != "lighting");
        }
        let Some(plain) = compile(&g, true, edits) else {
            eprintln!("SKIPPED: {name}");
            continue;
        };
        let plain = run(&mut plain.unwrap(), 6);
        let k = g.edges.iter().position(|e| e.from.node == from).expect("an edge from it");
        let edge = shown(&g.edges[k]);
        let want = as_output(&g, &g.edges[k].from, 6, edits);
        let mut p = compile(&g, true, edits).unwrap().unwrap();
        let before = p.edge_shown(k).unwrap();
        let how = before.how.clone();
        assert_eq!(before.parts.is_empty(), !lit, "{name}: {before}");
        for (i, plain) in plain.iter().enumerate().take(2) {
            assert_eq!(&frame(&mut p), plain, "{name}, frame {i}");
        }
        assert!(p.observe(g.edges.len(), Some(SEEN)).is_err());
        assert!(p.observe(k, Some("image")).unwrap_err().contains("another output"));
        p.observe(k, Some(SEEN)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let report = p.edge_shown(k).unwrap();
        assert_eq!((report.how.clone(), report.observed.as_deref().map(|o| held(o, SEEN))), (how, Some(true)), "{report}");
        assert!(!report.parts.is_empty(), "{name}: {report}");
        for i in 2..4 {
            let got = frame(&mut p);
            same_frames(&got, &plain[i], &format!("{name}, observed, frame {i}"));
            assert_eq!(named(&got, SEEN), named(&want[i], SEEN), "{name}, frame {i}");
        }
        p.observe(k, None).unwrap();
        for (i, plain) in plain.iter().enumerate().skip(4) {
            assert_eq!(&frame(&mut p), plain, "{name}, no longer observed, frame {i}");
        }
        println!("{name}: {edge} observed from frame 2 to 3 of a running program, frames as before");
    }
}

/// Two observations, or an observation and an output, of one name are refused.
#[test]
fn a_name_observed_by_is_taken_once() {
    let edits = 0.0;
    let mut g = structure("spine");
    g.edges[0].observe = Some("image".into());
    let e = compile(&g, true, edits).unwrap().err().expect("a name taken twice");
    assert!(e.iter().any(|e| e.reason.contains("another output")), "{e:?}");
}

#[test]
fn an_edge_a_producer_reads_is_observed() {
    // The world streamed to the storage, and a second storage beside it in the world's
    // producer, reading the world there: that edge is the producer's.
    let edits = 24.0;
    let mut g = structure("spine");
    let k = g.edges.iter().position(|e| e.from.node == "world").expect("the world's edge");
    let mut plain_g = g.clone();
    plain_g.outputs.push((SEEN.into(), g.edges[k].from.clone()));
    let mut world = compile(&plain_g, false, edits).unwrap().unwrap_or_else(|e| panic!("{e:?}"));
    // The values the world gave so far, one a frame.
    let mut plain: Vec<Vec<Output>> = vec![];
    g.edges[k].asynchronous = true;
    let reader = g.nodes.iter().find(|n| n.id == g.edges[k].to.node).unwrap().clone();
    g.nodes.push(mr_core::structure::NodeSpec { id: "beside".into(), ..reader });
    let mut inner = g.edges[k].clone();
    inner.asynchronous = false;
    inner.to.node = "beside".into();
    inner.observe = Some(SEEN.into());
    let edge = shown(&inner);
    g.edges.push(inner);
    let mut p = compile(&g, true, edits).unwrap().unwrap_or_else(|e| panic!("{e:?}"));
    let report = p.edge_shown(g.edges.len() - 1).unwrap();
    assert!(report.observed.as_deref().is_some_and(|o| held(o, SEEN)), "{report}");
    // Each value seen is one the world gave, in the order it gave them; one more than once where
    // the producer runs again before the next is set (its input holds it until then).
    let (mut last, mut frames) = (0, 0);
    let mut arrive = |p: &mut Fed, world: &mut Fed, plain: &mut Vec<Vec<Output>>, at: &str| {
        let start = std::time::Instant::now();
        let (mut arrived, first) = (0, last);
        while arrived < 2 || last == first {
            assert!(start.elapsed().as_secs() < 30, "{at}: {arrived} values seen, the last {last}");
            plain.push(frame(world));
            let got = frame(p);
            let seen = named(&got, SEEN).unwrap_or_else(|| panic!("{at}, frame {frames}: not observed"));
            if seen.words.is_empty() {
                assert_eq!(seen.extent, None);
            } else {
                let j = plain.iter().position(|w| named(w, SEEN) == Some(seen)).unwrap_or_else(|| panic!("{at}, frame {frames}: a value the world never gave"));
                assert!(j >= last, "{at}, frame {frames}: the world's value {j} after {last}");
                last = j;
                arrived += 1;
            }
            frames += 1;
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        arrived
    };
    let arrived = arrive(&mut p, &mut world, &mut plain, "observed");
    // On the running program, observed no longer, then again: the producer, compiled anew on
    // its thread, goes on, and the values seen again follow those seen before.
    p.observe(g.edges.len() - 1, None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(p.edge_shown(g.edges.len() - 1).unwrap().observed, None);
    for i in 0..3 {
        plain.push(frame(&mut world));
        assert!(named(&frame(&mut p), SEEN).is_none(), "frame {i}: observed no longer");
    }
    p.observe(g.edges.len() - 1, Some(SEEN)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(p.edge_shown(g.edges.len() - 1).unwrap().observed.as_deref().map(|o| held(o, SEEN)), Some(true));
    let again = arrive(&mut p, &mut world, &mut plain, "observed again");
    println!("{edge}, read in the world's producer: {arrived} values seen, in order; {again} more observed again on the running program");
}

/// A probe with one input of type `ty`, its other inputs bound to edges of `g` of their types
/// that no producer reads, each observed (as `arg{j}`, marked in `g`): the probe and per
/// input the observation it takes (`None`: the input of `ty`).
fn probe_for(lib: &Library, g: &mut BuiltStructure, ty: std::any::TypeId) -> Option<(mr_core::Component, Vec<Option<String>>)> {
    'probes: for p in &lib.made().parts {
        let probe = p.component.clone();
        if p.meaning != Some(mr_core::Meaning::Probe) || probe.inputs.iter().filter(|p| p.ty == ty).count() != 1 {
            continue;
        }
        let (mut h, mut args) = (g.clone(), vec![]);
        for (j, inp) in probe.inputs.iter().enumerate() {
            if inp.ty == ty {
                args.push(None);
                continue;
            }
            let free = |e: &mr_core::structure::EdgeSpec| !e.asynchronous && e.observe.is_none() && carried(lib, &h, &e.to) == Some(inp.ty);
            let Some(e) = h.edges.iter().position(free) else { continue 'probes };
            h.edges[e].observe = Some(format!("arg{j}"));
            args.push(Some(format!("arg{j}")));
        }
        *g = h;
        return Some((probe, args));
    }
    None
}

/// `probe` called outside the program on `open` at its input of `ty`, its other inputs the
/// values observed in `got` as `args` say: its output's words.
fn probed(probe: &mr_core::Component, args: &[Option<String>], got: &[Output], open: &Value) -> Vec<u32> {
    let whole = mr_core::known::whole(probe);
    let stored: Vec<Option<Value>> = whole
        .inputs
        .iter()
        .zip(args)
        .map(|(inp, a)| {
            let s = inp.stored?;
            Some((s.download)(&named(got, a.as_deref()?)?.words, None, s.held))
        })
        .collect();
    let inputs: Vec<Option<&Value>> = stored.iter().map(|s| s.as_ref().or(Some(open))).collect();
    let out = mr_core::known::call(probe, &inputs).unwrap_or_else(|e| panic!("{e}"));
    (whole.outputs[0].stored.unwrap().upload)(out[0].as_ref().unwrap())
}

#[test]
fn open_functions_a_producer_reads_are_observed() {
    let lib = mr_parts::library();
    // The world (unchanging after its first value) streamed to the storage, and beside them
    // in the world's producer a second storage and a walk over it: the open functions on the
    // edge between those two are the producer's, called in its runs.
    let edits = 0.0;
    let mut g = structure("spine");
    let k = g.edges.iter().position(|e| e.from.node == "world").expect("the world's edge");
    let v = g.edges.iter().position(|e| e.to.node == "walk" && open(&lib, &g, &e.from)).expect("the walk's open input");
    let ty = carried(&lib, &g, &g.edges[v].to).expect("its type");
    // The reference: the volume of the plain structure's storage, probed once the world is in it.
    let mut plain_g = g.clone();
    plain_g.edges[v].observe = Some(SEEN.into());
    let (probe, args) = probe_for(&lib, &mut plain_g, ty).expect("a probe of the walk's input");
    let mut plain = compile(&plain_g, true, edits).unwrap().unwrap_or_else(|e| panic!("{e:?}"));
    let plain_frames = run(&mut plain, 3);
    let want = probed(&probe, &args, &plain_frames[2], plain.handle(SEEN).unwrap_or_else(|e| panic!("{e}")));
    let image = named(&plain_frames[2], "image").unwrap().clone();
    let empty = (mr_core::known::whole(&probe).inputs.iter().find(|p| p.ty == ty).unwrap().empty.expect("an empty value").native)();
    g.edges[k].asynchronous = true;
    for (id, of) in [("beside", g.edges[k].to.node.clone()), ("bwalk", "walk".to_string())] {
        let spec = g.nodes.iter().find(|n| n.id == of).unwrap().clone();
        g.nodes.push(mr_core::structure::NodeSpec { id: id.into(), ..spec });
    }
    let mut world = g.edges[k].clone();
    world.asynchronous = false;
    world.to.node = "beside".into();
    let mut inner = g.edges[v].clone();
    (inner.from.node, inner.to.node) = ("beside".into(), "bwalk".into());
    let edge = shown(&inner);
    g.edges.extend([world, inner.clone()]);
    let n = g.edges.len() - 1;
    let (_, args2) = probe_for(&lib, &mut g, ty).expect("the same probe");
    assert_eq!(args, args2);
    // Observed as compiled, and observed on the running program from its fifth frame.
    for running in [false, true] {
        let mut obs = g.clone();
        obs.edges[n].observe = (!running).then(|| SEEN.into());
        let mut p = compile(&obs, true, edits).unwrap().unwrap_or_else(|e| panic!("{e:?}"));
        frame(&mut p);
        if running {
            for _ in 0..3 {
                frame_on(&mut p);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(p.handles().is_empty());
            p.observe(n, Some(SEEN)).unwrap_or_else(|e| panic!("{e}"));
            // Nothing read `bwalk`, so the storage beside was not kept up: it starts over, and is
            // given the world as held now by the frame fed next.
            frame(&mut p);
        }
        assert_eq!(p.edge_shown(n).unwrap().observed.as_deref().map(|o| held(o, SEEN)), Some(true));
        let (mut arrived, mut i, mut got) = (0, 0, vec![]);
        let start = std::time::Instant::now();
        // Until the producer's and the frame's own both show the world.
        while arrived == 0 || named(&got, "image") != Some(&image) {
            assert!(start.elapsed().as_secs() < 30, "running {running}: the world's volume seen in {arrived} of {i} frames, the frame as before: {}", named(&got, "image") == Some(&image));
            got = frame_on(&mut p);
            let h = p.handle(SEEN).unwrap_or_else(|e| panic!("running {running}, frame {i}: {e}"));
            // Each frame the functions the producer's walk called in a run, over the state
            // that run left (the whole world), or the type's empty value where none arrived.
            let now = probed(&probe, &args, &got, h);
            if now == want {
                arrived += 1;
            } else {
                assert_eq!(now, probed(&probe, &args, &got, &empty), "running {running}, frame {i}: neither the world's volume nor the empty value");
            }
            i += 1;
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        println!("{edge} observed (running: {running}): the producer's volume in {arrived} of {i} frames, the empty value in the others");
    }
}
