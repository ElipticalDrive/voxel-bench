//! An output asked for where it lives is not read back: heights-gpu.graph with its primary hits
//! (written by the GPU unit) and its view (an input, on the host) given beside the shaded
//! output. Two programs run the same frames, one handing every output out as words, one asked
//! for the shaded output and the view where they live (`Program::take_where_it_lives`):
//! the second downloads the shaded output's bytes fewer (`Program::downloaded`), names its
//! buffer instead (`Output::lives`), which holds the words the first got in the same frame
//! (`Program::read_lives`, after the counts); the view, living on the host, comes as
//! its words all the same, the same words (one `Arc`) on a frame that did not change them.
//! The hits left out as well (`Program::want_outputs`), their bytes are not downloaded either.
use std::sync::Arc;

use mr_core::compile::Output;
use mr_core::{Builds, Graph, Options, Program};
use mr_testing::{Framed, graph_text, unopened};

/// The graph's shaded output and the two given beside it.
const SHOWN: &str = "image";
const HITS: &str = "hits";
const VIEW: &str = "seen";

/// The shipped graph with `prim.hits` and the view given as outputs.
fn three_outputs() -> Graph {
    let more = format!("output {HITS} = prim.hits\noutput {VIEW} = view\n");
    Graph::parse(&(graph_text("heights-gpu.graph") + &more)).unwrap()
}

/// The graph compiled and fed with the tests' world, its built code not compared with the
/// dynamic form (a comparison reads every value it compares); `None` where no device opens.
fn program(g: &Graph) -> Option<mr_parts::Fed> {
    let wait = Options { builds: Builds::Wait, swap_checks: 0, ..Options::default() };
    match Program::compile_with(g, &mr_parts::library(), wait) {
        Ok(p) => Some(mr_testing::fed(p)),
        Err(e) if unopened(&e) => {
            eprintln!("SKIPPED: {e:?}");
            None
        }
        Err(e) => panic!("{e:?}"),
    }
}

/// Output `name` among `o`.
fn of<'a>(o: &'a [Output], name: &str) -> &'a Output {
    o.iter().find(|o| o.name == name).unwrap_or_else(|| panic!("no output {name}"))
}

/// One frame with the view moved to `shift` (nothing moved when `None`): the outputs given
/// and the bytes downloaded.
fn frame(p: &mut mr_parts::Fed, shift: Option<f64>) -> (Vec<Output>, usize) {
    if let Some(s) = shift {
        p.program().set_input_field("view", "shift", s).unwrap();
    }
    let o = p.outputs().unwrap();
    (o, p.program().downloaded())
}

#[test]
fn an_output_asked_for_where_it_lives_is_not_read_back() {
    let g = three_outputs();
    let (Some(mut words), Some(mut lives)) = (program(&g), program(&g)) else { return };
    assert!(lives.program().take_where_it_lives(&[SHOWN, "none"]).unwrap_err().contains("none"));
    lives.program().take_where_it_lives(&[SHOWN, VIEW]).unwrap();
    let mut last_view: Option<Arc<[u32]>> = None;
    for s in [None, Some(-0.6), None, Some(-0.4)] {
        let (a, a_bytes) = frame(&mut words, s);
        let (b, b_bytes) = frame(&mut lives, s);
        let (shown, place) = (of(&a, SHOWN), of(&b, SHOWN));
        assert!(shown.lives.is_none(), "{s:?}: handed out as words unless asked");
        let place = place.lives.clone().unwrap_or_else(|| panic!("{s:?}: the shaded output lives"));
        assert!(of(&b, SHOWN).words.is_empty(), "{s:?}: no words where it lives");
        assert_eq!(place.words, shown.words.len(), "{s:?}: its buffer as long as the words");
        assert_eq!(b_bytes + 4 * shown.words.len(), a_bytes, "{s:?}: the shaded one not read");
        assert_eq!(of(&b, HITS), of(&a, HITS), "{s:?}: the hits as words, alike");
        let view = of(&b, VIEW);
        assert!(view.lives.is_none() && !view.words.is_empty(), "{s:?}: on the host: words");
        assert_eq!(view.words, of(&a, VIEW).words, "{s:?}: the view's words");
        if s.is_none() && let Some(l) = &last_view {
            assert!(Arc::ptr_eq(l, &view.words), "{s:?}: an unchanged view, the same words");
        }
        last_view = Some(view.words.clone());
        let held = lives.program().read_lives(&place);
        assert_eq!(held, &shown.words[..], "{s:?}: its buffer holds the words of the other run");
    }
    // The hits not asked for either: neither they nor the shaded output downloaded.
    lives.program().want_outputs(Some(&[SHOWN, VIEW])).unwrap();
    let (a, a_bytes) = frame(&mut words, Some(-0.2));
    let (b, b_bytes) = frame(&mut lives, Some(-0.2));
    let bytes = |name: &str| 4 * of(&a, name).words.len();
    assert_eq!(b.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(), [SHOWN, VIEW]);
    assert_eq!(b_bytes + bytes(SHOWN) + bytes(HITS), a_bytes, "neither the hits nor the shaded");
    let held = lives.program().read_lives(of(&b, SHOWN).lives.as_ref().unwrap());
    assert_eq!(held, &of(&a, SHOWN).words[..]);
}
