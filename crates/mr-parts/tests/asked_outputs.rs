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
use std::time::Instant;

use mr_core::compile::{Format, Output, Shared};
use mr_core::{Builds, BuiltStructure, Options, Program};
use mr_testing::{Framed, opened, structure, show, unopened};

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
