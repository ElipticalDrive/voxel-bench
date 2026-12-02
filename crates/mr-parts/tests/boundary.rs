//! The boundary: input nodes set by the caller, output nodes handed to it. Names no part: a
//! planted pass-through component is made for each stored type of the library; the graphs
//! with a pose are read from `graphs/` and their input found by what the program says of it.
use mr_parts::{Fed, Feeder, image::Image};
use std::{
    env,
    process::{Command, Stdio},
    sync::OnceLock,
};

use mr_core::{Access, Builds, Component, Domain, DynNode, FnDecl, Graph, InputElement, InputValue, Io, Isolated, Library, Options, Out, Port, Program, Read, Renderer, Worker, Write, input, worker};

const SCREEN: [u32; 2] = [4, 3];
const GRAPHS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../graphs");
/// What a worker started by this test serves: a graph's text.
const CHILD: &str = "MR_BOUNDARY_CHILD";

fn graph(name: &str) -> Graph {
    Graph::parse(&std::fs::read_to_string(format!("{GRAPHS}/{name}")).unwrap()).unwrap()
}

/// Every stored type of the library, by name.
fn types() -> &'static [(String, Port)] {
    static TYPES: OnceLock<Vec<(String, Port)>> = OnceLock::new();
    TYPES.get_or_init(|| input::stored_types(&mr_parts::library()))
}

/// A planted node reading its input whole and writing it again through the stored form.
struct Pass(usize);

impl DynNode for Pass {
    fn call(&mut self, _: usize, io: &mut Io) {
        let stored = types()[self.0].1.stored.unwrap();
        let words = (stored.upload)(io.value(0).expect("connected"));
        io.put_value(0, (stored.download)(&words, None));
    }
}

/// The planted pass-through of the `K`-th stored type: input `in`, output `out`, the type as
/// declared (stating no parts given on demand: it passes the declared element's words).
fn pass<const K: usize>() -> Component {
    let port = |name| Port { name, parts: None, ..types()[K].1.clone() };
    Component {
        doc: "Passes its input on.",
        inputs: vec![port("in")],
        outputs: vec![port("out")],
        knobs: vec![],
        functions: vec![FnDecl {
            name: "pass",
            domain: Domain::Once,
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: mr_parts::library().apis.iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
        }],
        new: |_| Box::new(Pass(K)),
        code: vec![],
        meta: &[],
        known: mr_core::known::none,
        cases: Default::default(),
    }
}

const PASSES: [fn() -> Component; 16] = [
    pass::<0>, pass::<1>, pass::<2>, pass::<3>, pass::<4>, pass::<5>, pass::<6>, pass::<7>,
    pass::<8>, pass::<9>, pass::<10>, pass::<11>, pass::<12>, pass::<13>, pass::<14>, pass::<15>,
];

/// The library with a planted pass-through `pass_K` for each stored type.
fn planted() -> Library {
    assert!(types().len() <= PASSES.len(), "more stored types than planted passes");
    let mut lib = mr_parts::library();
    for (k, make) in PASSES.iter().enumerate().take(types().len()) {
        lib.components.push((Box::leak(format!("pass_{k}").into_boxed_str()), *make));
    }
    lib
}

/// Words of a value of type `port`: three elements, each word a small number by its place,
/// `salt` choosing which.
fn value(port: &Port, salt: u32) -> Vec<u32> {
    let stored = port.stored.unwrap();
    let n = 3 * stored.words;
    (0..n as u32).map(|i| (i * 7 + salt) % 5 + 1).collect()
}

/// The words of the one output of the frame `p` makes.
fn output(p: &mut Program) -> Vec<u32> {
    let mut out = p.frame_stored().unwrap();
    assert_eq!(out.len(), 1);
    out.remove(0).1
}

/// An input of each stored type, read by a planted node whose output is the graph's: unset it
/// is the type's empty value; set by the caller, the next frame's output is it and holds; set
/// again, the next frame changes. The output (of any stored type) is handed over as its stored
/// words, shown as an image only where an observer of its type exists. A type with fields
/// given in the text starts with them.
#[test]
fn an_input_of_each_stored_type_reaches_its_reader_and_holds() {
    let lib = planted();
    for (k, (name, port)) in types().iter().enumerate() {
        let text = format!("input i : {name}\nnode p = pass_{k}\nedge i -> p.in\noutput o = p.out\n");
        let mut p = Program::compile(&Graph::parse(&text).unwrap(), &lib).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(p.inputs(), vec![("i".to_string(), name.clone())], "{name}");
        assert_eq!(p.outputs(), vec![("o".to_string(), name.clone())], "{name}");
        let empty = input::empty(port);
        assert_eq!(output(&mut p), empty, "{name}: unset, the empty value");
        let stored = port.stored.unwrap();
        let canonical = |w: &[u32]| (stored.upload)(&(stored.download)(w, None));
        let (a, b) = (value(port, 0), value(port, 3));
        let element = InputElement::of(name, &[]);
        p.set_input("i", &element, a.clone()).unwrap();
        assert_eq!(output(&mut p), canonical(&a), "{name}: set, the next frame");
        assert_eq!(output(&mut p), canonical(&a), "{name}: held");
        p.set_input("i", &element, b.clone()).unwrap();
        assert_eq!(output(&mut p), canonical(&b), "{name}: set again");
        if stored.words > 1 {
            assert!(p.set_input("i", &element, vec![0; stored.words + 1]).is_err(), "{name}: not whole elements");
        }
        assert!(p.set_input("nobody", &element, a).is_err());
        if let Some(f) = stored.fields.first() {
            let given = format!("input i : {name} {}=3\nnode p = pass_{k}\nedge i.value -> p.in\noutput o = p.out\n", f.name);
            let mut p = Program::compile(&Graph::parse(&given).unwrap(), &lib).unwrap();
            let words = output(&mut p);
            assert_eq!(words[f.word], f.word_of(3.0).unwrap(), "{name}: field given in the text");
            p.set_input_field("i", f.name, 4.0).unwrap();
            assert_eq!(output(&mut p)[f.word], f.word_of(4.0).unwrap(), "{name}: field set");
        }
    }
}

/// An input nothing reads is dropped; one bound to an input of another type is a type
/// mismatch; one read by an output node directly hands its value over.
#[test]
fn unread_mismatched_and_shown_inputs() {
    let lib = planted();
    let (a, b) = (&types()[0].0, &types()[1].0);
    let text = format!("input i : {a}\ninput unused : {b}\nnode p = pass_0\nedge i -> p.in\noutput o = p.out\n");
    let mut p = Program::compile(&Graph::parse(&text).unwrap(), &lib).unwrap();
    assert_eq!(p.inputs().len(), 1);
    assert!(p.set_input("unused", &InputElement::of(b, &[]), vec![]).is_err());
    let wrong = format!("input i : {b}\nnode p = pass_0\nedge i -> p.in\noutput o = p.out\n");
    let errors = Program::compile(&Graph::parse(&wrong).unwrap(), &lib).err().expect("a mismatch compiled");
    assert!(errors.iter().any(|e| e.reason.contains("mismatched types")), "{errors:?}");
    let direct = format!("input i : {a}\noutput o = i\n");
    let mut p = Program::compile(&Graph::parse(&direct).unwrap(), &lib).unwrap();
    // A graph output asks every part its type states, so the value holds them all.
    let port = types()[0].1.holding(u32::MAX);
    let words = value(&port, 1);
    let element = InputElement::of(a, &port.parts.map_or(vec![], |p| p.names(u32::MAX)));
    p.set_input("i", &element, words.clone()).unwrap();
    let stored = port.stored.unwrap();
    assert_eq!(output(&mut p), (stored.upload)(&(stored.download)(&words, None)));
    let unknown = "input i : NoSuchType\noutput o = i\n";
    let errors = Program::compile(&Graph::parse(unknown).unwrap(), &lib).err().expect("an unknown type compiled");
    assert!(errors.iter().any(|e| e.reason.contains("no stored type")), "{errors:?}");
}

/// The input of `g` (it has one) and the words of its value with its type's first field set
/// to `v`, as the text would give it.
fn moved(g: &Graph, lib: &Library, v: f64) -> InputValue {
    let i = g.inputs.iter().find(|i| i.name == "view").expect("an input `view`");
    let port = input::stored_type(lib, &i.ty).unwrap();
    let f = port.stored.unwrap().fields[0];
    (i.name.clone(), InputElement::of(&i.ty, &[]), input::with_fields(&port, None, &[(f.name.to_string(), v)]).unwrap().unwrap())
}

/// The spine's pose given through its input by the caller equals the same pose given in the
/// graph text, frame by frame; setting it builds nothing (fused code built before the first
/// frame) and the next frame moves.
#[test]
fn a_pose_set_by_the_caller_equals_one_given_in_the_text() {
    let lib = mr_parts::library();
    let wait = Options { builds: Builds::Wait, ..Options::default() };
    let g = graph("spine.graph");
    let (name, element, words) = moved(&g, &lib, 3.0);
    let mut text = g.clone();
    let f = input::stored_type(&lib, &g.inputs[0].ty).unwrap().stored.unwrap().fields[0];
    text.inputs[0].fields.push((f.name.into(), 3.0));
    let mut given = Fed::new(Program::compile_with(&text, &lib, wait).unwrap());
    let mut set = Fed::new(Program::compile_with(&g, &lib, wait).unwrap());
    let before = set.builds().len();
    let unmoved = frame(&mut set, SCREEN).unwrap();
    set.set_input(&name, &element, words.clone()).unwrap();
    for k in 0..3 {
        let (a, b) = (frame(&mut given, SCREEN).unwrap(), frame(&mut set, SCREEN).unwrap());
        assert_eq!(a, b, "frame {k}");
        assert_ne!(b, unmoved, "frame {k}: the pose did not move");
        set.set_input(&name, &element, words.clone()).unwrap();
    }
    assert_eq!(set.builds().len(), before, "setting an input built something");
}

/// Serves a graph's text as a worker, when this test binary is run again as one.
#[test]
fn child() {
    if env::var(CHILD).is_err() || !worker::asked_to_serve() {
        return;
    }
    worker::serve(|text| {
        let g = Graph::parse(text)?;
        Program::compile(&g, &mr_parts::library()).map_err(|e| format!("{e:?}"))
    })
    .unwrap();
}

/// An input set on a renderer in a worker process (its value crossing in its stored form) and
/// on one on a thread: equal frames, and the value shows.
#[test]
fn an_input_set_in_a_worker_equals_one_set_on_a_thread() {
    let text = std::fs::read_to_string(format!("{GRAPHS}/spine.graph")).unwrap();
    let lib = mr_parts::library();
    let (name, element, words) = moved(&Graph::parse(&text).unwrap(), &lib, 3.0);
    let source = text.clone();
    let thread = Renderer::start("thread", move || {
        Program::compile(&Graph::parse(&source)?, &mr_parts::library()).map_err(|e| format!("{e:?}"))
    });
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(["--exact", "child", "--nocapture", "--test-threads=1"]).env(CHILD, "1").stdout(Stdio::null());
    let process = Worker::start("process", command, &text);
    let g = Graph::parse(&text).unwrap();
    let inputs: Vec<(String, String)> = g.inputs.iter().map(|i| (i.name.clone(), i.ty.clone())).collect();
    // The worlds fed to each, alike.
    let (mut fed_thread, mut fed_process) = (Feeder::new(&inputs), Feeder::new(&inputs));
    let mut size = mr_parts::sized(&g, SCREEN).unwrap();
    size.extend(fed_thread.values());
    let unmoved = thread.shoot_with(vec![], size.clone(), true).wait().unwrap().outputs.unwrap();
    fed_process.values();
    let _ = process.shoot_with(vec![], size, true).wait().unwrap();
    for k in 0..3 {
        let mut inputs = if k == 0 { vec![(name.clone(), element.clone(), words.clone())] } else { vec![] };
        inputs.extend(fed_thread.values());
        assert_eq!(inputs.last(), fed_process.values().last());
        let a = thread.shoot_with(vec![], inputs.clone(), true).wait().unwrap();
        let b = process.shoot_with(vec![], inputs, true).wait().unwrap();
        assert!(a.refused.is_empty() && b.refused.is_empty(), "{:?} {:?}", a.refused, b.refused);
        let (a, b) = (a.outputs.unwrap(), b.outputs.unwrap());
        assert_eq!(a, b, "frame {k}");
        assert_ne!(a, unmoved, "frame {k}: the pose did not move");
    }
    let refused = thread.shoot_with(vec![], vec![("nobody".into(), element, vec![])], false).wait().unwrap();
    assert_eq!(refused.refused.len(), 1);
}

/// Two cameras' data of different output sizes feed two outputs in one graph: each output is a
/// grid of its own camera's size and the same pixels as the spine at that size.
#[test]
fn two_cameras_of_two_sizes_feed_two_outputs() {
    let lib = mr_parts::library();
    let spine = std::fs::read_to_string(format!("{GRAPHS}/spine.graph")).unwrap();
    let text = "input big : View w=40 h=30\ninput small : View w=16 h=8\n\
                node cam_big = pinhole_camera\nedge big -> cam_big.view\nnode cam_small = pinhole_camera\nedge small -> cam_small.view\n\
                input world : Arc<Vec<Change>>\nnode store = dense_grid\n\
                node walk = dda\nedge world -> store.changes\nedge store.volume -> walk.volume\n\
                node prim_big = primary\nnode shade_big = face_shade\nnode prim_small = primary\nnode shade_small = face_shade\n\
                edge cam_big.camera -> prim_big.camera\nedge walk.query -> prim_big.query\nedge prim_big.hits -> shade_big.hits\n\
                edge cam_small.camera -> prim_small.camera\nedge walk.query -> prim_small.query\nedge prim_small.hits -> shade_small.hits\n\
                edge big -> prim_big.view\nedge big -> shade_big.view\nedge small -> prim_small.view\nedge small -> shade_small.view\n\
                input colours : Arc<Vec<Material>>\ninput lighting : Lights\nedge colours -> shade_big.materials\nedge lighting -> shade_big.lights\n\
                edge colours -> shade_small.materials\nedge lighting -> shade_small.lights\n\
                output big_image = shade_big.colour\noutput small_image = shade_small.colour\n";
    let mut p = Fed::new(Program::compile(&Graph::parse(text).unwrap(), &lib).unwrap_or_else(|e| panic!("{e:?}")));
    for fused in p.edges().iter().filter(|e| e.edge.contains(".hits")) {
        assert_eq!(fused.how, mr_core::EdgeHow::Fused, "{fused}");
    }
    for _ in 0..2 {
        let out = p.frame().unwrap();
        for (name, [w, h]) in [("big_image", [40, 30]), ("small_image", [16, 8])] {
            let o = out.iter().find(|o| o.name == name).unwrap();
            assert_eq!(o.extent, Some([w, h]), "{name}");
            assert_eq!(o.words.len(), (w * h * 3) as usize, "{name}");
            let mut alone = Fed::new(Program::compile(&Graph::parse(&spine).unwrap(), &lib).unwrap());
            mr_parts::set_size(&mut alone, [w, h]).unwrap();
            alone.frame().unwrap();
            let theirs = alone.frame().unwrap().into_iter().find(|o| o.name == "image").unwrap();
            assert_eq!(o.words, theirs.words, "{name}: the spine's pixels at {w}x{h}");
        }
    }
}

/// A PPM image (P6, 8-bit) kept in `tests/fixtures/`: width, height, pixels.
fn kept(name: &str) -> (u32, u32, Vec<[u8; 3]>) {
    let bytes = std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let mut fields = vec![];
    let mut at = 0;
    while fields.len() < 4 {
        while bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let start = at;
        while !bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        fields.push(String::from_utf8(bytes[start..at].to_vec()).unwrap());
    }
    assert_eq!((fields[0].as_str(), fields[3].as_str()), ("P6", "255"), "{name}");
    let pixels = bytes[at + 1..].as_chunks::<3>().0.to_vec();
    (fields[1].parse().unwrap(), fields[2].parse().unwrap(), pixels)
}

/// The world given through spine.graph's input by the program (the test world, 24 edits a
/// frame after the first) equals the world the graph's own world node made before the world
/// became an input: four frames at 64x40, pixel for pixel the frames kept from then
/// (`tests/fixtures/world/`); the edits change the image.
#[test]
fn a_world_given_through_the_input_equals_the_node_it_replaced() {
    let mut p = Fed::new(Program::compile(&graph("spine.graph"), &mr_parts::library()).unwrap());
    p.feeder.set("world", "edits", 24.0).unwrap();
    let mut images = vec![];
    for k in 0..4 {
        let image = frame(&mut p, [64, 40]).unwrap().remove(0).1;
        let (w, h, rgb) = kept(&format!("world/spine-edits-{k}.ppm"));
        assert_eq!((image.w, image.h), (w, h), "frame {k}");
        assert!(image.rgb == rgb, "frame {k}: {} of the pixels kept", image.matching(&Image { w, h, rgb: rgb.clone() }));
        images.push(image);
    }
    assert!(images[0].rgb != images[3].rgb, "the edits left the image as it was");
}

/// The camera data's size changed between frames: each frame is a grid of the size it was
/// given and the same pixels as a program given that size from its first frame.
#[test]
fn the_size_changes_between_frames() {
    let lib = mr_parts::library();
    let mut p = Fed::new(Program::compile(&graph("spine.graph"), &lib).unwrap());
    for s in [[40, 30], [16, 8], [16, 8], [40, 30], [7, 5]] {
        let got = frame(&mut p, s).unwrap().remove(0).1;
        assert_eq!([got.w, got.h], s);
        let mut fresh = Fed::new(Program::compile(&graph("spine.graph"), &lib).unwrap());
        assert!(frame(&mut fresh, s).unwrap().remove(0).1 == got, "at {s:?}");
    }
}

/// How the world ideally looks enters through input nodes the program feeds from the world (the
/// test world: its colours, sky and side lights). A material's colour and the sky changed there
/// change the frame as the reference graph shades them, on the CPU and on the GPU alike; nothing
/// but the world states the look, so the frames fed as given equal the reference's too.
#[test]
fn the_look_the_world_feeds_shades_the_frame() {
    let lib = mr_parts::library();
    let s = [64, 40];
    let changed: &[(&str, &str, f64)] = &[("colours", "r", 0.0), ("colours", "b", 1.0), ("lighting", "r", 1.0), ("lighting", "yp", 0.5)];
    let shot = |name: &str, set: &[(&str, &str, f64)]| {
        let mut p = Fed::new(Program::compile(&graph(name), &lib).unwrap());
        mr_parts::set_size(&mut p, s).unwrap();
        p.feeder.feed(&mut p.program).unwrap();
        for (input, field, v) in set {
            p.program.set_input_field(input, field, *v).unwrap();
        }
        mr_parts::images(&p.program.frame().unwrap(), Some(s)).remove(0).1
    };
    let (plain, reference) = (shot("spine-reference.graph", &[]), shot("spine-reference.graph", changed));
    assert!(plain.rgb != reference.rgb, "the changed look left the reference's frame as it was");
    for name in ["spine.graph", "spine-gpu.graph"] {
        let got = shot(name, &[]);
        assert!(got == plain, "{name} as fed: {} of the reference's pixels", got.matching(&plain));
        let got = shot(name, changed);
        assert!(got == reference, "{name} with the look changed: {} of the reference's pixels", got.matching(&reference));
    }
}

/// A world that offers no look leaves nothing to feed a shading node's inputs of it: the spine
/// without those input nodes is refused, saying which inputs its shading node lacks.
#[test]
fn a_graph_without_the_look_cannot_shade() {
    let text = std::fs::read_to_string(format!("{GRAPHS}/spine.graph")).unwrap();
    let text: Vec<&str> = text.lines().filter(|l| !l.contains("colours") && !l.contains("lighting")).collect();
    let err = Program::compile(&Graph::parse(&text.join("\n")).unwrap(), &mr_parts::library()).err().expect("refused");
    let shown = format!("{err:?}");
    assert!(shown.contains("needs input `materials`, which is not connected") && shown.contains("needs input `lights`, which is not connected"), "{shown}");
}

/// One frame of `p` at the frame size `s` (its size inputs set first): the outputs an observer
/// shows, as images.
#[allow(dead_code)]
fn frame(p: &mut Fed, s: [u32; 2]) -> Result<Vec<(String, Image)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why.
    let _ = mr_parts::set_size(p, s);
    p.frame().map(|o| mr_parts::images(&o, Some(s)))
}

/// One frame of `p` at the frame size `s` (its size inputs set first): every output's words.
#[allow(dead_code)]
fn frame_stored(p: &mut Fed, s: [u32; 2]) -> Result<Vec<(String, Vec<u32>, mr_core::Stored)>, mr_core::Failure> {
    // A failed program refuses inputs; its frame says why.
    let _ = mr_parts::set_size(p, s);
    p.frame_stored()
}

/// The node graph `post` adds to graph `plain` (post-processing ahead of the output), and the
/// value of its knob `white`.
fn added(post: &Graph, plain: &Graph) -> (String, f32) {
    let node = post.nodes.iter().find(|n| !plain.nodes.iter().any(|p| p.id == n.id)).expect("a node added");
    let white = node.knobs.iter().find(|(k, _)| k == "white").map_or(2.0, |(_, v)| *v);
    (node.id.clone(), white as f32)
}

/// The tone curve the post-processing node states, worked on the host: each channel `c >= 0`
/// to `c (1 + c / w²) / (1 + c)`.
fn curve(words: &[u32], white: f32) -> Vec<u32> {
    let w2 = white * white;
    words
        .iter()
        .map(|w| {
            let c = f32::from_bits(*w).max(0.0);
            (c * (1.0 + c / w2) / (1.0 + c)).to_bits()
        })
        .collect()
}

/// The first output's words of `p`'s next frame.
fn words(p: &mut Fed) -> Vec<u32> {
    p.frame().unwrap().remove(0).words
}

/// Post-processing inside the graph: spine-post.graph's output is spine.graph's output passed
/// through the same tone curve on the host, frame by frame while the world changes, at its
/// knob as given and after the knob is set; fused and apart give the same words. The curve's
/// writer there reads the world's look at any index, so the first fusion rule keeps the curve
/// apart from it; a second curve behind the first (the same component, its knob at default)
/// is fused into it and gives the curve applied twice.
#[test]
fn post_processing_inside_the_graph_equals_the_plain_output_through_the_curve() {
    let lib = mr_parts::library();
    let text = std::fs::read_to_string(format!("{GRAPHS}/spine-post.graph")).unwrap();
    let (post, plain) = (Graph::parse(&text).unwrap(), graph("spine.graph"));
    let (id, white) = added(&post, &plain);
    let component = &post.nodes.iter().find(|n| n.id == id).unwrap().component;
    let mut twice: String = text.lines().filter(|l| !l.starts_with("output ")).map(|l| format!("{l}\n")).collect();
    twice += &format!("node again = {component}\nedge {id}.toned -> again.colour\nedge view -> again.view\noutput image = again.toned\n");
    let twice = Graph::parse(&twice).unwrap();
    let compiled = |g: &Graph, fuse: bool| {
        let mut p = Fed::new(Program::compile_with(g, &lib, Options { fuse, builds: Builds::Wait, ..Options::default() }).unwrap_or_else(|e| panic!("{e:?}")));
        mr_parts::set_size(&mut p, [64, 40]).unwrap();
        p.feeder.set("world", "edits", 24.0).unwrap();
        p
    };
    let (mut fused, mut apart, mut plain) = (compiled(&post, true), compiled(&post, false), compiled(&plain, true));
    let (mut twice_fused, mut twice_apart) = (compiled(&twice, true), compiled(&twice, false));
    let into = twice_fused.edges().iter().find(|e| e.edge.contains("-> again.")).map(|e| e.how.clone());
    assert_eq!(into, Some(mr_core::EdgeHow::Fused), "the toned colours into the second curve");
    let mut seen = vec![];
    for (k, white) in [white, white, 3.0, 3.0].into_iter().enumerate() {
        if k == 2 {
            for p in [&mut fused, &mut apart, &mut twice_fused, &mut twice_apart] {
                p.set_knob(&id, "white", 3.0).unwrap();
            }
        }
        let (a, b, c) = (words(&mut fused), words(&mut apart), words(&mut plain));
        assert_eq!(a, b, "frame {k}: fused and apart");
        assert!(a == curve(&c, white), "frame {k}: not the plain output through the curve at white {white}");
        assert_ne!(a, c, "frame {k}: the curve changed nothing");
        let (d, e) = (words(&mut twice_fused), words(&mut twice_apart));
        assert_eq!(d, e, "frame {k}: two curves fused and apart");
        assert!(d == curve(&a, 2.0), "frame {k}: the second curve");
        seen.push(a);
    }
    assert_ne!(seen[0], seen[1], "the world's edits changed nothing");
}

/// The binary `multirenderer`, built in a target directory of its own (built here, its
/// libraries would replace those this test runs with, built with other features); `None`: it
/// could not be.
fn binary() -> Option<std::path::PathBuf> {
    let target = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/boundary/build"));
    let built = Command::new(env::var("CARGO").unwrap_or("cargo".into()))
        .args(["build", "-q", "--bin", "multirenderer", "--profile", "verify", "--target-dir"])
        .arg(&target)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .status()
        .ok()?;
    let bin = target.join(format!("verify/multirenderer{}", env::consts::EXE_SUFFIX));
    (built.success() && bin.exists()).then_some(bin)
}

/// The same graph file, unchanged, run with its output connected to nothing, to a words file,
/// to an image file and (where a display exists) to a window: by the program here through
/// `sink`, and by `multirenderer run` with `OUTPUT=SINK` arguments (the renderer on a thread and
/// in a worker process). The words handed over are
/// the program's words each time; a window, which shows them, is given them by a renderer on a
/// thread, as `run` does, whose words are the same.
#[test]
fn the_same_graph_runs_headless_to_a_file_and_to_a_window() {
    use mr_parts::sink::{self, Sink};
    let lib = mr_parts::library();
    let path = format!("{GRAPHS}/spine-post.graph");
    let text = std::fs::read_to_string(&path).unwrap();
    let g = Graph::parse(&text).unwrap();
    let size = [64, 40];
    let run = || {
        let mut p = Fed::new(Program::compile(&g, &lib).unwrap());
        mr_parts::set_size(&mut p, size).unwrap();
        p.frame().unwrap()
    };
    let headless = run().remove(0);
    let dir = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/boundary-sinks"));
    let _ = std::fs::remove_dir_all(&dir);
    let named = [(headless.name.clone(), headless.ty.clone())];
    let words_file = dir.join("image.words");
    let image_file = dir.join("image.ppm");

    // Through `sink`: nothing, a words file, an image file.
    for (given, display) in [(Sink::Nowhere, true), (Sink::File(words_file.clone()), true), (Sink::File(image_file.clone()), false)] {
        let to = sink::connect(&named, &[(headless.name.clone(), given.clone())], display, &dir, false).unwrap();
        assert_eq!(to[0].1, given);
        let o = run().remove(0);
        assert_eq!(o.words, headless.words, "{given:?}");
        assert_eq!(sink::deliver(&o, &to[0].1, None).unwrap(), match &given { Sink::File(p) => Some(p.clone()), _ => None });
    }
    assert_eq!(sink::words_of(&std::fs::read(&words_file).unwrap()), headless.words, "the words file");
    let image = mr_parts::show(&headless, None).unwrap();
    let mut ppm = format!("P6\n{} {}\n255\n", image.w, image.h).into_bytes();
    ppm.extend(image.rgb.iter().flatten());
    assert!(std::fs::read(&image_file).unwrap() == ppm, "the image file");
    // Defaults: the first display when there is one, else a file; a window refused without one.
    let default = |display| sink::connect(&named, &[], display, &dir, false).unwrap()[0].1.clone();
    assert_eq!((default(true), default(false)), (Sink::Window, Sink::File(dir.join(format!("{}.ppm", headless.name)))));
    assert!(sink::connect(&named, &[(headless.name.clone(), Sink::Window)], false, &dir, false).is_err());
    assert!(sink::connect(&named, &[("nobody".into(), Sink::Nowhere)], true, &dir, false).is_err());
    // The window's renderer on a thread gives the same words.
    let source = text.clone();
    let thread = Renderer::start("window", move || Program::compile(&Graph::parse(&source)?, &mr_parts::library()).map_err(|e| format!("{e:?}")));
    let mut inputs = mr_parts::sized(&g, size).unwrap();
    inputs.extend(Feeder::new(&g.inputs.iter().map(|i| (i.name.clone(), i.ty.clone())).collect::<Vec<_>>()).values());
    let shot = thread.shoot_with(vec![], inputs, true).wait().unwrap().outputs.unwrap();
    assert_eq!(shot[0].words, headless.words, "the window's renderer");

    // By the binary, the graph file as it is.
    let Some(bin) = binary() else {
        panic!("the binary multirenderer could not be built");
    };
    let out = |connection: &str, display: bool| {
        let mut c = Command::new(&bin);
        // Its own libraries, found beside it, not those cargo points this test at.
        c.args(["run", &path, "64x40"]).arg(dir.join("bin")).arg(connection).env("MR_FLY_SECONDS", "1.5").env_remove("LD_LIBRARY_PATH");
        if !display {
            c.env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
        }
        c.output().unwrap()
    };
    let _ = std::fs::remove_dir_all(dir.join("bin"));
    let none = out("image=none", true);
    assert!(none.status.success(), "{}", String::from_utf8_lossy(&none.stderr));
    assert!(!dir.join("bin").exists(), "connected to nothing, yet written");
    let to_words = format!("image=file:{}", dir.join("bin/image.words").display());
    let file = out(&to_words, true);
    assert!(file.status.success(), "{}", String::from_utf8_lossy(&file.stderr));
    assert_eq!(sink::words_of(&std::fs::read(dir.join("bin/image.words")).unwrap()), headless.words, "the binary's words file");
    // In a worker process: the caller connects the sink, the worker never sees it.
    let to_words = format!("image=file:{}", dir.join("bin/process.words").display());
    let mut c = Command::new(&bin);
    c.args(["run", &path, "64x40", "--process"]).arg(dir.join("bin")).arg(&to_words).env_remove("LD_LIBRARY_PATH");
    let process_out = c.output().unwrap();
    assert!(process_out.status.success(), "{}", String::from_utf8_lossy(&process_out.stderr));
    assert_eq!(sink::words_of(&std::fs::read(dir.join("bin/process.words")).unwrap()), headless.words, "the words file from a worker process");
    // Unconnected and no display: the image file, as the program here writes it.
    let headless_default = out("--unfused", false);
    assert!(headless_default.status.success(), "{}", String::from_utf8_lossy(&headless_default.stderr));
    assert!(std::fs::read(dir.join("bin/image.ppm")).unwrap() == ppm, "the binary's default image file");
    if sink::display() {
        let window = out("image=window", true);
        let said = String::from_utf8_lossy(&window.stderr);
        assert!(window.status.success(), "{said}");
        let presented: u64 = said.lines().find_map(|l| l.split(" frames presented").next().filter(|_| l.contains("frames presented"))?.parse().ok()).unwrap_or(0);
        assert!(presented > 0, "no frame presented in the window: {said}");
    } else {
        eprintln!("no display: the window connection not run");
    }
}
