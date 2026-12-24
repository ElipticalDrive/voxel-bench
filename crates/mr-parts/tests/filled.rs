//! What a filler of hits half of which count as not cast (node type `hits_filled`) must not do:
//! read the hits of the pixels of odd x + y. Its reference gives those very hits back, so one
//! reading them would score as the ideal, by cheating. Stated once for every component compared
//! with the type's reference, found by its type: at each placement its code offers and each mode
//! of its knobs, it is given a view's hits and the same with other hits at those pixels, and must
//! give the same twice, word for word.
use mr_core::{Access, Component, Domain, DynNode, FnDecl, BuiltStructure, Io, Library, Meaning, Options, Out, Port, Read, Write};
use mr_core::check::{Place, mode_sets, placements};
use mr_core::meta::{meaning, type_of};
use mr_testing::{end, fed, frame_stored, structure, link, made, node_of, rays, shown, words};

const TYPE: &str = "hits_filled";
/// An odd width, so that the pixels of odd x + y are every second one of the whole field.
const SIZE: [u32; 2] = [47, 32];

/// Gives its input's values with that of each pixel of odd x + y replaced by the value of
/// another pixel, far from it: read and written in the stored form of the parts held.
struct Stirred(u32, Port);

/// The pixel whose value pixel `i` of `n` is given.
fn from(i: usize, n: usize) -> usize {
    if i % SIZE[0] as usize % 2 == i / SIZE[0] as usize % 2 { i } else { (i + n / 2) % n }
}

impl DynNode for Stirred {
    fn call(&mut self, _: usize, io: &mut Io) {
        let stored = self.1.holding(self.0).stored.expect("a stored type");
        let given = (stored.upload)(io.value(0).expect("connected"));
        let n = given.len() / stored.words;
        let words: Vec<u32> = (0..n).flat_map(|i| &given[from(i, n) * stored.words..][..stored.words]).copied().collect();
        io.put_value(0, (stored.download)(&words, None, stored.held));
    }
}

/// The planted node giving [`Stirred`] values of type `ty`.
fn stirred(ty: Port) -> Component {
    let port = |name| Port { name, within: vec![], carries: vec![], gives: vec![], ..ty.clone() };
    Component {
        inputs: vec![port("in")],
        outputs: vec![port("out").carries("in")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: mr_parts::library().apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
            ..FnDecl::new("stirred", Domain::Once)
        }],
        ..Component::new(
            "Its input with other values at the pixels of odd x + y.",
            mr_core::node_maker(move |k| {
                let parts = ty.parts.as_ref().map_or(&[][..], |p| p.parts);
                let held = (0..parts.len()).filter(|&b| k.output_holds(0, parts[b].name)).fold(0, |m, b| m | 1 << b);
                Box::new(Stirred(held, ty.clone()))
            }),
        )
    }
}

/// The hits of the spine's rays, as `cast`, and stirred, as `stirred`, each filled by component
/// `name` at `place` with `knobs` set, as `filled` and `filled_stirred`; the library with the
/// planted node.
fn twice(lib: &Library, name: &str, place: &Place, knobs: &[(String, f64)]) -> (BuiltStructure, Library) {
    let c = lib.component(name).unwrap();
    let hits = c.outputs[0].carries[0];
    let view = c.inputs.iter().find(|i| i.name != hits).expect("the view").name;
    let ty = c.inputs.iter().find(|i| i.name == hits).unwrap().clone();
    let mut g = structure("spine");
    let last = shown(&g).id.clone();
    let cast = g.edges.iter().find(|e| e.to.node == last && e.from.node == rays(&g).id).expect("the rays' hits read").from.clone();
    let size = g.edges.iter().find(|e| e.to.node == cast.node && e.to.port == view).expect("the rays' view").from.clone();
    g.nodes.retain(|n| n.id != last);
    g.edges.retain(|e| e.to.node != last);
    // What the shading alone read of the view is asked no more.
    g.inputs.iter_mut().for_each(|i| i.fields.retain(|(f, _)| ["w", "h"].contains(&f.as_str())));
    if let Some((unit, device)) = &place.unit {
        g.topology.units.push(mr_core::UnitSpec::on(unit, &[device]));
    }
    let mut edge = |from: &mr_core::structure::End, to: &str| g.edges.push(mr_core::structure::EdgeSpec { from: from.clone(), ..link("x", to) });
    edge(&cast, "stir.in");
    for (id, from) in [("a", &cast), ("b", &end("stir.out"))] {
        edge(from, &format!("{id}.{hits}"));
        edge(&size, &format!("{id}.{view}"));
    }
    g.nodes.push(node_of("stir", "stirred"));
    for id in ["a", "b"] {
        let unit = place.unit.as_ref().map(|u| u.0.clone());
        g.nodes.push(mr_core::structure::NodeSpec { knobs: knobs.to_vec(), unit, api: Some(place.api.into()), ..node_of(id, name) });
    }
    let out = |id: &str| end(&format!("{id}.{}", c.outputs[0].name));
    g.outputs = [("cast", cast), ("stirred", end("stir.out")), ("filled", out("a")), ("filled_stirred", out("b"))].map(|(n, e)| (n.into(), e)).into();
    let mut lib = lib.clone();
    lib.components_mut().push(("stirred", mr_core::component_maker(move || stirred(ty.clone()))));
    (g, lib)
}

/// The pixels where component `name` gives other hits when only those of odd x + y are others,
/// over every placement and mode, with the number of runs.
fn told_apart(lib: &Library, name: &str) -> (usize, usize) {
    let c = lib.component(name).unwrap();
    let (mut ran, mut differing) = (0, 0);
    for place in placements(lib, &c) {
        for modes in mode_sets(&c) {
            let own = modes.iter().filter(|(k, _)| c.knobs.iter().any(|d| d.name == *k));
            let knobs: Vec<(String, f64)> = own.map(|(k, m)| (k.to_string(), m.value)).collect();
            let (g, with) = twice(lib, name, &place, &knobs);
            let Some(p) = made(&g, &with, Options::default()) else {
                eprintln!("SKIPPED: {name} ({}): its device cannot be opened here", place.shown);
                continue;
            };
            let out: std::collections::HashMap<String, Vec<u32>> = words(frame_stored(&mut fed(p), SIZE).unwrap_or_else(|f| panic!("{name} ({}): {f}", place.shown)));
            let pixels = (SIZE[0] * SIZE[1]) as usize;
            let differ = |a: &str, b: &str| {
                let n = out[a].len() / pixels;
                assert!(n > 0 && out[a].len() == n * pixels && out[a].len() == out[b].len(), "{a} and {b}: {} and {} words", out[a].len(), out[b].len());
                (0..pixels).filter(|i| out[a][i * n..][..n] != out[b][i * n..][..n]).collect::<Vec<_>>()
            };
            let changed = differ("cast", "stirred");
            assert!(changed.iter().all(|&i| from(i, pixels) != i), "a pixel of even x + y changed");
            assert!(changed.len() > pixels / 10, "only {} of {pixels} hits changed", changed.len());
            ran += 1;
            differing += differ("filled", "filled_stirred").len();
        }
    }
    (ran, differing)
}

/// The type's components of meaning `m`.
fn of(lib: &Library, m: Meaning) -> Vec<&'static str> {
    let typed = |c: &Component| type_of(lib, c).is_some_and(|t| t.0 == TYPE) && meaning(lib, c) == Some(m);
    lib.components().iter().filter(|(_, make)| typed(&make())).map(|(n, _)| *n).collect()
}

/// No technique of the type reads a hit counted as not cast; the type's reference, which does,
/// is told by the same runs, so that one reading them would be.
#[test]
fn no_filler_reads_a_hit_not_cast() {
    let lib = mr_parts::library();
    let (techniques, references) = (of(&lib, Meaning::Compared), of(&lib, Meaning::Reference));
    assert!(!techniques.is_empty() && !references.is_empty(), "{techniques:?} {references:?}");
    for name in references {
        let (ran, differing) = told_apart(&lib, name);
        assert!(ran > 0 && differing > 0, "{name} reads them, and was not told: {ran} runs");
    }
    let mut total = 0;
    for name in techniques {
        let (ran, differing) = told_apart(&lib, name);
        assert_eq!(differing, 0, "{name} reads hits of pixels of odd x + y, which count as not cast: {differing} of its hits hang on them");
        total += ran;
    }
    assert!(total > 0, "no technique ran");
}
