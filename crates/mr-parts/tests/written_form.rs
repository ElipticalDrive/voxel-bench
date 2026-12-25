//! Every value of a type stating its form is written in it, by the system, whatever wrote it: a
//! planted writer of a bare colour above any top (`bright`) and a planted reader halving it
//! (`half`), neither forming what it writes, give their colours saturated at 2^headroom, below
//! zero kept: in the dynamic form, built, fused and on the GPU, alike.
//! Both are of [`mr_parts::planted::bare`], their ports found by what they are.
use mr_core::{Builds, Component, BuiltStructure, Options, Program};
use mr_parts::planted;
use mr_parts::planted::bare::{bright, found, half, library};
use mr_testing::{built, placed};

/// The structure at `headroom`, its outputs `half` and, if `both`, `bright` (an edge observed is
/// not fused), its nodes on the GPU if `gpu`.
fn structure(headroom: u32, both: bool, gpu: bool) -> BuiltStructure {
    let f = found();
    built(|s| {
        let unit = gpu.then(|| s.unit(&["gpu"]).named("gpu"));
        let view = s.input(&f.input).named("view").field("w", 8).field("h", 4).field(f.knob, headroom as i32);
        let b = placed(s.node("bright").named("b"), unit);
        let h = placed(s.node("half").named("h"), unit);
        b.read("view", view);
        h.read("view", view);
        h.read("colour", b.out("colour"));
        s.output(h.out("colour")).named("half");
        if both {
            s.output(b.out("colour")).named("bright");
        }
    })
}

/// The first value of each output of one frame (every value of it alike), or none where the
/// devices are lacking.
fn first(g: &BuiltStructure, options: Options) -> Option<Vec<(String, [f32; 3])>> {
    let mut p = match Program::compile_with(g, &library(), options) {
        Ok(p) => p,
        Err(e) if mr_testing::unopened(&e) => return None,
        Err(e) => panic!("{e:?}"),
    };
    let mut got: Vec<(String, [f32; 3])> = p
        .next_stored()
        .unwrap_or_else(|f| panic!("{f}"))
        .into_iter()
        .map(|(n, w, _)| {
            let c = [0, 1, 2].map(|k| f32::from_bits(w[k]));
            assert!(w.chunks(3).all(|e| e == &w[..3]), "{n}: values unlike");
            (n, c)
        })
        .collect();
    got.sort_by(|a, b| a.0.cmp(&b.0));
    Some(got)
}

/// What each output gives at `headroom`: the bare colours saturated at 2^headroom.
fn expected(headroom: u32, both: bool) -> Vec<(String, [f32; 3])> {
    let top = (1u32 << headroom) as f32;
    let bright = planted::BRIGHT.map(|x| x.min(top));
    let mut e = vec![("half".to_string(), bright.map(|x| (x * 0.5).min(top)))];
    if both {
        e.insert(0, ("bright".to_string(), bright));
    }
    e
}

/// Dynamic (the first frame of a build in the background), built unfused and built fused.
fn ways() -> [(&'static str, Options); 3] {
    let default = Options::default();
    [
        ("dynamic", Options { builds: Builds::Background, swap_checks: 0, ..default }),
        ("built", Options { builds: Builds::Wait, fuse: false, ..default }),
        ("fused", Options { builds: Builds::Wait, ..default }),
    ]
}

#[test]
fn a_bare_colour_above_the_top_is_written_at_the_top_on_the_cpu() {
    for headroom in [0, 2] {
        for both in [true, false] {
            for (way, options) in ways() {
                let got = first(&structure(headroom, both, false), options).expect("the CPU");
                assert_eq!(got, expected(headroom, both), "{way}, headroom {headroom}, bright observed: {both}");
            }
        }
    }
}

#[test]
fn a_bare_colour_above_the_top_is_written_at_the_top_on_the_gpu() {
    for headroom in [0, 2] {
        for both in [true, false] {
            let Some(got) = first(&structure(headroom, both, true), Options::default()) else {
                eprintln!("SKIPPED: no GPU");
                return;
            };
            assert_eq!(got, expected(headroom, both), "headroom {headroom}, bright observed: {both}");
        }
    }
}

/// The refusals of `lib` compiling the structure's dynamic way, as text.
fn refused(lib: &mr_core::Library) -> String {
    match Program::compile_with(&structure(0, true, false), lib, ways()[0].1) {
        Ok(_) => panic!("compiled"),
        Err(e) => format!("{e:?}"),
    }
}

/// A type stating a form some API's extension lacks is refused, naming the type and the API:
/// a planted type (the colour's, its form under a name no extension holds) in every API it
/// has code in; the colour with one API's extension emptied in that API alone.
#[test]
fn a_form_an_api_s_extension_lacks_is_refused() {
    let (native, text) = found().apis;
    let mut lib = library();
    let planted = |c: fn() -> Component| {
        move || {
            let mut c = c();
            for p in c.inputs.iter_mut().chain(c.outputs.iter_mut()) {
                if let Some(form) = p.stored.as_mut().and_then(|s| s.form.as_mut()) {
                    form.name = "Planted";
                }
            }
            c
        }
    };
    lib.components_mut().retain(|(n, _)| !["bright", "half"].contains(n));
    lib.components_mut().extend([
        ("bright", mr_core::component_maker(planted(bright))),
        ("half", mr_core::component_maker(planted(half))),
    ]);
    let why = refused(&lib);
    for api in [native, text] {
        assert!(why.contains("`Planted`") && why.contains(&format!("API `{api}`")), "{why}");
    }
    let mut lib = library();
    lib.apis_mut().iter_mut().find(|(n, _)| *n == text).unwrap().1.forms = &[];
    let why = refused(&lib);
    let name = found().colour.stored.as_ref().unwrap().form.unwrap().name;
    assert!(why.contains(&format!("`{name}`")) && why.contains(&format!("API `{text}`")), "{why}");
    assert!(!why.contains(&format!("API `{native}`")), "{why}");
}
