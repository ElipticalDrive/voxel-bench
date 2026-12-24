//! What the crates' tests share: the shipped renderers' graphs, a program's frames at a size.

pub mod drawn;
pub mod exact;
pub mod recorded;

use mr_core::compile::Output;
use mr_core::graph::{EdgeSpec, End, GateSpec, GroupSpec, INPUT_PORT, InputSpec, NodeSpec};
use mr_core::structure::{Input, Node, PLACE, Settings, Structure, Unit};
use mr_core::{Failure, Graph, InputValue, Invalid, Library, Options, Program, compile::StoredOutput};
use mr_parts::{Fed, Feeder, image::Image};

/// The shipped renderer (`mr_parts::programs`) `name`, also said as its program's file
/// (`NAME.rs`): what code calls one whose bare name is a part's too, which only that part may say.
fn program(name: &str) -> mr_parts::Written {
    mr_parts::program(name.strip_suffix(".rs").unwrap_or(name)).unwrap_or_else(|| panic!("no shipped renderer is named {name}"))
}

/// The graphs of the shipped renderers, by name, in its order.
pub fn shipped() -> Vec<(String, Graph)> {
    mr_parts::programs().iter().map(|p| (p.name.to_string(), graph(p.name))).collect()
}

/// Whether `g`, made with the features its views request ([`mr_core::members::Through`]), has
/// a node reading the part `part` (its last word, at any depth: `pictures` of
/// `materials.pictures`) or a port of the stored type of that name.
pub fn reads_part(lib: &Library, g: &Graph, part: &str) -> bool {
    let Ok(mr_core::members::AsCompiled { graph: g, library: lib }) = mr_core::members::through(g, lib, mr_core::members::Through::Features) else { return false };
    let lib = &lib;
    let ty = mr_core::input::stored_type(lib, part).ok().map(|p| p.ty);
    g.edges.iter().any(|e| {
        let Some(n) = g.nodes.iter().find(|n| n.id == e.to.node) else { return false };
        let Some(c) = mr_core::parts::component(lib, &g, n) else { return false };
        c.inputs.iter().filter(|p| p.name == e.to.port).any(|p| {
            Some(p.ty) == ty || p.reads.iter().any(|r| r.0.rsplit('.').next() == Some(part))
        })
    })
}

/// The reference graph the graph `name`, `g`, is checked against: derived from `g` itself
/// ([`mr_parts::pipeline::reference_of`]), said as `name`'s; why none, naming `name`.
pub fn reference_of(name: &str, g: &Graph) -> Result<(String, Graph), String> {
    let r = mr_parts::pipeline::reference_of(&mr_parts::library(), g).map_err(|e| format!("{name}: {e}"))?;
    Ok((format!("{name}'s reference"), r))
}

/// The graph `program` builds, as a renderer's program does ([`Structure`]): how a test states
/// its graph.
pub fn built(program: impl FnOnce(&Structure)) -> Graph {
    let s = Structure::default();
    program(&s);
    s.graph().unwrap_or_else(|e| panic!("{e}"))
}

/// [`built`], a knob's value also given as the name of one of its modes, as `lib`'s components
/// declare them.
pub fn built_in(lib: &Library, program: impl FnOnce(&Structure)) -> Graph {
    let s = Structure::default();
    program(&s);
    s.graph_in(lib).unwrap_or_else(|e| panic!("{e}"))
}

/// `node` put in `unit`, where there is one.
pub fn placed<'s>(node: Node<'s>, unit: Option<Unit<'s>>) -> Node<'s> {
    match unit {
        Some(k) => node.within(k),
        None => node,
    }
}

/// Puts the nodes of `g` that `which` picks in a unit `gpu` of the device `gpu`, added to it
/// where it has none, as the settings `NODE.place=gpu` put them ([`Settings`]).
pub fn on_gpu(g: &mut Graph, which: impl Fn(&mr_core::graph::NodeSpec) -> bool) {
    let words: Vec<String> = g.nodes.iter().filter(|n| which(n)).map(|n| format!("{}.{PLACE}=gpu", n.id)).collect();
    let settings = Settings::parse(words.iter().map(String::as_str)).expect("settings of nodes by name");
    settings.apply(g, &mr_parts::library(), &[]).unwrap_or_else(|e| panic!("{e}"));
}

/// The node `id` of `component` as a graph holds one, no knob set, in the default unit.
pub fn node_of(id: &str, component: &str) -> NodeSpec {
    NodeSpec { id: id.into(), component: component.into(), knobs: vec![], unit: None, api: None, on: vec![], places: Default::default() }
}

/// The edge `from -> to` ([`end`]) as a graph holds one, unmarked.
pub fn link(from: &str, to: &str) -> EdgeSpec {
    let (from, to) = (end(from), end(to));
    let (fuse, iterated, late, asynchronous) = Default::default();
    EdgeSpec { from, to, fuse, iterated, late, asynchronous, knobs: vec![], gates: vec![], observe: None, places: Default::default() }
}

/// The input node `name` of type `ty` as a graph holds one, given `fields`.
pub fn input_node(name: &str, ty: &str, fields: &[(&str, f64)]) -> InputSpec {
    InputSpec { name: name.into(), ty: ty.into(), fields: values(fields), knobs: vec![], places: Default::default() }
}

/// The group `name` of type `ty` as a graph holds one, given `members` by name, each an [`end`].
pub fn group_of(name: &str, ty: &str, members: &[(&str, &str)]) -> GroupSpec {
    let members = members.iter().map(|(m, from)| (m.to_string(), end(from))).collect();
    GroupSpec { name: name.into(), ty: ty.into(), members, places: Default::default() }
}

/// A gate as a graph holds one, its `knobs` set.
pub fn gated(knobs: &[(&str, f64)]) -> GateSpec {
    GateSpec { knobs: values(knobs), ..Default::default() }
}

fn values(set: &[(&str, f64)]) -> Vec<(String, f64)> {
    set.iter().map(|(n, v)| (n.to_string(), *v)).collect()
}

/// A graph stated as its data, so also one no program can state: `nodes` ([`node_of`]) and
/// `edges` ([`link`]), then `more` done to it.
pub fn wired(nodes: &[(&str, &str)], edges: &[(&str, &str)], more: impl FnOnce(&mut Graph)) -> Graph {
    let nodes = nodes.iter().map(|(id, component)| node_of(id, component)).collect();
    let edges = edges.iter().map(|(from, to)| link(from, to)).collect();
    let mut g = Graph { nodes, edges, ..Graph::default() };
    more(&mut g);
    g
}

/// The stages of a spine, wired: `cam` sees from `view`, `store` holds the world `cells`,
/// `walk` casts `prim`'s rays through it and `shade` colours their hits, shown as `image`.
pub fn spine<'s>(s: &'s Structure, view: Input<'s>, cells: Input<'s>, stages: [Node<'s>; 5]) {
    let [cam, store, walk, prim, shade] = stages;
    cam.read("view", view);
    store.read("changes", cells);
    walk.read("volume", store.out("volume"));
    prim.read("camera", cam.out("camera"));
    prim.read("query", walk.out("query"));
    prim.read("view", view);
    shade.read("hits", prim.out("hits"));
    shade.read("materials", cells);
    shade.read("lights", cells);
    shade.read("view", view);
    s.output(shade.out("colour")).named("image");
}

/// The node `id` of `g`, to change.
pub fn node_mut<'g>(g: &'g mut Graph, id: &str) -> &'g mut NodeSpec {
    g.nodes.iter_mut().find(|n| n.id == id).unwrap_or_else(|| panic!("no node {id}"))
}

/// Gives the input node `input` of `g` the field `field` at `value`, or takes it away (`None`).
pub fn set_field(g: &mut Graph, input: &str, field: &str, value: Option<f64>) {
    let found = g.inputs.iter_mut().find(|i| i.name == input);
    let fields = &mut found.unwrap_or_else(|| panic!("no input node {input}")).fields;
    fields.retain(|f| f.0 != field);
    fields.extend(value.map(|v| (field.to_string(), v)));
}

/// The end `at` of a graph: `node.port`, or an input node or a group by its name alone.
pub fn end(at: &str) -> End {
    let (node, port) = at.split_once('.').unwrap_or((at, INPUT_PORT));
    End { node: node.into(), port: port.into() }
}

/// Gives `g` (a shipped renderer's, say) the output `name`, showing `at` ([`end`]).
pub fn show(g: &mut Graph, name: &str, at: &str) {
    g.outputs.push((name.into(), end(at)));
}

/// The edge `from -> to` ([`end`]) of `g`, to mark or change.
pub fn edge_mut<'g>(g: &'g mut Graph, from: &str, to: &str) -> &'g mut EdgeSpec {
    let (a, b) = (end(from), end(to));
    let found = g.edges.iter_mut().find(|e| e.from == a && e.to == b);
    found.unwrap_or_else(|| panic!("no edge {from} -> {to}"))
}

/// The graph of the shipped renderer `name`.
pub fn graph(name: &str) -> Graph {
    program(name).graph().unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The settings by which the tests know their world, in its order, with their defaults: they
/// name no world (no part is named outside itself), and a program feeds no world unless one is
/// chosen where several could feed an input. Its sky gives it a sun: the sun's angular size
/// after its own (its day is the world input's knobs).
const TEST_WORLD_SETTINGS: [(&str, f64); 4] = [
    ("size", 32.0),
    ("edits", 0.0),
    ("seed", 0.0),
    ("sun_size", 0.0),
];

/// The name of the world the tests feed: the one of `all` whose settings and their defaults are
/// [`TEST_WORLD_SETTINGS`].
pub fn tests_world_among(all: &[(&'static str, mr_parts::World)]) -> &'static str {
    let same = |w: &mr_parts::World| w.settings.iter().map(|s| (s.0, s.1)).eq(TEST_WORLD_SETTINGS);
    let found: Vec<&str> = all.iter().filter(|w| same(&w.1)).map(|w| w.0).collect();
    match found[..] {
        [one] => one,
        _ => panic!("one world has the settings {TEST_WORLD_SETTINGS:?}; these do: {found:?}"),
    }
}

/// The name of the world the tests feed ([`tests_world_among`] the program's worlds).
pub fn tests_world() -> &'static str {
    tests_world_among(&mr_parts::worlds())
}

/// The one world whose textures differ from face to face of a material (every other world maps
/// a material's faces all to one texture, made by a rule from its colour), by the library's
/// list of worlds, at its default settings: the world of known pictures the tests of textures
/// look at.
pub fn pictured_by_side() -> &'static str {
    let ty = mr_core::input::stored_type(&mr_parts::library(), "pictures").expect("pictures").ty;
    let by_side = |w: &mr_parts::World| {
        let Some(feed) = w.member_of(ty) else { return false };
        let defaults: Vec<f64> = w.settings.iter().map(|s| s.1).collect();
        // The stored form: the number of materials, then five words per material and face
        // (the texture's number plus one, 0: none; its rectangle).
        let words = feed(&defaults)();
        let m = words.first().map_or(0, |&m| m as usize);
        let differ = |k: &[u32]| k.chunks(5).any(|f| f != &k[..5]);
        words.get(1..1 + 30 * m).is_some_and(|s| s.chunks(30).any(differ))
    };
    let found: Vec<&str> = mr_parts::worlds().into_iter().filter(|w| by_side(&w.1)).map(|w| w.0).collect();
    match found[..] {
        [one] => one,
        _ => panic!("one world's pictures differ from side to side; these do: {found:?}"),
    }
}

/// The feeder of the tests' world (at its default settings) for `inputs` (name, type).
pub fn feeder(inputs: &[(String, String)]) -> Feeder {
    Feeder::of_world(inputs, tests_world()).unwrap_or_else(|e| panic!("{e}"))
}

/// `program` fed the tests' world at its default settings.
pub fn fed(program: Program) -> Fed {
    Fed::with(program, tests_world()).unwrap_or_else(|e| panic!("{e}"))
}

/// A program whose frames feed the worlds of its input nodes first: a [`Fed`] by its feeder,
/// a bare [`Program`] by the tests' world at its default settings, a value refused ignored (a failed
/// program refuses every value; its frame says why).
pub trait Framed {
    /// The program.
    fn program(&mut self) -> &mut Program;
    /// One frame, the worlds fed first.
    fn outputs(&mut self) -> Result<Vec<Output>, Failure>;
    /// One frame's words of every output, the worlds fed first.
    fn stored(&mut self) -> Result<Vec<StoredOutput>, Failure>;
}

impl Framed for Fed {
    fn program(&mut self) -> &mut Program {
        &mut self.program
    }
    fn outputs(&mut self) -> Result<Vec<Output>, Failure> {
        self.frame()
    }
    fn stored(&mut self) -> Result<Vec<StoredOutput>, Failure> {
        self.frame_stored()
    }
}

impl Framed for Program {
    fn program(&mut self) -> &mut Program {
        self
    }
    fn outputs(&mut self) -> Result<Vec<Output>, Failure> {
        let _ = feeder(&self.inputs()).feed(self);
        self.next_values()
    }
    fn stored(&mut self) -> Result<Vec<StoredOutput>, Failure> {
        let _ = feeder(&self.inputs()).feed(self);
        self.next_stored()
    }
}

/// One frame of `p` at the frame size `s` (its size inputs set first): every output.
pub fn outputs_at(p: &mut impl Framed, s: [u32; 2]) -> Result<Vec<Output>, Failure> {
    // A failed program refuses inputs; its frame says why.
    let _ = mr_parts::set_size(p.program(), s);
    p.outputs()
}

/// One frame of `p` at the frame size `s` (its size inputs set first): the outputs an observer
/// shows, as images.
pub fn frame(p: &mut impl Framed, s: [u32; 2]) -> Result<Vec<(String, Image)>, Failure> {
    outputs_at(p, s).map(|o| mr_parts::images(&o, Some(s)))
}

/// One frame of `p` at the frame size `s` (its size inputs set first): every output's words.
pub fn frame_stored(p: &mut impl Framed, s: [u32; 2]) -> Result<Vec<StoredOutput>, Failure> {
    let _ = mr_parts::set_size(p.program(), s);
    p.stored()
}

/// The frame size `s` given to the camera data of graph `g`, and the whole world to its world
/// inputs at their default settings, as a program compiled anew is given first.
pub fn sized(g: &Graph, s: [u32; 2]) -> Vec<InputValue> {
    // An input of a type of members is fed as the members its readers read, as compiled.
    let mut all = mr_parts::sized(g, s).unwrap();
    all.extend(feeder(&mr_parts::inputs_of(g)).values());
    all
}

/// Whether every reason a graph failed to compile is a device that cannot be opened here: the
/// graph is not wrong, the machine lacks what it asks.
pub fn unopened(e: &[Invalid]) -> bool {
    mr_core::compile::unreachable(e)
}

/// `g` compiled with `lib` and `options`; `None` where its devices cannot be opened here.
pub fn compiled(g: &Graph, lib: &Library, options: Options) -> Option<Result<Program, Vec<Invalid>>> {
    match Program::compile_with(g, lib, options) {
        Err(e) if unopened(&e) => None,
        made => Some(made),
    }
}

/// `g` compiled with `lib` and `options`; `None` where its devices cannot be opened here, a
/// panic with the reasons and the graph where it is refused.
pub fn made(g: &Graph, lib: &Library, options: Options) -> Option<Program> {
    compiled(g, lib, options).map(|m| m.unwrap_or_else(|e| panic!("{}\n{g}", mr_core::compile::said(&e))))
}

/// Each output's words as `out` gives them, by name, in the collection the caller wants (a
/// map, or a list in the order given).
pub fn words<C: FromIterator<(String, Vec<u32>)>>(out: Vec<StoredOutput>) -> C {
    out.into_iter().map(|(n, w, _)| (n, w.to_vec())).collect()
}

/// Each output's words of one frame of `p` ([`Program::next_stored`]), by name.
pub fn stored_words(p: &mut Program) -> std::collections::HashMap<String, Vec<u32>> {
    words(p.next_stored().unwrap_or_else(|f| panic!("{f}")))
}

/// Each output's words of one frame of `p` ([`Program::next_values`]), sorted by name.
pub fn sorted_words(p: &mut Program) -> Vec<(String, Vec<u32>)> {
    let values = p.next_values().unwrap_or_else(|e| panic!("{e}"));
    let mut out: Vec<_> = values.into_iter().map(|o| (o.name, o.words.to_vec())).collect();
    out.sort();
    out
}

/// The nodes whose outputs feed `node`, in the order of the graph's edges, each once.
pub fn feeders<'a>(g: &'a Graph, node: &str) -> Vec<&'a mr_core::graph::NodeSpec> {
    let mut found: Vec<&mr_core::graph::NodeSpec> = Vec::new();
    for e in g.edges.iter().filter(|e| e.to.node == node) {
        if let Some(n) = g.nodes.iter().find(|n| n.id == e.from.node)
            && !found.iter().any(|f| f.id == n.id)
        {
            found.push(n);
        }
    }
    found
}

/// The node the graph's one output shows.
pub fn shown(g: &Graph) -> &mr_core::graph::NodeSpec {
    assert_eq!(g.outputs.len(), 1, "one output");
    g.nodes.iter().find(|n| n.id == g.outputs[0].1.node).expect("a node shown")
}

/// The rays of a spine-shaped graph: going down from the node the output shows by each node's
/// first feeder, the first node fed by two nodes (the camera and the walk).
pub fn rays(g: &Graph) -> &mr_core::graph::NodeSpec {
    let mut at = shown(g);
    loop {
        let fed = feeders(g, &at.id);
        assert!(!fed.is_empty(), "rays fed by two nodes below the shown one");
        if fed.len() >= 2 {
            return at;
        }
        at = fed[0];
    }
}

/// The walk of a spine-shaped graph: the rays' feeder that is itself fed by a node.
pub fn walk(g: &Graph) -> &mr_core::graph::NodeSpec {
    feeders(g, &rays(g).id)
        .into_iter()
        .find(|n| !feeders(g, &n.id).is_empty())
        .expect("a walk feeding the rays")
}

/// The unfed feeder (the camera) of a spine-shaped graph: the rays' feeder that nothing feeds.
pub fn unfed(g: &Graph) -> &mr_core::graph::NodeSpec {
    feeders(g, &rays(g).id)
        .into_iter()
        .find(|n| feeders(g, &n.id).is_empty())
        .expect("a camera feeding the rays")
}

/// The values other than its default a test sets knob `k` to: each mode other than its default;
/// a magnitude: twice its default, or 1.
pub fn other_values(k: &mr_core::KnobDecl) -> Vec<f64> {
    match k.modes {
        [] => vec![if k.default == 0.0 { 1.0 } else { k.default * 2.0 }],
        modes => modes.iter().map(|m| m.value).filter(|&v| v != k.default).collect(),
    }
}

/// The storage of a spine-shaped graph: the feeder of the walk.
pub fn storage(g: &Graph) -> &mr_core::graph::NodeSpec {
    feeders(g, &walk(g).id).into_iter().next().expect("a storage feeding the walk")
}

/// The input of the type `ty` (the only one): found by its type where the type says it.
pub fn input_of<'a>(g: &'a Graph, ty: &str) -> &'a str {
    let mut all = g.inputs.iter().filter(|i| i.ty == ty);
    let input = all.next().unwrap_or_else(|| panic!("an input of type `{ty}`"));
    assert!(all.next().is_none(), "one input of type `{ty}`");
    &input.name
}

/// The world input of a graph: the input of the world's type.
pub fn world(g: &Graph) -> &str {
    input_of(g, "world")
}

/// The edge from a port of node `from` into one of node `to` (the only one between them).
pub fn edge_between<'a>(g: &'a Graph, from: &str, to: &str) -> &'a mr_core::graph::EdgeSpec {
    let mut all = g.edges.iter().filter(|e| e.from.node == from && e.to.node == to);
    let edge = all.next().unwrap_or_else(|| panic!("an edge from `{from}` to `{to}`"));
    assert!(all.next().is_none(), "one edge from `{from}` to `{to}`");
    edge
}

/// The `count` hits in `words`, a graph output's (which holds every part its type states), as
/// eight words each: t, the cell, the orientation and the material; the words of parts stated
/// after the orientation (a planted one) dropped.
pub fn hits8(words: &[u32], count: usize) -> Vec<[u32; 8]> {
    let stride = words.len() / count.max(1);
    let hit = |h: &[u32]| std::array::from_fn(|k| if k < 7 { h[k] } else { h[stride - 1] });
    words.chunks(stride).map(hit).collect()
}

/// Planted: the library's first technique (compared with a reference) with code for an API that
/// is not native and placements in a native one too, that code made not to build (its native
/// form sound): its name, that API, the library planted and the library with it mended.
pub fn unbuildable(lib: &Library) -> (&'static str, &'static str, Library, Library) {
    unbuildable_where(lib, |_| true)
}

/// [`unbuildable`] of the first such technique `fits` takes.
pub fn unbuildable_where(lib: &Library, fits: impl Fn(&mr_core::Component) -> bool) -> (&'static str, &'static str, Library, Library) {
    let made = lib.made();
    let native = |a: &str| lib.apis().iter().any(|(n, d)| *n == a && d.facts.native);
    let (name, c, api) = made
        .parts
        .iter()
        .filter(|p| p.meaning == Some(mr_core::Meaning::Compared) && fits(&p.component))
        .find_map(|p| {
            let api = p.component.code.iter().map(|(a, _)| *a).find(|a| !native(a))?;
            let places = mr_core::check::placements(lib, &p.component);
            (places.iter().any(|q| native(q.api)) && places.iter().any(|q| q.api == api)).then(|| (p.name, p.component.clone(), api))
        })
        .expect("a technique with code for an API not native and a native form");
    let mut broken = c.clone();
    for (a, code) in broken.code.iter_mut().filter(|(a, _)| *a == api) {
        *code = Box::leak(format!("{code}\nthis is not {a} code;\n").into_boxed_str());
    }
    let with = |c: mr_core::Component| {
        let mut l = lib.clone();
        l.components_mut().iter_mut().find(|(n, _)| *n == name).expect("listed").1 = mr_core::component_maker(move || c.clone());
        l
    };
    (name, api, with(broken), with(c))
}

/// Planted: the library's first technique (compared with a reference) whose code for an API that
/// is not native chooses by a line `$if INPUT.NAME` outside any other choice, where one part of
/// the library with code there gives INPUT's type offering `NAME` and another gives it without:
/// the line after it made not to build ([`Branch`]).
pub fn unbuildable_branch(lib: &Library) -> Branch {
    let made = lib.made();
    let native = |a: &str| lib.apis().iter().any(|(n, d)| *n == a && d.facts.native);
    // The `$if` lines of `code` outside any other choice: (line, input, name).
    let choices = |code: &'static str| {
        let mut depth = 0usize;
        let mut found = vec![];
        for (i, line) in code.lines().enumerate() {
            let t = line.trim();
            if depth == 0
                && let Some((input, name)) = t.strip_prefix("$if ").and_then(|c| c.trim().split_once('.'))
            {
                found.push((i, input, name));
            }
            if ["$if ", "$with ", "$holds "].iter().any(|m| t.starts_with(m)) {
                depth += 1;
            } else if t == "$end" {
                depth = depth.saturating_sub(1);
            }
        }
        found
    };
    made.parts
        .iter()
        .filter(|p| p.meaning == Some(mr_core::Meaning::Compared))
        .find_map(|p| {
            let c = &p.component;
            let (api, code) = c.code.iter().copied().find(|(a, _)| !native(a))?;
            choices(code).into_iter().find_map(|(line, input, name)| {
                let ty = c.inputs.iter().find(|i| i.name == input)?.ty;
                let gives = |q: &mr_core::meta::Part, offering: bool| {
                    q.name != p.name
                        && lib.has_code(&q.component, api)
                        && q.component.outputs.iter().any(|o| o.ty == ty)
                        && q.component.outputs.iter().filter(|o| o.ty == ty).any(|o| o.offers.contains(&name)) == offering
                };
                let offering = made.parts.iter().find(|q| gives(q, true))?.name;
                let plain = made.parts.iter().find(|q| gives(q, false))?.name;
                let mut broken = c.clone();
                for (a, code) in broken.code.iter_mut().filter(|(a, _)| *a == api) {
                    let mut lines: Vec<String> = code.lines().map(String::from).collect();
                    lines.insert(line + 1, format!("this is not {a} code;"));
                    *code = Box::leak(lines.join("\n").into_boxed_str());
                }
                Some(Branch { name: p.name, api, ty, input, offered: name, offering, plain, broken, mended: c.clone() })
            })
        })
        .expect("a technique choosing its code by what a provider offers, and providers both ways")
}

/// What [`unbuildable_branch`] planted.
pub struct Branch {
    /// The technique's name.
    pub name: &'static str,
    /// The API whose code chooses.
    pub api: &'static str,
    /// The type of the input it chooses by.
    pub ty: std::any::TypeId,
    /// That input's name.
    pub input: &'static str,
    /// The name of the function it chooses by.
    pub offered: &'static str,
    /// A part giving that type offering the name the line asks.
    pub offering: &'static str,
    /// A part giving that type without offering it.
    pub plain: &'static str,
    /// The technique with the chosen branch made not to build.
    pub broken: mr_core::Component,
    /// The technique as it is.
    pub mended: mr_core::Component,
}

impl Branch {
    /// `lib` with the technique broken or mended, and of the parts giving the type only the
    /// two, made generators its input lists, the one offering first or second.
    pub fn library(&self, lib: &Library, broken: bool, offering_first: bool) -> Library {
        let mut l = lib.clone();
        let mut c = if broken { self.broken.clone() } else { self.mended.clone() };
        let order = if offering_first { [self.offering, self.plain] } else { [self.plain, self.offering] };
        for input in c.inputs.iter_mut().filter(|i| i.name == self.input) {
            input.generators = Box::leak(Box::new(order));
        }
        l.components_mut().iter_mut().find(|(n, _)| *n == self.name).expect("listed").1 = mr_core::component_maker(move || c.clone());
        let ty = self.ty;
        l.components_mut().retain(|(n, m)| *n == self.offering || *n == self.plain || *n == self.name || !m().outputs.iter().any(|o| o.ty == ty));
        for (_, m) in l.components_mut().iter_mut().filter(|(n, _)| order.contains(n)) {
            let made = mr_core::Component { meta: &[("is", "generator")], ..m() };
            *m = mr_core::component_maker(move || made.clone());
        }
        l
    }
}

/// A node giving each output of a function the value it gave at the call of it before (stale;
/// at its first call, that of a second call): wrong wherever what it reads changes between
/// frames.
struct Stale {
    inner: Box<dyn mr_core::DynNode>,
    outputs: usize,
    last: std::collections::HashMap<(usize, usize), mr_core::Value>,
}

impl mr_core::DynNode for Stale {
    fn call(&mut self, function: usize, io: &mut mr_core::Io) {
        self.inner.call(function, io);
        for o in 0..self.outputs {
            let Some(now) = io.take_output(o) else { continue };
            let before = match self.last.insert((function, o), now) {
                Some(before) => before,
                // At its first call, a second call's value.
                None => {
                    self.inner.call(function, io);
                    io.take_output(o).expect("given at the first call")
                }
            };
            io.put_value(o, before);
        }
    }
    fn words_version(&self) -> u64 {
        self.inner.words_version()
    }
    fn words(&self) -> Vec<Vec<u32>> {
        self.inner.words()
    }
    fn grow(&mut self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<Vec<Vec<u32>>> {
        self.inner.grow(read)
    }
    fn grow_reads(&self) -> Vec<usize> {
        self.inner.grow_reads()
    }
    fn refusal_reads(&self) -> Vec<usize> {
        self.inner.refusal_reads()
    }
    fn refused(&self, read: &mut dyn FnMut(usize) -> Vec<u32>) -> Option<String> {
        self.inner.refused(read)
    }
    fn takes_words(&self) -> bool {
        self.inner.takes_words()
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.inner.take_words(words);
    }
}

/// `c` its node made [`Stale`] where `stale` says, given its knobs (as a native node chooses
/// its code by them).
fn stale_where(c: &mr_core::Component, stale: impl Fn(&mr_core::Knobs) -> bool + Send + Sync + 'static) -> mr_core::Component {
    let (new, outputs) = (c.new.clone(), c.outputs.len());
    let new = mr_core::node_maker(move |k| {
        let inner = new(k);
        if stale(k) { Box::new(Stale { inner, outputs, last: Default::default() }) } else { inner }
    });
    mr_core::Component { new, ..c.clone() }
}

/// The APIs `c` is placed in that are native.
fn native_places(lib: &Library, c: &mr_core::Component) -> Vec<&'static str> {
    let native = |a: &str| lib.apis().iter().any(|(n, d)| *n == a && d.facts.native);
    mr_core::check::placements(lib, c).into_iter().map(|q| q.api).filter(|a| native(a)).collect()
}

/// Planted: the library's first technique (compared with a reference) placed in a native API
/// with an input that one part with code there gives offering a function and another gives
/// without: its node [`Stale`] only where the input's provider offers it, the choice made as a
/// native node makes it ([`mr_core::Knobs::offered`]) ([`Branch`]; its API the native one).
pub fn stale_branch(lib: &Library) -> Branch {
    let made = lib.made();
    made.parts
        .iter()
        .filter(|p| p.meaning == Some(mr_core::Meaning::Compared))
        .find_map(|p| {
            let c = &p.component;
            let api = *native_places(lib, c).first()?;
            c.inputs.iter().enumerate().find_map(|(i, input)| {
                // Only what the input uses is offered to it ([`mr_core::Knobs::offered`]).
                let used = |n: &&str| input.uses.iter().any(|(u, _)| u == n);
                let of_type = |q: &mr_core::meta::Part| q.component.outputs.iter().filter(|o| o.ty == input.ty).flat_map(|o| o.offers.clone()).filter(used).collect::<Vec<_>>();
                let gives = |q: &&mr_core::meta::Part| q.name != p.name && lib.has_code(&q.component, api) && q.component.outputs.iter().any(|o| o.ty == input.ty);
                let (offering, name) = made.parts.iter().filter(gives).find_map(|q| of_type(q).first().map(|&n| (q.name, n)))?;
                let plain = made.parts.iter().filter(gives).find(|q| !of_type(q).contains(&name))?.name;
                let broken = stale_where(c, move |k| k.offered(i, name));
                Some(Branch { name: p.name, api, ty: input.ty, input: input.name, offered: name, offering, plain, broken, mended: c.clone() })
            })
        })
        .expect("a technique placed natively whose input is given by providers offering a function and not")
}

/// Planted: the library's first technique (compared with a reference, with inputs) placed in a
/// native API with an output whose type states parts: its node [`Stale`] only where the
/// value on that output does not hold the type's first part, the choice made as a native node
/// makes it ([`mr_core::Knobs::output_holds`]).
pub fn stale_unheld(lib: &Library) -> Unheld {
    let made = lib.made();
    made.parts
        .iter()
        .filter(|p| p.meaning == Some(mr_core::Meaning::Compared) && !p.component.inputs.is_empty())
        .find_map(|p| {
            let c = &p.component;
            let api = *native_places(lib, c).first()?;
            let (o, port) = c.outputs.iter().enumerate().find(|(_, o)| o.parts.as_ref().is_some_and(|t| !t.parts.is_empty()))?;
            let part = port.parts.as_ref()?.parts[0].name;
            let broken = stale_where(c, move |k| !k.output_holds(o, part));
            Some(Unheld { name: p.name, api, output: port.name, part, broken, mended: c.clone() })
        })
        .expect("a technique placed natively with an output stating parts")
}

/// What [`stale_unheld`] planted.
pub struct Unheld {
    /// The technique's name.
    pub name: &'static str,
    /// The native API it is placed in.
    pub api: &'static str,
    /// The output whose parts it chooses by.
    pub output: &'static str,
    /// The part it chooses by.
    pub part: &'static str,
    /// The technique made stale where the output does not hold the part.
    pub broken: mr_core::Component,
    /// The technique as it is.
    pub mended: mr_core::Component,
}

impl Unheld {
    /// `lib` with the technique broken or mended.
    pub fn library(&self, lib: &Library, broken: bool) -> Library {
        let mut l = lib.clone();
        let c = if broken { self.broken.clone() } else { self.mended.clone() };
        l.components_mut().iter_mut().find(|(n, _)| *n == self.name).expect("listed").1 = mr_core::component_maker(move || c.clone());
        l
    }
}

/// Planted: the library's first technique (compared with a reference) given one open function
/// more, listing no API to run in, so its code offers no placement (an open function runs
/// where its callers do: no API has code for all of them): its name and the library planted.
pub fn unplaceable(lib: &Library) -> (&'static str, Library) {
    let made = lib.made();
    let p = made.parts.iter().find(|p| p.meaning == Some(mr_core::Meaning::Compared)).expect("a technique");
    let (name, mut c) = (p.name, p.component.clone());
    c.functions.push(mr_core::FnDecl { pure: false, ..mr_core::FnDecl::new("planted_nowhere", mr_core::Domain::Open) });
    let mut l = lib.clone();
    l.components_mut().iter_mut().find(|(n, _)| *n == name).expect("listed").1 = mr_core::component_maker(move || c.clone());
    (name, l)
}

/// Planted: an API `unopenable` with the facts and device slots of the library's first native
/// API, whose device cannot be opened (`planted: no such device`): a node running in it alone,
/// left to the compiler, is refused for what cannot be reached here.
pub fn unopenable(lib: &Library) -> (&'static str, mr_core::ApiDecl) {
    let native = &lib.apis().iter().find(|(_, d)| d.facts.native).expect("a native API").1;
    let decl = mr_core::ApiDecl {
        facts: mr_core::ApiFacts { fuses: false, ..native.facts },
        reaches: native.reaches,
        open: mr_core::opener(|_| Err("planted: no such device".into())),
        cache: mr_core::Cache::None("it opens nothing"),
        forms: native.forms,
        combines: native.combines,
    };
    ("unopenable", decl)
}

/// Faults, each a graph (of names no other has) with how every refusal of it begins, are
/// refused alone as they say, and all in one graph as each is alone: none hides another or says
/// more beside it. No code of any is made.
pub fn refused_beside_each_other(lib: &Library, faults: &[(Graph, &[&str])]) {
    let said = |g: &Graph| -> Vec<String> {
        let mut said: Vec<String> = Program::refused(g, lib, Options::default()).iter().map(|e| e.to_string()).collect();
        said.sort();
        said
    };
    let (mut alone, mut all) = (vec![], Graph::default());
    for (g, begins) in faults {
        let own = said(g);
        let as_stated = own.len() == begins.len() && begins.iter().all(|b| own.iter().any(|s| s.starts_with(b)));
        assert!(as_stated, "{g}{begins:?}: {own:#?}");
        alone.extend(own);
        let Graph { topology, inputs, nodes, groups, edges, outputs, .. } = g.clone();
        all.topology.units.extend(topology.units);
        all.inputs.extend(inputs);
        all.nodes.extend(nodes);
        all.groups.extend(groups);
        all.edges.extend(edges);
        all.outputs.extend(outputs);
    }
    alone.sort();
    assert_eq!(said(&all), alone);
}

/// The edge type the node type planted by [`formless`] gives.
struct Formless;

/// Planted: a node type `planted_formless` giving [`Formless`], its form left as `Default` gives
/// it (empty), and a component `planted_unformed` of it stating no metadata, beside `lib`'s: the
/// type's name, the component's, the library planted, and the library with the type's form
/// stated (a field `is` offering `technique` and `unchecked`, the latter carrying no meaning)
/// and the component stating `unchecked`.
pub fn formless(lib: &Library) -> (&'static str, &'static str, Library, Library) {
    const IS: mr_core::MetaField = mr_core::MetaField {
        name: "is",
        values: &[mr_core::MetaValue::TECHNIQUE, mr_core::MetaValue { name: "unchecked", meaning: None }],
        ..mr_core::MetaField::NONE
    };
    fn ty() -> mr_core::NodeType {
        mr_core::NodeType { doc: "planted", outputs: vec![mr_core::EdgeOf::of::<Formless>()], ..Default::default() }
    }
    fn stated() -> mr_core::NodeType {
        mr_core::NodeType { form: &[IS], ..ty() }
    }
    let component = |meta: &'static [(&'static str, &'static str)]| {
        let new = mr_core::node_maker(|_| -> Box<dyn mr_core::DynNode> { panic!("planted: never made") });
        let c = mr_core::Component { outputs: vec![mr_core::Port::of::<Formless>("out")], meta, ..mr_core::Component::new("planted", new) };
        mr_core::component_maker(move || c.clone())
    };
    let with = |t: mr_core::MakeNodeType, c: mr_core::MakeComponent| {
        let mut l = lib.clone();
        l.types_mut().push(("planted_formless", t));
        l.components_mut().push(("planted_unformed", c));
        l
    };
    ("planted_formless", "planted_unformed", with(ty, component(&[])), with(stated, component(&[("is", "unchecked")])))
}

/// The shipped graph `name` fed world `world` (its `settings` set, the others at their
/// defaults) and checked against the reference renderer (`reference`) for
/// `frames` frames at the frame size `s`: `None` where its devices cannot be opened here, else
/// whether every output was the reference's in every frame, or why not.
pub fn as_the_reference(name: &str, world: &str, settings: &[(&str, f64)], s: [u32; 2], frames: usize) -> Option<Result<(), String>> {
    as_reference(name, &graph("reference"), world, settings, s, frames)
}

/// As [`as_the_reference`], checked against the reference graph `reference`, every element
/// within the graph's rounding bound ([`rounding_bound`]).
pub fn as_reference(name: &str, reference: &Graph, world: &str, settings: &[(&str, f64)], s: [u32; 2], frames: usize) -> Option<Result<(), String>> {
    let steps = rounding_bound(&mr_parts::library(), &graph(name));
    as_reference_within(name, reference, world, settings, s, frames, steps)
}

/// The graph `g` with a node `post` of `component` behind its first output: its carried
/// input from that output, each other input from the graph's input of its type; its output the
/// graph's, under the same name.
pub fn behind_the_output(g: &Graph, component: &str) -> Graph {
    let c = mr_parts::library().component(component).unwrap();
    let out = &c.outputs[0];
    let mut made = g.clone();
    let (name, shown) = g.outputs[0].clone();
    made.nodes.push(node_of("post", component));
    let mut feed = |from: End, port: &str| {
        let mut edge = link("post", &format!("post.{port}"));
        edge.from = from;
        made.edges.push(edge);
    };
    feed(shown, out.carries[0]);
    for i in c.inputs.iter().filter(|i| i.name != out.carries[0]) {
        let from = g.inputs.iter().find(|x| x.ty.starts_with(&i.category_name())).unwrap();
        feed(end(&from.name), i.name);
    }
    made.outputs = vec![(name, end(&format!("post.{}", out.name)))];
    made
}

/// The difference from its reference graph `g` is allowed, in rounding steps: the largest
/// bound its components state ([`mr_core::Loss::Rounding`]) for the device each node runs on
/// (its unit's devices, else the CPU); 0, exact, where none states one.
pub fn rounding_bound(lib: &Library, g: &Graph) -> u64 {
    let devices = |n: &mr_core::graph::NodeSpec| -> Vec<&str> {
        match &n.unit {
            Some(k) => g.topology.unit(k).map_or(vec![], |u| u.devices.iter().map(String::as_str).collect()),
            None => vec!["cpu"],
        }
    };
    let bound = |n: &mr_core::graph::NodeSpec| {
        let loss = lib.component(&n.component)?.loss;
        devices(n).into_iter().filter_map(|d| loss.bound_on(d)).max()
    };
    g.nodes.iter().filter_map(bound).max().unwrap_or(0)
}

/// As [`as_reference`], every element of every frame equal to the reference's or differing by
/// at most `steps` rounding steps (for a graph whose technique loses by rounding).
fn as_reference_within(
    name: &str,
    reference: &Graph,
    world: &str,
    settings: &[(&str, f64)],
    s: [u32; 2],
    frames: usize,
    steps: u64,
) -> Option<Result<(), String>> {
    let ran = as_reference_at(&graph(name), reference, world, settings, s, frames, steps);
    ran.map(|r| r.map_err(|e| format!("{name}: {e}")))
}

/// As [`as_reference_within`], of the graph `g` as given (its input nodes' knobs among its
/// fields, as graph text says them).
pub fn as_reference_at(
    g: &Graph,
    reference: &Graph,
    world: &str,
    settings: &[(&str, f64)],
    s: [u32; 2],
    frames: usize,
    steps: u64,
) -> Option<Result<(), String>> {
    let options = Options { builds: mr_core::Builds::Wait, ..Options::default() };
    let program = match compiled(g, &mr_parts::library(), options)? {
        Ok(p) => p,
        Err(e) => return Some(Err(mr_core::compile::said(&e))),
    };
    let run = || -> Result<(), String> {
        let mut fed = Fed::with(program, world)?;
        let input = mr_parts::inputs_of(g).into_iter().find(|i| fed.feeder.world(&i.0) == Some(world));
        let input = input.ok_or(format!("{world} feeds no input of the graph"))?.0;
        for (setting, value) in settings {
            fed.feeder.set(&input, setting, *value)?;
        }
        let mut c = mr_parts::pipeline::Checked::new(fed, g, Some(reference));
        c.set_size(s)?;
        for _ in 0..frames {
            c.frame().map_err(|f| f.to_string())?;
        }
        let check = c.check().ok_or(format!("not checked: {:?}", c.not_checked))?;
        let near = |o: &mr_core::check::Compared| o.beyond(steps).next().is_none();
        let equal = check.frames == frames && check.compared.iter().all(|o| o.total > 0 && near(o));
        let largest = check.compared.iter().flat_map(|o| o.kinds.iter().filter_map(|k| k.largest)).max();
        let differ: usize = check.compared.iter().map(|o| o.total - o.equal).sum();
        let total: usize = check.compared.iter().map(|o| o.total).sum();
        let largest = largest.map_or("no difference in steps".to_string(), |l| format!("largest {l} steps"));
        let head = format!("{largest}, {differ} of {total} elements differ, {steps} allowed");
        equal.then_some(()).ok_or_else(|| format!("{head}\n{}", check.said()))
    };
    Some(run())
}

/// The graph `g` with each node it feeds from its inputs alone that `reference` holds under
/// the same name (the point of view both render from) made the reference's component there.
pub fn with_the_camera_of(g: &Graph, reference: &Graph) -> Graph {
    let sources = |g: &Graph| -> Vec<mr_core::graph::NodeSpec> {
        let fed_by_a_node = |n: &&mr_core::graph::NodeSpec| {
            g.edges.iter().any(|e| e.to.node == n.id && g.nodes.iter().any(|m| m.id == e.from.node))
        };
        g.nodes.iter().filter(|n| !fed_by_a_node(n)).cloned().collect()
    };
    let theirs = sources(reference);
    let mut made = g.clone();
    for ours in sources(g) {
        let Some(t) = theirs.iter().find(|t| t.id == ours.id) else { continue };
        made.nodes.iter_mut().filter(|n| n.id == ours.id).for_each(|n| n.component = t.component.clone());
    }
    assert_ne!(&made, g, "no source shared with the reference");
    made
}

/// The tests' world chosen for every input of `g` it feeds: (input, world), as the program
/// around a graph says which world feeds an input.
pub fn worlds_chosen(g: &Graph) -> Vec<(String, String)> {
    let fed = feeder(&mr_parts::inputs_of(g));
    g.inputs.iter().filter(|i| fed.feeds(&i.name)).map(|i| (i.name.clone(), tests_world().to_string())).collect()
}

/// `graph`, written with the generators feeding it among its nodes, as the graph and the
/// generators feeding its input nodes from outside: each node of a generator
/// ([`mr_core::Meaning::Generator`]) goes into the feed, an edge from one to the graph comes in by
/// an input node. Compiled by [`Program::compile_fed`] it runs as written.
pub fn feeding(lib: &Library, graph: &Graph) -> mr_core::feed::Generated {
    let made = lib.made();
    let generator = |n: &mr_core::graph::NodeSpec| made.part(&n.component).is_some_and(|p| p.meaning == Some(mr_core::Meaning::Generator));
    let mut fed = mr_core::feed::Generated::new(Graph { nodes: vec![], groups: vec![], edges: vec![], outputs: vec![], ..graph.clone() });
    for n in &graph.nodes {
        fed.node(n.clone(), generator(n));
    }
    for g in &graph.groups {
        fed.group(lib, g.clone());
    }
    for e in &graph.edges {
        fed.edge(lib, e.clone());
    }
    for (name, end) in &graph.outputs {
        fed.output(lib, name.clone(), end.clone());
    }
    fed
}

/// [`feeding`] compiled with `options`.
pub fn compile_feeding(graph: &Graph, lib: &Library, options: Options) -> Result<Program, Vec<Invalid>> {
    Program::compile_fed(&feeding(lib, graph), lib, options)
}

/// The back end, opened on the host, of the library's native API that fuses (the one that builds
/// native code from sources): the first such, or why there is none.
pub fn fusing_backend(lib: &mr_core::Library) -> Result<Box<dyn mr_core::Backend>, String> {
    let (_, decl) = lib.apis().iter().find(|(_, d)| d.facts.native && d.facts.fuses).ok_or("no native API that fuses")?;
    let reach = (decl.reaches)().into_iter().find(|r| r.host).ok_or("it reaches no host")?;
    (decl.open)(reach.device)
}

/// A technique with a reference of its type, code in a native API for every function (so it
/// is checked on the host), and a once-a-frame function writing only state (a frame's
/// changes), with that function.
pub fn plantable(lib: &Library) -> (&'static str, usize) {
    lib.components()
        .iter()
        .find_map(|(name, make)| {
            let c = make();
            let native = |f: &mr_core::FnDecl| f.apis.iter().any(|a| lib.apis().iter().any(|(n, d)| n == a && d.facts.native));
            if mr_core::meta::meaning(lib, &c) != Some(mr_core::Meaning::Compared) || !mr_core::check::has_reference(lib, &c) || !c.functions.iter().all(native) {
                return None;
            }
            let f = c.functions.iter().position(|f| matches!(f.domain, mr_core::Domain::Once) && f.writes_state() && f.writes.len() == 1 && f.chooses.is_none())?;
            Some((*name, f))
        })
        .expect("a technique with a state update to plant something in")
}

/// `g` with each `(node, knob, value)` set: a knob of the node of that id, else a field of the
/// input node of that name; one naming neither is left out.
pub fn knobbed(g: &Graph, knobs: &[(&str, &str, f64)]) -> Graph {
    let mut g = g.clone();
    for &(node, knob, value) in knobs {
        if let Some(n) = g.nodes.iter_mut().find(|n| n.id == node) {
            n.knobs.push((knob.into(), value));
        } else if let Some(i) = g.inputs.iter_mut().find(|i| i.name == node) {
            i.fields.push((knob.into(), value));
        }
    }
    g
}

/// `count` frames of the output `image` of `g` at the frame size `s`, fed the tests' world, each
/// `(input, setting, value)` of `settings` set first on the input the feeder feeds; `None` where
/// a device `g` needs cannot be opened.
pub fn images(g: &Graph, settings: &[(&str, &str, f64)], s: [u32; 2], count: usize) -> Option<Vec<Image>> {
    let mut p = match Program::compile(g, &mr_parts::library()).map(fed) {
        Ok(p) => p,
        Err(e) if unopened(&e) => {
            eprintln!("SKIPPED: {e:?}");
            return None;
        }
        Err(e) => panic!("{e:?}"),
    };
    for &(input, setting, value) in settings {
        if p.feeder.feeds(input) {
            p.feeder.set(input, setting, value).unwrap();
        }
    }
    Some((0..count).map(|_| frame(&mut p, s).unwrap().into_iter().find(|(n, _)| n == "image").unwrap().1).collect())
}

/// Values that must arrive together, for a test whose outputs are of no type of members:
/// outputs in no group are made apart, each at its own pace ([`mr_core::Program::next_values`]).
struct Together;

/// The name of the type [`together`] adds.
pub const TOGETHER: &str = "outputs together";

/// `g` with its outputs made one group, read by one output `o`, so they arrive together, as
/// output `o.NAME` each (the members named as the outputs were); and `lib` holding its type
/// `outputs together` (one per library: its members those outputs, each of the type its output
/// shows), stated by a component `together` reading it, never made.
pub fn together(g: &mut Graph, lib: &mut Library) {
    use mr_core::{Category, Parts, Port, TypePart};
    let port = |e: &End| -> Port {
        if let Some(i) = g.inputs.iter().find(|i| i.name == e.node) {
            return mr_core::input::stored_type(lib, &i.ty).unwrap_or_else(|e| panic!("{e}"));
        }
        let node = g.nodes.iter().find(|n| n.id == e.node).unwrap_or_else(|| panic!("no node `{}`", e.node));
        let c = lib.component(&node.component).unwrap_or_else(|| panic!("no component `{}`", node.component));
        c.outputs.into_iter().find(|p| p.name == e.port).unwrap_or_else(|| panic!("no output `{e}`"))
    };
    let ports: Vec<Port> = g.outputs.iter().map(|(_, e)| Port { name: "", ..port(e) }).collect();
    let parts: Vec<TypePart> = g.outputs.iter().map(|(n, _)| TypePart { name: n.clone().leak(), doc: "a member", needs: &[] }).collect();
    let parts: &'static [TypePart] = parts.leak();
    let bare = || Port::of::<Together>("").category(Category::new(TOGETHER, "values arriving together"));
    let variant = move |held: u32| match held.is_power_of_two() {
        true => ports.get(held.trailing_zeros() as usize).cloned().unwrap_or_else(bare),
        false => bare(),
    };
    let whole = Port { name: "in", ..bare() }.parts(Parts { parts, variant: mr_core::variant(variant), stated: &[], members: true, input_knobs: &[] });
    let component = move || {
        let never = |_: &mr_core::Knobs| -> Box<dyn mr_core::DynNode> { unreachable!("the type's holder is never made") };
        mr_core::Component { inputs: vec![whole.clone()], ..mr_core::Component::new("Holds the type of values arriving together.", mr_core::node_maker(never)) }
    };
    lib.components_mut().push(("together", mr_core::component_maker(component)));
    let members = std::mem::take(&mut g.outputs);
    g.groups.push(GroupSpec { name: "together".into(), ty: TOGETHER.into(), members, places: Default::default() });
    g.outputs = vec![("o".into(), End { node: "together".into(), port: INPUT_PORT.into() })];
}

/// The binary `multirenderer`, built in a target directory of its own (built in the test's,
/// its libraries would replace those the test runs with, built with other features); `None`:
/// it could not be.
pub fn binary() -> Option<std::path::PathBuf> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let target = std::path::Path::new(root).join("target/boundary/build");
    let built = std::process::Command::new(std::env::var("CARGO").unwrap_or("cargo".into()))
        .args(["build", "-q", "--bin", "multirenderer", "--profile", "verify", "--target-dir"])
        .arg(&target)
        .current_dir(root)
        .status()
        .ok()?;
    let bin = target.join(format!("verify/multirenderer{}", std::env::consts::EXE_SUFFIX));
    (built.success() && bin.exists()).then_some(bin)
}
