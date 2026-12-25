//! The split type: a type whose pieces are of another type than itself (a run of numbers that
//! knows where it starts), split for a work group, each member given its own piece, and the
//! bundle the members write joined by the join it carries, the split's; a program's own join in
//! its place, checked to take that piece and give that whole; a whole given where a piece is
//! taken, and the other way about, refused by name. And every type of the library stating a
//! split, found by itself, gives back the values its providers give split and joined, word for
//! word; a split planted wrong is caught.
use std::sync::Arc;

use mr_core::structure::{Structure, Unit};
use mr_core::{Access, Across, Cells, Component, Domain, DynNode, FnDecl, BuiltStructure, Io, Joins, Library, Options, Out, Port, Program};
use mr_core::{Read, Split, Stored, Write, split::joined};

/// The type split: numbers.
type Numbers = Arc<Vec<u32>>;

/// Its split type: a run of the numbers, knowing where it starts.
struct Run {
    first: u32,
    numbers: Vec<u32>,
}

/// Numbers divide into runs, joined in order.
struct Runs;

impl Split for Runs {
    const NAME: &'static str = "placed runs";
    type Value = Numbers;
    type Piece = Run;
    const REACH: Across = Across::Never;
    fn count(v: &Numbers) -> usize {
        v.len()
    }
    fn piece(v: &Numbers, cells: &Cells) -> Run {
        Run { first: cells.runs().first().map_or(0, |r| r.start), numbers: cells.of(v, 1).collect::<Vec<_>>().concat() }
    }
    fn join(pieces: Vec<(Cells, Run)>, _: Option<Numbers>) -> Numbers {
        Arc::new(joined(pieces.into_iter().map(|(cells, r)| (cells, r.numbers)).collect(), 1))
    }
}

/// A program's own join: the runs in the other order.
struct Reversed;

impl Joins for Reversed {
    type Piece = Run;
    type Whole = Numbers;
    fn join(pieces: Vec<Run>, _: Option<Numbers>) -> Numbers {
        Arc::new(pieces.into_iter().rev().flat_map(|r| r.numbers).collect())
    }
}

/// A join giving another whole than the bundle's.
struct Elsewhere;

impl Joins for Elsewhere {
    type Piece = Run;
    type Whole = Vec<f32>;
    fn join(_: Vec<Run>, _: Option<Vec<f32>>) -> Vec<f32> {
        vec![]
    }
}

const COUNT: u32 = 10;

fn numbers(name: &'static str) -> Port {
    let up = |v: &mr_core::Value| v.downcast_ref::<Numbers>().expect("numbers").to_vec();
    let down = |w: &[u32], _: Option<mr_core::Value>, _: u32| Box::new(Arc::new(w.to_vec()) as Numbers) as mr_core::Value;
    Port::of::<Numbers>(name).stored(Stored::new(1, up, down)).splits::<Runs>()
}

/// Gives the numbers 0..COUNT.
struct Counted;

impl DynNode for Counted {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put_value(0, Box::new(Arc::new((0..COUNT).collect::<Vec<u32>>()) as Numbers));
    }
}

/// Each number of its run plus 1000 times where the run starts.
struct Placed;

impl DynNode for Placed {
    fn call(&mut self, _: usize, io: &mut Io) {
        let run = io.value(0).expect("a run").downcast_ref::<Run>().expect("a run, not the numbers");
        let numbers = run.numbers.iter().map(|n| n + 1000 * run.first).collect();
        io.put_value(0, Box::new(Run { first: run.first, numbers }));
    }
}

/// Each number of its run plus the number at its place in the whole beside it.
struct Beside;

impl DynNode for Beside {
    fn call(&mut self, _: usize, io: &mut Io) {
        let whole = io.value(1).expect("the whole").downcast_ref::<Numbers>().expect("the numbers").clone();
        let run = io.value(0).expect("a run").downcast_ref::<Run>().expect("a run, not the numbers");
        let at = |k: usize| whole[run.first as usize + k];
        let numbers = run.numbers.iter().enumerate().map(|(k, n)| n + at(k)).collect();
        io.put_value(0, Box::new(Run { first: run.first, numbers }));
    }
}

/// Each number, plus 1000 times where its run starts.
fn placed(numbers: &[u32], members: usize) -> Vec<u32> {
    let at = |k: usize| (numbers.len() * k / members) as u32;
    (0..members).flat_map(|k| numbers[at(k) as usize..at(k + 1) as usize].iter().map(move |n| n + 1000 * at(k))).collect()
}

fn library() -> Library {
    let mut lib = mr_parts::library();
    let f = |domain, reads| FnDecl { reads, writes: vec![Write::Output { port: 0, how: Out::One }], apis: vec!["scalar"], ..FnDecl::new("f", domain) };
    let counted = Component {
        outputs: vec![numbers("numbers")],
        functions: vec![f(Domain::Once, vec![])],
        ..Component::new("The numbers to COUNT.", mr_core::node_maker(|_| Box::new(Counted)))
    };
    let placed = Component {
        inputs: vec![Port::of::<Run>("run")],
        outputs: vec![Port::of::<Run>("placed")],
        functions: vec![f(Domain::Items { input: 0 }, vec![Read::Input { input: 0, how: Access::AtOwn }])],
        ..Component::new("A run placed by where it starts.", mr_core::node_maker(|_| Box::new(Placed)))
    };
    let summed = Component { inputs: vec![numbers("numbers")], ..counted.clone() };
    let reads = vec![Read::Input { input: 0, how: Access::AtOwn }, Read::Input { input: 1, how: Access::AtAny }];
    let beside = Component {
        inputs: vec![Port::of::<Run>("run"), numbers("whole")],
        outputs: vec![Port::of::<Run>("beside")],
        functions: vec![f(Domain::Items { input: 0 }, reads)],
        ..Component::new("A run beside the whole.", mr_core::node_maker(|_| Box::new(Beside)))
    };
    lib.components_mut().extend([
        ("counted", mr_core::component_maker(move || counted.clone())),
        ("placed", mr_core::component_maker(move || placed.clone())),
        ("summed", mr_core::component_maker(move || summed.clone())),
        ("beside", mr_core::component_maker(move || beside.clone())),
    ]);
    lib
}

/// A work group of `n` units of one core each.
fn all(s: &Structure, n: usize) -> Unit<'_> {
    let units: Vec<_> = (0..n).map(|k| s.unit(&["cpu"]).cores(1).named(&format!("u{k}"))).collect();
    s.work_group(&units).named("all")
}

/// The numbers split over `members`, placed by each member, joined by `join` (a component's name,
/// or the program's own `Joins` named so).
fn program(members: usize, join: &str, own: Option<fn() -> Component>) -> (BuiltStructure, Library) {
    let s = Structure::default();
    let cut = s.node("split").named("cut");
    cut.read("whole", s.node("counted").named("source").out("numbers"));
    let placed = s.node("placed").named("placed").within(all(&s, members));
    placed.read("run", cut.out("pieces"));
    let joined = match own {
        Some(make) => s.own_node(Box::leak(join.to_string().into_boxed_str()), make),
        None => s.node(join),
    };
    joined.named("joined").read("pieces", placed.out("placed"));
    s.output(joined.out("whole")).named("o");
    let made = s.assembled(library()).unwrap_or_else(|e| panic!("{e}"));
    (made.structure, made.library)
}

fn run((g, lib): &(BuiltStructure, Library)) -> Vec<u32> {
    let mut p = Program::compile_with(g, lib, Options::default()).unwrap_or_else(|e| panic!("{e:?}\n{g}"));
    p.next_stored().unwrap_or_else(|f| panic!("{f}")).remove(0).1.to_vec()
}

fn said((g, lib): &(BuiltStructure, Library)) -> String {
    Program::refused(g, lib, Options::default()).iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n")
}

#[test]
fn each_member_is_given_its_own_piece_and_the_bundle_joins_by_the_split() {
    let numbers: Vec<u32> = (0..COUNT).collect();
    for members in [1, 2, 3, 12] {
        assert_eq!(run(&program(members, "join", None)), placed(&numbers, members), "{members} members");
    }
}

#[test]
fn a_program_joins_by_its_own_join_checked_to_take_the_piece_and_give_the_whole() {
    let numbers: Vec<u32> = (0..COUNT).collect();
    let reversed = program(3, "reversed", Some(mr_core::joining::<Reversed>));
    let runs = placed(&numbers, 3);
    let want: Vec<u32> = [&runs[6..], &runs[3..6], &runs[..3]].concat();
    assert_eq!(run(&reversed), want);
    let elsewhere = said(&program(3, "elsewhere", Some(mr_core::joining::<Elsewhere>)));
    assert!(elsewhere.contains("joined: its join gives `alloc::vec::Vec<f32>`, and the bundle bound to it joins into"), "{elsewhere}");
}

#[test]
fn a_whole_given_for_a_piece_and_a_piece_for_a_whole_are_refused_by_name() {
    let whole = {
        let s = Structure::default();
        let placed = s.node("placed").named("placed").within(all(&s, 2));
        placed.read("run", s.node("counted").named("source").out("numbers"));
        let joined = s.node("join").named("joined");
        joined.read("pieces", placed.out("placed"));
        s.output(joined.out("whole")).named("o");
        let lib = library();
        (s.built_in(&lib).unwrap(), lib)
    };
    let why = said(&whole);
    assert!(why.contains("it gives a whole `") && why.contains("put a `split` between"), "{why}");
    let piece = {
        let s = Structure::default();
        let cut = s.node("split").named("cut");
        cut.read("whole", s.node("counted").named("source").out("numbers"));
        let group = all(&s, 2);
        let placed = s.node("placed").named("placed").within(group);
        placed.read("run", cut.out("pieces"));
        let summed = s.node("summed").named("summed").within(group);
        summed.read("numbers", placed.out("placed"));
        s.output(summed.out("numbers")).named("o");
        let lib = library();
        (s.built_in(&lib).unwrap(), lib)
    };
    let why = said(&piece);
    assert!(why.contains("it gives a piece (`") && why.contains("put a `join` between"), "{why}");
}

/// The stored form of the type planted wrong ([`dropping`]).
static FORM: std::sync::OnceLock<Stored> = std::sync::OnceLock::new();

/// The value of `words` but its last element: a split by it loses an element at each piece and
/// at the join.
fn dropping(words: &[u32], reuse: Option<mr_core::Value>, held: u32) -> mr_core::Value {
    let form = FORM.get().expect("the form planted");
    let end = if words.len() > form.words { words.len() - form.words } else { words.len() };
    (form.download)(&words[..end], reuse, held)
}

#[test]
fn every_type_stating_a_split_gives_its_values_back_word_for_word() {
    let lib = mr_parts::library();
    let all = mr_core::check::split_round_trips(&lib);
    let failed: Vec<_> = all.iter().filter(|(_, _, r)| !matches!(r, Ok(n) if *n > 0)).collect();
    assert!(all.len() > 1 && failed.is_empty(), "{} splits; failed: {failed:#?}", all.len());
    // Each of the algorithms of a type stating several.
    assert!(all.iter().any(|(ty, by, _)| all.iter().any(|(other, another, _)| ty == other && by != another)), "{all:?}");
    // Planted: the first type found splits by a stored form losing an element.
    let ports = lib.made().parts.iter().flat_map(|p| p.component.inputs.iter().chain(&p.component.outputs).cloned()).collect::<Vec<_>>();
    // The lists are among them.
    let split = |list: &str| ports.iter().any(|p| p.category_name() == list && !p.splittings.is_empty());
    let unsplit: Vec<_> = ["faces", "points", "quads", "triangles", "tiles", "instances"].into_iter().filter(|list| !split(list)).collect();
    assert!(unsplit.is_empty(), "{unsplit:?} state no split");
    let first = ports.iter().find(|p| p.ty_name == all[0].0).expect("the type found");
    FORM.set(first.stored_form().expect("a stored form")).ok();
    let mut planted = lib.clone();
    for (_, make) in planted.components_mut().iter_mut() {
        let mut c = make();
        for p in c.inputs.iter_mut().chain(c.outputs.iter_mut()).filter(|p| p.ty == first.ty) {
            let wrong = Port { stored: Some(Stored { download: dropping, ..*FORM.get().unwrap() }), splittings: vec![], ..p.clone() };
            p.splittings = wrong.splits_as_stored(Across::Anywhere).splittings;
        }
        *make = mr_core::component_maker(move || c.clone());
    }
    let caught = mr_core::check::split_round_trips(&planted);
    let wrong: Vec<_> = caught.iter().filter(|(_, _, r)| r.is_err()).collect();
    assert!(wrong.len() == 1 && wrong[0].0 == all[0].0, "{wrong:?}");
    assert!(wrong[0].2.as_ref().unwrap_err().contains("a piece holds one value per cell of its share"), "{wrong:?}");
}

/// The numbers split over the `members` first of units `u0`.., placed by a node on that work
/// group, and placed again by one on the work group of the `other` first, given what the first
/// wrote (the same group where `other` is none), joined.
fn twice(members: usize, other: Option<usize>) -> (BuiltStructure, Library) {
    let s = Structure::default();
    let units: Vec<_> = (0..members.max(other.unwrap_or(0))).map(|k| s.unit(&["cpu"]).cores(1).named(&format!("u{k}"))).collect();
    let first = s.work_group(&units[..members]).named("all");
    let second = other.map_or(first, |m| s.work_group(&units[..m]).named("other"));
    let cut = s.node("split").named("cut");
    cut.read("whole", s.node("counted").named("source").out("numbers"));
    let placed = s.node("placed").named("placed").within(first);
    placed.read("run", cut.out("pieces"));
    let again = s.node("placed").named("again").within(second);
    again.read("run", placed.out("placed"));
    let joined = s.node("join").named("joined");
    joined.read("pieces", again.out("placed"));
    s.output(joined.out("whole")).named("o");
    let lib = library();
    (s.built_in(&lib).unwrap_or_else(|e| panic!("{e}")), lib)
}

/// A node on a work group given the pieces another node of the same members wrote takes piece k
/// on member k: no join between and no split asked of the runs, which state none. On a work
/// group of other members the pieces would be joined and divided anew: refused, saying which type
/// lacks what.
#[test]
fn a_member_is_given_the_piece_its_own_member_wrote_of_a_type_stating_no_split() {
    let numbers: Vec<u32> = (0..COUNT).collect();
    for members in [1, 2, 3] {
        let want: Vec<u32> = placed(&numbers, members).iter().zip(&numbers).map(|(p, n)| 2 * p - n).collect();
        assert_eq!(run(&twice(members, None)), want, "{members} members");
        assert_eq!(run(&twice(members, Some(members))), want, "{members} members, another group of them");
    }
    // The pieces the first wrote joined too, by a join said before the second: the second is
    // given them all the same, the join taking them after.
    let s = Structure::default();
    let group = all(&s, 3);
    let cut = s.node("split").named("cut");
    cut.read("whole", s.node("counted").named("source").out("numbers"));
    let first = s.node("placed").named("placed").within(group);
    first.read("run", cut.out("pieces"));
    let early = s.node("join").named("early");
    early.read("pieces", first.out("placed"));
    s.output(early.out("whole")).named("first");
    let again = s.node("placed").named("again").within(group);
    again.read("run", first.out("placed"));
    let joined = s.node("join").named("joined");
    joined.read("pieces", again.out("placed"));
    s.output(joined.out("whole")).named("o");
    let lib = library();
    let g = s.built_in(&lib).unwrap_or_else(|e| panic!("{e}"));
    let mut p = Program::compile_with(&g, &lib, Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let out = p.next_stored().unwrap_or_else(|f| panic!("{f}"));
    let of = |name: &str| out.iter().find(|o| o.0 == name).map(|o| o.1.to_vec());
    let once = placed(&numbers, 3);
    assert_eq!(of("first"), Some(once.clone()));
    assert_eq!(of("o"), Some(once.iter().zip(&numbers).map(|(p, n)| 2 * p - n).collect()));
    let why = said(&twice(2, Some(3)));
    assert!(why.contains("work group `all`, and is read on `other`") && why.contains("states no split"), "{why}");
}

/// A member reading both the piece its own member wrote and those pieces joined whole: the join
/// takes the pieces once every member read its own, so the member cannot be given what comes of
/// it; refused, naming both reads. `apart`: the member reads the pieces a second node of the
/// group made of them, which the join does not take: ordered, and run.
fn beside(members: usize, apart: bool) -> (BuiltStructure, Library) {
    let s = Structure::default();
    let group = all(&s, members);
    let cut = s.node("split").named("cut");
    cut.read("whole", s.node("counted").named("source").out("numbers"));
    let first = s.node("placed").named("placed").within(group);
    first.read("run", cut.out("pieces"));
    let early = s.node("join").named("early");
    early.read("pieces", first.out("placed"));
    let mut pieces = first.out("placed");
    if apart {
        let again = s.node("placed").named("again").within(group);
        again.read("run", first.out("placed"));
        pieces = again.out("placed");
    }
    let next = s.node("beside").named("beside").within(group);
    next.read("run", pieces);
    next.read("whole", early.out("whole"));
    let joined = s.node("join").named("joined");
    joined.read("pieces", next.out("beside"));
    s.output(joined.out("whole")).named("o");
    let lib = library();
    (s.built_in(&lib).unwrap_or_else(|e| panic!("{e}")), lib)
}

#[test]
fn a_member_reading_its_own_piece_and_their_join_is_refused_naming_both_reads() {
    let numbers: Vec<u32> = (0..COUNT).collect();
    for members in [1, 2, 3] {
        let why = said(&beside(members, false));
        let both = "reads on `run` the piece its own member of `placed` wrote, and on `whole` what is made of `early`";
        assert!(why.starts_with("beside") && why.contains(both) && !why.contains("cycle"), "{members} members: {why}");
        let once = placed(&numbers, members);
        let apart: Vec<u32> = once.iter().zip(&numbers).map(|(p, n)| 3 * p - n).collect();
        assert_eq!(run(&beside(members, true)), apart, "{members} members, apart");
    }
}

/// Numbers divide so that member k holds every n-th from the k-th on, a piece numbers itself.
struct Dealt;

impl Split for Dealt {
    const NAME: &'static str = "dealt";
    type Value = Numbers;
    type Piece = Numbers;
    const REACH: Across = Across::Never;
    fn count(v: &Numbers) -> usize {
        v.len()
    }
    fn shares([w, h]: [u32; 2], members: usize) -> Vec<Cells> {
        (0..members).map(|k| Cells::new((k as u32..w * h).step_by(members).map(|i| i..i + 1))).collect()
    }
    fn piece(v: &Numbers, cells: &Cells) -> Numbers {
        Arc::new(cells.of(v, 1).collect::<Vec<_>>().concat())
    }
    fn join(pieces: Vec<(Cells, Numbers)>, _: Option<Numbers>) -> Numbers {
        Arc::new(joined(pieces.into_iter().map(|(cells, p)| (cells, p.to_vec())).collect(), 1))
    }
}

/// Each pair of numbers of its two inputs summed.
struct Paired;

impl DynNode for Paired {
    fn call(&mut self, _: usize, io: &mut Io) {
        let of = |i: usize| io.value(i).expect("numbers").downcast_ref::<Numbers>().expect("the numbers").clone();
        let sums: Vec<u32> = of(0).iter().zip(of(1).iter()).map(|(a, b)| a + b).collect();
        io.put_value(0, Box::new(Arc::new(sums) as Numbers));
    }
}

/// The numbers, stating two ways to divide, split twice, by `first` and by `second` (none: the
/// type's default), summed pair by pair by a node on a work group of two; `source`: the way the
/// source is said to divide by, which divides nothing.
fn paired(first: Option<&str>, second: Option<&str>, source: Option<&str>) -> (BuiltStructure, Library) {
    let port = |name| {
        let up = |v: &mr_core::Value| v.downcast_ref::<Numbers>().expect("numbers").to_vec();
        let down = |w: &[u32], _: Option<mr_core::Value>, _: u32| Box::new(Arc::new(w.to_vec()) as Numbers) as mr_core::Value;
        Port::of::<Numbers>(name).stored(Stored::new(1, up, down)).splits_as_stored(Across::Never).splits::<Dealt>()
    };
    let writes = vec![Write::Output { port: 0, how: Out::One }];
    let given = Component {
        outputs: vec![port("numbers")],
        functions: vec![FnDecl { writes: writes.clone(), apis: vec!["scalar"], ..FnDecl::new("f", Domain::Once) }],
        ..Component::new("The numbers to COUNT.", mr_core::node_maker(|_| Box::new(Counted)))
    };
    let reads = vec![Read::Input { input: 0, how: Access::AtOwn }, Read::Input { input: 1, how: Access::AtOwn }];
    let paired = Component {
        inputs: vec![port("a"), port("b")],
        outputs: vec![port("sums")],
        functions: vec![FnDecl { reads, writes, apis: vec!["scalar"], ..FnDecl::new("f", Domain::Items { input: 0 }) }],
        ..Component::new("Numbers summed pair by pair.", mr_core::node_maker(|_| Box::new(Paired)))
    };
    let mut lib = mr_parts::library();
    lib.components_mut().extend([
        ("given", mr_core::component_maker(move || given.clone())),
        ("paired", mr_core::component_maker(move || paired.clone())),
    ]);
    let s = Structure::default();
    let by = |node: mr_core::structure::Node<'_>, by: Option<&str>| { by.map(|b| node.by(b)); };
    let given = s.node("given").named("source");
    by(given, source);
    let sum = s.node("paired").named("sum").within(all(&s, 2));
    for (name, port, way) in [("one", "a", first), ("two", "b", second)] {
        let cut = s.node("split").named(name);
        by(cut, way);
        cut.read("whole", given.out("numbers"));
        sum.read(port, cut.out("pieces"));
    }
    let joined = s.node("join").named("joined");
    joined.read("pieces", sum.out("sums"));
    s.output(joined.out("whole")).named("o");
    (s.built_in(&lib).unwrap_or_else(|e| panic!("{e}")), lib)
}

/// A split names one of the algorithms its type states, or none for the first; whichever, the
/// values are the same.
#[test]
fn a_split_divides_by_any_algorithm_of_its_type() {
    let twice: Vec<u32> = (0..COUNT).map(|n| 2 * n).collect();
    for (first, second) in [(None, None), (Some("runs"), Some("runs")), (Some("dealt"), Some("dealt")), (None, Some("runs"))] {
        assert_eq!(run(&paired(first, second, None)), twice, "by {first:?} and {second:?}");
    }
}

#[test]
fn a_split_by_an_algorithm_its_type_does_not_state_is_refused_listing_those_it_does() {
    let unknown = said(&paired(Some("diagonal"), None, None));
    let why = "states no split named `diagonal`: it states `runs`, `dealt`";
    assert!(unknown.starts_with("one: ") && unknown.contains(why), "{unknown}");
}

#[test]
fn an_algorithm_named_by_a_node_that_splits_nothing_is_refused() {
    let elsewhere = said(&paired(None, None, Some("dealt")));
    assert_eq!(elsewhere, "source: is to divide by `dealt`, and it is no `split`: only one divides a value");
}

#[test]
fn a_node_reading_the_pieces_of_two_algorithms_is_refused_naming_both() {
    let mixed = said(&paired(None, Some("dealt"), None));
    let why = "in the pieces of `one`, by `runs`, and of `two`, by `dealt`";
    assert!(mixed.starts_with("sum: ") && mixed.contains(why), "{mixed}");
}
