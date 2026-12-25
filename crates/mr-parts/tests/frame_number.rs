//! The frame's number belongs to the view and is fed with it from outside, held only where a
//! reader reads it. A structure with a reader of it (spine with one refining its output, each
//! component that does and whose input reads the number, on each API its function offers) gives
//! another image on frames 1 and 2 and the same image when the same number is fed again, on
//! every API of a component the same words at one number; a structure with none (spine) holds the
//! part on no edge and hands out the same words on a still view while the number advances.
use std::sync::Arc;

use mr_core::{BuiltStructure, Library, Program, UnitSpec, structure::INPUT_PORT};
use mr_testing::{Framed, structure, outputs_at, unopened};

const SCREEN: [u32; 2] = [40, 25];

/// The words of every output, frame by frame.
type Frames = Vec<Vec<Arc<[u32]>>>;

/// Whether `part` is a part holding the frame's number, of any type offering one.
fn is_the_number(part: &str) -> bool {
    mr_parts::frame_numbers().iter().any(|f| f.part == part)
}

/// Whether `component` gives one output carrying one of its inputs.
fn refines(lib: &Library, component: &str) -> bool {
    lib.component(component).is_some_and(|c| c.outputs.len() == 1 && !c.outputs[0].carries.is_empty())
}

/// Whether `component`'s ports read the frame's number.
fn reads_the_number(lib: &Library, component: &str) -> bool {
    lib.listed(component).is_some_and(|(_, make)| make().inputs.iter().any(|p| p.reads.iter().any(|(r, _)| is_the_number(r))))
}

/// The ports of `g` (node or input node, port, whether an output) holding the frame's number.
fn holding_the_number(g: &BuiltStructure, lib: &Library) -> Vec<(String, &'static str)> {
    let mr_core::members::AsCompiled { structure: traced, library: lib } = mr_core::members::as_compiled(g, lib).unwrap();
    let mut out = vec![];
    for n in &traced.nodes {
        let held = traced.held(&n.id);
        let c = mr_core::parts::component(&lib, &traced, n).expect("a known component");
        let ports = held.inputs.iter().map(|(p, b)| (c.inputs.iter().find(|q| q.name == *p), *b));
        let ports = ports.chain(held.outputs.iter().map(|(p, b)| (c.outputs.iter().find(|q| q.name == *p), *b)));
        for (port, bits) in ports {
            let port = port.expect("a port of the node");
            if mr_core::parts::names(port, bits).into_iter().any(is_the_number) {
                out.push((n.id.clone(), port.name));
            }
        }
    }
    for i in &traced.inputs {
        let port = mr_core::input::stored_type(&lib, &i.ty).unwrap();
        if mr_core::parts::names(&port, traced.held(&i.name).output(INPUT_PORT)).into_iter().any(is_the_number) {
            out.push((i.name.clone(), INPUT_PORT));
        }
    }
    out
}

/// The words of every output of `p`'s frame numbered `n`.
fn numbered(p: &mut Program, n: u32) -> Vec<Arc<[u32]>> {
    mr_parts::frames::number(p, n).unwrap();
    outputs_at(p, SCREEN).unwrap().into_iter().map(|o| o.words).collect()
}

#[test]
fn a_reader_of_the_frame_s_number_varies_by_it_and_repeats_with_it() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let spine = structure("spine");
    let readers: Vec<&str> = lib.components().iter().map(|(c, _)| *c).filter(|c| reads_the_number(&lib, c)).collect();
    let mut ran = 0;
    for c in readers {
        if !refines(&lib, c) {
            println!("{c}: reads the number, refines no input: not shown here");
            continue;
        }
        let mut base = mr_testing::behind_the_output(&lib, &spine, c);
        base.topology.units.push(UnitSpec::on("gpu", &["gpu"]));
        let made = lib.listed(c).unwrap().1();
        let mut seen: Option<(String, Frames)> = None;
        for &api in &made.functions[0].apis {
            let native = lib.apis().iter().find(|(n, _)| *n == api).unwrap().1.facts.native;
            let mut g = base.clone();
            let node = g.nodes.iter_mut().find(|n| n.component == c).unwrap();
            (node.api, node.unit) = (Some(api.into()), (!native).then(|| "gpu".into()));
            let what = format!("{c} on {api}");
            assert!(!holding_the_number(&g, &lib).is_empty(), "{what}: the number held");
            let mut p = match Program::compile(&g, &lib) {
                Ok(p) => p,
                Err(e) => {
                    assert!(unopened(&e), "{what}: {e:?}");
                    eprintln!("SKIPPED {what}: {e:?}");
                    continue;
                }
            };
            let got: Frames = [1, 2, 1].map(|n| numbered(&mut p, n)).into();
            assert_ne!(got[0], got[1], "{what}: frames 1 and 2 alike");
            assert_eq!(got[0], got[2], "{what}: frame 1 fed again differs");
            match &seen {
                Some((first, words)) => assert_eq!(words, &got, "{what} unlike {first}"),
                None => seen = Some((what.clone(), got)),
            }
            println!("{what}: varies by the number");
            ran += 1;
        }
    }
    assert!(ran > 0, "no reader of the number ran");
}

#[test]
fn a_structure_reading_no_number_holds_none_and_stays_still_as_it_advances() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let g = structure("spine");
    assert!(!g.nodes.iter().any(|n| reads_the_number(&lib, &n.component)), "spine reads no number");
    assert_eq!(holding_the_number(&g, &lib), vec![], "ports holding the number");
    let mut p = match Program::compile(&g, &lib) {
        Ok(p) => mr_testing::fed(p),
        Err(e) => {
            assert!(unopened(&e), "{e:?}");
            eprintln!("SKIPPED: {e:?}");
            return;
        }
    };
    for (name, _) in p.inputs() {
        assert!(!p.input_element(&name).unwrap().parts.iter().any(|q| is_the_number(q)), "input `{name}` holds the number");
    }
    // The fused form taking over between two frames makes the outputs anew: its builds are
    // finished before the first frame, which checks it, so it runs from the second.
    p.program().finish_builds();
    // The fed program numbers its frames 1, 2, 3, ...: from the second on nothing changes.
    let frames: Frames = (0..4).map(|_| outputs_at(&mut p, SCREEN).unwrap().into_iter().map(|o| o.words).collect()).collect();
    for (k, pair) in frames.windows(2).enumerate().skip(1) {
        for (a, b) in pair[0].iter().zip(&pair[1]) {
            assert!(Arc::ptr_eq(a, b), "frame {}: an output handed out anew", k + 2);
        }
    }
}
