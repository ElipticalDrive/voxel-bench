//! The boundary: input nodes set by the caller, output nodes handed to it. Names no part: a
//! planted pass-through component is made for each stored type of the library; the structures
//! with a pose are the shipped ones and their input found by what the program says of it.
use mr_testing::{frame, structure};
use mr_parts::image::Image;
use std::{
    env,
    process::{Command, Stdio},
    sync::OnceLock,
};

use mr_core::{Access, Builds, Component, Domain, DynNode, FnDecl, BuiltStructure, InputElement, InputValue, Io, Isolated, Library, Options, Out, Port, Program, Read, Renderer, Stored, Worker, Write, input, worker};
use mr_testing::built;

const SCREEN: [u32; 2] = [4, 3];
/// What a worker started by this test serves: a structure's text.
const CHILD: &str = "MR_BOUNDARY_CHILD";

/// Every stored type of the library, by name.
fn types() -> &'static [(String, Port)] {
    static TYPES: OnceLock<Vec<(String, Port)>> = OnceLock::new();
    // A type of members has no stored form of its own: its members are listed as types.
    TYPES.get_or_init(|| {
        input::stored_types(&mr_parts::library()).into_iter().filter(|(_, p)| p.stored.is_some()).collect()
    })
}

/// A planted node reading its input whole and writing it again through the stored form.
struct Pass(Stored);

impl DynNode for Pass {
    fn call(&mut self, _: usize, io: &mut Io) {
        let stored = &self.0;
        let words = (stored.upload)(io.value(0).expect("connected"));
        io.put_value(0, (stored.download)(&words, None, stored.held));
    }
}

/// The planted pass-through of the `k`-th stored type: input `in`, output `out`, the type as
/// declared (stating no parts given on demand: it passes the declared element's words), existing
/// with no feature (a view requests none here).
fn pass(k: usize) -> Component {
    let port = |name| Port { name, parts: None, only_with: vec![], ..types()[k].1.clone() };
    let stored = types()[k].1.stored.unwrap();
    Component {
        inputs: vec![port("in")],
        outputs: vec![port("out")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: mr_parts::library().apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
            ..FnDecl::new("pass", Domain::Once)
        }],
        ..Component::new(
            "Passes its input on.",
            mr_core::node_maker(move |_| Box::new(Pass(stored))),
        )
    }
}

/// The library with a planted pass-through `pass_K` for each stored type.
fn planted() -> Library {
    let mut lib = mr_parts::library();
    for k in 0..types().len() {
        lib.components_mut().push((Box::leak(format!("pass_{k}").into_boxed_str()), mr_core::component_maker(move || pass(k))));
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
fn output(p: &mut Program) -> std::sync::Arc<[u32]> {
    let mut out = p.next_stored().unwrap();
    assert_eq!(out.len(), 1);
    out.remove(0).1
}

/// An input node `i` of type `ty`, its `fields` given, read by the planted node `pass_{k}`,
/// whose output is the structure's.
fn passed(ty: &str, k: usize, fields: &[(&str, i32)]) -> BuiltStructure {
    built(|s| {
        let mut i = s.input(ty).named("i");
        for &(field, v) in fields {
            i = i.field(field, v);
        }
        let p = s.node(&format!("pass_{k}")).named("p");
        p.read("in", i);
        s.output(p.out("out")).named("o");
    })
}

/// An input of each stored type, read by a planted node whose output is the structure's: unset it
/// is the type's empty value; set by the caller, the next frame's output is it and holds, but for
/// a type of changes, which one run receives: the frame after has the empty change; set
/// again, the next frame changes. The output (of any stored type) is handed over as its stored
/// words, shown as an image only where an observer of its type exists. A type with fields
/// given in the text starts with them, as the type stores them.
#[test]
fn an_input_of_each_stored_type_reaches_its_reader_and_holds() {
    let lib = planted();
    for (k, (name, port)) in types().iter().enumerate() {
        let text = passed(name, k, &[]);
        let mut p = Program::compile(&text, &lib).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(p.inputs(), vec![("i".to_string(), name.clone())], "{name}");
        assert_eq!(p.outputs(), vec![("o".to_string(), name.clone())], "{name}");
        let empty = input::empty(port);
        assert_eq!(*output(&mut p), empty, "{name}: unset, the empty value");
        let stored = port.stored.unwrap();
        // What a type stating a form gives out: the canonical words put in the form by the
        // system's own function for it in the native API, the knobs at their values where the
        // view requests none; a type stating none, the canonical words.
        let native = lib.apis().iter().find(|(_, a)| a.facts.native).expect("a native API").1.forms;
        let canonical = |w: &[u32]| {
            let mut v = (stored.download)(w, None, stored.held);
            if let Some(form) = stored.form {
                let Some(mr_core::FormCode::Native(code)) = form.in_api(native) else { panic!("{name}: no native form") };
                let knobs: Vec<f64> = form.knobs.iter().map(|k| k.1).collect();
                (form.apply)(&mut v, &knobs, code);
            }
            (stored.upload)(&v)
        };
        let (a, b) = (value(port, 0), value(port, 3));
        let element = InputElement::of(name, &[]);
        p.set_input("i", &element, a.clone()).unwrap();
        assert_eq!(*output(&mut p), canonical(&a), "{name}: set, the next frame");
        let after = if port.changes.is_some() { empty } else { canonical(&a) };
        assert_eq!(*output(&mut p), after, "{name}: held, or changes received once");
        p.set_input("i", &element, b.clone()).unwrap();
        assert_eq!(*output(&mut p), canonical(&b), "{name}: set again");
        if stored.words > 1 {
            assert!(p.set_input("i", &element, vec![0; stored.words + 1]).is_err(), "{name}: not whole elements");
        }
        assert!(p.set_input("nobody", &element, a).is_err());
        if let Some(f) = stored.fields.first() {
            let given = passed(name, k, &[(f.name, 3)]);
            let mut p = Program::compile(&given, &lib).unwrap();
            let words = output(&mut p);
            // As the type itself stores an element holding the field alone (a type whose words
            // form one structure stores the canonical form of what it is given, as above).
            let kept = |x: f64| {
                let mut e = vec![0; stored.words];
                e[f.word] = f.word_of(x).unwrap();
                canonical(&e)[f.word]
            };
            assert_eq!(words[f.word], kept(3.0), "{name}: field given in the text");
            // A value already in the form is left unchanged, bit for bit.
            if stored.form.is_some() {
                let once = canonical(&value(port, 2));
                assert_eq!(canonical(&once), once, "{name}: a value in the form is kept");
            }
            p.set_input_field("i", f.name, 4.0).unwrap();
            assert_eq!(output(&mut p)[f.word], kept(4.0), "{name}: field set");
        }
    }
}

/// An input nothing reads is dropped; one bound to an input of another type is a type
/// mismatch; one read by an output node directly hands its value over.
#[test]
fn unread_mismatched_and_shown_inputs() {
    let lib = planted();
    let (a, b) = (&types()[0].0, &types()[1].0);
    let text = built(|s| {
        let i = s.input(a).named("i");
        s.input(b).named("unused");
        let p = s.node("pass_0").named("p");
        p.read("in", i);
        s.output(p.out("out")).named("o");
    });
    let mut p = Program::compile(&text, &lib).unwrap();
    assert_eq!(p.inputs().len(), 1);
    assert!(p.set_input("unused", &InputElement::of(b, &[]), vec![]).is_err());
    let wrong = passed(b, 0, &[]);
    let errors = Program::compile(&wrong, &lib).err().expect("a mismatch compiled");
    assert!(errors.iter().any(|e| e.reason.contains("mismatched types")), "{errors:?}");
    let shown = |ty: &str| {
        built(|s| {
            s.output(s.input(ty).named("i")).named("o");
        })
    };
    let mut p = Program::compile(&shown(a), &lib).unwrap();
    // A structure output asks every part its type states, so the value holds them all.
    let port = types()[0].1.holding(u32::MAX);
    let words = value(&port, 1);
    let element = InputElement::of(a, &port.parts.map_or(vec![], |p| p.names(u32::MAX)));
    p.set_input("i", &element, words.clone()).unwrap();
    let stored = port.stored.unwrap();
    assert_eq!(*output(&mut p), (stored.upload)(&(stored.download)(&words, None, stored.held)));
    let unknown = shown("NoSuchType");
    let errors = Program::compile(&unknown, &lib).err().expect("an unknown type compiled");
    assert!(errors.iter().any(|e| e.reason.contains("no stored type")), "{errors:?}");
}

/// The input of `g` (it has one) and the words of its value with its type's first field set
/// to `v`, as the structure would give it.
fn moved(g: &BuiltStructure, lib: &Library, v: f64) -> InputValue {
    let i = g.inputs.iter().find(|i| i.name == "view").expect("an input `view`");
    let port = input::stored_type(lib, &i.ty).unwrap();
    let f = port.stored.unwrap().fields[0];
    (i.name.clone(), InputElement::of(&i.ty, &[]), input::with_fields(&port, None, &[(f.name.to_string(), v)]).unwrap().unwrap())
}

/// The spine's pose given through its input by the caller equals the same pose given in the
/// structure, frame by frame; setting it builds nothing (fused code built before the first
/// frame) and the next frame moves.
#[test]
fn a_pose_set_by_the_caller_equals_one_given_in_the_structure() {
    let lib = mr_parts::library();
    let wait = Options { builds: Builds::Wait, ..Options::default() };
    let g = structure("spine");
    let (name, element, words) = moved(&g, &lib, 3.0);
    let mut text = g.clone();
    let f = input::stored_type(&lib, &g.inputs[0].ty).unwrap().stored.unwrap().fields[0];
    text.inputs[0].fields.push((f.name.into(), 3.0));
    let mut given = mr_testing::fed(Program::compile_with(&text, &lib, wait).unwrap());
    let mut set = mr_testing::fed(Program::compile_with(&g, &lib, wait).unwrap());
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

/// Serves the renderer named as a worker, when this test binary is run again as one.
#[test]
fn child() {
    if env::var(CHILD).is_err() || !worker::asked_to_serve() {
        return;
    }
    worker::serve(|name| {
        Program::compile(&structure(name), &mr_parts::library()).map_err(|e| format!("{e:?}"))
    })
    .unwrap();
}

/// An input set on a renderer in a worker process (its value crossing in its stored form) and
/// on one on a thread: equal frames, and the value shows.
#[test]
fn an_input_set_in_a_worker_equals_one_set_on_a_thread() {
    let lib = mr_parts::library();
    let g = structure("spine");
    let (name, element, words) = moved(&g, &lib, 3.0);
    let source = g.clone();
    let thread = Renderer::start("thread", move || {
        Program::compile(&source, &mr_parts::library()).map_err(|e| format!("{e:?}"))
    });
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(["--exact", mr_testing::test_name(module_path!(), "child").as_str(), "--nocapture", "--test-threads=1"]).env(CHILD, "1").stdout(Stdio::null());
    let process = Worker::start("process", command, "spine");
    let inputs: Vec<(String, String)> = mr_parts::inputs_of(&g);
    // The worlds fed to each, alike.
    let (mut fed_thread, mut fed_process) = (mr_testing::feeder(&inputs), mr_testing::feeder(&inputs));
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

/// Two cameras' data of different output sizes feed two outputs in one structure: each output is a
/// grid of its own camera's size and the same pixels as the spine at that size.
#[test]
fn two_cameras_of_two_sizes_feed_two_outputs() {
    let lib = mr_parts::library();
    let spine = structure("spine");
    let two = built(|s| {
        let view = |name: &str, w: i32, h: i32| {
            s.input("camera data").named(name).field("w", w).field("h", h).field("lighting", 1)
        };
        let (big, small) = (view("big", 40, 30), view("small", 16, 8));
        let world = s.input("world").named("world");
        let store = s.node("dense_grid").named("store");
        let walk = s.node("dda").named("walk");
        store.read("changes", world);
        walk.read("volume", store.out("volume"));
        for (size, view) in [("big", big), ("small", small)] {
            let part = |component: &str, name: &str| s.node(component).named(&format!("{name}_{size}"));
            let cam = part("pinhole_camera", "cam");
            let prim = part("primary", "prim");
            let shade = part("face_shade", "shade");
            cam.read("view", view);
            prim.read("camera", cam.out("camera"));
            prim.read("query", walk.out("query"));
            shade.read("hits", prim.out("hits"));
            prim.read("view", view);
            shade.read("view", view);
            shade.read("materials", world);
            shade.read("sky", world);
            s.output(shade.out("colour")).named(&format!("{size}_image"));
        }
    });
    let mut p = mr_testing::fed(Program::compile(&two, &lib).unwrap_or_else(|e| panic!("{e:?}")));
    for fused in p.edges().iter().filter(|e| e.edge.contains(".hits")) {
        assert_eq!(fused.how, mr_core::EdgeHow::Fused, "{fused}");
    }
    for _ in 0..2 {
        let out = p.frame().unwrap();
        for (name, [w, h]) in [("big_image", [40, 30]), ("small_image", [16, 8])] {
            let o = out.iter().find(|o| o.name == name).unwrap();
            assert_eq!(o.extent, Some([w, h]), "{name}");
            assert_eq!(o.words.len(), (w * h * 3) as usize, "{name}");
            let mut alone = mr_testing::fed(Program::compile(&spine, &lib).unwrap());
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

/// The world given through spine's input by the program (the test world, 24 edits a
/// frame after the first) equals the world the structure's own world node made before the world
/// became an input: four frames at 64x40, pixel for pixel the frames kept from then
/// (`tests/fixtures/world/`); the edits change the image.
#[test]
fn a_world_given_through_the_input_equals_the_node_it_replaced() {
    let mut p = mr_testing::fed(Program::compile(&structure("spine"), &mr_parts::library()).unwrap());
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

/// The view's height in cells is said with the view, as its field of view is: it changes what a
/// camera of parallel rays shows, a camera of a field of view does not read it, and it stays
/// when the camera of the structure holding it is exchanged.
#[test]
fn the_view_s_height_is_said_with_the_view_whatever_camera_reads_it() {
    let lib = mr_parts::library();
    let shot = |g: &BuiltStructure| {
        let mut p = mr_testing::fed(Program::compile(g, &lib).unwrap_or_else(|e| panic!("{e:?}")));
        frame(&mut p, [64, 40]).unwrap().remove(0).1
    };
    let with = |component: &str, height: Option<f64>| {
        let mut g = structure("spine");
        let view = g.inputs.iter_mut().find(|i| i.name == "view").expect("a view");
        view.fields.extend(height.map(|h| ("height".into(), h)));
        g.nodes.iter_mut().find(|n| n.id == "cam").expect("a camera").component = component.into();
        g
    };
    let mut swapped = with("pinhole_camera", Some(8.0));
    assert!(shot(&swapped) == shot(&with("pinhole_camera", None)), "a pinhole camera reads the height");
    swapped.nodes.iter_mut().find(|n| n.id == "cam").expect("a camera").component = "orthographic_camera".into();
    let near = shot(&swapped);
    assert!(near == shot(&with("orthographic_camera", Some(8.0))), "the height was lost with the camera");
    let unsaid = shot(&with("orthographic_camera", None));
    assert!(near != unsaid, "the height changes nothing");
    assert!(unsaid == shot(&with("orthographic_camera", Some(32.0))), "unsaid, the view is 32 cells high");
}

/// The camera data's size changed between frames: each frame is a grid of the size it was
/// given and the same pixels as a program given that size from its first frame.
#[test]
fn the_size_changes_between_frames() {
    let lib = mr_parts::library();
    let mut p = mr_testing::fed(Program::compile(&structure("spine"), &lib).unwrap());
    for s in [[40, 30], [16, 8], [16, 8], [40, 30], [7, 5]] {
        let got = frame(&mut p, s).unwrap().remove(0).1;
        assert_eq!([got.w, got.h], s);
        let mut fresh = mr_testing::fed(Program::compile(&structure("spine"), &lib).unwrap());
        assert!(frame(&mut fresh, s).unwrap().remove(0).1 == got, "at {s:?}");
    }
}

/// How the world ideally looks enters through input nodes the program feeds from the world (the
/// test world: its colours, sky and side lights). A material's colour and the sky changed there
/// change the frame, on the CPU and on the GPU alike.
#[test]
fn the_look_the_world_feeds_shades_the_frame() {
    let lib = mr_parts::library();
    let s = [64, 40];
    let (colours, sky) = ("world.materials.colours", "world.lighting.sky");
    let changed: &[(&str, &str, f64)] = &[(colours, "r", 0.0), (colours, "b", 1.0), (sky, "r", 1.0), (sky, "yp", 0.5)];
    let shot = |name: &str, set: &[(&str, &str, f64)]| {
        let mut p = mr_testing::fed(Program::compile(&structure(name), &lib).unwrap());
        mr_parts::set_size(&mut p, s).unwrap();
        p.feeder.feed(&mut p.program).unwrap();
        for (input, field, v) in set {
            p.program.set_input_field(input, field, *v).unwrap();
        }
        mr_parts::images(&p.program.next_values().unwrap(), Some(s)).remove(0).1
    };
    let (plain, other) = (shot("spine", &[]), shot("spine", changed));
    assert!(plain.rgb != other.rgb, "the changed look left the frame as it was");
    for (what, set, want) in [("as fed", &[][..], &plain), ("with the look changed", changed, &other)] {
        let got = shot("spine walk.place=gpu prim.place=gpu shade.place=gpu", set);
        assert!(got == *want, "on the GPU {what}: {} of the CPU's pixels", got.matching(want));
    }
}

/// A world that offers no look leaves nothing to feed a shading node's inputs of it: the spine
/// without those input nodes is refused, saying which inputs its shading node lacks.
#[test]
fn a_structure_without_the_look_cannot_shade() {
    let mut g = structure("spine");
    g.edges.retain(|e| e.from.node != "world" || e.to.node != "shade");
    let err = Program::compile(&g, &mr_parts::library()).err().expect("refused");
    let shown = format!("{err:?}");
    assert!(shown.contains("needs input `materials`, which is not connected") && shown.contains("needs input `sky`, which is not connected"), "{shown}");
}

/// One output named with several sinks goes to every one, by the program run: here a words file
/// and an image file. Nowhere beside another sink is refused, naming the output.
#[test]
fn an_output_goes_to_every_sink_named() {
    let dir = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/boundary-several"));
    let _ = std::fs::remove_dir_all(&dir);
    let bin = mr_testing::binary().expect("the binary multirenderer beside the test");
    let run = |to: &[String]| {
        let mut c = Command::new(&bin);
        c.args(["run", "spine", "64x40", "view.media=0"]).arg(dir.join("bin")).args(to).arg(format!("--world={}", mr_testing::tests_world())).env_remove("LD_LIBRARY_PATH");
        c.output().unwrap()
    };
    let (words, image) = (dir.join("a.words"), dir.join("a.ppm"));
    let to = |p: &std::path::Path| format!("image=file:{}", p.display());
    let ran = run(&[to(&words), to(&image)]);
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    assert!(words.exists() && image.exists(), "words {}, image {}", words.exists(), image.exists());
    let ran = run(&[to(&words), "image=none".into()]);
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(!ran.status.success() && said.contains("`image`"), "{said}");
}

/// The same renderer, unchanged, run with its output connected to nothing, to a words file,
/// to an image file and (where a display exists) to a window: by the program here through
/// `sink`, and by `multirenderer run` with `OUTPUT=SINK` arguments (the renderer in a worker
/// process, the caller connecting the sink). The words handed over are the program's words
/// each time; a window, which shows them, is given them by the same worker.
#[test]
fn the_same_structure_runs_headless_to_a_file_and_to_a_window() {
    use mr_parts::sink::{self, Sink};
    let lib = mr_parts::library();
    let path = "spine";
    let g = mr_testing::structure(path);
    let size = [64, 40];
    let run = || {
        let mut p = mr_testing::fed(Program::compile(&g, &lib).unwrap());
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
        assert_eq!(to[0].1, vec![given.clone()]);
        let o = run().remove(0);
        assert_eq!(o.words, headless.words, "{given:?}");
        assert_eq!(sink::deliver(&o, &to[0].1[0], None).unwrap(), match &given { Sink::File(p) => Some(p.clone()), _ => None });
    }
    assert_eq!(sink::words_of(&std::fs::read(&words_file).unwrap()), *headless.words, "the words file");
    let image = mr_parts::show(&headless, None).unwrap();
    let mut ppm = format!("P6\n{} {}\n255\n", image.w, image.h).into_bytes();
    ppm.extend(image.rgb.iter().flatten());
    assert!(std::fs::read(&image_file).unwrap() == ppm, "the image file");
    // Defaults: the first display when there is one, else a file; a window refused without one.
    let default = |display| sink::connect(&named, &[], display, &dir, false).unwrap()[0].1.clone();
    assert_eq!((default(true), default(false)), (vec![Sink::Window], vec![Sink::File(dir.join(format!("{}.ppm", headless.name)))]));
    // Several, each once, in the order named; nowhere stands alone.
    let several = |to: &[Sink]| sink::connect(&named, &to.iter().map(|s| (headless.name.clone(), s.clone())).collect::<Vec<_>>(), true, &dir, false);
    let file = Sink::File(words_file.clone());
    assert_eq!(several(&[Sink::Window, file.clone(), Sink::Window]).unwrap()[0].1, [Sink::Window, file.clone()]);
    assert!(several(&[file, Sink::Nowhere]).is_err());
    assert!(sink::connect(&named, &[(headless.name.clone(), Sink::Window)], false, &dir, false).is_err());
    assert!(sink::connect(&named, &[("nobody".into(), Sink::Nowhere)], true, &dir, false).is_err());
    // The window's renderer on a thread gives the same words.
    let source = g.clone();
    let thread = Renderer::start("window", move || Program::compile(&source, &mr_parts::library()).map_err(|e| format!("{e:?}")));
    let mut inputs = mr_parts::sized(&g, size).unwrap();
    inputs.extend(mr_testing::feeder(&mr_parts::inputs_of(&g)).values());
    let shot = thread.shoot_with(vec![], inputs, true).wait().unwrap().outputs.unwrap();
    assert_eq!(shot[0].words, headless.words, "the window's renderer");

    // By the binary, the renderer as it is.
    let Some(bin) = mr_testing::binary() else {
        panic!("the binary multirenderer is not beside the test (`cargo test --workspace` builds it)");
    };
    let out = |connection: &str, display: bool| {
        let mut c = Command::new(&bin);
        // Its own libraries, found beside it, not those cargo points this test at.
        c.args(["run", path, "64x40", "view.media=0"]).arg(dir.join("bin")).arg(connection).arg(format!("--world={}", mr_testing::tests_world())).env("MR_FLY_SECONDS", "1.5").env_remove("LD_LIBRARY_PATH");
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
    assert_eq!(sink::words_of(&std::fs::read(dir.join("bin/image.words")).unwrap()), *headless.words, "the binary's words file");
    // Unconnected and no display: the image file, as the program here writes it.
    let headless_default = out("--option=fuse=off", false);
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
