//! The form of the colour a graph gives out: the shading clips it at 2^headroom, the knob
//! needing recompilation `headroom` of its view, and keeps what lies below zero. A shipped graph
//! at headroom 0 gives nothing above 1.0, at headroom 2 nothing above 4.0 and the same wherever
//! its light lies below 1; a change of the headroom leaves stale exactly the nodes asking it,
//! every writer of colour among them.
use mr_core::{Graph, Options, Program};

const SIZE: [u32; 2] = [64, 40];

/// The shipped graph `name` with its view's headroom set to `headroom`; a name ending in `+gpu`:
/// the graph before it with its walk, primary rays and shading on the GPU.
fn at(name: &str, headroom: u32) -> Graph {
    let (file, gpu) = name.strip_suffix("+gpu").map_or((name, false), |f| (f, true));
    let text = mr_testing::graph_text(&format!("{file}.graph"));
    let moved = |l: &str| gpu && ["node walk ", "node prim ", "node shade "].iter().any(|n| l.starts_with(n));
    let text: String = (if gpu { "kernel gpu = gpu\n" } else { "" }).to_string()
        + &text
            .lines()
            .map(|l| match l.starts_with("input view : camera data") {
                true => format!("{l} headroom={headroom}\n"),
                false if moved(l) => format!("{l} in gpu\n"),
                false => format!("{l}\n"),
            })
            .collect::<String>();
    Graph::parse(&text).unwrap_or_else(|e| panic!("{name}: {e}"))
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
fn a_shipped_graph_gives_its_colour_clipped_at_its_headroom() {
    let top = clipped_at_the_headroom("spine").expect("the CPU");
    eprintln!("spine: largest channel at headroom 2: {top}");
    if let Some(top) = clipped_at_the_headroom("spine-gpu") {
        eprintln!("spine-gpu: largest channel at headroom 2: {top}");
    }
}

/// The sunlit writers too: spine-shadow-rays, its light reaching above 1, clipped at headroom 0
/// and not at 2, on the CPU and the GPU.
#[test]
fn a_sunlit_writer_gives_its_colour_clipped_at_its_headroom() {
    let top = clipped_at_the_headroom("spine-shadow-rays").expect("the CPU");
    assert!(top > 1.0, "spine-shadow-rays: nothing above 1 at headroom 2 ({top})");
    if let Some(top) = clipped_at_the_headroom("spine-shadow-rays+gpu") {
        assert!(top > 1.0, "spine-shadow-rays on the GPU: nothing above 1 at headroom 2 ({top})");
    }
}

/// A component of the library rewriting the graph's output in place, whose own code asks
/// nothing of the form's knob `knob`: its output of a type stating a form, carrying an input of
/// that type, its other inputs among the graph `g`'s, and no code of it naming the knob.
fn formless_rewriter(g: &Graph, knob: &str) -> &'static str {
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
/// of the graph not.
#[test]
fn a_change_of_headroom_leaves_stale_exactly_the_nodes_asking_it() {
    let p = program("spine", 0).expect("the CPU");
    assert_eq!(p.incomplete("headroom", 2.0), ["shade"]);
    let spine = mr_testing::graph_text("spine.graph");
    let rewriter = formless_rewriter(&Graph::parse(&spine).unwrap(), "headroom");
    eprintln!("the rewriter behind the output: {rewriter}");
    let text = mr_testing::behind_the_output(&spine, rewriter);
    let g = Graph::parse(&text).unwrap();
    let sharpened = match mr_testing::compiled(&g, &mr_parts::library(), Options::default()).expect("the CPU") {
        Ok(p) => p,
        Err(e) => panic!("{e:?}"),
    };
    assert_eq!(sharpened.incomplete("headroom", 2.0), ["post", "shade"], "every writer of colour");
    assert!(p.incomplete("headroom", 0.0).is_empty());
    assert!(p.incomplete("precision", 12.0).is_empty(), "nothing asks the precision");
}

#[test]
fn the_colour_is_made_in_the_form_of_the_headroom_its_code_is_compiled_for() {
    use mr_parts::image::{by_headroom, AtHeadroom, Rgb, HIGHEST};
    let c = [-0.5, 3.0, 20.0];
    assert_eq!(*Rgb::at::<0>(c), [-0.5, 1.0, 1.0]);
    assert_eq!(*Rgb::at::<2>(c), [-0.5, 3.0, 4.0]);
    struct Top;
    impl AtHeadroom for Top {
        type Out = f32;
        fn make<const H: u32>(self) -> f32 {
            Rgb::at::<H>([f32::MAX; 3])[0]
        }
    }
    let at = |h: f64| {
        let k = mr_core::Knobs { recompiling: vec![("headroom", h)], ..Default::default() };
        by_headroom(&k, Top)
    };
    assert_eq!(by_headroom(&mr_core::Knobs::default(), Top), 1.0, "none reaching it: 0");
    assert_eq!(at(2.0), 4.0);
    assert_eq!(at(HIGHEST as f64), (1u32 << HIGHEST) as f32);
}

#[test]
fn a_headroom_above_the_highest_is_refused_by_name() {
    let above = mr_parts::image::HIGHEST + 1;
    let lib = mr_parts::library();
    let made = mr_testing::compiled(&at("spine", above), &lib, Options::default()).expect("the CPU");
    let Err(e) = made else { panic!("a headroom of {above} compiled") };
    let said = format!("{e:?}");
    assert!(said.contains("`headroom`") && said.contains("largest"), "{said}");
}
