//! An output not asked for is not read back from the device: heights-gpu.graph with its
//! primary hits given as a second output beside the shaded one, both written by the GPU unit.
//! Two programs run the same frames, one asked for both outputs, one for the shaded one alone
//! (`Program::want_outputs`): the second reads one value a frame and the bytes of the hits
//! fewer (`Program::outputs_read`, `Program::downloaded`), its shaded value the same bit for
//! bit; asked for the hits again after frames that wrote them, it gives their newest value,
//! not the one it read before leaving them out; asked for all again (`None`), both.
use mr_core::compile::Output;
use mr_core::{Builds, Graph, Options, Program};
use mr_testing::{Framed, graph_text, unopened};

/// The graph's shaded output and the second one given beside it.
const SHOWN: &str = "image";
const SECOND: &str = "hits";

/// The shipped graph with `prim.hits` given as a second output.
fn two_outputs() -> Graph {
    let text = graph_text("heights-gpu.graph") + &format!("output {SECOND} = prim.hits\n");
    Graph::parse(&text).unwrap()
}

/// The graph compiled and fed with the tests' world; `None` where no device opens.
fn program(g: &Graph) -> Option<mr_parts::Fed> {
    let wait = Options { builds: Builds::Wait, ..Options::default() };
    match Program::compile_with(g, &mr_parts::library(), wait) {
        Ok(p) => Some(mr_testing::fed(p)),
        Err(e) if unopened(&e) => {
            eprintln!("SKIPPED: {e:?}");
            None
        }
        Err(e) => panic!("{e:?}"),
    }
}

/// The words of the outputs given, by name, in their order.
fn words(o: &[Output]) -> Vec<(String, Vec<u32>)> {
    o.iter().map(|o| (o.name.clone(), o.words.to_vec())).collect()
}

/// The words of output `name` among `o`.
fn of<'a>(o: &'a [(String, Vec<u32>)], name: &str) -> &'a [u32] {
    &o.iter().find(|o| o.0 == name).unwrap_or_else(|| panic!("no output {name}")).1
}

/// One frame with the view moved to `shift` (nothing moved when `None`): the outputs given,
/// the values read back and the bytes downloaded.
fn frame(p: &mut mr_parts::Fed, shift: Option<f64>) -> (Vec<(String, Vec<u32>)>, usize, usize) {
    if let Some(s) = shift {
        p.program().set_input_field("view", "shift", s).unwrap();
    }
    let o = words(&p.outputs().unwrap());
    (o, p.program().outputs_read(), p.program().downloaded())
}

#[test]
fn an_output_not_asked_for_is_not_read_back_from_the_device() {
    let g = two_outputs();
    let (Some(mut all), Some(mut one)) = (program(&g), program(&g)) else { return };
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
