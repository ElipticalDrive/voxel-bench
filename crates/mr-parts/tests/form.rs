//! The form of the colour a structure gives out: the shading clips it at 2^headroom, the knob
//! needing recompilation `headroom` of its view, and keeps what lies below zero. A shipped
//! structure at headroom 0 gives nothing above 1.0, at headroom 2 nothing above 4.0 and the same
//! wherever its light lies below 1; a change of the headroom leaves stale exactly the nodes asking
//! it, every writer of colour among them. A colour above full white, its view asking the headroom
//! for it, comes through every node the system makes to hand it on as it was written: a gate, two
//! of them, an asynchronous edge (gated too), a producer's output or observed edge, a split
//! and a join; and so does one open functions read, where they are made again behind a gate or an asynchronous edge.
//! The precision its view asks is met or refused: a precision the numbers of the colour cannot
//! hold at the headroom, and a writer whose stated rounding loss is more than half a step of it.
use std::sync::Arc;

use mr_core::structure::{Edge, Gate, Structure};
use mr_core::{Access, BuiltStructure, Component, Departs, Domain, DynNode, Empty, FnDecl, Io, KnobDecl, Library, Loss, Options, Out, Port, Program, Read, Stored, Write};
use mr_parts::planted::{BRIGHT, bare};

const SIZE: [u32; 2] = [64, 40];

/// The shipped structure `name` (`NAME SETTING...`) with its view's headroom set to `headroom`.
fn at(name: &str, headroom: u32) -> BuiltStructure {
    let mut g = mr_testing::structure(name);
    let view = g.inputs.iter_mut().find(|i| i.name == "view").expect("a view");
    view.fields.push(("headroom".into(), headroom.into()));
    g
}

/// The program of `name` at `headroom`, or none where its devices are lacking.
fn program(name: &str, headroom: u32) -> Option<Program> {
    match mr_testing::compiled(&at(name, headroom), &mr_parts::library(), Options::default())? {
        Ok(p) => Some(p),
        Err(e) => panic!("{name}: {e:?}"),
    }
}

/// The channels of the output `image` of one frame of `p`.
fn channels(mut p: Program) -> Vec<f32> {
    let out = mr_testing::outputs_at(&mut p, SIZE).unwrap_or_else(|e| panic!("{e:?}"));
    let image = out.iter().find(|o| o.name == "image").expect("an output image");
    image.words.iter().map(|&w| f32::from_bits(w)).collect()
}

/// `name` at headroom 0 and 2: nothing above the top of each; equal below 1; returns the
/// largest channel at headroom 2.
fn clipped_at_the_headroom(name: &str) -> Option<f32> {
    let (none, two) = (channels(program(name, 0)?), channels(program(name, 2)?));
    assert_eq!(none.len(), two.len());
    let top = |v: &[f32]| v.iter().copied().fold(f32::MIN, f32::max);
    assert!(top(&none) <= 1.0, "{name}: {} above 1 at headroom 0", top(&none));
    assert!(top(&two) <= 4.0, "{name}: {} above 4 at headroom 2", top(&two));
    for (k, (&a, &b)) in none.iter().zip(&two).enumerate() {
        if b < 1.0 {
            assert_eq!(a.to_bits(), b.to_bits(), "{name}: channel {k} below 1 differs");
        } else {
            assert_eq!(a, 1.0, "{name}: channel {k} of {b} at headroom 2 is not 1 at headroom 0");
        }
    }
    Some(top(&two))
}

#[test]
fn a_shipped_structure_gives_its_colour_clipped_at_its_headroom() {
    let top = clipped_at_the_headroom("spine").expect("the CPU");
    eprintln!("spine: largest channel at headroom 2: {top}");
    if let Some(top) = clipped_at_the_headroom("spine walk.place=gpu prim.place=gpu shade.place=gpu") {
        eprintln!("spine on the GPU: largest channel at headroom 2: {top}");
    }
}

/// The sunlit writers too: spine-sunlit, its light reaching above 1, clipped at headroom 0
/// and not at 2, on the CPU and the GPU.
#[test]
fn a_sunlit_writer_gives_its_colour_clipped_at_its_headroom() {
    let top = clipped_at_the_headroom("spine-sunlit").expect("the CPU");
    assert!(top > 1.0, "spine-sunlit: nothing above 1 at headroom 2 ({top})");
    if let Some(top) = clipped_at_the_headroom("spine-sunlit walk.place=gpu prim.place=gpu shade.place=gpu") {
        assert!(top > 1.0, "spine-sunlit on the GPU: nothing above 1 at headroom 2 ({top})");
    }
}

/// A component of the library rewriting the structure's output in place, whose own code asks
/// nothing of the form's knob `knob`: its output of a type stating a form, carrying an input of
/// that type, its other inputs among the structure `g`'s, and no code of it naming the knob.
fn formless_rewriter(g: &BuiltStructure, knob: &str) -> &'static str {
    let lib = mr_parts::library();
    let made = lib.made();
    made.parts
        .iter()
        .find(|p| {
            let c = &p.component;
            let Some(out) = c.outputs.first() else { return false };
            let formed = out.stored.as_ref().is_some_and(|s| s.form.is_some());
            let carried = out.carries.first().and_then(|n| c.inputs.iter().find(|i| i.name == *n));
            formed
                && carried.is_some_and(|i| i.ty == out.ty)
                && c.inputs.iter().filter(|i| Some(i.name) != out.carries.first().copied()).all(|i| {
                    g.inputs.iter().any(|x| x.ty.starts_with(&i.category_name()))
                })
                && c.code.iter().all(|(_, t)| !t.contains(knob))
                && c.functions.len() == 1
        })
        .map(|p| p.name)
        .expect("a component rewriting a formed value in place, asking nothing of the form")
}

/// Every writer of colour asks the headroom, its type's form reading it: the shading and a
/// rewriter behind it (found by what it is), whose own code asks nothing of it, alike; the rest
/// of the structure not.
#[test]
fn a_change_of_headroom_leaves_stale_exactly_the_nodes_asking_it() {
    let p = program("spine", 0).expect("the CPU");
    assert_eq!(p.incomplete("headroom", 2.0), ["shade"]);
    let spine = mr_testing::structure("spine");
    let rewriter = formless_rewriter(&spine, "headroom");
    eprintln!("the rewriter behind the output: {rewriter}");
    let g = mr_testing::behind_the_output(&mr_parts::library(), &spine, rewriter);
    let sharpened = match mr_testing::compiled(&g, &mr_parts::library(), Options::default()).expect("the CPU") {
        Ok(p) => p,
        Err(e) => panic!("{e:?}"),
    };
    assert_eq!(sharpened.incomplete("headroom", 2.0), ["post", "shade"], "every writer of colour");
    assert!(p.incomplete("headroom", 0.0).is_empty());
    // Each is held against the precision too, so another is met only once each is compiled at it.
    assert_eq!(p.incomplete("precision", 12.0), ["shade"]);
    assert_eq!(sharpened.incomplete("precision", 12.0), ["post", "shade"], "every writer of colour");
    assert!(p.incomplete("precision", 8.0).is_empty());
}

#[test]
fn a_headroom_above_the_highest_is_refused_by_the_form_by_name() {
    let above = mr_parts::image::HIGHEST + 1;
    let lib = mr_parts::library();
    let made = mr_testing::compiled(&at("spine", above), &lib, Options::default()).expect("the CPU");
    let Err(e) = made else { panic!("a headroom of {above} compiled") };
    let said = format!("{e:?}");
    assert!(said.contains("`headroom`") && said.contains("largest"), "{said}");
}

/// Why [`bare::ABOVE`], stating `loss`, is refused with a view asking `headroom` and
/// `precision` (none: neither said); `None`: it compiles.
fn refused(loss: Loss, asked: Option<(u32, u32)>) -> Option<String> {
    refused_at(loss, asked, COARSE.default_value())
}

/// A knob of [`refused_at`]'s writer that its code does not read.
const COARSE: KnobDecl = KnobDecl { name: "coarse", default: Some(1.0), doc: "planted", ..KnobDecl::NONE };

/// [`refused`], the writer's knob [`COARSE`] at `coarse`.
fn refused_at(loss: Loss, asked: Option<(u32, u32)>, coarse: f64) -> Option<String> {
    let mut lib = bare::library();
    lib.components_mut().retain(|(n, _)| *n != bare::ABOVE);
    lib.components_mut().push((bare::ABOVE, mr_core::component_maker(move || Component { loss, knobs: vec![COARSE], ..bare::bright() })));
    let g = mr_testing::built(|s| {
        let mut view = s.input(&bare::found().input).named("view").field("w", 8).field("h", 4);
        if let Some((headroom, precision)) = asked {
            view = view.field("headroom", f64::from(headroom)).field("precision", f64::from(precision));
        }
        let b = s.node(bare::ABOVE).named("b").knob(COARSE.name, coarse);
        b.read("view", view);
        s.output(b.out("colour")).named("o");
    });
    Program::compile_with(&g, &lib, Options::default()).err().map(|e| mr_core::compile::said(&e))
}

/// Just below 2^headroom an f32 holds 24 - headroom bits after the point: a precision of more is
/// refused at the writer, naming both numbers asked, whatever loss the writer states.
#[test]
fn a_precision_the_colour_cannot_hold_is_refused() {
    for (headroom, most) in [(0, 24), (4, 20)] {
        assert_eq!(refused(Loss::None, Some((headroom, most))), None);
        for loss in [Loss::None, Loss::Design] {
            let said = refused(loss, Some((headroom, most + 1))).expect("held by no f32");
            let asked = [format!("`headroom` {headroom}"), format!("`precision` {}", most + 1)];
            assert!(said.contains("b: ") && asked.iter().all(|a| said.contains(a)), "{said}");
        }
    }
}

/// A writer's stated rounding loss is at most half a step of the precision asked, 2^-precision,
/// at 2^headroom, where a rounding step is 2^(headroom - 23): one step more is refused, naming
/// both and the device; on a device it states no loss for, the largest it states counts.
#[test]
fn a_writer_losing_more_than_the_precision_asked_is_refused() {
    let on_cpu = |n: u64| Loss::Rounding(vec![("cpu", n)].leak());
    for (asked, most) in [(None, 1 << 14), (Some((4, 8)), 1 << 10), (Some((0, 12)), 1 << 10), (Some((4, 18)), 1), (Some((4, 19)), 0)] {
        assert_eq!(refused(on_cpu(most), asked), None, "{asked:?}");
        let said = refused(on_cpu(most + 1), asked).unwrap_or_else(|| panic!("{asked:?}: a loss of {} compiled", most + 1));
        let numbers = [format!("{} rounding steps on `cpu`", most + 1), format!("at most {most}")];
        assert!(said.contains("b: ") && numbers.iter().all(|n| said.contains(n)), "{said}");
    }
    let elsewhere = Loss::Rounding(&[("elsewhere", 1025)]);
    assert!(refused(elsewhere, Some((4, 8))).is_some(), "a loss stated for another device alone");
}

/// The loss held against the precision asked is the one stated for the value the node is made at:
/// too large at one value, the writer is refused there and compiled at the other.
#[test]
fn a_writer_is_refused_by_the_loss_stated_for_its_value() {
    const AT: Departs = Departs::Knob(COARSE.name, 2.0);
    let coarser = Loss::RoundingAt(&[("cpu", 1024)], &[(AT, &[("cpu", 1025)])]);
    let finer = Loss::RoundingAt(&[("cpu", 1025)], &[(AT, &[("cpu", 1024)])]);
    for (loss, coarse, stands) in [(coarser, 1.0, true), (coarser, 2.0, false), (finer, 1.0, false), (finer, 2.0, true)] {
        let said = refused_at(loss, Some((4, 8)), coarse);
        assert_eq!(said.is_none(), stands, "{loss:?} at {coarse}: {said:?}");
    }
}

/// Every writer of colour in the library meets the default precision at the highest headroom,
/// by the loss it states.
#[test]
fn every_writer_of_the_library_meets_the_default_precision() {
    let lib = mr_parts::library();
    let made = lib.made();
    let mut held = 0;
    for p in &made.parts {
        for form in p.component.outputs.iter().filter_map(|o| o.stored?.form) {
            assert!(form.knobs.iter().map(|k| k.0).eq(["headroom", "precision"]));
            let most = (form.leaves)(&[f64::from(mr_parts::image::HIGHEST), mr_parts::image::ASKED]).expect("a bound");
            for (device, steps) in p.component.loss.stated() {
                assert!(steps <= most, "{}: {steps} steps on {device}, at most {most}", p.name);
                held += 1;
            }
        }
    }
    assert!(held > 0, "no writer of colour states a rounding loss");
}

/// Numbers, one word each.
fn numbers(name: &'static str) -> Port {
    let up = |v: &mr_core::Value| v.downcast_ref::<Vec<u32>>().expect("numbers").clone();
    Port::of::<Vec<u32>>(name).stored(Stored::new(1, up, |w, _, _| Box::new(w.to_vec())))
}

/// Open functions giving a word of a value by its place, none past its end.
type Words = Arc<dyn Fn(usize) -> Option<u32> + Send + Sync>;

fn words(name: &'static str) -> Port {
    Port::of::<Words>(name).empty(Empty { native: || Box::new(Arc::new(|_| None) as Words), code: &[], offers: &[] })
}

/// Its input's stored words: as open functions made over them, or as numbers.
struct WordsOf(Stored, bool);

impl DynNode for WordsOf {
    fn call(&mut self, _: usize, io: &mut Io) {
        let words = (self.0.upload)(io.value(0).expect("a value bound"));
        match self.1 {
            true => io.put::<Words>(0, Arc::new(move |k| words.get(k).copied())),
            false => io.put_value(0, Box::new(words)),
        }
    }
}

/// The stored form of a colour.
fn stored() -> Stored {
    bare::found().colour.stored.expect("a colour is stored")
}

/// The first three words the open functions it takes give, as numbers.
struct Asked;

impl DynNode for Asked {
    fn call(&mut self, _: usize, io: &mut Io) {
        let f = io.input::<Words>(0).clone();
        io.put_value(0, Box::new((0..3).map_while(|k| f(k)).collect::<Vec<u32>>()));
    }
}

/// The planted writers of bare colour, and planted readers giving the words they read, as they
/// are: `seen` a colour's, `over` a colour's by open functions, `asked` those of such functions.
fn library() -> Library {
    let mut lib = bare::library();
    let native = lib.apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect::<Vec<_>>();
    let part = |input: Port, output: Port, (read, out, domain), make: fn() -> Box<dyn DynNode>| {
        let function = FnDecl {
            reads: vec![Read::Input { input: 0, how: read }],
            writes: vec![Write::Output { port: 0, how: out }],
            apis: native.clone(),
            ..FnDecl::new("f", domain)
        };
        let c = Component {
            inputs: vec![input.asynchronous()],
            outputs: vec![output],
            functions: vec![function],
            ..Component::new("A planted reader of words.", mr_core::node_maker(move |_| make()))
        };
        mr_core::component_maker(move || c.clone())
    };
    let colour = || Port { name: "in", ..bare::found().colour.clone() };
    let once = |read| (read, Out::One, Domain::Once);
    let parts = [
        ("seen", part(colour(), numbers("out"), once(Access::AtAny), || Box::new(WordsOf(stored(), false)))),
        ("over", part(colour(), words("out"), (Access::AtAny, Out::Callable, Domain::Open), || Box::new(WordsOf(stored(), true)))),
        ("asked", part(words("in"), numbers("out"), once(Access::Calls), || Box::new(Asked))),
    ];
    lib.components_mut().extend(parts);
    lib
}

/// The first colour output `o` of the program shows, once one arrived.
fn arrived(name: &str, program: impl FnOnce(&Structure)) -> [f32; 3] {
    let g = mr_testing::built(program);
    let mut p = Program::compile_with(&g, &library(), Options::default()).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let started = std::time::Instant::now();
    loop {
        let shown = p.next_stored().unwrap_or_else(|f| panic!("{name}: {f}"));
        let words = &shown.iter().find(|o| o.0 == "o").expect("an output o").1;
        if words.len() >= 3 {
            return [0, 1, 2].map(|k| f32::from_bits(words[k]));
        }
        assert!(started.elapsed().as_secs() < 60, "{name}: nothing arrived");
        std::thread::yield_now();
    }
}

/// Every way a value is handed on by the system gives the colour its writer wrote: saturated at
/// the headroom 2 its view asks, so far above full white, and below zero kept.
#[test]
fn a_colour_the_system_hands_on_arrives_as_written() {
    type Way = for<'s> fn(Edge<'s>) -> Edge<'s>;
    const WAYS: [(&str, Way); 5] = [
        ("an edge", |e| e),
        ("a gate", |e| e.gate(Gate::default())),
        ("two gates", |e| e.gate(Gate::default()).gate(Gate::default())),
        ("an asynchronous edge", |e| e.asynchronous()),
        ("an asynchronous gated edge", |e| e.asynchronous().gate(Gate::default())),
    ];
    let f = bare::found();
    let written = BRIGHT.map(|c| c.min(4.0));
    let mut wrong = vec![];
    let mut hold = |name: String, got: [f32; 3], want: [f32; 3]| {
        if got != want {
            wrong.push(format!("{name}: {got:?}, written {want:?}"));
        }
    };
    for (name, way) in WAYS {
        let got = arrived(name, |s| {
            let b = s.node(bare::ABOVE).named("b");
            b.read("view", s.input(&f.input).named("view").field("w", 8).field("h", 4).field(f.knob, 2));
            let seen = s.node("seen").named("seen");
            way(seen.read("in", b.out("colour")));
            s.output(seen.out("out")).named("o");
        });
        hold(name.into(), got, written);
        let got = arrived(name, |s| {
            let b = s.node(bare::ABOVE).named("b");
            b.read("view", s.input(&f.input).named("view").field("w", 8).field("h", 4).field(f.knob, 2));
            let (over, asked) = (s.node("over").named("over"), s.node("asked").named("asked"));
            over.read("in", b.out("colour"));
            way(asked.read("in", over.out("out")));
            s.output(asked.out("out")).named("o");
        });
        hold(format!("open functions over it across {name}"), got, written);
    }
    // An output a producer makes, and an edge within one observed: each arrives by a node of its own.
    for observed in [false, true] {
        let name = if observed { "an observed edge of a producer" } else { "an output of a producer" };
        let got = arrived(name, |s| {
            let view = s.input(&f.input).named("view").field("w", 8).field("h", 4).field(f.knob, 2);
            let (b, h) = (s.node(bare::ABOVE).named("b"), s.node(bare::HALVED).named("h"));
            b.read("view", view);
            h.read("view", view);
            let within = h.read("colour", b.out("colour"));
            match observed {
                true => _ = within.observe("o"),
                false => _ = s.output(b.out("colour")).named("o"),
            }
            let seen = s.node("seen").named("seen");
            seen.read("in", h.out("colour")).asynchronous();
            s.output(seen.out("out")).named("seen");
        });
        hold(name.into(), got, written);
    }
    // Split over a work group whose members halve it, and joined.
    let got = arrived("a split and a join", |s| {
        let all = s.work_group(&[s.unit(&["cpu"]).cores(1).named("u"), s.unit(&["cpu"]).cores(1).named("v")]).named("all");
        let view = s.input(&f.input).named("view").field("w", 8).field("h", 4).field(f.knob, 2);
        let (b, h) = (s.node(bare::ABOVE).named("b"), s.node(bare::HALVED).named("h").within(all));
        let (cut, joined, seen) = (s.node("split").named("cut"), s.node("join").named("joined"), s.node("seen").named("seen"));
        b.read("view", view);
        cut.read("whole", b.out("colour"));
        h.read("view", view);
        h.read("colour", cut.out("pieces"));
        joined.read("pieces", h.out("colour"));
        seen.read("in", joined.out("whole"));
        s.output(seen.out("out")).named("o");
    });
    hold("a split and a join".into(), got, written.map(|c| c * 0.5));
    assert!(wrong.is_empty(), "handed on as another colour:\n{}", wrong.join("\n"));
}
