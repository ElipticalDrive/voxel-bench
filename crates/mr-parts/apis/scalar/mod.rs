//! Scalar Rust on the host's processor: the component's own Rust object is its code, values
//! are Rust values, open functions are trait objects called at run time, except in code built
//! together, where they are compiled in.
//!
//! Code compiled together. A function whose reads are fused is built: Rust source calling the
//! components' own element functions, written for the group and compiled by `rustc` (the one
//! whose std this process runs) into a library linked against the very `mr_core` and `mr_parts`
//! libraries the process has loaded, then loaded into it. Built once per source and cached
//! next to those libraries (`mr-builds/`, a directory per key of the toolchain), keyed by the
//! source, rustc's version, the libraries' contents and, for a build for the machine
//! ([`Plan::for_machine`]: compiled with `-C target-cpu=native`), what that names here; the key
//! is built in and checked on loading, and a build is refused once a library the process runs
//! was replaced on disk. The first build of a process removes the builds of other libraries,
//! which nothing that may still build can load. Each is listed under its key with what it is
//! of (a file beside it) and can be removed alone, unless this process has loaded it. All
//! APIs' kept builds stay under the user's one size limit (`mr_core::kept_limit`): adding one
//! removes the least recently used of them (`mr_core::trim_kept`).
//!
//! What parts state for it, as their `scalar` code (`MODULE::{name, ...}`, the module by
//! `module_path!()`, each name a `pub` `#[inline]` function there or a path to one there ending in
//! its name, `TYPE::<A, B>::name`; lines `$with FEATURE`,
//! `$else`, `$end` around it choose the module by the features the node is made with, lines
//! `$holds PORT.PART` by the parts of their types its ports' values hold (a generic element
//! function needs none: the build's `at` and `collect` of the type holding them choose its
//! parameters); `#[inline]` lets the build
//! compile it into its caller):
//! - a component: per function it names, `fn NAME(node, INDEX, ARGS, WRITES) -> E`, one rule
//!   per fact it states:
//!   - where its code chooses by what its inputs offer, its choices first: a value of the
//!     `mr_core::Choices` type of them (in the order of `mr_core::offers_chosen`), so each is a
//!     constant in the code built;
//!   - its node's Rust object next, `&Node`, or `&mut Node` if it writes state;
//!   - INDEX by its domain: over a grid `px: [u32; 2], extent: [u32; 2]` (its index, column and
//!     row, and the grid's width and height); over items `i: u32, count: u32, area: [u32; 2]`
//!     (the item's index, the number of items and the width and height of the grid it scatters
//!     into first, `[0, 0]` when none); once a frame none (one call, at index 0 of a grid one
//!     wide and high);
//!   - ARGS one per input it reads, in input order: `&E` (the value at its own index) for a
//!     read at its own index, the carried value `&V` otherwise; `Option` of either for an
//!     input that need not be connected or exists only with a feature, `None` where the
//!     node is made without it (the read its declaration lost, `mr_core::Knobs::left_out`);
//!   - its first write of one value at its own index is the value returned (`()` if none);
//!     WRITES one per other output write, in write order: `&mut Vec<E>` it pushes onto (one
//!     value at its own index: exactly one per call; emitted items: any number), `&mut
//!     Vec<(u32, f32, E)>` for a scatter (index, distance, value; the nearest wins, among
//!     equally near ones the first pushed, the first call first; where the system asks, the
//!     built code hands it the distance that won at each index, `mr_core::Group::put_keys`;
//!     a node's own `call` does so through `mr_core::Io::put_keys`);
//! - a function running its calls in bands (`mr_core::FnDecl::band` above 1): none; its
//!   node's own `call` runs the bands in order, each as a loop over its calls (it reads nothing
//!   at its own index, so nothing is built for it);
//! - an edge type: `at(&V, usize) -> &E`, the value at an index of a grid (row by row);
//!   `collect(Vec<E>) -> V`, the value of the elements written, in order;
//!   `scattered([w, h], impl FnMut(u32) -> Option<E>) -> V`, a scatter's
//!   value, `f` giving what landed on each index of its grid (none: the type's empty value);
//!   `len(&V) -> usize`, the number of items of a value a function runs over;
//!   `view(&V) -> &W`, where stated, the form its built code reads a value in: every value
//!   read is bound through it, so `at`, `len` and a function taking the whole value take `&W`;
//! - a component giving open functions: per such function, `fn NAME(node, ARGS) -> V`, `V`
//!   its own value of them (implementing its edge type's trait), ARGS as above (never at its
//!   own index), but an input it calls taken by value, generic over its edge type's trait (the
//!   build passes a reference, the node's own `call` the carried value); a build calling them
//!   makes it once before its loop, from what it calls made the same way, so the caller's
//!   generic element function is compiled with the provider's own type and its calls inlined.
//!   Its node's own `call` gives `NAME(self, ...)` as the dynamic form, so the two cannot
//!   differ. `V` answers every set of parts of its type that is asked, whatever its output
//!   holds (its trait implemented generically over the set, if the trait names one): a caller
//!   taking fewer calls it as it is, nothing put around it. One fixed to a set fails the build
//!   of a caller asking another, which says so by the provider's name;
//! - an open edge type: `open(&V) -> &dyn Trait`, the carried value as its dynamic form, for an
//!   open read the build does not make in place (its trait implemented for `&T`, so a value
//!   made in place is passed by reference); one stating parts that follow
//!   ([`mr_core::Follows`]): `given(T, bits) -> U`, a provider's own value made in place given
//!   those of them its output holds and it does not give (the bits), its calls compiled in
//!   alike;
//! - an optional function of an open edge type with an adapter ([`mr_core::TypeFn`]), as that
//!   function's code: `giving_NAME(T) -> U`, a value giving it from the type's other functions,
//!   put around the value called (made in place, or its dynamic form) for a reader requiring
//!   the function of a provider lacking it.
#[cfg(test)]
mod tests;
pub mod extension;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use mr_core::{
    Access, ApiDecl, ApiFacts, Backend, Bind, Built, Cache, Combine, Domain, DynNode, Group, Invalid, Io, Kept,
    KeptBuild, Need, Out, Plan, Reach, Read, Tie, Write, kept_limit, trim_kept,
};

struct Scalar;

/// What a build exports: the function, called with its bindings.
type Entry = for<'a, 'b> fn(&'a mut Group<'b>);

/// A loaded build's entry, and how it was found or made. Builds are never unloaded.
struct Loaded(Entry, Origin);

use mr_core::code_item as item;

/// The element function of function `f` of node `n` (its code's lines chosen by the features
/// the node is made with: `$with FEATURE`, `$else`, `$end`; `$knob.NAME` the value of a knob
/// needing recompilation reaching it, as in `NAME::<$knob.NAME>::f`; see [`mr_core::chosen`]).
fn element(plan: &Plan, n: usize, f: usize) -> Result<String, String> {
    let node = &plan.nodes[n];
    let name = node.decl.functions[f].name;
    let holds = |port: &str, part: &str| match node.decl.inputs.iter().position(|p| p.name == port) {
        Some(i) => node.knobs.input_holds(i, part),
        None => node.decl.outputs.iter().position(|p| p.name == port).is_some_and(|o| node.knobs.output_holds(o, part)),
    };
    let offered = |input: &str, name: &str| {
        let i = node.decl.inputs.iter().position(|p| p.name == input);
        i.is_some_and(|i| node.knobs.offered(i, name))
    };
    let chosen = |c| mr_core::chosen(c, offered, |x| node.knobs.with(x), holds, |l| mr_core::lists::numbers(&node.decl.inputs, l), |k| node.knobs.recompiled(k));
    let code = node.decl.code("scalar").map(chosen).transpose()?;
    if let Some(why) = node.knobs.undeclared(&node.decl) {
        return Err(why);
    }
    let code = code.as_deref().map(str::trim);
    item(code, name).ok_or(format!("`{}` states no scalar element function", plan.name(n, f)))
}

/// The choices of node `n`'s code by what its inputs offer, as the first argument of its element
/// functions (a value of a `mr_core::Choices` type, the first choice outermost, and a comma);
/// empty where it chooses by nothing.
fn choices(plan: &Plan, n: usize) -> String {
    let node = &plan.nodes[n];
    let on = mr_core::offers_chosen(&node.decl.inputs, &node.knobs);
    if on.is_empty() {
        return String::new();
    }
    let made = on.iter().rev().fold("::mr_core::No".to_string(), |inner, &on| {
        format!("::mr_core::{}({inner})", if on { "On" } else { "Off" })
    });
    made + ", "
}

/// Edge type function `name` (`at` or `collect`) of the type in `slot`.
fn port_fn(plan: &Plan, slot: usize, name: &str) -> Result<String, String> {
    named_fn(&plan.ports[slot], name)
}

/// Edge type function `name` of `port`'s type.
fn named_fn(port: &mr_core::Port, name: &str) -> Result<String, String> {
    let found = port.code.iter().filter(|(a, _)| *a == "scalar").find_map(|(_, c)| item(Some(c), name));
    found.ok_or(format!("type `{}` states no scalar `{name}`", port.category_name()))
}

/// The item of the adapter of `f`, an optional function of `port`'s type
/// ([`mr_core::TypeFn::adapter`]): `giving_NAME`.
fn giving(port: &mr_core::Port, f: &mr_core::TypeFn) -> Result<String, String> {
    let code = f.adapter.iter().find(|(a, _)| *a == "scalar").map(|(_, c)| *c);
    let missing = || format!("type `{}` states no scalar adapter of `{}`, which is called at run time", port.category_name(), f.name);
    item(code, &format!("giving_{}", f.name)).ok_or_else(missing)
}

/// Of open function `f` of node `n`: its type's `given` and the bits of the parts it gives
/// itself on the output `f` writes ([`mr_core::Follows`]), where it gives any there.
fn given(plan: &Plan, n: usize, f: usize) -> Result<Option<(String, u32)>, String> {
    let node = &plan.nodes[n];
    let Some(port) = node.decl.functions[f].writes.iter().find_map(|w| match *w {
        Write::Output { port, how: Out::Callable } => Some(port),
        _ => None,
    }) else {
        return Ok(None);
    };
    match node.knobs.given_out(port, &node.decl.outputs[port]) {
        0 => Ok(None),
        bits => Ok(Some((port_fn(plan, node.slots[port], "given")?, bits))),
    }
}

/// Whether `slot` holds a value of open functions.
fn open(plan: &Plan, slot: usize) -> bool {
    let port = plan.writer_port(slot);
    plan.writer.get(&slot).is_some_and(|&(p, g)| plan.out_kind(p, g, port) == Out::Callable)
}

/// The bits of the parts input `input` of `node` holds, and of those its code takes: those it
/// asked for ([`mr_core::Knobs::asked_input`]) and those stated (features, on for it where
/// held: [`mr_core::Parts::stated`]), all where it carries the value on. Code not
/// asking takes the value as holding no part (an observed edge or another reader asks for more
/// than the node reads), as its node's own code narrows it.
fn taken(node: &mr_core::PlanNode, input: usize) -> (u32, u32) {
    let port = &node.decl.inputs[input];
    let Some(parts) = &port.parts else { return (0, 0) };
    let carried = node.decl.outputs.iter().any(|o| o.carries.contains(&port.name));
    let held: Vec<&str> = node.knobs.held_in.iter().filter(|&&(i, _)| i == input).map(|&(_, p)| p).collect();
    let taken = held.iter().copied().filter(|p| carried || node.knobs.asked_input(input, p));
    let held = parts.bits(held.iter().copied());
    (held, parts.bits(taken) | held & parts.stated_bits())
}

/// Why function `f` of node `n` cannot be built together, if it cannot: what the build needs
/// that its parts do not state. `reader`: the function built, whose writes the build makes
/// (a writer computed in place writes only its one returned value); `fused`: the slot of a read
/// asked to be fused, not yet in [`Plan::inline`].
fn buildable(plan: &Plan, n: usize, f: usize, reader: bool, fused: Option<usize>) -> Result<(), String> {
    let node = &plan.nodes[n];
    let decl = &node.decl.functions[f];
    // A component stating no scalar code runs by its node's object alone; what code it states
    // has the element item under every choice (the declaration check `meta::use_misfit`).
    element(plan, n, f)?;
    if decl.domain == Domain::Open && reader {
        let name = plan.name(n, f);
        return Err(format!("`{name}` gives open functions, made only inside its callers"));
    }
    // Never asked: a band reads nothing at its own index, so it has no fused read.
    if decl.band > 1 {
        let name = plan.name(n, f);
        return Err(format!("`{name}` runs its calls in bands, which its node's own `call` runs"));
    }
    // What each use takes of its port's type is stated: the declaration check.
    let stated = |slot: usize, item: &str| {
        port_fn(plan, slot, item).map(drop).expect("stated, or refused by the declaration check `meta::use_misfit`")
    };
    if let Domain::Items { input } = decl.domain
        && reader
    {
        let slot = node.bound[input].ok_or(format!("`{}` runs over no items", plan.name(n, f)))?;
        stated(slot, "len");
    }
    for r in &decl.reads {
        let Read::Input { input, how } = *r else { continue };
        let port = node.decl.inputs[input].name;
        if mr_core::lists::member(port).is_some_and(|(list, _)| node.decl.inputs.iter().any(|p| p.list && p.name == list)) {
            return Err(format!("`{}` reads the list member `{port}`, which only its node's own object is handed", plan.name(n, f)));
        }
        let Some(slot) = node.bound[input] else { continue };
        let (held, taken) = taken(node, input);
        if held != taken {
            port_fn(plan, slot, "narrow")?;
        }
        if how == Access::Calls {
            let given = plan.adapted(n, input, false);
            for f in &given {
                giving(&node.decl.inputs[input], f)?;
            }
            // Whether the value is the empty one is known as it runs: its adapter goes around it then.
            if let Some(f) = plan.adapted(n, input, true).iter().find(|f| given.iter().all(|g| g.name != f.name)) {
                let port = node.decl.inputs[input].name;
                return Err(format!(
                    "`{}` requires `{}` of its input `{port}`, whose type's empty value, held until a value comes, does not offer it",
                    node.id, f.name
                ));
            }
        }
        if plan.inline.contains(&(n, f, input)) || fused == Some(slot) {
            continue;
        }
        if how == Access::AtOwn {
            stated(slot, "at");
        } else if how == Access::Calls && open(plan, slot) {
            stated(slot, "open");
        }
    }
    if !reader {
        return Ok(());
    }
    for w in &decl.writes {
        // One nothing reads too: its type's code says what the list its code writes is of.
        let Some((port, how)) = w.output() else { continue };
        let slot = node.slots[port];
        match how {
            Out::One | Out::Emit | Out::Work => stated(slot, "collect"),
            Out::Scatter(..) => stated(slot, "scattered"),
            Out::Whole(_) | Out::Callable => unreachable!("a whole grid, or open functions of a function not open: refused by `meta::use_misfit`"),
        };
    }
    Ok(())
}

/// Function `f` of node `n` and the writers computed in its build, each once, it first.
fn computed(plan: &Plan, n: usize, f: usize) -> Vec<(usize, usize)> {
    let mut all = vec![(n, f)];
    let mut next = 0;
    while let Some(&(n, f)) = all.get(next) {
        next += 1;
        for (input, slot) in plan.nodes[n].bound.iter().enumerate() {
            if let Some(slot) = slot
                && plan.inline.contains(&(n, f, input))
                && !all.contains(&plan.writer[slot])
            {
                all.push(plan.writer[slot]);
            }
        }
    }
    all
}

/// Why the build of function `f` of node `n` failed, `why` being rustc's messages: where a bound
/// is not met (E0277) and providers of open functions of a type with parts are compiled in, led
/// by their names, one fixed to a set of parts being such a failure. Which set a provider's own
/// value answers stands in its Rust alone, so nothing tells it before rustc does.
fn failed(plan: &Plan, n: usize, f: usize, why: String) -> String {
    let parted = |&(p, g): &(usize, usize)| {
        let decl = &plan.nodes[p].decl;
        decl.functions[g].writes.iter().any(|w| {
            matches!(*w, Write::Output { port, how: Out::Callable } if decl.outputs[port].parts.is_some())
        })
    };
    let made = computed(plan, n, f).into_iter().skip(1).filter(parted);
    let named: Vec<String> = made.map(|(p, g)| format!("`{}`", plan.name(p, g))).collect();
    if named.is_empty() || !why.contains("error[E0277]") {
        return why;
    }
    format!(
        "a bound is not met with the open functions of {} compiled in: a provider's own open functions \
         answer every set of parts asked, never one alone\n{why}",
        named.join(", ")
    )
}

/// What the build of function `f` of node `n` is of, as the list of kept builds says: it and
/// the writers computed in it, each with its element function, and the machines it is made
/// for.
fn described(plan: &Plan, n: usize, f: usize) -> String {
    let named: Vec<String> = computed(plan, n, f)
        .iter()
        .map(|&(n, f)| {
            let code = element(plan, n, f).unwrap_or_default();
            format!("{} ({})", plan.name(n, f), code.trim_start_matches(':'))
        })
        .collect();
    let made_for = if plan.for_machine { "this machine" } else { "any machine" };
    format!("{}, for {made_for}", named.join(" + "))
}

/// Rust source of the build of function `f` of node `n`, and what its bindings are bound to.
/// Made from the function's facts, one rule per fact: its domain gives the loop and the index
/// passed, each read its argument (a fused one computed in place by its writer's element
/// function, called first), each write its argument and how its value is made after the loop.
fn source(plan: &Plan, n: usize, f: usize) -> Result<(String, Vec<Bind>), String> {
    struct Gen<'p> {
        plan: &'p Plan,
        binds: Vec<Bind>,
        pre: String,
        /// Locals made so far in the loop's body.
        locals: usize,
        /// The names of the locals made before the loop, each saying what it holds and its form.
        made: Vec<String>,
    }
    impl Gen<'_> {
        /// The index of the binding `b`, bound once.
        fn bound(&mut self, b: Bind) -> usize {
            self.binds.iter().position(|x| *x == b).unwrap_or_else(|| {
                self.binds.push(b);
                self.binds.len() - 1
            })
        }
        /// The local `name`, holding `value`, made before the loop once.
        fn once(&mut self, name: String, value: String) -> String {
            if !self.made.contains(&name) {
                writeln!(self.pre, "    let {name} = {value};").unwrap();
                self.made.push(name.clone());
            }
            name
        }
        /// The local holding input `slot` as bound, in the form `get` gives (`input`, or
        /// `input_if`, an `Option`): one per form.
        fn input(&mut self, slot: usize, get: &str) -> String {
            let k = self.bound(Bind::Input(slot));
            // A type stating a `view` is read through it, as the form its code takes.
            let view = port_fn(self.plan, slot, "view").ok();
            match (view, get == "input_if") {
                (Some(view), true) => self.once(format!("b{k}_if"), format!("g.{get}({k}).map({view})")),
                (Some(view), false) => self.once(format!("b{k}"), format!("{view}(g.{get}({k}))")),
                (None, true) => self.once(format!("b{k}_if"), format!("g.{get}({k})")),
                (None, false) => self.once(format!("b{k}"), format!("g.{get}({k})")),
            }
        }
        /// The local holding the object of node `n`, taken once: `node_mut` where the function
        /// built writes its state.
        fn node(&mut self, n: usize, get: &str) -> String {
            let k = self.bound(Bind::State(n, 0));
            let name = format!("b{k}");
            if !self.made.contains(&name) {
                let mutable = if get == "node_mut" { "mut " } else { "" };
                writeln!(self.pre, "    let {mutable}{name} = g.{get}({k});").unwrap();
                self.made.push(name.clone());
            }
            name
        }
        /// A local holding the value bound to `slot` narrowed by `narrow` to the parts `taken`
        /// (an `Option` where `optional`): narrowed once per set taken, a local per form.
        fn narrowed(&mut self, slot: usize, narrow: &str, taken: u32, optional: bool) -> String {
            let k = self.bound(Bind::Input(slot));
            let value = self.once(format!("v{k}_{taken}"), format!("g.value_if({k}).map(|v| {narrow}(v, {taken}))"));
            let down = "v.downcast_ref().expect(\"narrowed\")";
            let down = port_fn(self.plan, slot, "view").map_or(down.to_string(), |view| format!("{view}({down})"));
            let (form, got) = if optional { ("_if", "") } else { ("", ".expect(\"a value this frame\")") };
            self.once(format!("n{k}_{taken}{form}"), format!("{value}.as_ref().map(|v| {down}){got}"))
        }
        /// The value in `slot` as its reader's code takes it: the value bound there, or the
        /// element `inlined` (a local) its writer computes in place; where it holds more parts
        /// than taken (`held`, `took`), narrowed to those (a value by its type's `narrow`, an
        /// element by its `to`, pinned by the `at` of the type holding the parts taken), as its
        /// node's own code narrows it.
        fn taken(&mut self, slot: usize, get: &str, (held, took): (u32, u32), optional: bool, inlined: Option<(&str, &mut String)>) -> Result<String, String> {
            match inlined {
                Some((e, _)) if held == took => Ok(e.to_string()),
                Some((e, body)) => {
                    let to = port_fn(self.plan, slot, "to")?;
                    let at = named_fn(&self.plan.ports[slot].holding(took), "at")?;
                    let k = self.locals;
                    self.locals += 1;
                    writeln!(body, "        let a{k} = typed({at}, {to}(&{e}));").unwrap();
                    Ok(format!("a{k}"))
                }
                None if held == took => Ok(self.input(slot, get)),
                None => {
                    let narrow = port_fn(self.plan, slot, "narrow")?;
                    Ok(self.narrowed(slot, &narrow, took, optional))
                }
            }
        }
        /// The local, made before the loop, holding `value` (an `Option` where `optional`), what input
        /// `input` of node `n` calls, giving the functions the input requires and is not
        /// offered by its type's adapters, one around another; none where it lacks none.
        fn adapted(&mut self, n: usize, input: usize, value: &str, optional: bool) -> Result<Option<String>, String> {
            let plan = self.plan;
            let lacking = plan.adapted(n, input, false);
            if lacking.is_empty() {
                return Ok(None);
            }
            let mut made = value.to_string();
            for f in lacking {
                let giving = giving(&plan.nodes[n].decl.inputs[input], f)?;
                made = if optional { format!("{made}.map({giving})") } else { format!("{giving}({made})") };
            }
            let k = self.locals;
            self.locals += 1;
            writeln!(self.pre, "    let a{k} = {made};").unwrap();
            Ok(Some(format!("a{k}")))
        }
        /// The arguments of function `f` of node `n` after its node and index, one per input
        /// it reads; a fused read's value made by a statement pushed onto `body` first.
        fn args(&mut self, n: usize, f: usize, body: &mut String) -> Result<Vec<String>, String> {
            let plan = self.plan;
            let node = &plan.nodes[n];
            let decl = &node.decl.functions[f];
            let mut args = vec![];
            // An input not given: of open functions, none of the dynamic form its type gives
            // (`open`), the code taking it being generic over what is given.
            let none = |input: usize| {
                let port = node.decl.inputs[input].holding(taken(node, input).1);
                named_fn(&port, "open").map_or("None".to_string(), |open| format!("absent({open})"))
            };
            for (_, input) in mr_core::members::places(node.decl.inputs.len(), &node.knobs.members_in) {
                let port = &node.decl.inputs[input];
                // A read its features left out: not given.
                if node.knobs.left_out.contains(&(decl.name, input)) {
                    args.push(none(input));
                    continue;
                }
                let Some(how) = decl.reads.iter().find_map(|r| match *r {
                    Read::Input { input: i, how } if i == input => Some(how),
                    _ => None,
                }) else {
                    continue;
                };
                let optional = port.need != Need::Always;
                let Some(slot) = node.bound[input] else {
                    args.push(none(input));
                    continue;
                };
                let get = if optional { "input_if" } else { "input" };
                let (held, took) = taken(node, input);
                // An input existing only with a feature is given as one that may be left out.
                let feature = !optional && !port.only_with.is_empty();
                let arg = if plan.inline.contains(&(n, f, input)) {
                    let (p, g) = plan.writer[&slot];
                    let value = self.value(p, g, body)?;
                    // Open functions are made whole before the loop and answer whatever set of
                    // parts is asked; an element is made in it, holding what its slot holds.
                    let value = match plan.nodes[p].decl.functions[g].domain == Domain::Open {
                        true => self.adapted(n, input, &format!("&{value}"), false)?.unwrap_or(value),
                        false => self.taken(slot, get, (held, took), optional, Some((&value, &mut *body)))?,
                    };
                    if optional { format!("Some(&{value})") } else { format!("&{value}") }
                } else if how == Access::AtOwn {
                    // At its index of the value as its code takes it: the `at` of the type
                    // holding the parts taken.
                    let at = named_fn(&plan.ports[slot].holding(took), "at")?;
                    let v = self.taken(slot, get, (held, took), optional, None)?;
                    let i = "i";
                    if optional { format!("{v}.map(|v| {at}(v, {i}))") } else { format!("{at}({v}, {i})") }
                } else if open(plan, slot) {
                    // Called through its value as its code takes it: the dynamic form (`open`)
                    // of the open type holding the parts taken.
                    let dynamic = named_fn(&plan.ports[slot].holding(took), "open")?;
                    let v = self.taken(slot, get, (held, took), optional, None)?;
                    let called = match optional {
                        true => format!("{v}.map({dynamic})"),
                        false => format!("{dynamic}({v})"),
                    };
                    match self.adapted(n, input, &called, optional)? {
                        Some(a) if optional => format!("{a}.as_ref()"),
                        Some(a) => format!("&{a}"),
                        None => called,
                    }
                } else {
                    self.taken(slot, get, (held, took), optional, None)?
                };
                args.push(if feature { format!("Some({arg})") } else { arg });
            }
            Ok(args)
        }
        /// A local holding the value writer function `f` of node `n` gives at the index,
        /// made by statements pushed onto `body`.
        fn value(&mut self, n: usize, f: usize, body: &mut String) -> Result<String, String> {
            buildable(self.plan, n, f, false, None)?;
            let node = self.node(n, "node");
            if self.plan.nodes[n].decl.functions[f].domain == Domain::Open {
                // Open functions, made once before the loop as the writer's own value: what it
                // calls made the same way, its calls compiled into the caller's.
                let mut made = String::new();
                let args = self.args(n, f, &mut made)?;
                self.pre.push_str(&made);
                let k = self.locals;
                self.locals += 1;
                let call = element(self.plan, n, f)?;
                let args: String = args.iter().map(|a| format!(", {a}")).collect();
                let chosen = choices(self.plan, n);
                let made = format!("{call}({chosen}&*{node}{args})");
                // Giving the parts its type gives itself there, through its type's `given`.
                let made = match given(self.plan, n, f)? {
                    Some((given, bits)) => format!("{given}({made}, {bits})"),
                    None => made,
                };
                writeln!(self.pre, "    let a{k} = {made};").unwrap();
                return Ok(format!("a{k}"));
            }
            let args = self.args(n, f, body)?;
            let k = self.locals;
            self.locals += 1;
            let call = element(self.plan, n, f)?;
            let call = format!("{call}({}", choices(self.plan, n));
            let (index, args) = ("px, extent", args.iter().map(|a| format!(", {a}")).collect::<String>());
            // The value's type pinned by its slot's `at`: a generic element function (one
            // over the parts its type holds) is then called as the type held there.
            let slot = self.plan.nodes[n].decl.functions[f].writes.iter().find_map(|w| match *w {
                Write::Output { port, how: Out::One } => Some(self.plan.nodes[n].slots[port]),
                _ => None,
            });
            let value = match slot.and_then(|s| port_fn(self.plan, s, "at").ok()) {
                Some(at) => format!("typed({at}, {call}&*{node}, {index}{args}))"),
                None => format!("{call}&*{node}, {index}{args})"),
            };
            // Fused, written in the form of its type as unfused.
            let value = slot.map_or(value.clone(), |s| formed(self.plan, n, s, &value));
            writeln!(body, "        let a{k} = {value};").unwrap();
            Ok(format!("a{k}"))
        }
    }
    buildable(plan, n, f, true, None)?;
    let node = &plan.nodes[n];
    let decl = &node.decl.functions[f];
    let mut w = Gen { plan, binds: vec![], pre: String::new(), locals: 0, made: vec![] };
    let me = w.node(n, if decl.writes_state() { "node_mut" } else { "node" });
    let me = if decl.writes_state() { format!("&mut *{me}") } else { format!("&*{me}") };
    let mut body = String::new();
    let mut args = w.args(n, f, &mut body)?;
    // Per output write: the list it gathers into (`oK`), and how its value is made after.
    let returned = decl.writes.iter().position(|x| matches!(x.output(), Some((_, Out::One))));
    // The loop over its domain and the index passed.
    let (index, looped): (&str, fn(&str) -> String) = match decl.domain {
        Domain::Grid(_) => ("px, extent", |body| {
            format!(
                "    for y in 0..extent[1] {{\n    for x in 0..extent[0] {{\n        let px = [x, y];\n        \
                 let i = y as usize * extent[0] as usize + x as usize;\n{body}    }}\n    }}\n"
            )
        }),
        Domain::Items { input } => {
            let slot = node.bound[input].expect("checked by `buildable`");
            // Of the value as its code takes it: the local its argument is read from.
            let (held, took) = taken(node, input);
            let len = named_fn(&plan.ports[slot].holding(took), "len")?;
            let optional = node.decl.inputs[input].need != Need::Always;
            let get = if optional { "input_if" } else { "input" };
            let v = w.taken(slot, get, (held, took), optional, None)?;
            let got = if optional { ".expect(\"items this frame\")" } else { "" };
            writeln!(w.pre, "    let count = {len}({v}{got}) as u32;").unwrap();
            let looped = |body: &str| format!("    for i in 0..count as usize {{\n{body}    }}\n");
            ("i as u32, count, extent", looped)
        }
        Domain::Once => {
            let looped = |body: &str| format!("    {{\n        let i = 0usize;\n{body}    }}\n");
            ("", looped)
        }
        Domain::Open => unreachable!("refused by `buildable`"),
    };
    let mut lists = String::new();
    let mut after = String::new();
    // What is said of the lists before any becomes a value.
    let mut counted = String::new();
    // The grids it states after its own (none but over a grid): each scatter's, in write order.
    let mut grids = matches!(decl.domain, Domain::Grid(_)) as usize;
    for (k, x) in decl.writes.iter().enumerate() {
        let Some((port, how)) = x.output() else { continue };
        let slot = node.slots[port];
        writeln!(lists, "    let mut o{k} = Vec::new();").unwrap();
        if Some(k) != returned {
            args.push(format!("&mut o{k}"));
        }
        if let Write::Unread { .. } = x {
            // Nothing is made of it. Its list stays, an argument of the code; what its elements are
            // is said by the type's own code, never run. Returned, its calls alone are counted.
            grids += matches!(how, Out::Scatter(..)) as usize;
            let of = match how {
                Out::Scatter(..) => format!("{}([0, 0], |_| o{k}.pop().map(|(_, _, v)| v))", port_fn(plan, slot, "scattered")?),
                _ if Some(k) == returned => continue,
                _ => format!("{}(o{k})", port_fn(plan, slot, "collect")?),
            };
            writeln!(after, "    if false {{\n        let _ = {of};\n    }}").unwrap();
            continue;
        }
        w.binds.push(Bind::Output(slot));
        let b = w.binds.len() - 1;
        let value = match how {
            Out::One | Out::Emit | Out::Work => {
                let collect = port_fn(plan, slot, "collect")?;
                if how == Out::One && Some(k) != returned {
                    let name = &node.decl.outputs[port].name;
                    writeln!(counted, "    assert_eq!(o{k}.len(), o{}.len(), \"`{name}`: one value per call\");", returned.expect("one is returned")).unwrap();
                }
                // The one returned is in its form already.
                match formed(plan, n, slot, "v") {
                    v if v == "v" || Some(k) == returned => format!("{collect}(o{k})"),
                    v => format!("{collect}(o{k}.into_iter().map(|v| {v}).collect())"),
                }
            }
            Out::Scatter(combine, _) => {
                let grid = grids;
                grids += 1;
                let scattered = port_fn(plan, slot, "scattered")?;
                // A nearest-wins scatter's keys, handed where the system asks for them.
                let keys = if combine.keyed() {
                    w.binds.push(Bind::Keys(slot));
                    let kb = w.binds.len() - 1;
                    format!(
                        "\n        if g.wants_keys({kb}) {{\n            \
                         let [w, h] = g.extents[{grid}];\n            \
                         let mut nearest = vec![None; w as usize * h as usize];\n            \
                         for (k, l) in landed.iter().enumerate() {{\n                \
                         if let (Some(d), Some((e, _))) = (nearest.get_mut(k), l) {{\n                    \
                         *d = Some(*e);\n                }}\n            }}\n            \
                         g.put_keys({kb}, &nearest);\n        }}"
                    )
                } else {
                    String::new()
                };
                // How a value lands where one landed before, and what an index nothing lands
                // on holds (empty: what the field states).
                let ext = format!("::{}::extension", module_path!());
                let set = "landed[k] = Some((d, v));";
                let (land, empty) = match combine {
                    Combine::Nearest => {
                        let nearer = "landed[k].as_ref().is_none_or(|(e, _)| d < *e)";
                        (format!("if {nearer} {{\n                {set}\n            }}"), String::new())
                    }
                    Combine::Unique => (set.to_string(), String::new()),
                    // The fold through this API's code of the combine the element's type states.
                    Combine::Stated => {
                        let c = plan.ports[slot].stored.and_then(|s| s.combine);
                        let c = c.expect("refused when the node was made: its type states a combine");
                        let at = extension::COMBINES.iter().position(|x| x.0 == c.name);
                        let at = at.expect("refused when the node was made: the extension holds it");
                        let fold = format!("let v = match landed[k].take() {{\n                \
                                            Some((_, a)) => {ext}::combined(a, v, {at}),\n                \
                                            None => v,\n            }};");
                        let empty = format!(".or_else(|| Some((0.0, {ext}::empty())))");
                        (format!("{fold}\n            {set}"), empty)
                    }
                };
                format!(
                    "{{\n        let mut landed = Vec::new();\n        for (k, d, v) in o{k} {{\n            \
                     let k = k as usize;\n            if landed.len() <= k {{\n                \
                     landed.resize_with(k + 1, || None);\n            }}\n            \
                     {land}\n        }}{keys}\n        \
                     {scattered}(g.extents[{grid}], |k| landed.get_mut(k as usize).and_then(Option::take){empty}.map(|(_, v)| {}))\n    }}",
                    formed(plan, n, slot, "v")
                )
            }
            Out::Whole(_) | Out::Callable => unreachable!("refused by `buildable`"),
        };
        writeln!(after, "    let value = {value};\n    g.put({b}, value);").unwrap();
    }
    let call = element(plan, n, f)?;
    let index = (!index.is_empty()).then(|| index.to_string());
    let args = [me].into_iter().chain(index).chain(args).collect::<Vec<_>>().join(", ");
    let args = format!("{}{args}", choices(plan, n));
    let value = format!("{call}({args})");
    let (value, keep) = match returned.map(|k| (k, decl.writes[k])) {
        Some((k, Write::Output { port, .. })) => (formed(plan, n, node.slots[port], &value), format!("o{k}.push(value);")),
        Some((k, Write::Unread { port, .. })) => {
            let collect = port_fn(plan, node.slots[port], "collect")?;
            (value, format!("if false {{\n            let _ = {collect}(vec![value]);\n        }}\n        o{k}.push(());"))
        }
        Some((_, Write::State)) | None => (value, "let () = value;".into()),
    };
    writeln!(body, "        let value = {value};\n        {keep}").unwrap();
    let looped = looped(&body);
    // Its nodes taken first: asked only whether their objects are of the types its code takes
    // (`Group::probing`), it returns then.
    let (nodes, rest): (Vec<&str>, Vec<&str>) =
        w.pre.lines().partition(|l| l.contains(" = g.node(") || l.contains(" = g.node_mut("));
    let pre = format!(
        "{}    if g.probing() {{\n        return;\n    }}\n{}",
        nodes.iter().map(|l| format!("{l}\n")).collect::<String>(),
        rest.iter().map(|l| format!("{l}\n")).collect::<String>()
    );
    let text = format!(
        "// Built for `{}`.\n{HELPERS}#[unsafe(no_mangle)]\n#[allow(unused_variables, clippy::all)]\npub fn mr_built(g: &mut ::mr_core::Group) {{\n    \
         let extent = g.extent;\n{pre}{lists}{looped}{counted}{after}}}\n",
        plan.name(n, f),
    );
    Ok((text, w.binds))
}

/// The code of `e`, a value node `n` writes to slot `slot`, in the form of the slot's type where
/// it states one ([`mr_core::Element::FORM`]): this API's extension's code of it
/// ([`extension::formed`]), the form's knobs reaching `n` as constants.
fn formed(plan: &Plan, n: usize, slot: usize, e: &str) -> String {
    let Some(form) = plan.ports[slot].stored.and_then(|s| s.form) else { return e.to_string() };
    let at = extension::FORMS.iter().position(|f| f.0 == form.name).expect("refused when the node was made");
    let knobs: Vec<String> = form.values(&plan.nodes[n].knobs).iter().map(|v| format!("{v:?}f64")).collect();
    format!("::{}::extension::formed({e}, {at}, &[{}])", module_path!(), knobs.join(", "))
}

/// What every build may call: `typed` gives `e`, its type the element `at` gives (what a fused
/// writer's value is pinned by); `absent` gives no value, of the dynamic form `open` gives.
const HELPERS: &str = "#[allow(dead_code)]\n#[inline(always)]\nfn typed<V: ?Sized, E>(_: for<'a> fn(&'a V, usize) -> &'a E, e: E) -> E {\n    e\n}\n\
    #[allow(dead_code)]\n#[inline(always)]\nfn absent<'a, V: ?Sized, D: ?Sized>(_: fn(&'a V) -> &'a D) -> Option<&'a D> {\n    None\n}\n";

/// Shared libraries this process has loaded whose file name starts with `prefix`, with the
/// inode each was mapped from.
fn loaded(prefix: &str) -> Vec<(PathBuf, u64)> {
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
    let mut out: Vec<(PathBuf, u64)> = maps
        .lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let inode = w.nth(4)?.parse().ok()?;
            Some((PathBuf::from(w.next()?), inode))
        })
        .filter(|(p, _)| {
            p.file_name().and_then(|f| f.to_str()).is_some_and(|f| f.starts_with(prefix) && f.contains(".so"))
        })
        .collect();
    out.dedup();
    out
}

/// The inode of the file at `path` now.
fn inode(path: &Path) -> Result<u64, String> {
    let m = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    #[cfg(unix)]
    return Ok(std::os::unix::fs::MetadataExt::ino(&m));
    #[cfg(not(unix))]
    return Err(format!("cannot tell whether {} is the file loaded ({m:?})", path.display()));
}

/// A library this process runs: where, and the inode it was loaded from.
struct Lib {
    path: PathBuf,
    inode: u64,
}

impl Lib {
    /// Whether the file at its path is still the one loaded. A build is linked against the
    /// file there, so one built against a library replaced on disk (rebuilt while the process
    /// runs) would not fit the one loaded.
    fn unchanged(&self) -> Result<(), String> {
        match inode(&self.path)? == self.inode {
            true => Ok(()),
            false => Err(format!(
                "{} was replaced on disk since this process loaded it: a build linked against it \
                 would not fit (start the process anew to build)",
                self.path.display()
            )),
        }
    }
}

/// What a build is made with: rustc, the core and parts libraries this process runs, and
/// the directories holding the crates those were built with; and what keys its builds.
struct Toolchain {
    rustc: PathBuf,
    core: Lib,
    parts: Lib,
    deps: Vec<PathBuf>,
    /// A hash of everything a build depends on besides its source: rustc's version (`-vV`),
    /// the contents of the core and parts libraries this process runs, and their paths.
    key: u64,
}

/// The directories of the cargo target directory `profile` (`target/<profile>`) holding
/// compiled crates: `deps/`, and each unit's `build/<crate>/<hash>/out/`. Stale crates there
/// do no harm: rustc picks each by the hash its user recorded.
fn crate_dirs(profile: &Path) -> Vec<PathBuf> {
    let read = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let mut dirs = vec![profile.to_path_buf(), profile.join("deps")];
    for unit in read(&profile.join("build")).iter().flat_map(|c| read(c)) {
        dirs.push(unit.join("out"));
    }
    dirs.retain(|d| {
        read(d).iter().any(|f| f.extension().is_some_and(|x| x == "rlib" || x == "rmeta" || x == "so"))
    });
    dirs
}

/// The one library of this process whose file name starts with `prefix`.
fn one(prefix: &str) -> Result<Lib, String> {
    let found = loaded(prefix);
    match &found[..] {
        [(path, inode)] => Ok(Lib { path: path.clone(), inode: *inode }),
        _ => Err(format!("cannot tell which `{prefix}*` library this process runs (found {found:?})")),
    }
}

/// The directory builds against the library of parts at `parts` are cached under.
fn builds_root(parts: &Path) -> PathBuf {
    parts.parent().expect("a file").join("mr-builds")
}

fn toolchain() -> Result<&'static Toolchain, String> {
    static T: OnceLock<Result<Toolchain, String>> = OnceLock::new();
    T.get_or_init(|| {
        // std lives in <sysroot>/lib/rustlib/<target>/lib.
        let std = one("libstd-")?;
        let sysroot = std.path.ancestors().nth(5).ok_or("std is not in a sysroot")?;
        let rustc = sysroot.join("bin/rustc");
        let (core, parts) = (one("libmr_core.")?, one("libmr_parts.")?);
        let version = std::process::Command::new(&rustc)
            .arg("-vV")
            .output()
            .map_err(|e| format!("running {}: {e}", rustc.display()))?;
        let mut h = DefaultHasher::new();
        version.stdout.hash(&mut h);
        for lib in [&core, &parts] {
            lib.unchanged()?;
            lib.path.hash(&mut h);
            std::fs::read(&lib.path).map_err(|e| format!("{}: {e}", lib.path.display()))?.hash(&mut h);
            // Replaced while it was read: the contents hashed may not be the ones loaded.
            lib.unchanged()?;
        }
        let deps = crate_dirs(parts.path.parent().expect("a file"));
        Ok(Toolchain { rustc, core, parts, deps, key: h.finish() })
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// What a build for this machine is made for, as `rustc` says: the processor it takes
/// `native` for and the target features that gives. Part of such a build's key, so a cache
/// carried to another machine is not used there.
fn machine(rustc: &Path) -> Result<&'static [u8], String> {
    static M: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();
    M.get_or_init(|| {
        let out = std::process::Command::new(rustc)
            .args(["-C", "target-cpu=native", "--print", "cfg", "--print", "target-cpus"])
            .output()
            .map_err(|e| format!("running {}: {e}", rustc.display()))?;
        match out.status.success() {
            true => Ok(out.stdout),
            false => Err(format!("rustc cannot tell this machine: {}", String::from_utf8_lossy(&out.stderr))),
        }
    })
    .as_deref()
    .map_err(Clone::clone)
}

/// A finished build in the cache: its file, size and when it was last asked for.
struct Cached {
    path: PathBuf,
    bytes: u64,
    used: SystemTime,
}

/// The finished builds under the cache `root` (in its directories, one per toolchain key).
fn cached(root: &Path) -> Vec<Cached> {
    let read = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    read(root)
        .iter()
        .flat_map(|d| if d.is_dir() { read(d) } else { vec![d.clone()] })
        .filter(|p| p.extension().is_some_and(|x| x == "so"))
        .filter_map(|path| {
            let m = std::fs::metadata(&path).ok()?;
            Some(Cached { bytes: m.len(), used: m.modified().ok()?, path })
        })
        .collect()
}

/// Marks the build at `lib` as used now (its modification time, which orders removal). One
/// that cannot be marked keeps its place.
fn touch(lib: &Path) {
    let _ = std::fs::File::options().append(true).open(lib).and_then(|f| f.set_modified(SystemTime::now()));
}

/// The builds this process has loaded, by key, each with its file in the cache.
static LOADED: Mutex<Option<HashMap<u64, (Entry, PathBuf)>>> = Mutex::new(None);

/// The start of a build's file name; its key follows.
const FILE_PREFIX: &str = "mr_built_";

/// The key by which the build at `lib` is listed and removed.
fn listed_key(lib: &Path) -> String {
    let stem = lib.file_stem().unwrap_or_default().to_string_lossy();
    stem.strip_prefix(FILE_PREFIX).unwrap_or(&stem).to_string()
}

/// The file beside the build at `lib` saying what it is of.
fn of_file(lib: &Path) -> PathBuf {
    lib.with_extension("of")
}

/// The directory of the builds kept next to this process's library of parts.
fn kept_root() -> Result<PathBuf, String> {
    Ok(builds_root(&one("libmr_parts.")?.path))
}

/// The builds kept there.
fn kept() -> Result<Kept, String> {
    let at = kept_root()?;
    let builds = cached(&at)
        .into_iter()
        .map(|c| KeptBuild {
            key: listed_key(&c.path),
            of: std::fs::read_to_string(of_file(&c.path)).unwrap_or_else(|_| "not recorded".into()),
            bytes: c.bytes,
            used: c.used,
        })
        .collect();
    Ok(Kept { at, builds })
}

/// Removes the build of `key`, unless this process has loaded it.
fn remove(key: &str) -> Result<(), String> {
    let at = kept_root()?;
    // Held while removing, so the file is not loaded meanwhile.
    let loaded = LOADED.lock().unwrap();
    let build = cached(&at)
        .into_iter()
        .filter(|c| listed_key(&c.path) == key)
        .min_by_key(|c| c.used)
        .ok_or(format!("no build of key {key} is kept in {}", at.display()))?;
    if loaded.iter().flatten().any(|(_, (_, lib))| *lib == build.path) {
        return Err(format!("{} stays: this process has loaded it", build.path.display()));
    }
    std::fs::remove_file(&build.path).map_err(|e| format!("{}: {e}", build.path.display()))?;
    let _ = std::fs::remove_file(of_file(&build.path));
    Ok(())
}

/// Removes the cache with all it holds. A build being made in it at the same time fails,
/// as shown by its program.
fn clear() -> Result<Kept, String> {
    let kept = kept()?;
    match std::fs::remove_dir_all(&kept.at) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{}: {e}", kept.at.display())),
        _ => Ok(kept),
    }
}

/// How a build was found or made, for its cost as shown.
#[derive(Clone)]
enum Origin {
    /// Already loaded in this process (from this file).
    Loaded(PathBuf),
    /// Loaded from the cache on disk.
    Disk(PathBuf),
    /// Compiled now (`.1`: why the file cached under its key was not used, if one was there).
    Compiled(PathBuf, Option<String>),
}

/// The name of the symbol a build exports its key under, checked when it is loaded.
const KEY_SYMBOL: &[u8] = b"mr_built_key";

/// Loads the build at `lib`, if it exports `key`.
fn load(lib: &Path, key: u64) -> Result<Entry, String> {
    // SAFETY: a library in the builds directory is made by this module (from a source it
    // wrote, against the very libraries loaded here: the key covers both, and is checked
    // before anything else is used); it exports `mr_built_key: u64` and `mr_built` of type
    // `Entry`, and is never unloaded.
    unsafe {
        let l = libloading::Library::new(lib).map_err(|e| format!("loading {}: {e}", lib.display()))?;
        let found: *const u64 = *l.get::<*const u64>(KEY_SYMBOL).map_err(|e| format!("{}: {e}", lib.display()))?;
        if *found != key {
            return Err(format!("{} holds the build of key {:016x}, not {key:016x}", lib.display(), *found));
        }
        let e: Entry = *l.get::<Entry>(b"mr_built").map_err(|e| format!("{}: {e}", lib.display()))?;
        std::mem::forget(l);
        Ok(e)
    }
}

/// Builds `text`, for this machine or for any of its architecture (or finds it built), and
/// loads it. Builds are cached on disk under a key covering the source and everything else
/// they depend on ([`Toolchain::key`], and [`machine`] for a build for this one); the key is
/// built into the library and checked when it is loaded, so a cached file that is not the
/// build asked for (another key under its name, a broken file) is never used: it is
/// compiled again in its place. A compiled one is recorded as being of `of`, and all APIs'
/// kept builds (`caches`) are then trimmed to the limit.
fn build_and_load(text: &str, for_machine: bool, of: &str, caches: &[Cache]) -> Result<(Entry, Origin), String> {
    mr_core::tally::time("scalar.build", Some(mr_core::tally::key(text)), || build_and_load_untallied(text, for_machine, of, caches))
}

fn build_and_load_untallied(text: &str, for_machine: bool, of: &str, caches: &[Cache]) -> Result<(Entry, Origin), String> {
    let t = toolchain()?;
    let mut h = DefaultHasher::new();
    t.key.hash(&mut h);
    text.hash(&mut h);
    for_machine.hash(&mut h);
    if for_machine {
        machine(&t.rustc)?.hash(&mut h);
    }
    let key = h.finish();
    if let Some((e, lib)) = LOADED.lock().unwrap().get_or_insert_default().get(&key) {
        touch(lib);
        return Ok((*e, Origin::Loaded(lib.clone())));
    }
    t.core.unchanged()?;
    t.parts.unchanged()?;
    let root = builds_root(&t.parts.path);
    let dir = root.join(format!("{:016x}", t.key));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    static PRUNED: std::sync::Once = std::sync::Once::new();
    PRUNED.call_once(|| prune(&root, &dir));
    let lib = dir.join(format!("{FILE_PREFIX}{key:016x}.so"));
    let why = {
        // Held from loading to recording it, so no build added meanwhile removes the file.
        let mut loaded = LOADED.lock().unwrap();
        match lib.is_file().then(|| load(&lib, key)) {
            Some(Ok(entry)) => {
                loaded.get_or_insert_default().insert(key, (entry, lib.clone()));
                touch(&lib);
                return Ok((entry, Origin::Disk(lib)));
            }
            not => not.and_then(Result::err),
        }
    };
    let limit = kept_limit()?;
    let made = mr_core::tally::time("scalar.rustc", Some(key), || compile(t, text, for_machine, &dir, key))?;
    let entry = {
        let mut loaded = LOADED.lock().unwrap();
        // Loaded before it takes its place, so a build in the cache is one that loads.
        let entry = load(&made, key).and_then(|entry| {
            // Only for the listing: one that cannot be written is shown as not recorded.
            let _ = std::fs::write(of_file(&lib), of);
            std::fs::rename(&made, &lib).map_err(|e| format!("{}: {e}", lib.display()))?;
            Ok(entry)
        });
        let entry = entry.inspect_err(|_| {
            let _ = std::fs::remove_file(&made);
        })?;
        loaded.get_or_insert_default().insert(key, (entry, lib.clone()));
        entry
    };
    // With the lock released: removing a build takes it.
    trim_kept(caches, limit);
    Ok((entry, Origin::Compiled(lib, why)))
}

/// Removes from the cache `root` everything but `kept`, the builds of this process's
/// libraries: a build against other libraries can be loaded by no process that may still
/// build (the libraries on disk are this process's, checked before every build), so the
/// cache holds only what can be used. A file that cannot be removed stays.
fn prune(root: &Path, kept: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path != kept {
            let _ = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        }
    }
}

/// Compiles `text` into a library in `dir` exporting `key`, and returns it: a file of its
/// own, to be renamed into place when done, so builds running at once never see each other's
/// halves.
fn compile(t: &Toolchain, text: &str, for_machine: bool, dir: &Path, key: u64) -> Result<PathBuf, String> {
    let tag = format!("{key:016x}.{}.{:?}", std::process::id(), std::thread::current().id()).replace(['(', ')'], "");
    let src = dir.join(format!("mr_built_{tag}.rs"));
    let tmp = dir.join(format!("mr_built_{tag}.so.part"));
    let full = format!("{text}\n#[unsafe(no_mangle)]\npub static mr_built_key: u64 = 0x{key:016x};\n");
    std::fs::write(&src, &full).map_err(|e| format!("{}: {e}", src.display()))?;
    let mut cmd = std::process::Command::new(&t.rustc);
    cmd.args(["--edition", "2024", "--crate-type", "cdylib", "--crate-name", "mr_built", "-C", "opt-level=3"])
        .args(["-C", "prefer-dynamic", "-C", "debuginfo=0", "-A", "non_upper_case_globals"]);
    if for_machine {
        cmd.args(["-C", "target-cpu=native"]);
    }
    for d in &t.deps {
        cmd.arg("-L").arg(format!("dependency={}", d.display()));
    }
    cmd.arg("--extern")
        .arg(format!("mr_core={}", t.core.path.display()))
        .arg("--extern")
        .arg(format!("mr_parts={}", t.parts.path.display()))
        .arg("-o")
        .arg(&tmp)
        .arg(&src);
    let out = cmd.output().map_err(|e| format!("running {}: {e}", t.rustc.display()))?;
    let _ = std::fs::remove_file(&src);
    if !out.status.success() {
        let _ = std::fs::remove_file(&tmp);
        let err = String::from_utf8_lossy(&out.stderr);
        let head: String = err.lines().take(30).collect::<Vec<_>>().join("\n");
        return Err(format!("rustc failed on the build:\n{head}\n--- source ---\n{text}"));
    }
    Ok(tmp)
}

impl Backend for Scalar {
    fn call(&self, node: &mut dyn DynNode, f: usize, io: &mut Io) {
        node.call(f, io);
    }
    fn source(&self, plan: &Plan, n: usize, f: usize) -> Option<String> {
        source(plan, n, f).ok().map(|(src, _)| src)
    }
    fn sources_of(&self, plan: &Plan, node: &str) -> (Named, Named) {
        sources_of(plan, node)
    }
    fn type_checked(&self, units: &[(String, String)]) -> Named {
        type_checked(units)
    }
    fn can_fuse(&self, plan: &Plan, (n, f): (usize, usize), (p, g): (usize, usize)) -> Result<(), String> {
        // The slot the reader reads in place: the one the writer writes.
        let shared = plan.nodes[p].decl.functions[g].writes.iter().find_map(|w| match *w {
            Write::Output { port, .. } => Some(plan.nodes[p].slots[port]),
            Write::Unread { .. } | Write::State => None,
        });
        // A reader giving open functions is itself computed in place, inside its callers.
        let reader = plan.nodes[n].decl.functions[f].domain != Domain::Open;
        buildable(plan, n, f, reader, shared)?;
        buildable(plan, p, g, false, None)
    }
    fn build(&self, plan: &Plan, n: usize, f: usize) -> Result<(Built, Vec<Bind>), Invalid> {
        let fail = |reason: String| Invalid::new(plan.name(n, f), reason);
        let (text, binds) = source(plan, n, f).map_err(fail)?;
        let (entry, origin) =
            build_and_load(&text, plan.for_machine, &described(plan, n, f), &plan.caches).map_err(|why| fail(failed(plan, n, f, why)))?;
        Ok((Box::new(Loaded(entry, origin)), binds))
    }
    fn build_note(&self, built: &Built) -> String {
        let Loaded(_, origin) = built.downcast_ref().expect("built by this back end");
        match origin {
            Origin::Loaded(_) => "already loaded in this process".into(),
            Origin::Disk(lib) => format!("loaded from the cache ({})", lib.display()),
            Origin::Compiled(lib, None) => format!("compiled by rustc ({})", lib.display()),
            Origin::Compiled(lib, Some(why)) => {
                format!("compiled by rustc ({}), the file cached under its key unusable: {why}", lib.display())
            }
        }
    }
    fn build_size(&self, built: &Built) -> Option<u64> {
        let Loaded(_, origin) = built.downcast_ref().expect("built by this back end");
        let (Origin::Loaded(lib) | Origin::Disk(lib) | Origin::Compiled(lib, _)) = origin;
        std::fs::metadata(lib).ok().map(|m| m.len())
    }
    fn bakes_knobs(&self, _: &Plan, _: usize) -> bool {
        // Knobs live in the node objects the build is called with.
        false
    }
    fn call_built(&self, built: &Built, group: &mut Group) {
        let Loaded(entry, _) = built.downcast_ref().expect("built by this back end");
        entry(group);
    }
}

pub fn api() -> ApiDecl {
    ApiDecl {
        facts: ApiFacts {
            native: true,
            shader: false,
            allocates: true,
            // Functions with fused reads are built together (module doc); the rest are called
            // as each node's own Rust object.
            fuses: true,
            // A value landing on an index another holds at the same distance loses: the first
            // to land wins (the node's own code and the built loop alike). Of a node on a work
            // group the earlier member's wins: the first of the whole set where each member's
            // share is one run of it, maybe a later one where a type splits it interleaved.
            ties: &[Tie { combine: Combine::Nearest, case: "tie", mode: "first" }],
            // Each function runs once per call, whatever it scatters.
            repeats: &[],
            // A band is its node's own code over the band's calls, a loop of any length.
            band: u32::MAX,
        },
        reaches: || {
            vec![Reach {
                device: "cpu",
                host: true,
            }]
        },
        open: mr_core::opener(|_| Ok(Box::new(Scalar))),
        cache: Cache::Kept { list: kept, remove, clear },
        forms: extension::FORMS,
        combines: extension::COMBINES,
    }
}

use mr_core::backend::Named;

/// The sources of the build of every scalar function of node `node` of `plan`, as named
/// `NODE.FUNCTION`, for [`type_checked`], and each function that has none with why: an open
/// function is computed only inside its callers' builds, a refused one says why.
fn sources_of(plan: &Plan, node: &str) -> (Named, Named) {
    let (mut made, mut left) = (vec![], vec![]);
    let Some(n) = plan.nodes.iter().position(|p| p.id == node) else { return (made, left) };
    for f in 0..plan.nodes[n].decl.functions.len() {
        if plan.nodes[n].decl.code("scalar").is_none() {
            continue;
        }
        let name = plan.name(n, f);
        if plan.nodes[n].decl.functions[f].domain == Domain::Open {
            left.push((name, "open: built only inside its callers".into()));
            continue;
        }
        // As the declaration check says: built are functions over a grid and those calling
        // open functions; any other runs by its node's object.
        let decl = &plan.nodes[n].decl.functions[f];
        let calls = decl.reads.iter().any(|r| matches!(r, Read::Input { how: Access::Calls, .. }));
        if !calls && !matches!(decl.domain, Domain::Grid(_)) {
            left.push((name, "never built: not over a grid and calling no open function".into()));
            continue;
        }
        match source(plan, n, f) {
            Ok((text, _)) => made.push((name, text)),
            Err(why) => left.push((name, why)),
        }
    }
    (made, left)
}

/// Type checks (no code made, nothing run) the builds `units` (a name and the source of
/// [`sources_of`] each) as one crate, one module each, with rustc: the name and the messages of
/// each unit that does not check.
fn type_checked(units: &[(String, String)]) -> Vec<(String, String)> {
    let t = match toolchain() {
        Ok(t) => t,
        Err(e) => return vec![("toolchain".into(), e)],
    };
    let mut text = String::new();
    let mut at = vec![];
    for (k, (_, source)) in units.iter().enumerate() {
        text.push_str(&format!("mod m{k} {{\n"));
        at.push(text.lines().count() + 1);
        text.push_str(&source.replace("#[unsafe(no_mangle)]\n", ""));
        text.push_str("}\n");
    }
    // Its own place per call: calls run at once (tests of one process) must not share a file.
    static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("mr_checked_{}_{call}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let src = dir.join("checked.rs");
    if let Err(e) = std::fs::write(&src, &text) {
        return vec![("crate".into(), e.to_string())];
    }
    let mut cmd = std::process::Command::new(&t.rustc);
    cmd.args(["--edition", "2024", "--crate-type", "lib", "--crate-name", "mr_checked", "--emit=metadata"])
        .args(["-A", "non_upper_case_globals", "-A", "warnings", "--error-format=short"]);
    for d in &t.deps {
        cmd.arg("-L").arg(format!("dependency={}", d.display()));
    }
    cmd.arg("--extern")
        .arg(format!("mr_core={}", t.core.path.display()))
        .arg("--extern")
        .arg(format!("mr_parts={}", t.parts.path.display()))
        .arg("--out-dir")
        .arg(&dir)
        .arg(&src);
    let out = cmd.output();
    let _ = std::fs::remove_dir_all(&dir);
    let out = match out {
        Ok(o) => o,
        Err(e) => return vec![("crate".into(), e.to_string())],
    };
    if out.status.success() {
        return vec![];
    }
    let mut found: Vec<(String, String)> = vec![];
    let stderr = String::from_utf8_lossy(&out.stderr);
    for line in stderr.lines().filter(|l| l.contains("checked.rs:")) {
        // Short form: `PATH:LINE:COL: error[..]: message`.
        let line_of = line.split_once("checked.rs:").and_then(|(_, r)| r.split(':').next()?.parse::<usize>().ok());
        let name = match line_of.and_then(|l| at.iter().rposition(|&a| a <= l)) {
            Some(k) => units[k].0.clone(),
            None => "crate".into(),
        };
        match found.iter_mut().find(|(n, _)| *n == name) {
            Some((_, m)) => m.push_str(&format!("\n{line}")),
            None => found.push((name, line.to_string())),
        }
    }
    if found.is_empty() {
        found.push(("crate".into(), stderr.lines().take(10).collect::<Vec<_>>().join("\n")));
    }
    found
}
