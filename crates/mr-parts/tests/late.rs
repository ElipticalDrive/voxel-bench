//! Edges from the previous frame (`late`). Any one edge of a structure, marked late, makes the
//! structure show each frame what it showed the frame before where the edge's source depends on the
//! world input (fed changed cells every frame, nothing else changing), and the same frame where it
//! does not or the parts it hands its reader do not change (an input node's edge, whose value
//! is the same every frame; the world's materials): on the CPU, the GPU and
//! across them, fused or not, CPU and GPU forms of a structure alike. An edge carrying open
//! functions carries them over its node's state as the run before ended (a volume, a walk:
//! the world's edits seen a frame late). The first frame takes the empty value of the type (no
//! items, a grid of empty elements; open functions: every ray misses, so one colour), a grid
//! also the first after its grid changes size (the frame's size set anew; shown on the CPU and
//! the GPU, fused and not); a value with no grid extent of its own (a set of items, open
//! functions, an input value) is carried across a change of size. A camera states no
//! empty value, so it is refused as a type mismatch. A cycle is
//! invalid unless a timing breaks it: the iterated edge of a structure replaced by a plain edge is
//! refused, by a late one runs. Structures are configured only by knobs on node ids; no component
//! is named.
use mr_testing::{compiled, frame, frame_stored, structure, unopened};

use mr_parts::{Fed, image::Image};
use mr_core::{Builds, EdgeHow, BuiltStructure, Options, Program, UnitSpec};
use mr_testing::built;

const SCREEN: [u32; 2] = [80, 50];
const FRAMES: usize = 4;
const NAMES: [&str; 5] = [
    "spine",
    "spine walk.place=gpu prim.place=gpu shade.place=gpu",
    "spine cam.place=gpu store.place=gpu walk.place=gpu prim.place=gpu shade.place=gpu",
    "faces.rs",
    "faces raster.place=gpu shade.place=gpu",
];

/// `p` fed the test world with 24 edits a frame.
fn edited(mut p: Fed, world: &str) -> Fed {
    p.feeder.set(world, "edits", 24.0).unwrap();
    p
}

fn options(fuse: bool) -> Options {
    Options {
        fuse,
        builds: Builds::Wait,
        ..Options::default()
    }
}

/// `g` compiled; `None` where its devices cannot be opened here.
fn compile(g: &BuiltStructure, fuse: bool) -> Option<Result<Fed, Vec<mr_core::Invalid>>> {
    compile_of(&mr_parts::library(), g, fuse)
}

/// [`compile`] with the parts of `lib`.
fn compile_of(lib: &mr_core::Library, g: &BuiltStructure, fuse: bool) -> Option<Result<Fed, Vec<mr_core::Invalid>>> {
    compiled(g, lib, options(fuse)).map(|made| made.map(mr_testing::fed).map(|p| edited(p, mr_testing::world(g))))
}

fn frames(p: &mut Fed, screen: [u32; 2], n: usize) -> Vec<Image> {
    (0..n).map(|_| frame(p, screen).unwrap().remove(0).1).collect()
}

/// The name a late edge is observed by.
const SEEN: &str = "late";

/// An observed value written over a grid: its name, words and grid.
type Grid = (String, Vec<u32>, [u32; 2]);

/// One frame of `p` at `screen`: the image, and the late edge observed where it holds a grid
/// (each member, of a type of members).
fn framed(p: &mut Fed, screen: [u32; 2]) -> (Image, Vec<Grid>) {
    let all = mr_testing::outputs_at(p, screen).unwrap();
    let ours = |n: &str| n == SEEN || n.starts_with(&format!("{SEEN}."));
    let grids = all.iter().filter(|o| ours(&o.name)).filter_map(|o| Some((o.name.clone(), o.words.to_vec(), o.extent?))).collect();
    let shown: Vec<_> = all.into_iter().filter(|o| !ours(&o.name)).collect();
    (mr_parts::images(&shown, Some(screen)).remove(0).1, grids)
}

/// Whether node `to` depends on node `from` in `g` (through edges, any timing).
fn depends(g: &BuiltStructure, from: &str, to: &str) -> bool {
    let (mut seen, mut todo) = (vec![from.to_string()], vec![from.to_string()]);
    while let Some(n) = todo.pop() {
        for e in g.edges.iter().filter(|e| e.from.node == n) {
            if !seen.contains(&e.to.node) {
                seen.push(e.to.node.clone());
                todo.push(e.to.node.clone());
            }
        }
    }
    seen.iter().any(|n| n == to)
}

/// Whether the value edge `k` of `g` hands its reader changes from frame to frame: the edge
/// observed, the parts its reader's port reads (all where it names none; an edge of a type of
/// members observed as each member, `seen.PART`). `None` where it is observed as no output (open
/// functions, observed as a handle).
fn changes(g: &BuiltStructure, k: usize) -> Option<bool> {
    let mut seen = g.clone();
    seen.edges[k].observe = Some("seen".into());
    let mut p = compile(&seen, false)?.unwrap_or_else(|e| panic!("{e:?}"));
    let spec = g.nodes.iter().find(|n| n.id == g.edges[k].to.node)?;
    let port = mr_parts::library().component(&spec.component)?.inputs.into_iter().find(|i| i.name == g.edges[k].to.port)?;
    let near = |a: &str, b: &str| a == b || a.starts_with(&format!("{b}.")) || b.starts_with(&format!("{a}."));
    let read = |name: &str| match name.strip_prefix("seen.") {
        Some(part) => port.reads.is_empty() || port.reads.iter().any(|r| near(part, r.0)),
        None => name == "seen",
    };
    let values: Vec<Vec<mr_core::compile::Output>> = (0..FRAMES)
        .map(|_| {
            mr_parts::set_size(&mut p, SCREEN).unwrap();
            p.frame().unwrap_or_else(|f| panic!("{f}")).into_iter().filter(|o| read(&o.name)).collect()
        })
        .collect();
    (!values[0].is_empty()).then(|| values.windows(2).any(|w| w[0] != w[1]))
}

#[test]
fn a_late_edge_carries_the_previous_frame() {
    // Per (structure family, edge, fuse), the frames of its first structure: the others equal them.
    let mut families: std::collections::HashMap<(String, String, bool), Vec<Image>> = Default::default();
    for name in NAMES {
        let g = structure(name);
        let family = name.trim_end_matches(".rs").split('-').next().unwrap().to_string();
        for fuse in [true, false] {
            let Some(plain) = compile(&g, fuse) else {
                eprintln!("SKIPPED: {name}");
                break;
            };
            let mut plain = plain.unwrap();
            // The edges carrying open functions: called or compiled into their callers.
            let opens: Vec<usize> = (0..g.edges.len())
                .filter(|&k| plain.edge_shown(k).is_some_and(|e| matches!(e.how, EdgeHow::Called(_) | EdgeHow::CompiledIn)))
                .collect();
            let plain = frames(&mut plain, SCREEN, FRAMES);
            let (mut carried, mut opened, mut grids) = (0, 0, 0);
            for k in 0..g.edges.len() {
                let mut late = g.clone();
                late.edges[k].late = true;
                late.edges[k].fuse = None;
                late.edges[k].observe = Some(SEEN.into());
                let edge = format!("{} -> {}", g.edges[k].from, g.edges[k].to);
                let mut p = match compile(&late, fuse).unwrap() {
                    Ok(p) => p,
                    Err(e) => {
                        assert!(
                            e.iter().all(|e| e.reason.starts_with("mismatched types:") && e.reason.contains("states no empty value")),
                            "{name}, {edge} late: {e:?}"
                        );
                        continue;
                    }
                };
                let shown = p.edge_shown(k).unwrap();
                assert_eq!(shown.how, EdgeHow::Late, "{name}, {edge}");
                carried += 1;
                let (got, seen): (Vec<Image>, Vec<Vec<Grid>>) = (0..FRAMES).map(|_| framed(&mut p, SCREEN)).unzip();
                // A value not depending on the world is the same every frame, as is one whose
                // parts read do not change (the world's materials): carried a frame late it
                // changes nothing after the first.
                let depending = depends(&g, mr_testing::world(&g), &g.edges[k].from.node);
                let same = !depending || changes(&g, k) == Some(false);
                if opens.contains(&k) {
                    opened += 1;
                    let one = got[0].rgb.iter().all(|&c| c == got[0].rgb[0]);
                    assert!(one, "{name} (fuse {fuse}), {edge} late: the first frame is not one colour (the empty value)");
                }
                match families.get(&(family.clone(), edge.clone(), fuse)) {
                    Some(first) => {
                        for i in 0..FRAMES {
                            let (a, b) = (&got[i], &first[i]);
                            let equal = if a.rgb.is_empty() && b.rgb.is_empty() { 1.0 } else { a.matching(b) };
                            assert!(equal == 1.0, "{name} (fuse {fuse}), {edge} late, frame {i}: {:.4} % as its family's first structure", 100.0 * equal);
                        }
                    }
                    None => {
                        families.insert((family.clone(), edge.clone(), fuse), got.clone());
                    }
                }
                for i in 1..FRAMES {
                    let equal = got[i].matching(&plain[if same { i } else { i - 1 }]);
                    assert!(equal == 1.0, "{name} (fuse {fuse}), {edge} late, frame {i}: {:.4} % as the frame before", 100.0 * equal);
                }
                // The frame's size changed: a late grid starts over empty, at the new size: as
                // the edge gave it in its first frame, of the new size's elements. Also to the
                // same number of elements, other rows.
                for size in [[SCREEN[1], SCREEN[0]], [40, 30], SCREEN] {
                    let (_, now) = framed(&mut p, size);
                    for (seen, first, at) in &seen[0] {
                        let one = &first[..first.len() / (at[0] * at[1]) as usize];
                        assert!(first.chunks(one.len()).all(|e| e == one), "{name} (fuse {fuse}), {edge} late: {seen} in the first frame is not one element over");
                        let got = now.iter().find(|g| g.0 == *seen).unwrap_or_else(|| panic!("{name}: {seen} gone"));
                        assert_eq!(got.2, size, "{name} (fuse {fuse}), {edge} late: {seen}'s grid at {size:?}");
                        let want = one.repeat((size[0] * size[1]) as usize);
                        assert!(got.1 == want, "{name} (fuse {fuse}), {edge} late: {seen} at {size:?} is not empty in its first frame there");
                    }
                    grids += seen[0].len();
                }
            }
            assert!(carried > 0, "{name}: no edge could be late");
            assert!(opens.len() < 2 || opened > 0, "{name}: no edge carrying open functions could be late");
            assert!(grids > 0, "{name}: no late edge carried a grid");
            println!("{name} (fuse {fuse}): {carried} of {} edges late ({opened} of them open), each frame the frame before's; {grids} grids empty after a change of size", g.edges.len());
        }
    }
}

#[test]
fn late_edges_from_one_output_each_carry_its_value() {
    let _keep = mr_core::Keep::new();
    for name in NAMES {
        let g = structure(name);
        let Some(plain) = compile(&g, true) else {
            eprintln!("SKIPPED: {name}");
            continue;
        };
        let plain = frames(&mut plain.unwrap(), SCREEN, FRAMES);
        // Every output read by several edges: all of them late at once.
        let mut shared = 0;
        let mut sources: Vec<String> = g.edges.iter().map(|e| e.from.to_string()).collect();
        sources.dedup();
        sources.sort();
        sources.dedup();
        for from in sources {
            let all: Vec<usize> = (0..g.edges.len()).filter(|&k| g.edges[k].from.to_string() == from).collect();
            if all.len() < 2 {
                continue;
            }
            let e = &g.edges[all[0]];
            let mut late = g.clone();
            for &k in &all {
                late.edges[k].late = true;
                late.edges[k].fuse = None;
            }
            let mut p = compile(&late, true).unwrap().unwrap_or_else(|e| panic!("{name}, {from} late: {e:?}"));
            let got = frames(&mut p, SCREEN, FRAMES);
            let same = !depends(&g, mr_testing::world(&g), &e.from.node);
            for i in 1..FRAMES {
                let equal = got[i].matching(&plain[if same { i } else { i - 1 }]);
                assert!(equal == 1.0, "{name}, every edge from {from} late, frame {i}: {:.4} %", 100.0 * equal);
            }
            shared += 1;
        }
        assert!(shared > 0, "{name}: no output read by several edges");
        println!("{name}: {shared} outputs read by several late edges, each edge its value");
    }
}

/// A value carried late into a writer compiled into its reader (the spine with a planted
/// effect, halving each colour, shown and a second behind it, reading it fused): frame by frame, as the size changes (to no pixels and
/// back), what the structure shows unfused, on the CPU and on the GPU (skipped where `gpu` cannot
/// be opened); the first frame and each first one of another size show the empty value.
#[test]
fn a_late_value_read_by_a_writer_compiled_into_its_reader() {
    let lib = mr_parts::planted::bare::library();
    let one = mr_testing::behind_the_output(&lib, &structure("spine"), mr_parts::planted::bare::HALVED);
    let (post_id, component) = (mr_testing::shown(&one).id.as_str(), mr_testing::shown(&one).component.as_str());
    let out = one.outputs[0].1.to_string();
    // The edges into the shown node, again into the second; the one from a node, from the first.
    let mut colour_in = String::new();
    let mut g = one.clone();
    g.topology.units.push(UnitSpec::on("gpu", &["gpu"]));
    g.nodes.push(mr_testing::node_of("again", component));
    for e in one.edges.iter().filter(|e| e.to.node == post_id) {
        let from = if one.nodes.iter().any(|n| n.id == e.from.node) {
            colour_in = e.to.to_string();
            out.clone()
        } else {
            e.from.to_string()
        };
        g.edges.push(mr_testing::link(&from, &format!("again.{}", e.to.port)));
    }
    let port = out.rsplit('.').next().unwrap();
    g.outputs = vec![("image".into(), mr_testing::end(&format!("again.{port}")))];
    g.edges.iter_mut().find(|e| e.to.to_string() == colour_in).unwrap().late = true;
    let made = lib.listed(component).unwrap().1();
    for &api in &made.functions[0].apis {
        let native = lib.apis().iter().find(|(n, _)| *n == api).unwrap().1.facts.native;
        for n in g.nodes.iter_mut().filter(|n| [post_id, "again"].contains(&n.id.as_str())) {
            n.api = Some(api.into());
            n.unit = (!native).then(|| "gpu".into());
        }
        let (Some(fused), Some(apart)) = (compile_of(&lib, &g, true), compile_of(&lib, &g, false)) else {
            eprintln!("SKIPPED: {api}");
            continue;
        };
        let (mut fused, mut apart) = (fused.unwrap(), apart.unwrap());
        let mut none = None;
        let into = fused.edges().iter().find(|e| e.edge.contains(&format!("-> again.{}", colour_in.rsplit('.').next().unwrap()))).unwrap().how.clone();
        assert_eq!(into, EdgeHow::Fused, "{api}");
        for (k, size) in [[80, 50], [80, 50], [50, 80], [40, 0], [40, 30], [40, 30]].into_iter().enumerate() {
            let (a, b) = (frames(&mut fused, size, 1).remove(0), frames(&mut apart, size, 1).remove(0));
            assert_eq!(a.rgb, b.rgb, "{api}, frame {k}: fused and apart");
            // Whether it shows the grid of empty elements: one colour, the first frame's.
            let one = *none.get_or_insert_with(|| a.rgb[0]);
            let empty = a.rgb.iter().all(|&c| c == one);
            assert_eq!(empty, k != 1 && k != 5, "{api}, frame {k}: the empty value where the size is new, else the frame before's");
        }
        println!("{api}: fused as apart");
    }
}

#[test]
fn a_cycle_needs_a_timing() {
    for name in ["discover", "discover store.place=gpu walk.place=gpu disc.place=gpu shade.place=gpu"] {
        let g = structure(name);
        let k = g.edges.iter().position(|e| e.iterated).expect("an iterated edge");
        // The cycle closed by a plain edge, the input's other edge removed.
        let mut plain = g.clone();
        plain.edges[k].iterated = false;
        let to = plain.edges[k].to.clone();
        plain.edges.retain(|e| e.to != to || e.from == g.edges[k].from);
        let Some(refused) = compile(&plain, true) else {
            eprintln!("SKIPPED: {name}");
            continue;
        };
        let refused = refused.err().expect("a cycle with no timing compiled");
        println!("{name}, plain: {refused:?}");
        assert!(refused.iter().any(|e| e.reason.contains("cycle")), "{refused:?}");
        let mut late = plain.clone();
        let k = late.edges.iter().position(|e| e.to == to).unwrap();
        late.edges[k].late = true;
        let mut p = compile(&late, true).unwrap().unwrap_or_else(|e| panic!("{name}, late: {e:?}"));
        frames(&mut p, SCREEN, FRAMES);
        println!("{name}, late: runs");
    }
}

type Opened = std::sync::Arc<dyn Fn(u32) -> u32 + Send + Sync>;

/// Gives open functions adding 1 to what the open functions it takes (if it does) give.
struct Link(bool);

impl mr_core::DynNode for Link {
    fn call(&mut self, _: usize, io: &mut mr_core::Io) {
        let called: Option<Opened> = self.0.then(|| io.input::<Opened>(0).clone());
        io.put::<Opened>(0, std::sync::Arc::new(move |x: u32| x + 1 + called.as_ref().map_or(0, |c| c(0))));
    }
}

/// Hands on what the open functions it takes give for 0.
struct Ask;

impl mr_core::DynNode for Ask {
    fn call(&mut self, _: usize, io: &mut mr_core::Io) {
        let f = io.input::<Opened>(0).clone();
        io.put(0, vec![f(0)]);
    }
}

/// Planted `link` (takes open functions late, gives open functions calling them), `base`
/// (gives open functions, taking none) and `take` (reads open functions late, gives their value
/// for 0), native only.
fn linked() -> mr_core::Library {
    use mr_core::{Access, Component, Domain, FnDecl, Port, Read, Write, Out};
    fn part(inputs: Vec<Port>, outputs: Vec<Port>, domain: Domain, out: Out, calls: bool, new: fn(&mr_core::Knobs) -> Box<dyn mr_core::DynNode>) -> Component {
        let native = mr_parts::library().apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect();
        Component {
            inputs,
            outputs,
            functions: vec![FnDecl {
                reads: if calls { vec![Read::Input { input: 0, how: Access::Calls }] } else { vec![] },
                writes: vec![Write::Output { port: 0, how: out }],
                apis: native,
                pure: false,
                ..FnDecl::new("f", domain)
            }],
            ..Component::new("A planted node.", mr_core::node_maker(new))
        }
    }
    fn open(name: &'static str) -> Port {
        Port::of::<Opened>(name).empty(mr_core::Empty { native: || Box::new(std::sync::Arc::new(|_: u32| 0u32) as Opened), code: &[], offers: &[] })
    }
    let mut lib = mr_parts::library();
    lib.components_mut().extend([
        ("link", mr_core::component_maker(|| part(vec![open("b")], vec![open("f")], Domain::Open, Out::Callable, true, |_| Box::new(Link(true))))),
        ("base", mr_core::component_maker(|| part(vec![], vec![open("f")], Domain::Open, Out::Callable, false, |_| Box::new(Link(false))))),
        ("take", mr_core::component_maker(|| part(vec![open("f")], vec![numbers("out")], Domain::Once, Out::One, true, |_| Box::new(Ask)))),
    ]);
    lib
}

/// Planted: `sized` (a frame's size, its knobs `w` and `h`), `ramp` (over that frame) and over it
/// too ten times `last` plus `x` ([`mr_parts::planted::tens`]), `last` stating that it starts as
/// `x` (`tens`) or nothing (`tens_undeclared`).
fn starting() -> mr_core::Library {
    use mr_core::{Component, DynNode, KnobDecl, Knobs};
    use mr_parts::planted::{self, tens};
    const RAMP: &str = "
fn $self.ramp(px: vec2<u32>, extent: vec2<u32>) -> u32 {
    return ((px.y * extent.x + px.x) * 7u + 3u) % 61u;
}
";
    let mut lib = mr_parts::library();
    let apis = planted::apis(&lib);
    let part = move |inputs: &[&'static str], run, code: [&'static str; 2], new: fn(&Knobs) -> Box<dyn DynNode>| Component {
        inputs: inputs.iter().map(|n| planted::list(n, apis)).collect(),
        outputs: vec![planted::list("out", apis)],
        functions: vec![run],
        code: vec![(apis.0, code[0]), (apis.1, code[1])],
        ..Component::new("A planted node.", mr_core::node_maker(new))
    };
    let tens = move |starts: Option<&'static str>| {
        let run = planted::over_frame("tens", &[1, 2], apis);
        let mut c = part(&["size", "x", "last"], run, [tens::CODE, tens::TEXT], |_| Box::new(tens::Tens));
        c.inputs[2].starts_as = starts;
        c
    };
    let sized = move || Component {
        knobs: ["w", "h"].map(|name| KnobDecl { name, doc: "planted", default: Some(4.0), ..KnobDecl::NONE }).to_vec(),
        new: mr_core::node_maker(|k| Box::new(planted::Given(["w", "h"].map(|n| k.get(n) as u32).to_vec()))),
        ..planted::size(&[], apis)
    };
    lib.components_mut().extend([
        ("sized", mr_core::component_maker(sized)),
        ("ramp", mr_core::component_maker(move || part(&["size"], planted::over_frame("ramp", &[], apis), [planted::RAMP, RAMP], |_| Box::new(planted::Ramp)))),
        ("tens", mr_core::component_maker(move || tens(Some("x")))),
        ("tens_undeclared", mr_core::component_maker(move || tens(None))),
    ]);
    lib
}

/// An input stating what it starts as ([`mr_core::Port::starts_as`]) holds over a late edge, where
/// no value came before (the first run, the first of another size), that input's value of the same
/// run, not the empty one: on the CPU and the GPU, fused or not, what it starts as written just
/// before it (on the GPU in its batch in every other run). That value is stored, the edge saying
/// why; one stating none begins empty and has it fused.
#[test]
fn a_late_input_starts_as_the_value_it_states() {
    let lib = starting();
    for (component, declared) in [("tens", true), ("tens_undeclared", false)] {
        for (gpu, fuse) in [(false, true), (false, false), (true, true), (true, false)] {
            let g = built(|s| {
                let unit = gpu.then(|| s.unit(&["gpu"]));
                let z = s.node("sized").named("z");
                let x = mr_testing::placed(s.node("ramp").named("x"), unit);
                let t = mr_testing::placed(s.node(component).named("t"), unit);
                x.read("size", z.out("size"));
                t.read("size", z.out("size"));
                t.read("x", x.out("out"));
                t.read("last", t.out("out")).late();
                s.output(t.out("out")).named("t");
            });
            let said = format!("{component}, gpu {gpu}, fuse {fuse}");
            let Some(mut p) = mr_testing::made(&g, &lib, options(fuse)) else {
                eprintln!("SKIPPED: {said}");
                continue;
            };
            let how = p.edges().iter().find(|e| e.edge.contains("t.x")).unwrap().how.clone();
            match (&how, fuse) {
                (EdgeHow::Fused, true) => assert!(!declared, "{said}"),
                (EdgeHow::Stored(why), true) => assert!(declared && why.contains("`last`, bound late, starts as this value"), "{said}: {why}"),
                (how, _) => assert!(matches!(how, EdgeHow::Stored(_)), "{said}: {how:?}"),
            }
            for [w, h] in [[4, 4], [5, 3], [3, 5]] {
                p.set_knob("z", "w", f64::from(w)).unwrap();
                p.set_knob("z", "h", f64::from(h)).unwrap();
                for by in if declared { [11, 111, 1111] } else { [1, 11, 111] } {
                    let want: Vec<u32> = (0..w * h).map(|i| (i * 7 + 3) % 61 * by).collect();
                    assert_eq!(mr_testing::stored_words(&mut p)["t"], want, "{said}, {w} x {h}, {by} times x");
                }
            }
        }
    }
}

/// A grid read late by what does not read its size is fitted to this run's size, made before it,
/// wherever the nodes run: on a GPU it is made in a batch before the reader's. Declared in either
/// order, one of another size than the run before's is empty.
#[test]
fn a_late_grid_is_fitted_to_a_size_made_on_a_device_in_the_same_run() {
    let lib = starting();
    for (gpu, back) in [(false, false), (false, true), (true, false), (true, true)] {
        let g = built(|s| {
            let unit = gpu.then(|| s.unit(&["gpu"]));
            let node = |component: &str, id: &str| mr_testing::placed(s.node(component).named(id), unit);
            let sized = |id: &str, w: i32, h: i32| s.node("sized").named(id).knob("w", w).knob("h", h);
            let (two, z, none) = (sized("two", 2, 1), sized("z", 4, 4), sized("none", 0, 0));
            let (four, ones) = (sized("four", 2, 2), sized("ones", 1, 1));
            // `size`, two words, is what `z` gives, made where the grid is.
            let mut made = if back { ["seen", "size"] } else { ["size", "seen"] }.map(|id| node("tens_undeclared", id));
            if back {
                made.reverse();
            }
            let ([size, seen], grid) = (made, node("ramp", "grid"));
            size.read("size", two.out("size"));
            size.read("x", z.out("size"));
            size.read("last", none.out("size"));
            grid.read("size", size.out("out"));
            seen.read("size", four.out("size"));
            seen.read("x", ones.out("size"));
            seen.read("last", grid.out("out")).late();
            s.output(seen.out("out")).named("seen");
        });
        let said = format!("gpu {gpu}, back {back}");
        let Some(mut p) = mr_testing::made(&g, &lib, options(true)) else {
            eprintln!("SKIPPED: {said}");
            continue;
        };
        // Ten times what it reads late, plus 1, 1, 0, 0: the ramp's 3, 10, 17, 24, or nothing.
        let mut run = |w: u32| {
            p.set_knob("z", "w", f64::from(w)).unwrap();
            mr_testing::stored_words(&mut p)["seen"].clone()
        };
        let (none, ramp) = ([1, 1, 0, 0], [31, 101, 170, 240]);
        assert_eq!([4, 4, 3, 3, 5, 4, 4].map(&mut run), [none, ramp, none, ramp, none, none, ramp], "{said}");
    }
}

/// A port of numbers, each a word: native only.
fn numbers(name: &'static str) -> mr_core::Port {
    mr_core::Port::of::<Vec<u32>>(name).stored(mr_core::Stored {
        ..mr_core::Stored::new(
            1,
            |v| v.downcast_ref::<Vec<u32>>().expect("numbers").clone(),
            |w, _, _| Box::new(w.to_vec()),
        )
    })
}

/// Late edges whose open functions call each other in a cycle are a self-reference error, of
/// its own kind (not a type mismatch): each call around the cycle asks for a frame further
/// back. A chain of late edges is no cycle, and runs.
#[test]
fn late_edges_calling_each_other_in_a_cycle_are_a_self_reference() {
    let run = |g: BuiltStructure| -> Result<Vec<u32>, Vec<mr_core::Invalid>> {
        let mut p = Program::compile_with(&g, &linked(), options(false))?;
        Ok((0..3).map(|_| p.next_stored().unwrap().iter().find(|o| o.0 == "t").unwrap().1[0]).collect())
    };
    let cycle = built(|s| {
        let (g, h) = (s.node("link").named("g"), s.node("link").named("h"));
        let t = s.node("take").named("t");
        s.output(t.out("out")).named("t");
        h.read("b", g.out("f")).late();
        g.read("b", h.out("f")).late();
        t.read("f", h.out("f")).late();
    });
    let e = run(cycle).expect_err("refused");
    assert!(!e.is_empty() && e.iter().all(|e| e.reason.starts_with("a self-reference") && !e.reason.contains("mismatched")), "{e:?}");
    assert!(e.iter().all(|e| e.at.starts_with("g.b") || e.at.starts_with("h.b")), "{e:?}");
    let chain = built(|s| {
        let (b, h) = (s.node("base").named("b"), s.node("link").named("h"));
        let t = s.node("take").named("t");
        s.output(t.out("out")).named("t");
        h.read("b", b.out("f")).late();
        t.read("f", h.out("f")).late();
    });
    let got = run(chain).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(got.len(), 3, "{got:?}");
}

/// Emits the frame's number, from 1, as one item.
struct Count(u32);

impl mr_core::DynNode for Count {
    fn call(&mut self, _: usize, io: &mut mr_core::Io) {
        self.0 += 1;
        io.put(0, vec![self.0]);
    }
    fn words(&self) -> Vec<Vec<u32>> {
        vec![vec![self.0]]
    }
}

/// Gives open functions answering the first item it reads (0 where none).
struct Answer;

impl mr_core::DynNode for Answer {
    fn call(&mut self, _: usize, io: &mut mr_core::Io) {
        let first = io.input::<Vec<u32>>(0).first().copied().unwrap_or(0);
        io.put::<Opened>(0, std::sync::Arc::new(move |_| first));
    }
}

/// Hands on the words of the value it reads, by the stored form of its input's type.
struct Words(fn(&mr_core::Value) -> Vec<u32>);

impl mr_core::DynNode for Words {
    fn call(&mut self, _: usize, io: &mut mr_core::Io) {
        let words = (self.0)(io.value(0).expect("a value"));
        io.put(0, words);
    }
}

/// [`linked`] with planted `count` (a set of one item, the frame's number), `answer` (open
/// functions answering the item it reads), `item_words` (hands on the items it reads) and
/// `input_words` (hands on the words of a value of type `ty`), native only.
fn counted(ty: &str) -> mr_core::Library {
    use mr_core::{Access, Component, Domain, FnDecl, Port, Read, Write, Out};
    fn part(inputs: Vec<Port>, output: Port, domain: Domain, how: Access, writes: Vec<Write>, new: impl Fn(&mr_core::Knobs) -> Box<dyn mr_core::DynNode> + Send + Sync + 'static) -> Component {
        let native = mr_parts::library().apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect();
        let reads = if inputs.is_empty() { vec![Read::State] } else { vec![Read::Input { input: 0, how }] };
        Component {
            inputs,
            outputs: vec![output],
            functions: vec![FnDecl { reads, writes, apis: native, pure: false, ..FnDecl::new("f", domain) }],
            ..Component::new("A planted node.", mr_core::node_maker(new))
        }
    }
    fn input(ty: &str) -> Port {
        Port { name: "in", ..mr_core::input::stored_type(&mr_parts::library(), ty).unwrap() }
    }
    fn open() -> Port {
        Port::of::<Opened>("f").empty(mr_core::Empty { native: || Box::new(std::sync::Arc::new(|_: u32| 0u32) as Opened), code: &[], offers: &[] })
    }
    fn one() -> Vec<Write> {
        vec![Write::Output { port: 0, how: Out::One }]
    }
    let ty = ty.to_string();
    let mut lib = linked();
    lib.components_mut().extend([
        ("count", mr_core::component_maker(|| part(vec![], numbers("out"), Domain::Once, Access::AtAny, vec![Write::State, Write::Output { port: 0, how: Out::Emit }], |_| Box::new(Count(0))))),
        ("answer", mr_core::component_maker(|| part(vec![numbers("in")], open(), Domain::Open, Access::AtAny, vec![Write::Output { port: 0, how: Out::Callable }], |_| Box::new(Answer)))),
        ("item_words", mr_core::component_maker(|| part(vec![numbers("in")], numbers("out"), Domain::Once, Access::AtAny, one(), |_| Box::new(Words(|v| v.downcast_ref::<Vec<u32>>().expect("numbers").clone()))))),
        ("input_words", mr_core::component_maker(move || {
            let upload = input(&ty).stored.expect("a stored form").upload;
            part(vec![input(&ty)], numbers("out"), Domain::Once, Access::AtAny, one(), move |_| Box::new(Words(upload)))
        })),
    ]);
    lib
}

/// A frame's outputs: name, words.
type Frame = Vec<(String, Vec<u32>)>;

/// Values with no grid extent of their own are carried across a change of the frame's size: a
/// late set of items, late open functions and a late input value hold in each frame what they
/// held at the end of the frame before (the first frame: the empty value), also in the first
/// frame of another size, in which the structure's grids change extent. Planted nodes, natively, on
/// the spine structures (their image's grids changing size), compared with the same structure with
/// no edge late; the input is the one whose value holds the frame's size.
#[test]
fn values_with_no_grid_extent_are_carried_across_a_change_of_size() {
    let _keep = mr_core::Keep::new();
    for name in ["spine", "spine walk.place=gpu prim.place=gpu shade.place=gpu"] {
        let g = structure(name);
        let sized = mr_parts::inputs_of(&g);
        let size = g.inputs.iter().find(|i| mr_parts::dimensioned(&sized).iter().any(|(n, _)| *n == i.name)).expect("an input holding the size");
        let lib = counted(&size.ty);
        let mut late = structure(name);
        for (id, component) in [("c", "count"), ("a", "answer"), ("t", "take"), ("i", "item_words"), ("v", "input_words")] {
            late.nodes.push(mr_testing::node_of(id, component));
        }
        for (from, to, is_late) in [("c.out", "a.in", false), ("c.out", "i.in", true), ("a.f", "t.f", true), (size.name.as_str(), "v.in", true)] {
            let mut edge = mr_testing::link(from, to);
            edge.late = is_late;
            late.edges.push(edge);
        }
        for (name, at) in [("items", "i.out"), ("open", "t.out"), ("input", "v.out")] {
            mr_testing::show(&mut late, name, at);
        }
        let mut plain = late.clone();
        plain.edges.iter_mut().for_each(|e| e.late = false);
        // The image and the planted outputs arrive together: one part, the frame.
        let run = |g: &BuiltStructure| -> Option<Vec<Frame>> {
            let (mut g, mut lib) = (g.clone(), lib.clone());
            mr_testing::together(&mut g, &mut lib);
            let g = &g;
            let mut p = match Program::compile_with(g, &lib, options(true)).map(mr_testing::fed).map(|p| edited(p, mr_testing::world(g))) {
                Err(e) if unopened(&e) => return None,
                made => made.unwrap_or_else(|e| panic!("{name}: {e:?}")),
            };
            let sizes = [[80, 50], [80, 50], [40, 30], [40, 30], [80, 50]];
            Some(sizes.into_iter().map(|s| mr_testing::words(frame_stored(&mut p, s).unwrap())).collect())
        };
        let (Some(late), Some(plain)) = (run(&late), run(&plain)) else {
            eprintln!("SKIPPED: {name}");
            continue;
        };
        let of = |f: &Frame, n: &str| f.iter().find(|o| o.0 == format!("o.{n}")).unwrap().1.clone();
        // The image's grids change extent in frames 2 and 4.
        let pixels: Vec<usize> = plain.iter().map(|f| of(f, "image").len()).collect();
        assert!(pixels[1] != pixels[2] && pixels[3] != pixels[4], "{name}: {pixels:?}");
        assert!(of(&plain[1], "input") != of(&plain[2], "input"), "{name}: the input does not change with the size");
        assert_eq!((of(&late[0], "items"), of(&late[0], "open")), (vec![], vec![0]), "{name}: the first frame");
        for k in 1..late.len() {
            for out in ["items", "open", "input"] {
                assert_eq!(of(&late[k], out), of(&plain[k - 1], out), "{name}, frame {k}, {out}: not the frame before's");
            }
        }
        println!("{name}: a late set of items, open functions and input carried across each change of size");
    }
}
