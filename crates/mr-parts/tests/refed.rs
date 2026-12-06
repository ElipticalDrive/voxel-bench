//! A knob changed live remakes its node, its state starting over as at the first frame: a
//! storage made anew is filled again from the world, as at the first frame. For every storage
//! fitting the spine (spine.graph, its storage's component swapped) and every knob it declares,
//! set to another value (each mode other than its default; a magnitude: twice its default, or
//! 1), the image of the frame after `Program::set_knob` equals the image of a program compiled
//! with that knob value from the start: the same world, the same camera. A value a fresh program
//! refuses is skipped, saying so.
use mr_testing::{frame, graph, unopened};

use mr_core::{Graph, Program};
use mr_parts::image::Image;

const SCREEN: [u32; 2] = [160, 100];

/// The image a fed program of `g` shows at its second frame, after `change` between the frames.
fn image(g: &Graph, change: impl FnOnce(&mut Program) -> Result<(), String>) -> Result<Image, String> {
    let lib = mr_parts::library();
    let mut p = Program::compile(g, &lib).map(mr_testing::fed).map_err(|e| format!("{e:?}"))?;
    frame(&mut p, SCREEN).map_err(|e| e.to_string())?;
    change(&mut p)?;
    let images = frame(&mut p, SCREEN).map_err(|e| e.to_string())?;
    Ok(images.into_iter().find(|(n, _)| n == "image").expect("an image").1)
}

#[test]
fn a_storage_remade_by_a_knob_is_filled_again_from_the_world() {
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let spine = graph("spine.graph");
    let store = mr_testing::storage(&spine).id.clone();
    if let Err(e) = Program::compile(&spine, &lib) {
        assert!(unopened(&e), "{e:?}");
        eprintln!("SKIPPED: {e:?}");
        return;
    }
    let (mut storages, mut knobs) = (0, 0);
    for (c, make) in lib.components() {
        let mut g = spine.clone();
        g.nodes.iter_mut().find(|n| n.id == store).unwrap().component = c.to_string();
        if Program::compile(&g, &lib).is_err() {
            continue;
        }
        storages += 1;
        for k in &make().knobs {
            let values: Vec<f64> = match k.modes {
                [] => vec![if k.default == 0.0 { 1.0 } else { k.default * 2.0 }],
                modes => modes.iter().map(|m| m.value).filter(|&v| v != k.default).collect(),
            };
            for value in values {
                let what = format!("{c}, knob `{}` at {value}", k.name);
                let mut fresh = g.clone();
                fresh.nodes.iter_mut().find(|n| n.id == store).unwrap().knobs.push((k.name.into(), value));
                let expected = match image(&fresh, |_| Ok(())) {
                    Ok(i) => i,
                    Err(e) => {
                        eprintln!("SKIPPED {what}: a fresh program refuses it: {e}");
                        continue;
                    }
                };
                let got = image(&g, |p| p.set_knob(&store, k.name, value)).unwrap_or_else(|e| panic!("{what}: {e}"));
                assert_eq!(got.matching(&expected), 1.0, "{what}: the image after the change");
                knobs += 1;
            }
        }
    }
    eprintln!("{storages} storages, {knobs} knob values");
    assert!(storages >= 2 && knobs >= 1, "{storages} storages, {knobs} knob values");
}
