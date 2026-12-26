//! Splitting: a node on a work group runs on every unit of it, each over a piece of what it
//! reads, a `split` going in and a `join` coming out; the values are those of the program
//! unsplit, bit for bit, on the free schedule and the deterministic one. Shipped programs with
//! their last stage split over groups of two and three; a reader of its neighbours, reading
//! across the pieces' borders; two stages on one group, the second reading the first's pieces; a
//! split fed asynchronously, a joined value observed, a knob set while it runs. What is not
//! split, and what mixes pieces and whole values, is refused, saying why. A node over a grid
//! reading nothing in pieces stands on a group as well, its own grid giving the pieces. (A batch
//! of rays, the other type splitting, is held to the same beside its type.)
//!
//! A node over items scattering on a work group of two and of three (planted sums of whole
//! numbers and of floats, a unique scatter, a nearest-wins one) gives the grid it gives on one
//! unit: each member writes the grid whole and the grids join by the scatter's combine, the
//! nearest by the keys the members hand; so does a shipped raster. An ordered combine there
//! is refused by name, and so is a grid whose extent is read in pieces. An item keeps its index
//! in the whole set, and the set's count, on whichever member it runs.
use mr_core::structure::{Node, Structure, Unit};
use mr_core::{Access, Cells, Combine, Component, Domain, DynNode, FnDecl, BuiltStructure, Io, Library, Options, Out, Program, Read, Write};
use mr_testing::{built, end, frame_stored, structure, link, node_of};

/// The device slot the system itself runs on.
const HOST: &str = "cpu";
const SIZE: [u32; 2] = [48, 31];

/// A work group `all` of `n` units of one core each (`u0`..), created in `s`.
fn all(s: &Structure, n: usize) -> Unit<'_> {
    let units: Vec<_> = (0..n).map(|k| s.unit(&[HOST]).cores(1).named(&format!("u{k}"))).collect();
    s.work_group(&units).named("all")
}

/// `g` with node `node` on a work group of `n` units, its output `out` joined after it, for
/// every reader; what it reads, read whole.
fn grouped(g: &BuiltStructure, node: &str, out: &str, n: usize) -> BuiltStructure {
    let mut g = g.clone();
    g.topology.units.extend(built(|s| { all(s, n); }).topology.units);
    mr_testing::node_mut(&mut g, node).unit = Some("all".into());
    let from = end(&format!("{node}.{out}"));
    let joined = end("joined.whole");
    g.edges.iter_mut().filter(|e| e.from == from).for_each(|e| e.from = joined.clone());
    g.outputs.iter_mut().filter(|o| o.1 == from).for_each(|o| o.1 = joined.clone());
    g.nodes.push(node_of("joined", "join"));
    g.edges.push(link(&from.to_string(), "joined.pieces"));
    g
}

/// `g` with node `node` on a work group of `n` units: what it reads by `port` split before it,
/// its output `out` joined after it, for every reader.
fn split(g: &BuiltStructure, node: &str, port: &str, out: &str, n: usize) -> BuiltStructure {
    let mut g = grouped(g, node, out, n);
    let to = end(&format!("{node}.{port}"));
    let read = g.edges.iter_mut().find(|e| e.to == to).expect("the port is bound");
    let whole = std::mem::replace(&mut read.from, end("cut.pieces"));
    g.nodes.push(node_of("cut", "split"));
    g.edges.push(link(&whole.to_string(), "cut.whole"));
    g
}

/// What an effect gives, by its component.
fn gives(component: &str) -> &'static str {
    mr_parts::library().component(component).expect("in the library").outputs[0].name
}

/// `g` with `component` reading the colour its output shows and shown in its place.
fn then(g: &BuiltStructure, component: &str) -> BuiltStructure {
    let mut g = g.clone();
    let view = mr_testing::input_of(&g, "camera data").to_string();
    let shown = std::mem::replace(&mut g.outputs[0].1, end(&format!("after.{}", gives(component))));
    g.nodes.push(node_of("after", component));
    g.edges.extend([link(&shown.to_string(), "after.colour"), link(&format!("{view}.value"), "after.view")]);
    g
}

fn made(g: &BuiltStructure, lib: &Library, deterministic: bool) -> Program {
    let options = Options { deterministic, builds: mr_core::Builds::Wait, ..Options::default() };
    Program::compile_with(g, lib, options).unwrap_or_else(|e| panic!("{e:?}\n{g}"))
}

/// The outputs of three runs, each of another size than the one before, so that nothing is
/// skipped as unchanged, and what ran where.
fn runs(p: Program) -> (Vec<Vec<u32>>, Vec<mr_core::RanOn>) {
    let mut p = mr_testing::fed(p);
    let words = [SIZE, [33, 14], [40, 25]].into_iter().flat_map(|s| frame_stored(&mut p, s).unwrap_or_else(|f| panic!("{f}"))).map(|o| o.1.to_vec()).collect();
    (words, p.ran_on())
}

/// Holds `g`, a structure whose `node` is on a work group of `n`, to the values of `whole`, on both
/// schedules: each unit ran its share once a run, on its one core, and the join ran.
fn same(name: &str, whole: &BuiltStructure, g: &BuiltStructure, node: &str, n: usize) {
    let lib = mr_parts::library();
    let want = runs(made(whole, &lib, false)).0;
    assert!(want.iter().all(|w| w.iter().any(|&x| x != w[0])), "{name}: nothing to see");
    for deterministic in [false, true] {
        let (words, ran) = runs(made(g, &lib, deterministic));
        assert!(words == want, "{name} over {n} units, deterministic {deterministic}: other values");
        for k in 0..n {
            let unit = ran.iter().find(|r| r.units == [format!("u{k}")]).unwrap_or_else(|| panic!("{ran:?}"));
            assert!(unit.calls.contains(&(node.into(), 3)), "{name}: {ran:?}");
            assert_eq!(unit.at_once, usize::from(!deterministic), "{name}: {ran:?}");
        }
    }
}

#[test]
fn a_shipped_program_split_over_a_work_group_gives_its_values() {
    for name in ["spine", "columns", "spine-mesh", "textured", "spine-async"] {
        let g = structure(name);
        let shade = mr_testing::shown(&g).id.clone();
        for n in [2, 3] {
            same(name, &g, &split(&g, &shade, "hits", "colour", n), &shade, n);
        }
    }
}

#[test]
fn a_reader_of_its_neighbours_reads_across_the_borders_of_pieces() {
    for component in ["fxaa", "binomial_blur"] {
        let g = then(&structure("spine"), component);
        // As many pieces as rows, nearly: every window crosses borders.
        for n in [2, 3, 16] {
            same(component, &g, &split(&g, "after", "colour", gives(component), n), "after", n);
        }
    }
}

/// A node over a grid reading nothing in pieces is given its pieces by its own grid's size, as
/// its output's type divides it: the primary rays, sized by the view, and what reads its
/// neighbours, the colour read whole.
#[test]
fn a_grid_node_reading_nothing_in_pieces_stands_on_a_work_group() {
    let g = structure("spine");
    let prim = mr_testing::feeders(&g, "shade").iter().find(|n| n.component == "primary").expect("fed").id.clone();
    for n in [2, 3] {
        same("primary", &g, &grouped(&g, &prim, "hits", n), &prim, n);
    }
    let g = then(&g, "fxaa");
    for n in [2, 3, 16] {
        same("fxaa", &g, &grouped(&g, "after", gives("fxaa"), n), "after", n);
    }
}

/// The shading and what reads its neighbours on one work group: the second reads the first's
/// pieces, no join between.
#[test]
fn a_node_reads_the_pieces_its_own_work_group_wrote() {
    let g = then(&structure("spine"), "fxaa");
    let shade = mr_testing::feeders(&g, "after").iter().find(|n| !n.component.is_empty()).expect("fed").id.clone();
    let mut both = split(&g, &shade, "hits", "colour", 3);
    mr_testing::node_mut(&mut both, "after").unit = Some("all".into());
    // The join stands after the last.
    both.edges.retain(|e| e.from != end("joined.whole") && e.to != end("joined.pieces"));
    both.edges.extend([link(&format!("{shade}.colour"), "after.colour"), link(&format!("after.{}", gives("fxaa")), "joined.pieces")]);
    both.outputs[0].1 = end("joined.whole");
    same("both", &g, &both, "after", 3);
    same("both", &g, &both, &shade, 3);
}

/// `g` (a program ending in `after`) with its shading split over a work group of two and `after`
/// split again after the join, over the group `second`: `all` itself, or another of its members.
fn in_series(g: &BuiltStructure, second: &str) -> BuiltStructure {
    let shade = mr_testing::feeders(g, "after").iter().find(|n| !n.component.is_empty()).expect("fed").id.clone();
    let mut two = split(g, &shade, "hits", "colour", 2);
    if second != "all" {
        let again = mr_core::UnitSpec { name: second.into(), ..two.topology.unit("all").expect("the group").clone() };
        two.topology.units.push(again);
    }
    let out = two.outputs[0].1.clone();
    mr_testing::edge_mut(&mut two, "joined.whole", "after.colour").from = end("cut2.pieces");
    two.outputs[0].1 = end("joined2.whole");
    two.nodes.extend([node_of("cut2", "split"), node_of("joined2", "join")]);
    two.edges.extend([link("joined.whole", "cut2.whole"), link(&out.to_string(), "joined2.pieces")]);
    mr_testing::node_mut(&mut two, "after").unit = Some(second.into());
    two
}

/// Two stages split in series over the same units, a join and a split between, on one work group
/// or on two of the same members: each join is the one of its own split, and the values are
/// those of the program unsplit.
#[test]
fn two_stages_split_in_series_over_the_same_units_give_the_values_unsplit() {
    let g = then(&structure("spine"), "fxaa");
    let shade = mr_testing::feeders(&g, "after").iter().find(|n| !n.component.is_empty()).expect("fed").id.clone();
    for second in ["all", "again"] {
        let two = in_series(&g, second);
        same(second, &g, &two, "after", 2);
        same(second, &g, &two, &shade, 2);
    }
}

/// A split given what its own join gives: no type is known for either, and the edge closing the
/// circle is refused by name.
#[test]
fn a_split_reading_its_own_join_is_refused_naming_the_edge_closing_the_circle() {
    let circle = built(|s| {
        let cut = s.node("split").named("cut");
        let smooth = s.node("fxaa").named("smooth").within(all(s, 2));
        smooth.read("colour", cut.out("pieces"));
        smooth.read("view", s.input("camera data").named("view"));
        let joined = s.node("join").named("joined");
        joined.read("pieces", smooth.out(gives("fxaa")));
        cut.read("whole", joined.out("whole"));
        s.output(joined.out("whole")).named("o");
    });
    let said = said(&circle, &mr_parts::library());
    let closes = |s: &String| s.contains("joined.whole -> cut.whole") && s.contains("closes a circle of splits and joins (`cut`, `joined`)");
    assert!(said.iter().any(closes), "{said:?}");
}

/// Pieces divided and joined on units of their own, the edges into and out of the group
/// observed: every value the program unsplit gives, and the parts run where they are put.
#[test]
fn split_and_join_are_placed_and_observed_as_any_part() {
    let g = structure("spine");
    let shade = mr_testing::shown(&g).id.clone();
    let mut cut = split(&g, &shade, "hits", "colour", 2);
    cut.topology.units.extend(built(|s| { s.unit(&[HOST]).cores(1).named("ends"); }).topology.units);
    for id in ["cut", "joined"] {
        mr_testing::node_mut(&mut cut, id).unit = Some("ends".into());
    }
    let (_, ran) = runs(made(&cut, &mr_parts::library(), false));
    let ends = ran.iter().find(|r| r.units == ["ends"]).expect("they ran");
    assert_eq!(ends.calls, [("cut".to_string(), 3), ("joined".to_string(), 3)]);
    same("placed", &g, &cut, &shade, 2);
    mr_testing::edge_mut(&mut cut, &format!("{shade}.colour"), "joined.pieces").observe = Some("seen".into());
    let mut p = mr_testing::fed(made(&cut, &mr_parts::library(), false));
    let out = frame_stored(&mut p, SIZE).unwrap();
    assert_eq!(out.len(), 2);
    assert!(out[0].1 == out[1].1, "the value observed is the one joined");
}

/// A split hands on the parts its readers read, not every part the value's writer gives another
/// reader: hits of the frame before, of another size than the shading's grid, are fitted to it
/// as the edge past the split holds them, though an output holds them whole.
#[test]
fn a_split_hands_on_the_parts_its_readers_read() {
    let mut g = structure("spine");
    let view = mr_testing::input_of(&g, "camera data").to_string();
    mr_testing::edge_mut(&mut g, &format!("{view}.value"), "prim.view").late = true;
    let cut = split(&g, "shade", "hits", "colour", 2);
    let words = |mut g: BuiltStructure| {
        mr_testing::show(&mut g, "hits", "prim.hits");
        runs(made(&g, &mr_parts::library(), false)).0
    };
    let (whole, cut) = (words(g), words(cut));
    assert!(whole[4].iter().any(|&w| w != whole[4][0]), "nothing to see");
    assert!(whole == cut, "other values split");
}

/// A type stating its split by its stored form alone: its pieces are runs of whole elements and
/// join back, the memory handed for it taken by the form; a program whose fields all split so
/// gives its values.
#[test]
fn a_type_splits_by_its_stored_form() {
    let by_form = |p: &mr_core::Port| mr_core::Port { splittings: vec![], ..p.clone() }.splits_as_stored(mr_core::Across::Anywhere);
    let tiles = by_form(&mr_parts::library().component("screen_tiles").unwrap().outputs[0]);
    let (form, split) = (tiles.stored.unwrap(), tiles.splitting().unwrap());
    let words: Vec<u32> = (0..20).collect();
    let whole = (form.download)(&words, None, form.held);
    let shares = split.shares([5, 1], 2).unwrap();
    assert_eq!((split.count(&whole), &shares[..]), (5, &[Cells::from(0..2), Cells::from(2..5)][..]));
    let pieces: Vec<_> = shares.into_iter().map(|cells| (cells.clone(), split.piece(&whole, &cells))).collect();
    assert_eq!((form.upload)(&pieces[1].1), words[8..]);
    let last = split.same(&whole);
    assert_eq!((form.upload)(&split.join(pieces, Some(last))), words);

    let mut lib = mr_parts::library();
    let g = then(&structure("spine"), "fxaa");
    for (_, make) in lib.components_mut().iter_mut().filter(|c| c.0 == "fxaa") {
        let mut c = make();
        c.inputs[0] = by_form(&c.inputs[0]);
        c.outputs[0] = by_form(&c.outputs[0]);
        *make = mr_core::component_maker(move || c.clone());
    }
    let want = runs(made(&g, &lib, false)).0;
    for deterministic in [false, true] {
        let cut = self::split(&g, "after", "colour", gives("fxaa"), 3);
        assert!(runs(made(&cut, &lib, deterministic)).0 == want, "deterministic {deterministic}: other values");
    }
}

/// Whichever way of the type of what it reads a split divides by, the values are those unsplit:
/// the shading's rows dealt out in turn, on two units, on three and on more than the machine may
/// have cores.
#[test]
fn a_program_split_by_an_algorithm_it_names_gives_its_values() {
    let g = structure("spine");
    let shade = mr_testing::shown(&g).id.clone();
    for n in [2, 3, 16] {
        let mut cut = split(&g, &shade, "hits", "colour", n);
        mr_testing::node_mut(&mut cut, "cut").by = Some("interleaved".into());
        same("spine", &g, &cut, &shade, n);
    }
}

/// Each item of its input with every word one more, by the stored form of the list's type.
struct Moved(mr_core::Stored);

impl DynNode for Moved {
    fn call(&mut self, _: usize, io: &mut Io) {
        let words: Vec<u32> = (self.0.upload)(io.value(0).expect("bound")).iter().map(|w| w + 1).collect();
        io.put_value(0, (self.0.download)(&words, None, self.0.held));
    }
}

/// A list divides over a work group: a node over the tiles of a frame, planted, is given its
/// member's run of them, and what the members write joins into the list it gives whole.
#[test]
fn a_node_over_a_list_split_over_a_group_gives_its_values() {
    let mut lib = mr_parts::library();
    let tiles = lib.component("screen_tiles").unwrap().outputs[0].clone();
    let form = tiles.stored.expect("a stored form");
    let moved = Component {
        inputs: vec![mr_core::Port { name: "in", ..tiles.clone() }],
        outputs: vec![mr_core::Port { name: "out", ..tiles }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec![apis().0],
            ..FnDecl::new("f", Domain::Items { input: 0 })
        }],
        ..Component::new("Planted.", mr_core::node_maker(move |_| Box::new(Moved(form))))
    };
    lib.components_mut().push(("moved", mr_core::component_maker(move || moved.clone())));
    let whole = mr_testing::built_in(&lib, |s| {
        let from = s.node("screen_tiles").knob("size", 8);
        from.read("view", s.input("camera data").named("view"));
        let moved = s.node("moved").named("moved");
        moved.read("in", from.out("tiles"));
        s.output(moved.out("out")).named("o");
    });
    let want = runs(made(&whole, &lib, false)).0;
    assert!(want.iter().all(|w| w.len() > 4), "one tile: nothing to split");
    for n in [2, 3] {
        let (words, ran) = runs(made(&split(&whole, "moved", "in", "out", n), &lib, false));
        assert!(words == want, "over {n} units: other values");
        assert_eq!(ran.iter().filter(|r| r.calls.contains(&("moved".into(), 3))).count(), n, "{ran:?}");
    }
}

/// A knob set while the program runs reaches every member.
#[test]
fn a_knob_set_reaches_every_member_of_the_group() {
    let g = then(&structure("spine"), "binomial_blur");
    let gave = |g: &BuiltStructure| {
        let mut p = mr_testing::fed(made(g, &mr_parts::library(), false));
        let before = frame_stored(&mut p, SIZE).unwrap()[0].1.to_vec();
        p.set_knob("after", "strength", 0.0).unwrap();
        (before, frame_stored(&mut p, SIZE).unwrap()[0].1.to_vec())
    };
    let whole = gave(&g);
    assert!(whole.0 != whole.1, "the knob changes nothing");
    assert!(gave(&split(&g, "after", "colour", gives("binomial_blur"), 3)) == whole);
}

/// The members' runs start no thread of their own: over many runs each unit's one core has one
/// thread at most (threads are called as their units; Linux: `/proc/self/task/*/comm`).
#[cfg(target_os = "linux")]
#[test]
fn the_members_run_on_the_threads_of_their_units() {
    let g = then(&structure("spine"), "fxaa");
    let mut cut = split(&g, "after", "colour", gives("fxaa"), 3);
    // Names no other test's units have.
    for u in &mut cut.topology.units {
        u.members.iter_mut().for_each(|m| *m = format!("member-{m}"));
        if !u.is_group() {
            u.name = format!("member-{}", u.name);
        }
    }
    let mut p = mr_testing::fed(made(&cut, &mr_parts::library(), false));
    let of_a_member = |t: &std::fs::DirEntry| std::fs::read_to_string(t.path().join("comm")).is_ok_and(|c| c.starts_with("member-"));
    let mut threads = std::collections::HashSet::new();
    for k in 0..12 {
        frame_stored(&mut p, [SIZE[0] + k, SIZE[1]]).unwrap();
        let alive = std::fs::read_dir("/proc/self/task").expect("the process's threads").flatten();
        threads.extend(alive.filter(of_a_member).map(|t| t.file_name()));
    }
    assert!((1..=3).contains(&threads.len()), "{} threads over twelve runs on three units", threads.len());
}

/// Crashes when called.
struct Planted;

impl DynNode for Planted {
    fn call(&mut self, _: usize, _: &mut Io) {
        panic!("planted crash of a member");
    }
}

/// The library with a node crashing, one taking and giving a type stating no split
/// and one doing work once a run.
fn library() -> Library {
    let mut lib = mr_parts::library();
    let (colour, view) = {
        let c = lib.component("fxaa").unwrap();
        (c.inputs[0].clone(), (c.inputs[1].clone(), c.functions[0].domain))
    };
    let unsplit = words("", false);
    let port = |p: &mr_core::Port, name| mr_core::Port { name, ..p.clone() };
    let planted = |of: &mr_core::Port, how: Access, domain: Domain| {
        let inputs = vec![port(of, "in"), view.0.clone()];
        let outputs = vec![port(of, "out").carries("in")];
        let declared = Component {
            inputs,
            outputs,
            functions: vec![FnDecl {
                reads: vec![Read::Input { input: 0, how }],
                writes: vec![Write::Output { port: 0, how: Out::One }],
                apis: vec!["scalar"],
                ..FnDecl::new("f", domain)
            }],
            ..Component::new("Planted.", mr_core::node_maker(|_| Box::new(Planted)))
        };
        mr_core::component_maker(move || declared.clone())
    };
    let made = [
        ("seeds", mr_core::component_maker(seeds)),
        ("items_sum", mr_core::component_maker(items_sum)),
        ("items_ordered", mr_core::component_maker(items_ordered)),
        ("items_mark", mr_core::component_maker(items_mark)),
        ("numbered", mr_core::component_maker(numbered)),
        ("items_nearest", mr_core::component_maker(items_nearest)),
        ("items_unkeyed", mr_core::component_maker(items_unkeyed)),
        ("crashing", planted(&colour, Access::AtOwn, view.1)),
        ("unsplit", planted(&unsplit, Access::AtOwn, Domain::Items { input: 0 })),
        ("once", planted(&colour, Access::AtAny, Domain::Once)),
        ("over_unsplit", planted(&unsplit, Access::AtAny, view.1)),
    ];
    lib.components_mut().extend(made);
    lib
}

#[test]
fn a_member_crashing_fails_the_run_naming_the_node() {
    let g = {
        let mut g = structure("spine");
        let shown = std::mem::replace(&mut g.outputs[0].1, end("bad.out"));
        g.nodes.push(node_of("bad", "crashing"));
        let view = mr_testing::input_of(&g, "camera data").to_string();
        g.edges.extend([link(&shown.to_string(), "bad.in"), link(&format!("{view}.value"), "bad.view")]);
        split(&g, "bad", "in", "out", 2)
    };
    for deterministic in [false, true] {
        let mut p = mr_testing::fed(made(&g, &library(), deterministic));
        let f = frame_stored(&mut p, SIZE).expect_err("a member crashed");
        assert_eq!(f.at, "bad.f");
        assert!(f.reason == "panicked: planted crash of a member", "{f}");
    }
}

/// Every refusal of `g`, no code of it made.
fn said(g: &BuiltStructure, lib: &Library) -> Vec<String> {
    Program::refused(g, lib, Options::default()).iter().map(|e| e.to_string()).collect()
}

/// What a program states, and how the refusal of it begins.
type Case<'a> = (&'a dyn Fn(&Structure), &'a str);

#[test]
fn what_is_not_split_is_refused_saying_why() {
    let lib = library();
    let refused = |state: &dyn Fn(&Structure)| said(&mr_testing::built_in(&lib, state), &lib);
    // The frame's colours, one for each of its cells.
    fn given(s: &Structure) -> Node<'_> {
        let blur = s.node("binomial_blur").named("blur");
        blur.read("colour", s.input("field of colours").named("colour"));
        blur.read("view", s.input("camera data").named("view"));
        blur
    }
    /// A `component` on the group reading `from` by `port`, split before it.
    fn on<'s>(s: &'s Structure, component: &str, port: &str, from: mr_core::structure::Output<'s>) -> Node<'s> {
        let node = s.node(component).named("n").within(all(s, 2));
        let cut = s.node("split").named("cut");
        cut.read("whole", from);
        node.read(port, cut.out("pieces"));
        node.read("view", s.input("camera data").named("size"));
        node
    }
    fn joined(s: &Structure, node: Node, out: &str) {
        let join = s.node("join").named("joined");
        join.read("pieces", node.out(out));
        s.output(join.out("whole")).named("o");
    }
    assert_eq!(refused(&|s| joined(s, on(s, "fxaa", "colour", given(s).out("colour")), "colour")), Vec::<String>::new());
    let whole = |s: &Structure| {
        let node = s.node("fxaa").named("n").within(all(s, 2));
        node.read("colour", given(s).out("colour"));
        node.read("view", s.input("camera data").named("size"));
        joined(s, node, "colour");
    };
    assert_eq!(refused(&whole), Vec::<String>::new());
    let cases: [Case; 13] = [
        (
            &|s| joined(s, on(s, "unsplit", "in", s.node("seeds").out("size")), "out"),
            "cut: `Vec<u32>` states no split: nothing says how a value of it divides into pieces and joins back",
        ),
        (
            &|s| joined(s, on(s, "once", "in", given(s).out("colour")), "out"),
            "n: is put on a work group, and `f` is not a function over a grid or a set writing one value per index or scattering, and no state",
        ),
        (&|s| { s.output(on(s, "fxaa", "colour", given(s).out("colour")).out("colour")).named("o"); }, "o: `n.colour` is in pieces, and only"),
        (
            &|s| {
                let after = s.node("fxaa").named("after");
                after.read("colour", on(s, "fxaa", "colour", given(s).out("colour")).out("colour"));
                after.read("view", s.input("camera data").named("v"));
                s.output(after.out("colour")).named("o");
            },
            "n.colour -> after.colour: `n.colour` is in pieces, and only",
        ),
        (
            &|s| {
                let node = s.node("over_unsplit").named("n").within(all(s, 2));
                node.read("in", s.node("seeds").out("size"));
                node.read("view", s.input("camera data").named("size"));
                joined(s, node, "out");
            },
            "n: on work group `all`: no input of it is in pieces, and its output `out`: `Vec<u32>` states no split",
        ),
        (
            &|s| {
                let node = s.node("crashing").named("n").within(all(s, 2));
                node.read("in", given(s).out("colour"));
                node.read("view", s.input("camera data").named("size"));
                joined(s, node, "out");
            },
            "n: on work group `all`: `in` is read at each call's own index, so it is taken in pieces: put a `split` before it",
        ),
        (&|s| joined(s, given(s), "colour"), "blur.colour -> joined.pieces: `blur.colour` is one value, and a `join` takes the pieces of one"),
        (
            &|s| {
                let node = on(s, "fxaa", "colour", given(s).out("colour"));
                let twice = s.node("split").named("twice");
                twice.read("whole", node.out("colour"));
                joined(s, twice, "pieces");
            },
            "n.colour -> twice.whole: `n.colour` is in pieces already",
        ),
        (&|s| joined(s, s.node("split").named("bare"), "pieces"), "bare: nothing is bound to its input `whole`"),
        (
            &|s| {
                let (a, b) = (all(s, 2), s.unit(&[HOST]).named("b"));
                s.work_group(&[a, b]).named("nested");
            },
            "nested: a work group of `all`, which is one itself",
        ),
        (
            &|s| {
                let a = s.unit(&[HOST]).named("a");
                s.work_group(&[a, a]).named("twice");
            },
            "twice: unit `a` is given twice",
        ),
        (&|s| { all(s, 2).cores(3); }, "all: a work group owns no cores or devices and has no driver: its units do"),
        (&|s| s.default_unit(all(s, 2)), "all: the default unit, and it is a work group"),
    ];
    for (state, why) in cases {
        let said = refused(state);
        assert!(said.iter().any(|e| e.starts_with(why)), "{why}: {said:?}");
        // Beside a node of no type to do with it, wrongly made: each says what it says alone.
        let beside = refused(&|s| {
            state(s);
            s.node("binomial_blur").named("other").knob("zz", 1);
        });
        let (other, rest): (Vec<_>, Vec<_>) = beside.into_iter().partition(|e| e.starts_with("other: "));
        assert_eq!(rest, said);
        let unbound = |port| format!("other: needs input `{port}`, which is not connected");
        let knob = "other: `binomial_blur` has no knob `zz`".to_string();
        assert_eq!(other, [knob, unbound("colour"), unbound("view")], "{why}");
    }
    let empty = Structure::default();
    empty.work_group(&[]);
    assert_eq!(empty.built().unwrap_err(), "a work group of no unit");
}

/// A work group a structure states of a unit that is not there: refused once, by the group, beside
/// whatever else is wrong; what is placed on it is said nothing of.
#[test]
fn a_member_that_is_not_there_is_refused_beside_another() {
    let lib = library();
    let mut g = split(&structure("spine"), "shade", "hits", "colour", 2);
    assert_eq!(said(&g, &lib), Vec::<String>::new());
    let group = g.topology.units.iter_mut().find(|u| u.is_group()).expect("a work group");
    group.members = vec!["gone".into()];
    assert_eq!(said(&g, &lib), ["all: a work group of unit `gone`, which is not there"]);
    g.nodes.push(node_of("other", "fxaa"));
    assert_eq!(
        said(&g, &lib),
        [
            "all: a work group of unit `gone`, which is not there",
            "other: needs input `colour`, which is not connected",
            "other: needs input `view`, which is not connected",
        ]
    );
}

#[test]
fn a_program_is_written_with_its_work_groups() {
    let g = split(&structure("spine"), "shade", "hits", "colour", 2);
    let program = mr_core::structure::written(&g, "", |_| None).unwrap();
    for statement in ["let all = s.work_group(&[u0, u1]).named(\"all\");", ".within(all)", "s.node(\"split\").named(\"cut\")"] {
        assert!(program.contains(statement), "{statement} in\n{program}");
    }
}

/// Whether `part` holds the frame's number, of any type offering one.
fn is_the_number(part: &str) -> bool {
    mr_parts::frame_numbers().iter().any(|f| f.part == part)
}

/// A structure split over a work group, as a program compiled of it has it, comes with the library
/// its stages made, and says what each input node holds of itself, its stages not run again
/// (where a split made nodes they would refuse it): what the structure as written holds, the
/// frame's number read behind the output among it; before, none.
#[test]
fn a_split_structure_as_compiled_holds_its_inputs_as_written() {
    let lib = mr_parts::library();
    let reads = |c: &str| lib.listed(c).is_some_and(|(_, make)| make().inputs.iter().any(|p| p.reads.iter().any(|(r, _)| is_the_number(r))));
    let refines = |c: &str| lib.component(c).is_some_and(|c| c.outputs.len() == 1 && !c.outputs[0].carries.is_empty());
    let reader = lib.components().iter().map(|(c, _)| *c).find(|c| reads(c) && refines(c)).expect("a reader of the number");
    let g = mr_testing::behind_the_output(&lib, &structure("spine"), reader);
    let g = split(&g, "shade", "hits", "colour", 2);
    let traced = mr_core::members::as_compiled(&g, &lib).unwrap_or_else(|e| panic!("{e:?}"));
    let mut held = 0;
    for i in traced.structure.inputs.iter().filter(|i| g.inputs.iter().any(|w| w.name == i.name)) {
        let written = mr_parts::input_held(&g, &lib, &i.name).unwrap();
        let none = mr_core::InputElement::given(&i.ty, &mr_core::input::stored_type(&lib, &i.ty).unwrap(), 0);
        held += usize::from(written.0 != none);
        assert_eq!(traced.input_held(&i.name).unwrap().0, written.0, "{}", i.name);
    }
    assert!(held > 0, "no input holds a part");
}

/// The items [`Seeds`] gives, each below [`GRID`].
const ITEMS: u32 = 200;
/// The size of the grid the items scatter into: one row.
const GRID: [u32; 2] = [256, 1];

/// The library's native API and the API holding words, by their facts.
fn apis() -> (&'static str, &'static str) {
    let lib = mr_parts::library();
    let api = |native: bool| lib.apis().iter().find(|(_, a)| a.facts.native == native).expect("an API").0;
    (api(true), api(false))
}

/// A list of words; `items`: one that splits, as its stored form, into runs of items.
fn words(name: &'static str, items: bool) -> mr_core::Port {
    let p = mr_parts::planted::list(name, apis());
    if items { p.splits_as_stored(mr_core::Across::Never) } else { p }
}

/// Once: `out` the items 0..ITEMS shuffled, `size` the grid's.
struct Seeds;

impl DynNode for Seeds {
    fn call(&mut self, _: usize, io: &mut Io) {
        io.put(0, (0..ITEMS).map(|v| (v * 37) % ITEMS).collect::<Vec<u32>>());
        io.put(1, GRID.to_vec());
    }
}

fn seeds() -> Component {
    let writes = vec![Write::Output { port: 0, how: Out::One }, Write::Output { port: 1, how: Out::One }];
    Component {
        outputs: vec![words("out", true), words("size", false)],
        functions: vec![FnDecl { writes, apis: vec![apis().0], ..FnDecl::new("seeds", Domain::Once) }],
        ..Component::new("Planted seeds.", mr_core::node_maker(|_| Box::new(Seeds)))
    }
}

/// Over the items `in`: `out` each by [`numbered_as`].
fn numbered() -> Component {
    let (reads, writes) = (vec![Read::Input { input: 0, how: Access::AtOwn }], vec![Write::Output { port: 0, how: Out::One }]);
    Component {
        inputs: vec![words("in", true)],
        outputs: vec![words("out", true)],
        functions: vec![FnDecl { reads, writes, apis: vec![apis().0], ..FnDecl::new("number", Domain::Items { input: 0 }) }],
        ..Component::new("Planted: items numbered.", mr_core::node_maker(|_| Box::new(Numbered)))
    }
}

/// The low byte of item `v`, the number of items and the item's index `i`, in one word.
fn numbered_as(v: u32, count: u32, i: u32) -> u32 {
    v << 24 | count << 12 | i
}

struct Numbered;

impl DynNode for Numbered {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (count, items) = io.items(io.input::<Vec<u32>>(0).iter());
        let out: Vec<u32> = items.map(|(i, &v)| numbered_as(v, count, i)).collect();
        io.put(0, out);
    }
}

/// An item keeps its index in the whole set, and the set's count, on whichever member of a work
/// group it runs: given its piece by a split, and by an earlier node of the group.
#[test]
fn an_item_keeps_its_index_in_a_share() {
    let lib = library();
    let first: Vec<u32> = (0..ITEMS).map(|i| numbered_as((i * 37) % ITEMS, ITEMS, i)).collect();
    let second: Vec<u32> = (0..).zip(&first).map(|(i, &v)| numbered_as(v, ITEMS, i)).collect();
    for members in [0, 2, 3] {
        let g = built(|s| {
            let (seed, a, b) = (s.node("seeds").named("s"), s.node("numbered").named("a"), s.node("numbered").named("b"));
            let (mut given, mut placed) = (seed.out("out"), [a, b]);
            if members > 0 {
                let group = all(s, members);
                placed = placed.map(|n| n.within(group));
                let cut = s.node("split").named("cut");
                cut.read("whole", given);
                given = cut.out("pieces");
            }
            for (node, name) in placed.into_iter().zip(["first", "second"]) {
                node.read("in", given);
                given = node.out("out");
                let shown = if members > 0 {
                    let whole = s.node("join").named(&format!("{name}_whole"));
                    whole.read("pieces", given.clone());
                    whole.out("whole")
                } else {
                    given.clone()
                };
                s.output(shown).named(name);
            }
        });
        for deterministic in [false, true] {
            let got: std::collections::HashMap<_, _> = mr_testing::stored_words(&mut made(&g, &lib, deterministic));
            for (name, want) in [("first", &first), ("second", &second)] {
                assert_eq!(&got[name], want, "{name} on {members} members, deterministic {deterministic}");
            }
        }
    }
}

/// Over the items `in`, scattering into the grid `size` gives, as `how` into `outputs`.
fn over_items(outputs: Vec<mr_core::Port>, how: Combine, new: fn(&mr_core::Knobs) -> Box<dyn DynNode>) -> Component {
    let extent = mr_core::Extent { input: 1, shape: &mr_parts::planted::FLAT };
    let writes = (0..outputs.len()).map(|port| Write::Output { port, how: Out::Scatter(how, extent) }).collect();
    let reads = vec![Read::Input { input: 0, how: Access::AtOwn }];
    let f = FnDecl { reads, writes, pure: true, apis: vec![apis().0], ..FnDecl::new("scatter", Domain::Items { input: 0 }) };
    Component {
        inputs: vec![words("in", true), words("size", false)],
        outputs,
        functions: vec![f],
        ..Component::new("A planted scatter over items.", mr_core::node_maker(new))
    }
}

/// Each item summed into `count` and `weight` as their types state ([`mr_parts::planted::sum`]).
fn items_sum() -> Component {
    use mr_parts::planted::{Count, Weight, elements};
    let outputs = vec![elements::<Count>("count", apis(), "u32"), elements::<Weight>("weight", apis(), "f32")];
    over_items(outputs, Combine::Stated, |_| Box::new(SumItems))
}

/// Each item into `count` and `weight` at [`mr_parts::planted::sum_of`].
struct SumItems;

impl DynNode for SumItems {
    fn call(&mut self, _: usize, io: &mut Io) {
        use mr_parts::planted::{Count, Weight};
        let n = (io.extent[0] * io.extent[1]) as usize;
        let (mut counts, mut weights) = (vec![Count(0); n], vec![Weight(0.0); n]);
        for &v in io.input::<Vec<u32>>(0) {
            let (i, c, w) = mr_parts::planted::sum_of(v);
            counts[i as usize].0 += c.0;
            weights[i as usize].0 += w.0;
        }
        io.put(0, counts);
        io.put(1, weights);
    }
}

/// `items_sum` whose count's type states its sum ordered.
fn items_ordered() -> Component {
    let mut c = items_sum();
    c.outputs[0] = mr_parts::planted::elements::<mr_parts::planted::Ordered>("count", apis(), "u32");
    c
}

/// `items_mark` stating nearest-wins and handing no keys.
fn items_unkeyed() -> Component {
    over_items(vec![words("mark", false)], Combine::Nearest, |_| Box::new(Mark))
}

/// Item `i` of the set, `v`: the index it lands on and its distance. On indices 0 to 2 the last
/// item is nearest, on 3 to 5 all are equally near, on 6 and 7 the distances are mixed.
fn near_of(i: u32, v: u32) -> (u32, f32) {
    let k = v % 8;
    let far = match k {
        0..=2 => ITEMS - i,
        3..=5 => 1,
        _ => (v * 37) % 61,
    };
    (k, far as f32)
}

/// Each item at [`near_of`] into `mark`, one more than its index in the whole set, nearest wins.
fn items_nearest() -> Component {
    over_items(vec![words("mark", false)], Combine::Nearest, |_| Box::new(Near))
}

struct Near;

impl DynNode for Near {
    fn call(&mut self, _: usize, io: &mut Io) {
        let mut mark = vec![0u32; (io.extent[0] * io.extent[1]) as usize];
        // The indices past the eighth have none, which the keys handed need not say.
        let mut best = [None; 8];
        for (i, &v) in io.items(io.input::<Vec<u32>>(0).iter()).1 {
            let (k, t) = near_of(i, v);
            if best[k as usize].is_none_or(|b| t < b) {
                (best[k as usize], mark[k as usize]) = (Some(t), i + 1);
            }
        }
        io.put(0, mark);
        if io.wants_keys(0) {
            io.put_keys(0, &best);
        }
    }
}

/// Each item v at index v of `mark`, as 7 v + 1, uniquely.
struct Mark;

impl DynNode for Mark {
    fn call(&mut self, _: usize, io: &mut Io) {
        let mut mark = vec![0u32; (io.extent[0] * io.extent[1]) as usize];
        for &v in io.input::<Vec<u32>>(0) {
            mark[v as usize] = 7 * v + 1;
        }
        io.put(0, mark);
    }
}

fn items_mark() -> Component {
    over_items(vec![words("mark", false)], Combine::Unique, |_| Box::new(Mark))
}

/// The seeds' items scattered by `component`, its outputs `shown`: on one unit (`members` 0)
/// or on a work group of `members`, the items split going in and the size, where `cut_size`, too.
fn scattering(component: &str, shown: &[&str], members: usize, cut_size: bool) -> BuiltStructure {
    built(|s| {
        let seed = s.node("seeds").named("s");
        let mut p = s.node(component).named("p");
        if members > 0 {
            p = p.within(all(s, members));
            let cut = s.node("split").named("cut");
            cut.read("whole", seed.out("out"));
            p.read("in", cut.out("pieces"));
        } else {
            p.read("in", seed.out("out"));
        }
        if cut_size {
            let cut = s.node("split").named("cut_size");
            cut.read("whole", seed.out("size"));
            p.read("size", cut.out("pieces"));
        } else {
            p.read("size", seed.out("size"));
        }
        for &out in shown {
            s.output(p.out(out)).named(out);
        }
    })
}

#[test]
fn a_scatter_on_a_work_group_joins_the_members_grids_by_its_combine() {
    let lib = library();
    let outputs = |g: &BuiltStructure, deterministic: bool| -> Vec<(String, Vec<u32>)> {
        let mut p = made(g, &lib, deterministic);
        let mut got: Vec<_> = (0..2).flat_map(|_| p.next_stored().unwrap_or_else(|f| panic!("{f}"))).map(|(n, w, _)| (n, w.to_vec())).collect();
        got.sort();
        got
    };
    for (component, shown) in [("items_sum", &["count", "weight"][..]), ("items_mark", &["mark"][..])] {
        let one = outputs(&scattering(component, shown, 0, false), false);
        assert!(one.iter().all(|(_, w)| w.iter().any(|&x| x != w[0])), "{component}: nothing to see");
        for members in [2, 3] {
            for deterministic in [false, true] {
                let got = outputs(&scattering(component, shown, members, false), deterministic);
                assert_eq!(got, one, "{component} on {members} members, deterministic {deterministic}");
            }
        }
    }
    // An ordered combine, and an extent read in pieces, refused by name.
    let ordered = said(&scattering("items_ordered", &["count"], 2, false), &lib);
    assert!(ordered.iter().any(|r| r.contains("is put on a work group, and `scatter` scatters into `count` by `u32 sum`, which depends on the order values land in")), "{ordered:?}");
    let cut = said(&scattering("items_sum", &["count"], 2, true), &lib);
    let why = "`size` gives the extent of the grid `count` scatters into, and is in pieces: each member writes the same whole grid";
    assert!(cut.iter().any(|r| r.contains(why)), "{cut:?}");
}

/// The items landing on one index at different distances, the nearest in the first share, in the
/// last or equally near in several: on a work group the grid is that of one unit, the first of
/// equally near ones winning. A node handing no keys fails the run, named.
#[test]
fn a_nearest_wins_scatter_on_a_work_group_joins_by_the_keys_its_members_hand() {
    let lib = library();
    let mut want = vec![0u32; GRID[0] as usize];
    let mut best = [f32::INFINITY; 8];
    for i in 0..ITEMS {
        let (k, t) = near_of(i, (i * 37) % ITEMS);
        if t < best[k as usize] {
            (best[k as usize], want[k as usize]) = (t, i + 1);
        }
    }
    assert!(want[..3].iter().all(|&w| w > ITEMS * 2 / 3) && want[3..6].iter().all(|&w| (1..=8).contains(&w)), "{want:?}");
    for members in [0, 2, 3] {
        for deterministic in [false, true] {
            let mut p = made(&scattering("items_nearest", &["mark"], members, false), &lib, deterministic);
            for _ in 0..2 {
                let got: std::collections::HashMap<_, _> = mr_testing::stored_words(&mut p);
                assert_eq!(got["mark"], want, "{members} members, deterministic {deterministic}");
            }
        }
    }
    for deterministic in [false, true] {
        let mut p = made(&scattering("items_unkeyed", &["mark"], 2, false), &lib, deterministic);
        let failure = p.next_values().expect_err("no keys handed").to_string();
        assert!(failure.contains("p did not hand the keys of its nearest-wins scatter `mark`"), "{failure}");
    }
}

/// Triangles drawn on a work group: the hits of one unit, word for word, the weights in the
/// triangle met and its number among them; neighbours share edges, where both are equally near.
#[test]
fn triangles_drawn_on_a_work_group_give_the_hits_of_one_unit() {
    let lib = mr_parts::library();
    // Three sheets one behind another, each a row of squares of two triangles, the nearest and
    // lowest last.
    let mut mesh = vec![];
    for (z, material) in [(9.0f32, 1), (8.0, 2), (7.0, 3)] {
        for x in 0..8 {
            let at = |dx: i32, y: f32| [(x + dx) as f32 * 0.7 - 2.8 - z * 0.1, y, z];
            let top = 1.3 * z - 9.7;
            let (a, b, c, d) = (at(0, -2.0), at(1, -2.0), at(1, top), at(0, top));
            for corners in [[a, b, c], [a, c, d]] {
                mesh.extend(corners.as_flattened().iter().map(|x| x.to_bits()));
                mesh.push(material);
            }
        }
    }
    let count = mesh.len() as u32 / 10;
    let hits = |members: usize, deterministic: bool| {
        let g = built(|s| {
            let view = s.input("camera data").named("view");
            for (field, v) in [("w", SIZE[0]), ("h", SIZE[1])] {
                view.field(field, f64::from(v));
            }
            for (field, v) in [("x", 0.0), ("y", 0.0), ("z", 0.0), ("tx", 0.0), ("ty", 0.0), ("tz", 1.0)] {
                view.field(field, v);
            }
            let given = s.input("triangles").named("mesh");
            let cam = s.node("pinhole_camera").named("cam");
            cam.read("view", view);
            let mut drawn = s.node("triangle_raster").named("drawn");
            if members > 0 {
                drawn = drawn.within(all(s, members));
                let cut = s.node("split").named("cut");
                cut.read("whole", given);
                drawn.read("triangles", cut.out("pieces"));
            } else {
                drawn.read("triangles", given);
            }
            drawn.read("camera", cam.out("camera"));
            drawn.read("view", view);
            s.output(drawn.out("hits")).named("hits");
        });
        let mut p = made(&g, &lib, deterministic);
        let element = p.input_element("mesh").unwrap().clone();
        p.set_input("mesh", &element, mesh.clone()).unwrap();
        let (_, words, form) = p.next_stored().unwrap_or_else(|f| panic!("{f}")).remove(0);
        let id = form.fields.iter().find(|f| f.name == "id").expect("the number of the triangle met").word;
        let ids: std::collections::BTreeSet<u32> = words.chunks(form.words).map(|h| h[id]).filter(|&i| i > 0).collect();
        (words.to_vec(), ids)
    };
    let (want, ids) = hits(0, false);
    // Triangles of the first share seen and of the last.
    assert!(ids.iter().any(|&i| i <= count / 3) && ids.iter().any(|&i| i > count * 2 / 3), "{ids:?}");
    for members in [2, 3] {
        for deterministic in [false, true] {
            assert!(hits(members, deterministic).0 == want, "{members} members, deterministic {deterministic}: other hits");
        }
    }
}

/// A piece of triangles holding parts holds its triangles' parts.
#[test]
fn a_piece_of_triangles_keeps_the_parts_they_hold() {
    let lib = mr_parts::library();
    let plain = lib.component("triangle_raster").unwrap().inputs[0].clone();
    let port = plain.holding(u32::MAX);
    let (form, plain) = (port.stored.unwrap(), plain.stored.unwrap());
    assert!(form.words > plain.words);
    let words: Vec<u32> = (0..12 * form.words as u32).map(|i| (i as f32).to_bits()).collect();
    let whole = (form.download)(&words, None, form.held);
    // As the triangles hold them: a material is a smaller number.
    let words = (form.upload)(&whole);
    let split = &port.splittings[0];
    for cells in split.shares([split.count(&whole) as u32, 1], 3).unwrap() {
        let want: Vec<u32> = cells.of(&words, form.words).flatten().copied().collect();
        assert_eq!((form.upload)(&split.piece(&whole, &cells)), want, "{cells:?}");
    }
}
