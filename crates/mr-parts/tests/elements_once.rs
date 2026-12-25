//! A caller of open functions over `Domain::Once` (one call a frame, no index), with planted
//! components defined here (their node objects and element functions in
//! `mr_parts::planted::once`): a table giving `pick(k) = 7 k + 3`, and a caller returning
//! `pick(5) + pick(7)`. On the CPU apart (the table's value called at run time through its
//! dynamic form) and fused (the caller built with the table's own value compiled in, calling
//! none through the dynamic form), and on the GPU apart and fused: each frame's value is the one
//! computed directly.
//!
//! The same calls hoisted out of a function over items: a node whose function over `Once` asks
//! the table into its own state (declaring no read of it), and whose function over items reads
//! that state; each item's value is the one computed directly, all four ways, and apart on the
//! CPU the table is called on the first frame only (its reads unchanged after).
//!
//! And the check of built code where a table made of another is made at run time (a caller over
//! `Once` stating no element function calls it) while a built caller calls both.
use mr_testing::unopened;

use mr_core::{
    Access, Builds, Component, Domain, DynNode, FnDecl, BuiltStructure, Library, Options, Out, Port, Program, Read, Write,
};
use mr_parts::planted::{self, once};
use mr_testing::{built, placed};

/// The value computed directly.
fn direct() -> u32 {
    once::Pick::pick(&once::Table, 5) + once::Pick::pick(&once::Table, 7)
}

fn apis() -> (&'static str, &'static str) {
    mr_parts::planted::apis(&mr_parts::library())
}

fn list(name: &'static str) -> Port {
    planted::list(name, apis())
}

fn table_port(name: &'static str) -> Port {
    Port::of::<once::Value>(name).code(apis().0, once::OPEN)
}

fn component(inputs: Vec<Port>, outputs: Vec<Port>, f: FnDecl, new: fn() -> Box<dyn DynNode>, scalar: &'static str, wgsl: &'static str) -> Component {
    Component {
        inputs,
        outputs,
        functions: vec![f],
        code: vec![(apis().0, scalar), (apis().1, wgsl)],
        ..Component::new("A planted part.", mr_core::node_maker(move |_| new()))
    }
}

const TABLE_WGSL: &str = "
fn $self.table.pick(k: u32) -> u32 {
    return 7u * k + 3u;
}
";

const ASK_WGSL: &str = "
fn $self.ask() -> u32 {
    return $table.pick(5u) + $table.pick(7u);
}
";

fn table() -> Component {
    let f = FnDecl {
        writes: vec![Write::Output { port: 0, how: Out::Callable }],
        apis: vec![apis().0, apis().1],
        ..FnDecl::new("table", Domain::Open)
    };
    component(vec![], vec![table_port("table")], f, || Box::new(once::Giver), once::GIVE, TABLE_WGSL)
}

fn asker() -> Component {
    let f = FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::Calls }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis: vec![apis().0, apis().1],
        ..FnDecl::new("ask", Domain::Once)
    };
    component(vec![table_port("table")], vec![list("out")], f, || Box::new(once::Asker), once::ASK, ASK_WGSL)
}

const HOISTER_WGSL: &str = "
@group(0) @binding($bind.0) var<storage, read_write> $self.base: array<u32, 1>;
fn $self.prime() {
    $self.base[0] = $table.pick(5u) + $table.pick(7u);
}
fn $self.each(i: u32, count: u32, area: vec2<u32>, k: u32) -> u32 {
    return $self.base[0] + k;
}
";

/// The number of items the hoisting caller runs over.
const ITEMS: u32 = 13;

fn count() -> Component {
    let f = FnDecl {
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis: vec![apis().0],
        ..FnDecl::new("count", Domain::Once)
    };
    Component { code: vec![], ..component(vec![], vec![list("ks")], f, || Box::new(once::Count(ITEMS)), "", "") }
}

fn hoister() -> Component {
    let prime = FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::Calls }],
        writes: vec![Write::State],
        apis: vec![apis().0, apis().1],
        ..FnDecl::new("prime", Domain::Once)
    };
    let each = FnDecl {
        reads: vec![Read::State, Read::Input { input: 1, how: Access::AtOwn }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis: vec![apis().0, apis().1],
        ..FnDecl::new("each", Domain::Items { input: 1 })
    };
    let inputs = vec![table_port("table"), list("ks")];
    let mut c = component(inputs, vec![list("out")], prime, || Box::<once::Hoister>::default(), once::HOIST, HOISTER_WGSL);
    c.functions.push(each);
    c
}

fn library() -> Library {
    let mut lib = mr_parts::library();
    lib.components_mut().extend([("table", mr_core::component_maker(table)), ("asker", mr_core::component_maker(asker))]);
    lib.components_mut().extend([("count", mr_core::component_maker(count)), ("hoister", mr_core::component_maker(hoister))]);
    lib
}

fn structure(gpu: bool) -> BuiltStructure {
    built(|s| {
        let gpu = gpu.then(|| s.unit(&["gpu"]));
        let t = placed(s.node("table").named("t"), gpu);
        let a = placed(s.node("asker").named("a"), gpu);
        a.read("table", t.out("table"));
        s.output(a.out("out")).named("ask");
    })
}

#[test]
fn a_caller_over_once_calls_its_provider_s_open_functions_whichever_way_it_runs() {
    let lib = library();
    let want = direct();
    assert_eq!(want, 38 + 52);
    let mut ran = 0;
    for (gpu, fused) in [(false, false), (false, true), (true, false), (true, true)] {
        let what = format!("{} {}", if gpu { "gpu" } else { "cpu" }, if fused { "fused" } else { "apart" });
        // An edge of open functions takes no mark: it is built with its caller, or not (`fuse`).
        let options = Options { builds: Builds::Wait, swap_checks: 0, fuse: fused, ..Options::default() };
        let mut p = match Program::compile_with(&structure(gpu), &lib, options) {
            Err(e) if unopened(&e) => {
                eprintln!("SKIPPED {what}: {e:?}");
                continue;
            }
            Err(e) => panic!("{what}: {e:?}"),
            Ok(p) => p,
        };
        let open = p.open_calls();
        for frame in 0..3 {
            open.counting(true);
            let out = p.next_stored().unwrap_or_else(|f| panic!("{what}: {f}"));
            let calls = open.calls();
            open.counting(false);
            let (_, words, _) = out.iter().find(|(n, _, _)| n == "ask").unwrap_or_else(|| panic!("{what}: no output"));
            assert_eq!(**words, vec![want], "{what}, frame {frame}");
            if !gpu && fused {
                assert_eq!(calls, 0, "{what}, frame {frame}: calls through the dynamic form in the built form");
            }
            // A pure function over unchanged reads is not run again: the first frame calls.
            if !gpu && !fused && frame == 0 {
                assert!(calls >= 2, "{what}, frame {frame}: {calls} calls through the dynamic form");
            }
        }
        ran += 1;
    }
    assert!(ran >= 2, "ran {ran} of 4 ways");
}

fn hoisted(gpu: bool) -> BuiltStructure {
    built(|s| {
        let gpu = gpu.then(|| s.unit(&["gpu"]));
        let t = placed(s.node("table").named("t"), gpu);
        let count = s.node("count").named("s");
        let h = placed(s.node("hoister").named("h"), gpu);
        h.read("table", t.out("table"));
        h.read("ks", count.out("ks"));
        s.output(h.out("out")).named("each");
    })
}

#[test]
fn calls_made_once_a_frame_into_state_are_read_per_item_whichever_way_it_runs() {
    let lib = library();
    let want: Vec<u32> = (0..ITEMS).map(|k| direct() + k).collect();
    let mut ran = 0;
    for (gpu, fused) in [(false, false), (false, true), (true, false), (true, true)] {
        let what = format!("{} {}", if gpu { "gpu" } else { "cpu" }, if fused { "fused" } else { "apart" });
        let options = Options { builds: Builds::Wait, swap_checks: 0, fuse: fused, ..Options::default() };
        let mut p = match Program::compile_with(&hoisted(gpu), &lib, options) {
            Err(e) if unopened(&e) => {
                eprintln!("SKIPPED {what}: {e:?}");
                continue;
            }
            Err(e) => panic!("{what}: {e:?}"),
            Ok(p) => p,
        };
        let open = p.open_calls();
        for frame in 0..3 {
            open.counting(true);
            let out = p.next_stored().unwrap_or_else(|f| panic!("{what}: {f}"));
            let calls = open.calls();
            open.counting(false);
            let (_, words, _) = out.iter().find(|(n, _, _)| n == "each").unwrap_or_else(|| panic!("{what}: no output"));
            assert_eq!(**words, want, "{what}, frame {frame}");
            if !gpu {
                // Two calls of the table, once a frame, only while its reads change; none built.
                let made = if fused || frame > 0 { 0 } else { 2 };
                assert_eq!(calls, made, "{what}, frame {frame}: calls through the dynamic form");
            }
        }
        ran += 1;
    }
    assert!(ran >= 2, "ran {ran} of 4 ways");
}

/// A structure where `b`, built, calls the table `t` and the table `r` made of it, in either order,
/// while `a`, stating no element function, calls `r` at run time, so `r` is made there from `t`'s
/// value.
fn relayed(swapped: bool) -> BuiltStructure {
    built(|s| {
        let t = s.node("table").named("t");
        let r = s.node("relay").named("r");
        let a = s.node("plain_asker").named("a");
        let b = s.node("both").named("b");
        r.read("table", t.out("table"));
        a.read("table", r.out("table"));
        let [first, second] = if swapped { [r, t] } else { [t, r] };
        b.read("first", first.out("table"));
        b.read("second", second.out("table"));
        s.output(a.out("out")).named("ask");
        s.output(b.out("out")).named("both");
    })
}

/// A built function is compared with the dynamic form it replaces, its providers run anew each
/// after those it reads, whether that read is compiled in or, as one also made at run time makes
/// it, stored: the frames go on and the forms are equal, built before the first run or after it.
#[test]
fn a_build_is_checked_beside_providers_reading_each_other_s_values() {
    let mut lib = library();
    let relay = || {
        let f = FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            apis: vec![apis().0],
            ..FnDecl::new("twice", Domain::Open)
        };
        Component { code: vec![(apis().0, once::RELAY)], ..component(vec![table_port("table")], vec![table_port("table")], f, || Box::new(once::Relay), "", "") }
    };
    let both = || {
        let f = FnDecl {
            reads: (0..2).map(|input| Read::Input { input, how: Access::Calls }).collect(),
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: vec![apis().0],
            ..FnDecl::new("both", Domain::Once)
        };
        let inputs = vec![table_port("first"), table_port("second")];
        Component { code: vec![(apis().0, once::BOTH)], ..component(inputs, vec![list("out")], f, || Box::new(once::Both), "", "") }
    };
    let plain_asker = || {
        let mut c = Component { code: vec![], ..asker() };
        c.functions[0].apis = vec![apis().0];
        c
    };
    lib.components_mut().extend([("relay", mr_core::component_maker(relay)), ("both", mr_core::component_maker(both)), ("plain_asker", mr_core::component_maker(plain_asker))]);
    let pick = |k| once::Pick::pick(&once::Table, k);
    for (swapped, want) in [(false, pick(5) + 2 * pick(7)), (true, 2 * pick(5) + pick(7))] {
        for builds in [Builds::Wait, Builds::Background] {
            let what = format!("swapped {swapped}, {builds:?}");
            let options = Options { builds, swap_checks: 2, ..Options::default() };
            let mut p = Program::compile_with(&relayed(swapped), &lib, options).unwrap_or_else(|e| panic!("{what}: {e:?}"));
            p.finish_builds();
            for frame in 0..4 {
                let out = p.next_stored().unwrap_or_else(|f| panic!("{what}, frame {frame}: {f}"));
                let of = |name: &str| out.iter().find(|(n, _, _)| n == name).unwrap_or_else(|| panic!("{what}: no output {name}")).1.to_vec();
                assert_eq!((of("ask"), of("both")), (vec![2 * direct()], vec![want]), "{what}, frame {frame}");
            }
            let checks: Vec<_> = p.swap_checks().iter().map(|c| (c.function.as_str(), c.runs, c.equal.clone())).collect();
            assert_eq!(checks, [("b.both", 2, Ok(1.0))], "{what}");
        }
    }
}
