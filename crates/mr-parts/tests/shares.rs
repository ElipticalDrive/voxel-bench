//! A type alone states which cells of its values each member is given: a planted type whose
//! shares are cells far apart, no two of a share touching, gives what it gives whole, on a work
//! group and across devices, in the code of every API and in the form the system makes of an
//! element function; one whose shares overlap, leave a gap or are too few is refused by name, as
//! it runs and by the check of every type's split. (In rounds: rounds.rs.)
use std::any::Any;

use mr_core::structure::Structure;
use mr_core::{Access, Cells, Component, Domain, DynNode, Extent, FnDecl, BuiltStructure, Io, Library, Out, Port, Program, Read, Stored, Value, Write, derived};
use mr_parts::planted::{self, Division, EveryNth, divided};
use mr_testing::{built, unopened};

/// The grid: no side a multiple of the members tried.
const SIZE: [u32; 2] = [13, 7];

/// A list dividing as `D` says, its elements read and gathered by the forms the system makes.
fn list<D: Division>(name: &'static str) -> Port {
    fn elements(v: &Value) -> (&dyn Any, usize) {
        let v = v.downcast_ref::<Vec<u32>>().expect("a list");
        (v, v.len())
    }
    let port = planted::list(name, planted::apis(&mr_parts::library()));
    let stored = Stored { elements: Some(elements), collect: Some(|e| e.downcast::<Vec<u32>>().expect("a list")), ..port.stored.expect("a list is stored") };
    divided::<D>(port.stored(stored))
}

/// Each cell's own value, where the cell lies and the value of the next, each in digits of its
/// own.
struct Placed;

impl DynNode for Placed {
    fn call(&mut self, _: usize, _: &mut Io) {
        unreachable!("its form is made by the system")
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
        functions: vec![FnDecl { reads, writes, apis: vec![apis.0, apis.1], dynamic: Some(derived!(placed)), ..FnDecl::new("placed", frame) }],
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
    let wrong: Vec<_> = caught.iter().filter(|(_, r)| r.is_err()).collect();
    assert!(wrong.len() == 1 && wrong[0].1.as_ref().unwrap_err().contains("wrong"), "{wrong:?}");
}

#[test]
fn a_type_whose_shares_are_not_each_cell_once_is_refused() {
    refused::<Twice>("cell 45 is in two shares");
    refused::<Without>("cell 0 is in none");
    refused::<Fewer>("1 shares");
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
        tried.into_iter().filter(|(n, _)| *n == std::any::type_name::<Vec<u32>>()).map(|(_, r)| r).collect()
    };
    let one = lists(&library::<EveryNth>());
    assert!(matches!(&one[..], [Ok(_)]), "one split stated by many ports is tried once: {one:?}");
    let both = lists(&lib);
    assert!(matches!(&both[..], [Ok(_), Err(why)] if why.contains("its type divides") && why.contains("wrong")), "{both:?}");
}
