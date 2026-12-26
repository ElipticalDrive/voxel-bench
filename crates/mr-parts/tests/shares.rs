//! A type alone states which cells of its values each member is given: a planted type whose
//! shares are cells far apart, no two of a share touching, gives what it gives whole, on a work
//! group and across devices, in the code of every API; one whose shares overlap, leave a gap or are too few is refused by name, as
//! it runs and by the check of every type's split. Of a type stating several algorithms each is
//! checked, and a node reading a split's pieces is given the cells the one named gives, over a grid
//! and over items. (In rounds: rounds.rs.)
use mr_core::structure::Structure;
use mr_core::{Access, Cells, Component, Domain, DynNode, Extent, FnDecl, BuiltStructure, Io, Library, Out, Port, Program, Read, Write};
use mr_parts::planted::{self, Division, EveryNth, divided};
use mr_testing::{built, unopened};

/// The grid: no side a multiple of the members tried.
const SIZE: [u32; 2] = [13, 7];

/// A list dividing as `D` says.
fn list<D: Division>(name: &'static str) -> Port {
    divided::<D>(planted::list(name, planted::apis(&mr_parts::library())))
}

/// Each cell's own value, where the cell lies and the value of the next, each in digits of its
/// own.
struct Placed;

impl DynNode for Placed {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (v, all): (&Vec<u32>, _) = (io.input(1), io.input(2));
        let own = |[x, y]: [u32; 2]| &v[(y * io.extent[0] + x) as usize];
        let out: Vec<u32> = io.places().map(|px| placed(self, px, io.extent, own(px), all)).collect();
        io.put(0, out);
    }
}

#[allow(clippy::ptr_arg)] // The value the edge carries.
fn placed(_: &Placed, [x, y]: [u32; 2], [w, _]: [u32; 2], v: &u32, all: &Vec<u32>) -> u32 {
    v + 1000 * x + 100_000 * y + 10_000_000 * (all[(y * w + x + 1) as usize % all.len()] % 7)
}

const PLACED: &str = "
fn $self.placed(px: vec2<u32>, extent: vec2<u32>, v: u32) -> u32 {
    let next = $any.all((px.y * extent.x + px.x + 1u) % $count.all);
    return v + 1000u * px.x + 100000u * px.y + 10000000u * (next % 7u);
}
";

fn library<D: Division>() -> Library {
    let mut lib = mr_parts::library();
    let apis = planted::apis(&lib);
    let frame = Domain::Grid(Extent { input: 0, shape: &planted::FRAME });
    let writes = vec![Write::Output { port: 0, how: Out::One }];
    let ramp = Component {
        inputs: vec![planted::list("size", apis)],
        outputs: vec![list::<D>("v")],
        functions: vec![FnDecl { writes: writes.clone(), apis: vec![apis.0], ..FnDecl::new("ramp", frame) }],
        ..Component::new("A planted ramp.", mr_core::node_maker(|_| Box::new(planted::Ramp)))
    };
    let reads = vec![Read::Input { input: 1, how: Access::AtOwn }, Read::Input { input: 2, how: Access::AtAny }];
    let placed = Component {
        inputs: vec![planted::list("size", apis), list::<D>("v"), list::<D>("all")],
        outputs: vec![list::<D>("out")],
        functions: vec![FnDecl { reads, writes, apis: vec![apis.0, apis.1], ..FnDecl::new("placed", frame) }],
        code: vec![(apis.1, PLACED)],
        ..Component::new("Each cell placed.", mr_core::node_maker(|_| Box::new(Placed)))
    };
    lib.components_mut().extend([
        ("size", mr_core::component_maker(move || planted::size(&SIZE, apis))),
        ("ramp", mr_core::component_maker(move || ramp.clone())),
        ("placed", mr_core::component_maker(move || placed.clone())),
    ]);
    lib
}

/// The ramp placed: on a work group of one unit per device of `members`, or, where `across`, on
/// one unit of them all.
fn structure(members: &[&str], across: bool) -> BuiltStructure {
    built(|s: &Structure| {
        let size = s.node("size").named("size");
        let ramp = s.node("ramp").named("ramp");
        ramp.read("size", size.out("size"));
        let mut p = s.node("placed").named("p");
        p.read("size", size.out("size"));
        p.read("all", ramp.out("v"));
        if across {
            p = p.within(s.unit(members).named("both")).on(members);
            p.read("v", ramp.out("v"));
            s.output(p.out("out")).named("out");
            return;
        }
        let units: Vec<_> = members.iter().enumerate().map(|(k, d)| s.unit(&[d]).named(&format!("u{k}"))).collect();
        p = p.within(s.work_group(&units).named("all"));
        let (cut, joined) = (s.node("split").named("cut"), s.node("join").named("joined"));
        cut.read("whole", ramp.out("v"));
        p.read("v", cut.out("pieces"));
        joined.read("pieces", p.out("out"));
        s.output(joined.out("whole")).named("out");
    })
}

/// What a plain loop gives of the ramp placed.
fn by_hand() -> Vec<u32> {
    let [w, h] = SIZE;
    let v = |i: u32| (i * 7 + 3) % 61;
    (0..w * h).map(|i| v(i) + 1000 * (i % w) + 100_000 * (i / w) + 10_000_000 * (v((i + 1) % (w * h)) % 7)).collect()
}

#[test]
fn shares_of_cells_far_apart_join_into_what_the_whole_gives() {
    let _keep = mr_core::Keep::new();
    let lib = library::<EveryNth>();
    let more = ["cpu"; 100];
    let groups: [&[&str]; 6] = [&["cpu"], &["cpu", "cpu", "cpu"], &more, &["gpu", "gpu"], &["cpu", "gpu"], &["gpu", "cpu", "gpu"]];
    let mut ran = 0;
    for (g, what) in groups.iter().map(|m| (structure(m, false), format!("on a work group of {m:?}"))).chain([(structure(&["cpu", "gpu"], true), "across devices".into())]) {
        let mut p = match Program::compile(&g, &lib) {
            Err(e) if unopened(&e) => continue,
            made => made.unwrap_or_else(|e| panic!("{what}: {e:?}\n{g}")),
        };
        for _ in 0..2 {
            assert_eq!(p.next_stored().unwrap_or_else(|f| panic!("{what}: {f}"))[0].1[..], by_hand(), "{what}");
        }
        ran += 1;
    }
    assert!(ran >= 3, "the host's groups run everywhere");
}

/// The first share with one cell more: the second's first.
struct Twice;

impl Division for Twice {
    const NAME: &'static str = "twice";
    fn shares(extent: [u32; 2], members: usize) -> Vec<Cells> {
        let mut shares = Cells::even(extent, members);
        let end = shares[0].runs().first().map_or(0, |r| r.end);
        shares[0] = Cells::from(0..end + 1);
        shares
    }
}

/// The first share without its first cell.
struct Without;

impl Division for Without {
    const NAME: &'static str = "without";
    fn shares(extent: [u32; 2], members: usize) -> Vec<Cells> {
        let mut shares = Cells::even(extent, members);
        let end = shares[0].runs().first().map_or(0, |r| r.end);
        shares[0] = Cells::from(1..end);
        shares
    }
}

/// One share too few.
struct Fewer;

impl Division for Fewer {
    const NAME: &'static str = "fewer";
    fn shares(extent: [u32; 2], members: usize) -> Vec<Cells> {
        Cells::even(extent, members - 1)
    }
}

/// `D` refused as it runs on two members, saying `why`, and by the check of every type's split,
/// alone.
fn refused<D: Division>(why: &str) {
    let lib = library::<D>();
    let mut p = Program::compile(&structure(&["cpu", "cpu"], false), &lib).unwrap_or_else(|e| panic!("{e:?}"));
    let failed = p.next_stored().map(|_| ()).expect_err("refused").to_string();
    assert!(failed.contains("divides 13 by 7 cells among 2 members wrong") && failed.contains(why), "{failed}");
    let caught = mr_core::check::split_round_trips(&lib);
    let wrong: Vec<_> = caught.iter().filter(|(_, _, r)| r.is_err()).collect();
    assert!(wrong.len() == 1 && wrong[0].2.as_ref().unwrap_err().contains("wrong"), "{wrong:?}");
}

#[test]
fn a_type_whose_shares_are_not_each_cell_once_is_refused() {
    refused::<Twice>("cell 45 is in two shares");
    refused::<Without>("cell 0 is in none");
    refused::<Fewer>("1 shares");
}

/// Each algorithm of one port is checked, and named: its second alone is wrong.
#[test]
fn each_algorithm_of_a_type_is_checked() {
    let mut lib = mr_parts::library();
    let other = Component { outputs: vec![divided::<Twice>(list::<EveryNth>("out"))], ..planted::size(&SIZE, planted::apis(&lib)) };
    lib.components_mut().push(("other", mr_core::component_maker(move || other.clone())));
    let tried = mr_core::check::split_round_trips(&lib);
    let lists: Vec<_> = tried.iter().filter(|(ty, ..)| *ty == std::any::type_name::<Vec<u32>>()).collect();
    assert!(matches!(&lists[..], [(_, "every n-th", Ok(_)), (_, "twice", Err(why))] if why.contains("wrong")), "{lists:?}");
}

/// Each member one run of cells: the default of the type of two algorithms.
struct Even;

impl Division for Even {
    const NAME: &'static str = "even";
    fn shares(extent: [u32; 2], members: usize) -> Vec<Cells> {
        Cells::even(extent, members)
    }
}

/// What a call was given: the cells it covers (over items, their own indices in the set), and the
/// values it reads.
type Call = (Cells, Vec<u32>);

/// What each call was given.
type Seen = std::sync::Arc<std::sync::Mutex<Vec<Call>>>;

/// The shares of a grid among so many members.
type Shares = fn([u32; 2], usize) -> Vec<Cells>;

/// The algorithms a split may name of the type of two, and the shares it is to divide by.
const WAYS: [(Option<&str>, Shares); 3] = [(None, Even::shares), (Some(Even::NAME), Even::shares), (Some(EveryNth::NAME), EveryNth::shares)];

/// Hands on what it reads of its cells (over items: all it is given), and notes what that was.
struct Noting(Seen, bool);

impl DynNode for Noting {
    fn call(&mut self, _: usize, io: &mut Io) {
        let v: &Vec<u32> = io.input(0);
        let given: Vec<u32> = if self.1 { v.clone() } else { io.cells.of(v, 1).flatten().copied().collect() };
        let cells = if self.1 { Cells::new(io.items(v.iter()).1.map(|(i, _)| i..i + 1)) } else { io.cells.clone() };
        self.0.lock().unwrap().push((cells, v.clone()));
        io.put(0, given);
    }
}

/// The ramp split over three members, by the algorithm named `by` where one is, read by a node
/// over its grid or, where `items`, over its items; what each member's call saw, in
/// the members' order, and the values joined.
fn noted(by: Option<&str>, items: bool) -> (Vec<Call>, Vec<u32>) {
    let seen = Seen::default();
    let mut lib = library::<Even>();
    let apis = planted::apis(&lib);
    let two = |name| divided::<EveryNth>(list::<Even>(name));
    for (_, make) in lib.components_mut().iter_mut().filter(|c| c.0 == "ramp") {
        let ramp = Component { outputs: vec![two("v")], ..make() };
        *make = mr_core::component_maker(move || ramp.clone());
    }
    let domain = if items { Domain::Items { input: 0 } } else { Domain::Grid(Extent { input: 1, shape: &planted::FRAME }) };
    let (reads, writes) = (vec![Read::Input { input: 0, how: Access::AtOwn }], vec![Write::Output { port: 0, how: Out::One }]);
    let notes = seen.clone();
    let noting = Component {
        inputs: vec![two("v"), planted::list("size", apis)],
        outputs: vec![two("out")],
        functions: vec![FnDecl { reads, writes, apis: vec![apis.0], ..FnDecl::new("noting", domain) }],
        ..Component::new("Notes what it is given.", mr_core::node_maker(move |_| Box::new(Noting(notes.clone(), items))))
    };
    lib.components_mut().push(("noting", mr_core::component_maker(move || noting.clone())));
    let g = mr_testing::built_in(&lib, |s| {
        let size = s.node("size").named("size");
        let ramp = s.node("ramp").named("ramp");
        ramp.read("size", size.out("size"));
        let cut = s.node("split").named("cut");
        by.map(|by| cut.by(by));
        cut.read("whole", ramp.out("v"));
        let units: Vec<_> = (0..3).map(|k| s.unit(&["cpu"]).named(&format!("u{k}"))).collect();
        let noting = s.node("noting").named("noting").within(s.work_group(&units).named("all"));
        noting.read("v", cut.out("pieces"));
        noting.read("size", size.out("size"));
        let joined = s.node("join").named("joined");
        joined.read("pieces", noting.out("out"));
        s.output(joined.out("whole")).named("out");
    });
    let options = mr_core::Options { deterministic: true, ..Default::default() };
    let mut p = Program::compile_with(&g, &lib, options).unwrap_or_else(|e| panic!("{e:?}"));
    let words = p.next_stored().unwrap_or_else(|f| panic!("{f}"))[0].1.to_vec();
    let seen = seen.lock().unwrap().clone();
    (seen, words)
}

/// What the ramp gives.
fn ramp() -> Vec<u32> {
    (0..SIZE[0] * SIZE[1]).map(|i| (i * 7 + 3) % 61).collect()
}

/// The cells a node over a grid covers are those of the algorithm the split names, not of the
/// type's first: equal values would not tell.
#[test]
fn a_node_over_a_grid_covers_the_shares_of_the_algorithm_its_split_names() {
    for (by, shares) in WAYS {
        let (seen, words) = noted(by, false);
        assert_eq!(words, ramp(), "by {by:?}");
        assert_eq!(seen.into_iter().map(|s| s.0).collect::<Vec<_>>(), shares(SIZE, 3), "by {by:?}");
    }
}

/// The pieces a node over items is given are those of the algorithm the split names, each item
/// with its own index in the whole set, also where a piece is of items far apart.
#[test]
fn a_node_over_items_is_given_the_pieces_of_the_algorithm_its_split_names() {
    let ramp = ramp();
    for (by, shares) in WAYS {
        let (seen, words) = noted(by, true);
        assert_eq!(words, ramp, "by {by:?}");
        let piece = |c: Cells| -> Call { (c.clone(), c.of(&ramp, 1).flatten().copied().collect()) };
        let want: Vec<_> = shares([SIZE[0] * SIZE[1], 1], 3).into_iter().map(piece).collect();
        assert_eq!(seen, want, "by {by:?}");
    }
}

/// Every split stated of a type is checked, not only that of the first port found: one port
/// states a right one, a later port of the same type a wrong one, which is named.
#[test]
fn a_second_split_of_a_type_is_checked_too() {
    let mut lib = library::<EveryNth>();
    let apis = planted::apis(&lib);
    let other = Component { outputs: vec![list::<Twice>("out")], ..planted::size(&SIZE, apis) };
    lib.components_mut().push(("other", mr_core::component_maker(move || other.clone())));
    let lists = |lib: &Library| -> Vec<Result<usize, String>> {
        let tried = mr_core::check::split_round_trips(lib);
        tried.into_iter().filter(|(n, ..)| *n == std::any::type_name::<Vec<u32>>()).map(|(_, _, r)| r).collect()
    };
    let one = lists(&library::<EveryNth>());
    assert!(matches!(&one[..], [Ok(_)]), "one split stated by many ports is tried once: {one:?}");
    let both = lists(&lib);
    assert!(matches!(&both[..], [Ok(_), Err(why)] if why.contains("its type divides") && why.contains("wrong")), "{both:?}");
}
