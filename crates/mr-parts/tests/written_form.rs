//! Every value of a type stating its form is written in it, by the system, whatever wrote it: a
//! planted writer of a bare colour above any top (`bright`) and a planted reader halving it
//! (`half`), neither forming what it writes, give their colours saturated at 2^headroom, below
//! zero kept: in the dynamic form, built, fused and on the GPU, alike.
//! The ports, the APIs and the input's type are found by what they are, not named: a writer
//! over the frame of a type stating a form in the library, the native API and the API of text.
use std::sync::OnceLock;

use mr_core::{Access, Builds, Component, Domain, FnDecl, Graph, Options, Out, Port, Program, Read, Write};
use mr_parts::planted;
use mr_testing::{built, placed};

/// What the test finds in the library: the colour port, the frame's port and its domain, the
/// frame's input type, the form's knob, the native API and the API of text.
struct Found {
    colour: Port,
    view: Port,
    domain: Domain,
    input: String,
    knob: &'static str,
    apis: (&'static str, &'static str),
}

fn found() -> &'static Found {
    static FOUND: OnceLock<Found> = OnceLock::new();
    FOUND.get_or_init(|| {
        let lib = mr_parts::library();
        let made = lib.made();
        let native = lib.apis().iter().find(|(_, d)| d.facts.native).expect("a native API").0;
        let text = lib.apis().iter().find(|(_, d)| !d.facts.native).expect("an API of text").0;
        let types = mr_core::input::stored_types(&lib);
        made.parts
            .iter()
            .map(|p| &p.component)
            .find_map(|c| {
                let f = c.functions.first()?;
                let Domain::Grid(extent) = f.domain else { return None };
                let colour = c.outputs.first().filter(|p| p.stored.as_ref().is_some_and(|s| s.form.is_some()))?;
                let knob = colour.stored.as_ref()?.form?.knobs.first()?.0;
                let view = c.inputs[extent.input].clone();
                let input = types.iter().find(|(_, p)| p.ty == view.ty)?.0.clone();
                Some(Found {
                    colour: Port { name: "colour", ..colour.clone() },
                    view: Port { name: "view", ..view },
                    domain: Domain::Grid(mr_core::Extent { input: 0, ..extent }),
                    input,
                    knob,
                    apis: (native, text),
                })
            })
            .expect("a writer over the frame of a type stating a form")
    })
}

fn words() -> planted::Words {
    let s = found().colour.stored.as_ref().expect("stored");
    planted::Words { upload: s.upload, download: s.download }
}

fn bright() -> Component {
    let f = found();
    Component {
        inputs: vec![f.view.clone()],
        outputs: vec![f.colour.clone()],
        functions: vec![FnDecl {
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec![f.apis.0, f.apis.1],
            ..FnDecl::new("bright", f.domain)
        }],
        code: vec![(f.apis.0, planted::BRIGHT_CODE), (f.apis.1, BRIGHT)],
        ..Component::new("A planted writer of a bare colour.", mr_core::node_maker(|_| Box::new(planted::Bright(words()))))
    }
}

const BRIGHT: &str = "
fn $self.bright(px: vec2<u32>, extent: vec2<u32>) -> Rgb {
    return Rgb(-1.0, 0.5, 40.0);
}
";

fn half() -> Component {
    let f = found();
    Component {
        inputs: vec![f.view.clone(), f.colour.clone()],
        outputs: vec![f.colour.clone()],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec![f.apis.0, f.apis.1],
            ..FnDecl::new("half", f.domain)
        }],
        code: vec![(f.apis.0, planted::HALF_CODE), (f.apis.1, HALF)],
        ..Component::new("A planted reader halving a colour, bare.", mr_core::node_maker(|_| Box::new(planted::Half(words()))))
    }
}

const HALF: &str = "
fn $self.half(px: vec2<u32>, extent: vec2<u32>, c: Rgb) -> Rgb {
    return Rgb(0.5 * c.x, 0.5 * c.y, 0.5 * c.z);
}
";

fn library() -> mr_core::Library {
    let mut lib = mr_parts::library();
    lib.components_mut().extend([("bright", mr_core::component_maker(bright)), ("half", mr_core::component_maker(half))]);
    lib
}

/// The graph at `headroom`, its outputs `half` and, if `both`, `bright` (an edge observed is not
/// fused), its nodes on the GPU if `gpu`.
fn graph(headroom: u32, both: bool, gpu: bool) -> Graph {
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
fn first(g: &Graph, options: Options) -> Option<Vec<(String, [f32; 3])>> {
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
const WAYS: [(&str, Options); 3] = [
    ("dynamic", Options { builds: Builds::Background, swap_checks: 0, ..DEFAULT }),
    ("built", Options { builds: Builds::Wait, fuse: false, ..DEFAULT }),
    ("fused", Options { builds: Builds::Wait, ..DEFAULT }),
];

const DEFAULT: Options = Options {
    fuse: true,
    builds: Builds::Background,
    swap_checks: 1,
    for_machine: true,
    gates_async: false,
    skip_unchanged: true,
    join_on_device: true,
    write_changed: true,
    time_functions: false,
    deterministic: false,
};

#[test]
fn a_bare_colour_above_the_top_is_written_at_the_top_on_the_cpu() {
    for headroom in [0, 2] {
        for both in [true, false] {
            for (way, options) in WAYS {
                let got = first(&graph(headroom, both, false), options).expect("the CPU");
                assert_eq!(got, expected(headroom, both), "{way}, headroom {headroom}, bright observed: {both}");
            }
        }
    }
}

#[test]
fn a_bare_colour_above_the_top_is_written_at_the_top_on_the_gpu() {
    for headroom in [0, 2] {
        for both in [true, false] {
            let Some(got) = first(&graph(headroom, both, true), DEFAULT) else {
                eprintln!("SKIPPED: no GPU");
                return;
            };
            assert_eq!(got, expected(headroom, both), "headroom {headroom}, bright observed: {both}");
        }
    }
}

/// The refusals of `lib` compiling the graph's dynamic way, as text.
fn refused(lib: &mr_core::Library) -> String {
    match Program::compile_with(&graph(0, true, false), lib, WAYS[0].1) {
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
