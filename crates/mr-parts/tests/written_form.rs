//! Every value of a type stating its form is written in it, by the system, whatever wrote it: a
//! planted writer of a bare colour above any top (`bright`) and a planted reader halving it
//! (`half`), neither forming what it writes, give their colours saturated at 2^headroom, below
//! zero kept: in the dynamic form, built, fused and on the GPU, alike.
use mr_core::{Access, Builds, Component, Domain, Extent, FnDecl, Graph, Options, Out, Program, Read, Write};
use mr_parts::edges::{camera_data, field};
use mr_parts::image::Rgb;
use mr_parts::planted;

fn bright() -> Component {
    Component {
        inputs: vec![camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![FnDecl {
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("bright", Domain::Grid(Extent { input: 0, shape: camera_data::pixels }))
        }],
        code: vec![("scalar", planted::BRIGHT_CODE), ("wgsl", BRIGHT)],
        ..Component::new("A planted writer of a bare colour.", mr_core::node_maker(|_| Box::new(planted::Bright)))
    }
}

const BRIGHT: &str = "
fn $self.bright(px: vec2<u32>, extent: vec2<u32>) -> Rgb {
    return Rgb(-1.0, 0.5, 40.0);
}
";

fn half() -> Component {
    Component {
        inputs: vec![camera_data::port("view"), field::port::<Rgb>("colour")],
        outputs: vec![field::port::<Rgb>("colour")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("half", Domain::Grid(Extent { input: 0, shape: camera_data::pixels }))
        }],
        code: vec![("scalar", planted::HALF_CODE), ("wgsl", HALF)],
        ..Component::new("A planted reader halving a colour, bare.", mr_core::node_maker(|_| Box::new(planted::Half)))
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
    let at = if gpu { " in gpu" } else { "" };
    let text = format!(
        "{}input view : camera data w=8 h=4 headroom={headroom}\nnode b = bright{at}\nnode h = half{at}\n\
         edge view -> b.view\nedge view -> h.view\nedge b.colour -> h.colour\noutput half = h.colour\n{}",
        if gpu { "kernel gpu = gpu\n" } else { "" },
        if both { "output bright = b.colour\n" } else { "" },
    );
    Graph::parse(&text).unwrap_or_else(|e| panic!("{e:?}"))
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
        .frame_stored()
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
