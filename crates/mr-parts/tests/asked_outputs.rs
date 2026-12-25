//! An output not asked for is not read back from the device: heights on the GPU with its
//! primary hits given as a second output beside the shaded one, both written by the GPU unit.
//! Two programs run the same frames, one asked for both outputs, one for the shaded one alone
//! (`Program::want_outputs`): the second reads one value a frame and the bytes of the hits
//! fewer (`Program::outputs_read`, `Program::downloaded`), its shaded value the same bit for
//! bit; asked for the hits again after frames that wrote them, it gives their newest value,
//! not the one it read before leaving them out; asked for all again (`None`), both.
//!
//! An output asked for where it lives is not read back: heights on the GPU with its primary hits
//! (written by the GPU unit) and its view (an input, on the host) given beside the shaded
//! output. Two programs run the same frames, one handing every output out as words, one asked
//! for the shaded output and the view where they live (`Program::give_as`, `Format::Here`):
//! the second downloads the shaded output's bytes fewer (`Program::downloaded`), names its
//! buffer instead (`Output::lives`), which holds the words the first got in the same frame
//! (`Program::read_lives`, after the counts); the view, living on the host, comes as
//! its words all the same (the view, a structure output, holds the frame's number, so its words change each frame).
//! The hits left out as well (`Program::want_outputs`), their bytes are not downloaded either.
//! Asked for in memory shared between processes (`Format::Shared`), the shaded output is not
//! downloaded either; the memory given, opened as another program opens it, holds its words, and
//! those of the frame before while that is held. Read back in a frame before and not made again,
//! it is given in either way all the same.
//!
//! An output not asked for is not computed: asked for the hits alone, the program is compiled
//! anew without the calls the shaded output alone reads, once, and gives the hits of the program
//! computing both, bit for bit; built in the background, the running program gives the hits each
//! frame until the new one takes over (`Program::asking`).
//!
//! Outputs no edge joins, each made by a part of its own: one not asked for, its part runs nothing,
//! nor does what that part alone reads; a part reading the same source goes on at its pace, and the
//! changes the source made meanwhile reach the part left out once it is asked for again, each once.
use std::sync::{Arc, atomic::{AtomicU64, Ordering}};
use std::time::Instant;

use mr_core::compile::{Format, Output, Shared};
use mr_core::{Access, Builds, BuiltStructure, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Library, Merge, Options, Out, Port, Program, Read, Stored, Value, Write};
use mr_testing::{Framed, built, opened, structure, show, unopened};

/// The structure's shaded output and the two given beside it.
const SHOWN: &str = "image";
const SECOND: &str = "hits";
const VIEW: &str = "seen";

/// The shipped structure with `prim.hits` given as a second output, and the view as a third where
/// `view`.
fn outputs(view: bool) -> BuiltStructure {
    let mut g = structure("heights walk.place=gpu prim.place=gpu shade.place=gpu");
    show(&mut g, SECOND, "prim.hits");
    if view {
        show(&mut g, VIEW, "view");
    }
    g
}

/// The structure compiled and fed with the tests' world, its built code compared with the dynamic
/// form only where `compared` (a comparison reads every value it compares); `None` where no
/// device opens.
fn program(g: &BuiltStructure, compared: bool) -> Option<mr_parts::Fed> {
    let mut wait = Options { builds: Builds::Wait, ..Options::default() };
    if !compared {
        wait.swap_checks = 0;
    }
    compiled(g, wait)
}

/// The structure compiled with `options` and fed with the tests' world; `None` where no device
/// opens.
fn compiled(g: &BuiltStructure, options: Options) -> Option<mr_parts::Fed> {
    match Program::compile_with(g, &mr_parts::library(), options) {
        Ok(p) => Some(mr_testing::fed(p)),
        Err(e) if unopened(&e) => {
            eprintln!("SKIPPED: {e:?}");
            None
        }
        Err(e) => panic!("{e:?}"),
    }
}

/// One frame with the view moved to `shift` (nothing moved when `None`): the outputs given,
/// the values read back and the bytes downloaded.
fn outputs_of(p: &mut mr_parts::Fed, shift: Option<f64>) -> (Vec<Output>, usize, usize) {
    if let Some(s) = shift {
        p.program().set_input_field("view", "shift", s).unwrap();
    }
    let o = p.outputs().unwrap();
    (o, p.program().outputs_read(), p.program().downloaded())
}

/// [`outputs_of`], the outputs as their words by name, in their order.
fn frame(p: &mut mr_parts::Fed, shift: Option<f64>) -> (Vec<(String, Vec<u32>)>, usize, usize) {
    let (o, read, bytes) = outputs_of(p, shift);
    (o.iter().map(|o| (o.name.clone(), o.words.to_vec())).collect(), read, bytes)
}

/// The words of output `name` among `o`.
fn of<'a>(o: &'a [(String, Vec<u32>)], name: &str) -> &'a [u32] {
    &o.iter().find(|o| o.0 == name).unwrap_or_else(|| panic!("no output {name}")).1
}

/// Output `name` among `o`.
fn output<'a>(o: &'a [Output], name: &str) -> &'a Output {
    o.iter().find(|o| o.name == name).unwrap_or_else(|| panic!("no output {name}"))
}

#[test]
fn an_output_not_asked_for_is_not_read_back_from_the_device() {
    let g = outputs(false);
    let (Some(mut all), Some(mut one)) = (program(&g, true), program(&g, true)) else { return };
    let names = |o: &[(String, Vec<u32>)]| o.iter().map(|o| o.0.clone()).collect::<Vec<_>>();
    // (1) Both asked for (as a program starts): both read back.
    let first = frame(&mut all, None);
    assert_eq!(names(&first.0), [SHOWN, SECOND]);
    assert_eq!(first.1, 2);
    assert_eq!(frame(&mut one, None).0, first.0, "the same first frame");
    // (2) One asked for: per frame that one alone is read, the hits' bytes not downloaded,
    // its value that of the run asking for both, bit for bit.
    one.program().want_outputs(Some(&[SHOWN])).unwrap();
    let shifts = [-0.6, -0.4, -0.2];
    let mut last = first.0.clone();
    for s in shifts {
        let (a, a_read, a_bytes) = frame(&mut all, Some(s));
        let (b, b_read, b_bytes) = frame(&mut one, Some(s));
        assert_eq!((a_read, b_read), (2, 1), "shift {s}");
        assert_eq!(names(&b), [SHOWN], "shift {s}");
        assert_eq!(of(&b, SHOWN), of(&a, SHOWN), "shift {s}: the shaded output, bit for bit");
        let hits = 4 * of(&a, SECOND).len();
        assert_eq!(b_bytes + hits, a_bytes, "shift {s}: the hits not downloaded");
        last = a;
    }
    assert_ne!(of(&last, SECOND), of(&first.0, SECOND), "the frames between moved the hits");
    // (3) The hits asked for again after frames that wrote them: their newest value, not the
    // one read before they were left out.
    one.program().want_outputs(Some(&[SECOND])).unwrap();
    let (b, b_read, _) = frame(&mut one, None);
    assert_eq!(b, [(SECOND.to_string(), of(&last, SECOND).to_vec())]);
    assert_eq!(b_read, 1);
    // (4) None: all again, as the run asking for both.
    one.program().want_outputs(None).unwrap();
    let (a, _, _) = frame(&mut all, Some(0.0));
    let (b, b_read, _) = frame(&mut one, Some(0.0));
    assert_eq!(b, a, "all asked for again: both, as the run asking for both");
    assert_eq!(b_read, 2);
}

#[test]
fn an_output_asked_for_where_it_lives_is_not_read_back() {
    let g = outputs(true);
    let (Some(mut words), Some(mut lives)) = (program(&g, false), program(&g, false)) else { return };
    assert!(lives.program().give_as(&[(SHOWN, Format::Here), ("none", Format::Here)]).unwrap_err().contains("none"));
    lives.program().give_as(&[(SHOWN, Format::Here), (VIEW, Format::Here)]).unwrap();
    for s in [None, Some(-0.6), None, Some(-0.4)] {
        let (a, _, a_bytes) = outputs_of(&mut words, s);
        let (b, _, b_bytes) = outputs_of(&mut lives, s);
        let (shown, place) = (output(&a, SHOWN), output(&b, SHOWN));
        assert!(shown.lives.is_none(), "{s:?}: handed out as words unless asked");
        let place = place.lives.clone().unwrap_or_else(|| panic!("{s:?}: the shaded output lives"));
        assert!(output(&b, SHOWN).words.is_empty(), "{s:?}: no words where it lives");
        assert_eq!(place.words, shown.words.len(), "{s:?}: its buffer as long as the words");
        assert_eq!(b_bytes + 4 * shown.words.len(), a_bytes, "{s:?}: the shaded one not read");
        assert_eq!(output(&b, SECOND), output(&a, SECOND), "{s:?}: the hits as words, alike");
        let view = output(&b, VIEW);
        assert!(view.lives.is_none() && !view.words.is_empty(), "{s:?}: on the host: words");
        assert!(view.instead.as_ref().is_some_and(|why| why.contains("on the host")), "{s:?}: why, said: {:?}", view.instead);
        assert_eq!(view.words, output(&a, VIEW).words, "{s:?}: the view's words");
        let held = lives.program().read_lives(&place).unwrap();
        assert_eq!(held, &shown.words[..], "{s:?}: its buffer holds the words of the other run");
    }
    // The hits not asked for either: neither they nor the shaded output downloaded.
    lives.program().want_outputs(Some(&[SHOWN, VIEW])).unwrap();
    let (a, _, a_bytes) = outputs_of(&mut words, Some(-0.2));
    let (b, _, b_bytes) = outputs_of(&mut lives, Some(-0.2));
    let bytes = |name: &str| 4 * output(&a, name).words.len();
    assert_eq!(b.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(), [SHOWN, VIEW]);
    assert_eq!(b_bytes + bytes(SHOWN) + bytes(SECOND), a_bytes, "neither the hits nor the shaded");
    let held = lives.program().read_lives(output(&b, SHOWN).lives.as_ref().unwrap()).unwrap();
    assert_eq!(held, &output(&a, SHOWN).words[..]);
}

#[test]
fn an_output_asked_for_shared_is_not_read_back() {
    let g = outputs(true);
    let (Some(mut words), Some(mut shared)) = (program(&g, false), program(&g, false)) else { return };
    shared.program().give_as(&[(SHOWN, Format::Shared), (VIEW, Format::Shared)]).unwrap();
    let mut before: Option<(Shared, Vec<u32>)> = None;
    for s in [None, Some(-0.6), None, Some(-0.4)] {
        let (a, _, a_bytes) = outputs_of(&mut words, s);
        let (b, _, b_bytes) = outputs_of(&mut shared, s);
        let (shown, given) = (output(&a, SHOWN), output(&b, SHOWN));
        if let Some(why) = &given.instead {
            assert_eq!(given.words, shown.words, "refused, it comes as words");
            return eprintln!("SKIPPED: not shared here: {why}");
        }
        assert!(given.words.is_empty(), "{s:?}: no words");
        assert_eq!(b_bytes + 4 * shown.words.len(), a_bytes, "{s:?}: the shaded one not read");
        assert_eq!(output(&b, SECOND), output(&a, SECOND), "{s:?}: the hits as words, alike");
        let view = output(&b, VIEW);
        assert!(view.shared.is_none() && view.words == output(&a, VIEW).words, "{s:?}: on the host: words");
        assert!(view.instead.as_ref().is_some_and(|why| why.contains("on the host")), "{s:?}: why, said: {:?}", view.instead);
        let given = given.shared.clone().expect("shared, or why not");
        assert_eq!(opened(&given).unwrap().words(), shown.words[..], "{s:?}: it holds the words of the other run");
        if let Some((held, was)) = before {
            assert_eq!(opened(&held).unwrap().words(), was, "{s:?}: the one before, still held, as it was");
        }
        before = Some((given, shown.words.to_vec()));
    }
}

/// Read back once and not made again since, a value still lives on its device: asked for there, or
/// in shared memory, after its words, it is given so though nothing runs anew.
#[test]
fn an_output_read_back_before_is_given_where_it_lives_though_nothing_changed() {
    let Some(mut p) = program(&outputs(false), false) else { return };
    for format in [Format::Here, Format::Shared] {
        p.program().give_as(&[]).unwrap();
        let words = output(&outputs_of(&mut p, None).0, SHOWN).words.to_vec();
        p.program().give_as(&[(SHOWN, format)]).unwrap();
        let given = output(&outputs_of(&mut p, None).0, SHOWN).clone();
        assert!(!given.instead.as_ref().is_some_and(|why| why.contains("on the host")), "{format:?}: {:?}", given.instead);
        let held = match (&given.lives, &given.shared) {
            (Some(lives), _) => p.program().read_lives(lives).unwrap(),
            (_, Some(shared)) => opened(shared).unwrap().words().to_vec(),
            _ => return eprintln!("SKIPPED: not shared here: {:?}", given.instead),
        };
        assert!(given.words.is_empty() && held == words, "{format:?}: what was read before");
    }
}

#[test]
fn an_output_not_asked_for_is_not_computed() {
    let g = outputs(false);
    let background = Options { narrow_after: 0, swap_checks: 0, ..Options::default() };
    let (Some(mut all), Some(mut one)) = (program(&g, false), compiled(&g, background)) else {
        return;
    };
    let before = one.program().calls();
    frame(&mut all, None);
    frame(&mut one, None);
    let asked = Instant::now();
    one.program().want_outputs(Some(&[SECOND])).unwrap();
    let asking_took = asked.elapsed();
    // The old program runs on until the new one is ready: every frame gives the hits.
    let mut frames = 0;
    while one.program().asking().switches == 0 {
        let (b, _, _) = frame(&mut one, None);
        assert_eq!(b.iter().map(|o| o.0.as_str()).collect::<Vec<_>>(), [SECOND]);
        frames += 1;
        assert!(asked.elapsed().as_secs() < 600, "never taken over");
    }
    let asking = one.program().asking();
    let after = one.program().calls();
    eprintln!(
        "asked in {asking_took:?}; compiled in {:?}; {frames} frames ran meanwhile; calls {} -> {}",
        asking.compiles,
        before.len(),
        after.len()
    );
    assert_eq!((asking.switches, asking.compiles.len()), (1, 1));
    assert_eq!(asking.computes, Some(vec![SECOND.to_string()]));
    let fewer = after.len() < before.len() && after.iter().all(|c| before.contains(c));
    assert!(fewer, "{before:?} -> {after:?}");
    for s in [-0.6, -0.4] {
        let (a, _, _) = frame(&mut all, Some(s));
        let (b, _, _) = frame(&mut one, Some(s));
        assert_eq!(of(&b, SECOND), of(&a, SECOND), "shift {s}: the hits, bit for bit");
    }
}

/// A planted list of steps, a type whose values are changes, joined end to end.
struct Steps(Vec<u32>);

fn steps(name: &'static str) -> Port {
    let upload = |v: &Value| v.downcast_ref::<Steps>().expect("steps").0.clone();
    Port::of::<Steps>(name).stored(Stored::new(1, upload, |w, _, _| Box::new(Steps(w.to_vec())))).changes(mr_core::end_to_end)
}

/// Every step taken so far.
fn taken(name: &'static str) -> Port {
    let upload = |v: &Value| v.downcast_ref::<Vec<u32>>().expect("numbers").clone();
    Port::of::<Vec<u32>>(name).stored(Stored::new(1, upload, |w, _, _| Box::new(w.to_vec())))
}

/// How many runs each planted node made, by its knob `at`.
type Runs = Arc<[AtomicU64; 5]>;

/// Gives `[n]` in its nth run.
struct Step(Runs, usize);
impl DynNode for Step {
    fn call(&mut self, _: usize, io: &mut Io) {
        let n = self.0[self.1].fetch_add(1, Ordering::SeqCst) + 1;
        io.put(0, Steps(vec![n as u32]));
    }
}

/// Gives every step it took so far, in the order taken.
struct Gather(Runs, usize, Vec<u32>);
impl DynNode for Gather {
    fn call(&mut self, _: usize, io: &mut Io) {
        self.0[self.1].fetch_add(1, Ordering::SeqCst);
        self.2.extend(&io.input::<Steps>(0).0);
        io.put(0, self.2.clone());
    }
}

/// The library with the planted `step` and `gather`, counting their runs in `runs`.
fn counting(runs: &Runs) -> Library {
    let mut lib = mr_parts::library();
    let native: Vec<&'static str> = lib.apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect();
    let planted = |inputs: Vec<Port>, output: Port, new: fn(Runs, usize) -> Box<dyn DynNode>| {
        let (runs, apis) = (runs.clone(), native.clone());
        mr_core::component_maker(move || {
            let runs = runs.clone();
            Component {
                functions: vec![FnDecl {
                    reads: (0..inputs.len()).map(|input| Read::Input { input, how: Access::AtAny }).collect(),
                    writes: vec![Write::Output { port: 0, how: Out::One }],
                    apis: apis.clone(),
                    pure: false,
                    ..FnDecl::new("run", Domain::Once)
                }],
                inputs: inputs.clone(),
                outputs: vec![output.clone()],
                knobs: vec![KnobDecl { name: "at", ..Default::default() }],
                ..Component::new("A planted node.", mr_core::node_maker(move |k| new(runs.clone(), k.get("at") as usize)))
            }
        })
    };
    let step = planted(vec![], steps("out"), |runs, at| Box::new(Step(runs, at)));
    let gather = planted(vec![steps("in").asynchronous()], taken("out"), |runs, at| Box::new(Gather(runs, at, vec![])));
    lib.components_mut().extend([("step", step), ("gather", gather)]);
    lib
}

#[test]
fn an_output_a_part_of_its_own_makes_costs_nothing_while_not_asked_for() {
    // `both` is read by `a` and `b`, `alone` by `c`: five parts, three making an output.
    let [both, a, b, alone, c] = [0, 1, 2, 3, 4];
    let g = built(|s| {
        let source = |name, at: usize| s.node("step").named(name).knob("at", at as i32);
        let (shared, own) = (source("both", both), source("alone", alone));
        for (name, at, from) in [("a", a, shared), ("b", b, shared), ("c", c, own)] {
            let n = s.node("gather").named(name).knob("at", at as i32);
            n.read("in", from.out("out")).asynchronous();
            s.output(n.out("out")).named(name);
        }
    });
    let runs: Runs = Arc::default();
    // Its producers run once at most after each run of the caller's part.
    let options = Options { narrow_after: 0, builds: Builds::Wait, deterministic: true, merge: Merge::Off, ..Options::default() };
    let mut p = Program::compile_with(&g, &counting(&runs), options).unwrap_or_else(|e| panic!("{e:?}"));
    let count = || [both, a, b, alone, c].map(|k| runs[k].load(Ordering::SeqCst));
    // One run of the caller's part: the steps `name` gave, each once and in order.
    let frame = |p: &mut Program, name: &str| -> u64 {
        let out = p.next_values().unwrap();
        let got = out.iter().find(|o| o.name == name).unwrap_or_else(|| panic!("no output {name}")).words.to_vec();
        assert!(got.iter().copied().eq(1..=got.len() as u32), "{name}: {got:?}");
        got.len() as u64
    };
    (0..5).for_each(|_| _ = frame(&mut p, "b"));
    p.want_outputs(Some(&["a"])).unwrap();
    assert_eq!(p.asking().switches, 1);
    let left = count();
    assert!(left.iter().all(|&n| n > 0), "every part ran while asked for: {left:?}");
    let shown: Vec<u64> = (0..20).map(|_| frame(&mut p, "a")).collect();
    let hidden = count();
    assert_eq!([b, alone, c].map(|k| hidden[k]), [b, alone, c].map(|k| left[k]), "left out, they run nothing: {left:?} -> {hidden:?}");
    assert_eq!([both, a].map(|k| hidden[k]), [both, a].map(|k| left[k] + 20), "asked for, each runs in every frame");
    assert!(shown[19] >= shown[0] + 19, "what is asked for goes on at its pace: {shown:?}");
    // Asked for again: they go on, `b` taking every step made meanwhile.
    p.want_outputs(None).unwrap();
    let took = (0..5).map(|_| frame(&mut p, "b")).last().unwrap();
    assert!(took >= hidden[both], "{took} of the {} steps made while it was left out", hidden[both]);
    let again = count();
    assert!([b, alone, c].iter().all(|&k| again[k] > hidden[k]), "{hidden:?} -> {again:?}");
}
