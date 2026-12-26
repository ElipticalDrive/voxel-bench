//! Known answers: tiny inputs written by hand, as values of a component's input edge types,
//! with the outputs expected of it, derived by hand. A reference is trusted through them before
//! anything is scored against it ([`crate::check`]); a new node type's reference arrives with
//! its own. The node itself is run on them, alone, never a structure: made with its knobs at the
//! settings the answer states ([`Known::at`], the others at their defaults), each frame every
//! function called once in the dynamic form (those writing state first, otherwise in declared
//! order; a function over a grid over the whole grid its input states). A reference deciding
//! corner cases gives answers that tell each mode of each ([`trust_reference`]).
use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::{Component, Io, Knobs, Value};

/// One hand-checked case: frames run in order on one node.
pub struct Known {
    /// What the case exercises, for reports.
    pub name: &'static str,
    /// The settings it holds at: knobs of the component by their names, each with the mode it is
    /// in by its name (a case's free mode among them, [`crate::Case::any`]), or of a knob without
    /// modes the number; a knob not named is at its default.
    pub at: Vec<(&'static str, &'static str)>,
    /// The frames, run in this order on one node (state carries from frame to frame).
    pub frames: Vec<Frame>,
}

/// One frame of a case: a value per input (`None`: not connected) and per output what is
/// expected of it (`None`: not looked at in this frame).
pub struct Frame {
    /// The value of each input of the node, in its order: of a type of members, that of the one
    /// member it is read as, or its members' by their names ([`by_member`]).
    pub inputs: Vec<Option<Value>>,
    /// What is expected of each output of the node, in its order.
    pub expect: Vec<Option<Expect>>,
}

/// What an output must be.
pub enum Expect {
    /// For a stored type: this value, word for word in the type's stored form.
    Stored(Value),
    /// For any type: questions put to the value, with their answers; gives what differed (a
    /// type of open functions is known by what its functions answer; a type whose contract
    /// leaves something free, such as a set's order, asks only what it fixes).
    Asked(Questions),
}

/// Questions put to an output's value: what differed from their answers.
type Questions = Box<dyn Fn(&Value) -> Vec<String>>;

impl Expect {
    /// A value of a stored type.
    pub fn stored<T: Any + Send + Sync>(value: T) -> Expect {
        Expect::Stored(Box::new(value))
    }
    /// Questions put to a value of carried type `T`.
    pub fn asked<T: Any>(questions: impl Fn(&T) -> Vec<String> + 'static) -> Expect {
        Expect::Asked(Box::new(move |v| match v.downcast_ref::<T>() {
            Some(v) => questions(v),
            None => vec![format!("the output is not a {}", std::any::type_name::<T>())],
        }))
    }
}

/// An input's value in a frame.
pub fn given<T: Any + Send + Sync>(value: T) -> Option<Value> {
    Some(Box::new(value))
}

/// The members of an input's value, each by its name (`PART`, or `PART.PART` to any depth).
struct ByMember(Vec<(&'static str, Option<Value>)>);

/// An input's value in a frame, of a type of members of which the node reads several: each by
/// its name (`PART`, or `PART.PART` to any depth), as [`given`] or `None`, not connected. Of a
/// list input ([`crate::Port::list`](fn@crate::Port::list)): each member by its number (`0`, `1`;
/// of a type of members, `0.PART`).
pub fn by_member(members: Vec<(&'static str, Option<Value>)>) -> Option<Value> {
    given(ByMember(members))
}

/// For a component without known answers.
pub fn none() -> Vec<Known> {
    vec![]
}

/// The extent of the grid function `f` of `c` knows, stated from its inputs' values or from
/// `knobs`, its node's ([0, 0] when it states none or the input is not given).
fn extent(c: &Component, knobs: &Knobs, f: usize, inputs: &[Option<&Value>]) -> [u32; 2] {
    let words = |i: usize| Some((c.inputs.get(i)?.stored?.upload)(inputs.get(i).copied().flatten()?));
    c.functions[f].known_extent().and_then(|e| e.of(knobs, words)).unwrap_or([0, 0])
}

/// `c` with every port holding every part its type gives on demand ([`crate::Parts`]), and its
/// default knobs saying so: known answers state whole values, as a structure's output shows them.
///
/// A port of a type of members holds the members its node reads or gives, each holding every part in
/// turn, to any depth ([`crate::members`]); a value given for such a port holding one member is
/// that member's ([`spread`]).
fn whole_made(c: &Component) -> (Component, Knobs) {
    let all = |ports: &[crate::Port], list: &mut Vec<(&'static str, u32)>, named: &dyn Fn(&crate::Port, &str) -> bool| {
        let mut more = false;
        for p in ports {
            if let Some(parts) = &p.parts
                && !list.iter().any(|(n, _)| *n == p.name)
            {
                let held = parts.parts.iter().enumerate().filter(|(_, t)| !parts.members || named(p, t.name));
                list.push((p.name, held.fold(0, |bits, (k, _)| bits | 1 << k)));
                more = true;
            }
        }
        more
    };
    let mut held = crate::parts::Held::default();
    let mut decl = c.clone();
    let read = |outputs: &[crate::Port], p: &crate::Port, part: &str| crate::members::asked(outputs, p, part);
    let given = |p: &crate::Port, part: &str| {
        p.gives.is_empty() || !p.carries.is_empty() || p.gives.iter().any(|g| g.split('.').next() == Some(part))
    };
    while all(&decl.inputs, &mut held.inputs, &|p, part| read(&decl.outputs, p, part)) | all(&decl.outputs, &mut held.outputs, &given) {
        decl = crate::parts::declared(c.clone(), &held);
    }
    // Each knob needing recompilation the inputs' types state, their members' among them,
    // reaches the node at its value in the checks, as in a check's structure
    // ([`crate::InputKnob::checked`]).
    let knobs = Knobs::checked(&decl);
    for &(name, value) in &knobs.recompiling {
        if !held.knobs.iter().any(|(n, _)| *n == name) {
            held.knobs.push((name, value));
        }
    }
    let knobs = crate::parts::knobs(knobs, &decl, &held);
    // The node reads and gives a port standing as one member as that member's value, so the
    // port here has that member's stored form.
    for (ports, members) in [(&mut decl.inputs, &knobs.members_in), (&mut decl.outputs, &knobs.members_out)] {
        for (p, m) in crate::members::standing(members) {
            ports[p].stored = ports[m].stored;
        }
    }
    (decl, knobs)
}

/// `c` with the members of its lists that some of `sets`, values of its declared inputs, give by
/// their numbers ([`by_member`], [`crate::lists::with`]).
fn listed(c: &Component, sets: &[Vec<Option<&Value>>]) -> Component {
    crate::lists::with(c, |list| {
        let i = c.inputs.iter().position(|p| p.name == list);
        let given = sets.iter().filter_map(|s| (*s.get(i?)?)?.downcast_ref::<ByMember>());
        given.flat_map(|m| &m.0).filter_map(|(name, _)| name.split('.').next()?.parse().ok()).collect()
    })
}

/// The values `given` for the declared inputs of a component, as the inputs of `c` (made by
/// [`whole_made`]) take them: one given by its members ([`by_member`]) gives each its value, and
/// a port of members standing as one member has that member's; or the member `c` does not hold.
fn spread<'a>(c: &Component, knobs: &Knobs, given: &[Option<&'a Value>]) -> Result<Vec<Option<&'a Value>>, String> {
    let mut inputs: Vec<Option<&Value>> = (0..c.inputs.len()).map(|i| given.get(i).copied().flatten()).collect();
    for i in 0..given.len() {
        let Some(ByMember(members)) = inputs[i].and_then(|v| v.downcast_ref()) else { continue };
        inputs[i] = None;
        for (part, v) in members {
            let name = crate::members::name(c.inputs[i].name, part);
            let m = c.inputs.iter().position(|p| p.name == name);
            inputs[m.ok_or_else(|| format!("input `{}` holds no member `{part}`", c.inputs[i].name))?] = v.as_ref();
        }
    }
    for (i, m) in crate::members::standing(&knobs.members_in) {
        let v = inputs[i].or(inputs[m]);
        (inputs[i], inputs[m]) = (v, v);
    }
    Ok(inputs)
}

/// `c` with every port holding every part its type gives on demand: the component [`run`] and
/// [`call`] make nodes of (their values, stored forms and empty values are those of it).
pub fn whole(c: &Component) -> Component {
    whole_made(c).0
}

/// What a report calls `known`: its name and the settings it states.
fn named(known: &Known) -> String {
    let at: Vec<String> = known.at.iter().map(|(knob, word)| format!("{knob} {word}")).collect();
    if at.is_empty() { known.name.into() } else { format!("{} (at {})", known.name, at.join(", ")) }
}

/// `c` with its knobs' defaults at the settings `known` states ([`Known::at`]); refused where it
/// names a knob or a mode `c` does not declare.
fn set(c: &Component, known: &Known) -> Result<Component, String> {
    let mut c = c.clone();
    for &(knob, word) in &known.at {
        let refused = |why: String| format!("{}: stated at `{knob}` `{word}`: {why}", known.name);
        let free = c.cases.covers.iter().find(|d| d.knob == knob).and_then(|d| d.case.any);
        let Some(k) = c.knobs.iter_mut().find(|k| k.name == knob) else {
            return Err(refused(format!("the component declares no knob `{knob}`")));
        };
        let modes: Vec<crate::Mode> = k.modes.iter().copied().chain(free).collect();
        let value = match modes.iter().find(|m| m.name == word) {
            Some(m) => Ok(m.value),
            None if modes.is_empty() => word.parse().map_err(|_| format!("`{word}` is not a number, and knob `{knob}` has no modes")),
            None => Err(format!("knob `{knob}` has no such mode, only {}", modes.iter().map(|m| format!("`{}`", m.name)).collect::<Vec<_>>().join(", "))),
        };
        k.default = Some(k.rounded(value.map_err(refused)?));
    }
    Ok(c)
}

/// Runs one case on a node of `c` at the settings it states: what differed from the expected
/// outputs, or that the node failed, else nothing.
pub fn run(c: &Component, known: &Known) -> Result<(), String> {
    run_as_set(&set(c, known)?, known)
}

/// [`run`] on `c` with its knobs' defaults as they are, whatever `known` states.
fn run_as_set(c: &Component, known: &Known) -> Result<(), String> {
    let declared = (c.inputs.len(), c.outputs.len());
    // A frame may leave out the outputs giving another's truth ([`crate::Port::truth_of`](field@crate::Port::truth_of)):
    // its expectations are then of the others, in their order.
    let contract: Vec<usize> = (0..c.outputs.len()).filter(|&p| c.outputs[p].truth_of.is_none()).collect();
    let sets: Vec<Vec<Option<&Value>>> = known.frames.iter().map(|f| f.inputs.iter().map(Option::as_ref).collect()).collect();
    let (c, knobs) = &whole_made(&listed(c, &sets));
    let mut order: Vec<usize> = (0..c.functions.len()).collect();
    order.sort_by_key(|&f| !c.functions[f].writes_state());
    let mut node = catch_unwind(AssertUnwindSafe(|| (c.new)(knobs))).map_err(|p| format!("{}: making the node panicked: {}", named(known), said(&p)))?;
    for (k, frame) in known.frames.iter().enumerate() {
        let at = |what: String| format!("{}, frame {k}: {what}", named(known));
        let ports: Vec<usize> = if frame.expect.len() == contract.len() { contract.clone() } else { (0..declared.1).collect() };
        if frame.inputs.len() != declared.0 || frame.expect.len() != ports.len() {
            return Err(at(format!("{} inputs and {} outputs given, the node has {} and {}", frame.inputs.len(), frame.expect.len(), declared.0, declared.1)));
        }
        let inputs = spread(c, knobs, &sets[k]).map_err(at)?;
        let outputs = call_all((c, knobs), &mut *node, &order, &inputs).map_err(at)?;
        for (&p, expect) in ports.iter().zip(&frame.expect) {
            let Some(expect) = expect else { continue };
            let port = &c.outputs[p];
            let Some(got) = &outputs[p] else { return Err(at(format!("output `{}` was not written", port.name))) };
            let differ = match expect {
                Expect::Stored(want) => {
                    let Some(stored) = port.stored else { return Err(at(format!("output `{}` has no stored form: ask it", port.name))) };
                    let (a, b) = ((stored.upload)(got), (stored.upload)(want));
                    let (a, b) = (a.chunks(stored.words), b.chunks(stored.words));
                    let mut differ: Vec<String> = a.clone().zip(b.clone()).enumerate().filter(|(_, (x, y))| x != y).map(|(i, (x, y))| format!("element {i}: {x:?}, expected {y:?}")).collect();
                    if a.len() != b.len() {
                        differ.push(format!("{} elements, expected {}", a.len(), b.len()));
                    }
                    differ
                }
                Expect::Asked(questions) => catch_unwind(AssertUnwindSafe(|| questions(got))).map_err(|p| at(format!("asking `{}` panicked: {}", port.name, said(&p))))?,
            };
            if !differ.is_empty() {
                return Err(at(format!("output `{}`: {}", port.name, differ.join("; "))));
            }
        }
    }
    Ok(())
}

/// Each function of `c` (it and `knobs` as [`whole_made`] gives) called once on `node` in `order`,
/// on `inputs`: the outputs written.
fn call_all((c, knobs): (&Component, &Knobs), node: &mut dyn crate::DynNode, order: &[usize], inputs: &[Option<&Value>]) -> Result<Vec<Option<Value>>, String> {
    let mut outputs: Vec<Option<Value>> = (0..c.outputs.len()).map(|_| None).collect();
    for &f in order {
        let extent = extent(c, knobs, f, inputs);
        let stored_in = c.inputs.iter().map(|p| p.stored.as_ref()).collect();
        let stored_out = c.outputs.iter().map(|p| p.stored.as_ref()).collect();
        let mut io = Io { inputs: inputs.to_vec(), outputs: (0..c.outputs.len()).map(|_| None).collect(), extent, cells: crate::Cells::whole(extent), share: None, unread: vec![], keys_wanted: vec![], keys: vec![], open_calls: Default::default(), stored_in, stored_out, newer: &[] };
        catch_unwind(AssertUnwindSafe(|| node.call(f, &mut io))).map_err(|p| format!("`{}` panicked: {}", c.functions[f].name, said(&p)))?;
        for (p, v) in io.outputs.into_iter().enumerate() {
            if let Some(v) = v {
                if !c.functions[f].writes_output(p) {
                    return Err(format!("`{}` wrote output {p}, which it does not declare", c.functions[f].name));
                }
                if let Some(why) = c.outputs[p].refuses(&v) {
                    return Err(format!("`{}` {why}", c.functions[f].name));
                }
                outputs[p] = Some(v);
            }
        }
    }
    Ok(outputs)
}

/// A node of `c` (default knobs) called alone, outside any program, on values the caller
/// holds (an open function's handle among them, [`crate::Program::handle`]): every function
/// once, state writers first; the outputs written, or why it failed.
pub fn call(c: &Component, inputs: &[Option<&Value>]) -> Result<Vec<Option<Value>>, String> {
    if inputs.len() != c.inputs.len() {
        return Err(format!("{} inputs given, the node has {}", inputs.len(), c.inputs.len()));
    }
    let (c, knobs) = &whole_made(&listed(c, &[inputs.to_vec()]));
    let mut order: Vec<usize> = (0..c.functions.len()).collect();
    order.sort_by_key(|&f| !c.functions[f].writes_state());
    let mut node = catch_unwind(AssertUnwindSafe(|| (c.new)(knobs))).map_err(|p| format!("making the node panicked: {}", said(&p)))?;
    call_all((c, knobs), &mut *node, &order, &spread(c, knobs, inputs)?)
}

/// What the check of undeclared state reads ([`undeclared_state_reads`]) made of a component
/// it did not find reading its state unsaid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateReads {
    /// Every function it would compare declares reading the state ([`silent`]): nothing to run.
    Declared,
    /// Each function of [`silent`] ran from two starting states on equal reads, and nothing it
    /// gives differed.
    Compared {
        /// The runs compared, over every such function and set of reads.
        runs: usize,
    },
    /// It could not be compared: why.
    NotCovered(String),
}

/// The reads [`undeclared_state_reads`] runs `c` on: its known answers' inputs; none for a
/// component without inputs; empty for one with inputs and no known answers.
pub fn known_reads(c: &Component) -> Vec<Vec<Option<Value>>> {
    if c.inputs.is_empty() {
        return vec![vec![]];
    }
    let known = catch_unwind(AssertUnwindSafe(|| (c.known)())).unwrap_or_default();
    known.into_iter().flat_map(|k| k.frames.into_iter().map(|f| f.inputs)).collect()
}

/// The functions of `c` whose reads say they do not read its state, where it has one (a
/// function writes it): each writing it, and each pure one, which the system does not run
/// again while what it declares reading is unchanged.
pub fn silent(c: &Component) -> Vec<usize> {
    let has_state = c.functions.iter().any(|f| f.writes_state());
    (0..c.functions.len())
        .filter(|&f| has_state && (c.functions[f].writes_state() || c.functions[f].pure) && !c.functions[f].reads.contains(&crate::Read::State))
        .collect()
}

/// Frames run after the function on both nodes, every function once each, their outputs
/// compared: state the function leaves that only later calls read shows there.
const AFTER: usize = 2;

/// How a value of an output without a stored form (open functions) is seen as words: by calls
/// on generated arguments ([`crate::check::state_reads`]: a probe of its type); `None` where it
/// cannot be.
pub type Seen<'a> = &'a dyn Fn(&crate::Port, &Value) -> Option<Vec<u32>>;

/// Whether every function of `c` in [`silent`] reads no state, on `reads` (sets of its
/// inputs): each is run on equal reads from different starting states, and what it gives
/// compared: its stored outputs and its open ones as `seen` sees them. One writing its state is
/// run on a fresh node and one that ran it twice, also its state words where it takes words and
/// the outputs of [`AFTER`] frames more (every function once, state writers first), which show
/// native state any function reads; one not writing it on a fresh node and one whose state
/// writers ran twice. A function listing no native API of `lib` has no code the host could call:
/// it is passed over, never called. One that differs reads its state without saying so (`Err`). Not covered
/// where no run could be compared (no reads, every run failing, no code to call) or nothing of it can be (no
/// output seen, its state not words).
pub fn undeclared_state_reads(lib: &crate::Library, c: &Component, reads: &[Vec<Option<Value>>], seen: Seen) -> Result<StateReads, String> {
    let sets: Vec<Vec<Option<&Value>>> = reads.iter().map(|r| r.iter().map(Option::as_ref).collect()).collect();
    let (c, knobs) = &whole_made(&listed(c, &sets));
    let silent = silent(c);
    if silent.is_empty() {
        return Ok(StateReads::Declared);
    }
    let native = |f: &usize| c.functions[*f].apis.iter().any(|a| lib.apis().iter().any(|(n, d)| n == a && d.facts.native));
    let names = |fs: &[usize]| fs.iter().map(|&f| format!("`{}`", c.functions[f].name)).collect::<Vec<_>>().join(", ");
    let (silent, passed): (Vec<usize>, Vec<usize>) = silent.into_iter().partition(native);
    if silent.is_empty() {
        return Ok(StateReads::NotCovered(format!("{} declare no read of its state, and have code for no native API to run", names(&passed))));
    }
    if reads.is_empty() {
        return Ok(StateReads::NotCovered(format!("{} declare no read of its state, and no reads are given to run them on", names(&silent))));
    }
    let node = || catch_unwind(AssertUnwindSafe(|| (c.new)(knobs))).map_err(|p| format!("making the node panicked: {}", said(&p)));
    let mut every: Vec<usize> = (0..c.functions.len()).filter(native).collect();
    every.sort_by_key(|&f| !c.functions[f].writes_state());
    let writers: Vec<usize> = every.iter().copied().filter(|&f| c.functions[f].writes_state()).collect();
    let words = |o: &Option<Value>, p: usize| {
        let v = o.as_ref()?;
        match c.outputs[p].stored {
            Some(s) => Some((s.upload)(v)),
            None => catch_unwind(AssertUnwindSafe(|| seen(&c.outputs[p], v))).ok().flatten(),
        }
    };
    let compare = |a: &[Option<Value>], b: &[Option<Value>]| {
        let (mut any, mut differs) = (false, None);
        for p in 0..c.outputs.len() {
            let (x, y) = (words(&a[p], p), words(&b[p], p));
            any |= x.is_some() || y.is_some();
            if differs.is_none() && x != y {
                differs = Some(p);
            }
        }
        (any, differs)
    };
    let (mut runs, mut failed) = (0, None);
    for &f in &silent {
        let writes = c.functions[f].writes_state();
        let from = if writes { "run again on the same reads from another state" } else { "run on the same reads from another state" };
        let unsaid = |what: String| format!("`{}` reads its node's state without declaring Read::State: {from}, {what}", c.functions[f].name);
        for given in &sets {
            let inputs = match spread(c, knobs, given) {
                Ok(inputs) => inputs,
                Err(e) => {
                    failed = Some(e);
                    continue;
                }
            };
            let ran = (|| -> Result<_, String> {
                let (mut fresh, mut used) = (node()?, node()?);
                let before: &[usize] = if writes { &[f] } else { &writers };
                (0..2).try_for_each(|_| call_all((c, knobs), &mut *used, before, &inputs).map(drop))?;
                let first = (call_all((c, knobs), &mut *fresh, &[f], &inputs)?, call_all((c, knobs), &mut *used, &[f], &inputs)?);
                Ok((fresh, used, first))
            })();
            let (mut fresh, mut used, (a, b)) = match ran {
                Ok(r) => r,
                Err(e) => {
                    failed = Some(e);
                    continue;
                }
            };
            let (mut any, differs) = compare(&a, &b);
            if let Some(p) = differs {
                return Err(unsaid(format!("its output `{}` differs", c.outputs[p].name)));
            }
            if writes {
                let takes = fresh.takes_words() && used.takes_words();
                if takes && fresh.words() != used.words() {
                    return Err(unsaid("its state differs".into()));
                }
                for k in 0..AFTER {
                    let (Ok(a), Ok(b)) = (call_all((c, knobs), &mut *fresh, &every, &inputs), call_all((c, knobs), &mut *used, &every, &inputs)) else { break };
                    let (more, differs) = compare(&a, &b);
                    any |= more;
                    if let Some(p) = differs {
                        return Err(unsaid(format!("its output `{}` differs {} frame(s) later", c.outputs[p].name, k + 1)));
                    }
                    if takes && fresh.words() != used.words() {
                        return Err(unsaid(format!("its state differs {} frame(s) later", k + 1)));
                    }
                }
                any |= takes;
            }
            if !any {
                return Ok(StateReads::NotCovered(format!("`{}`: nothing it gives can be compared (no output seen as words, its state not words)", c.functions[f].name)));
            }
            runs += 1;
        }
    }
    if runs == 0 {
        return Ok(StateReads::NotCovered(format!("{}: no run on the reads given could be compared ({})", names(&silent), failed.unwrap_or_default())));
    }
    Ok(StateReads::Compared { runs })
}

/// Runs every known answer of `c`: how many passed, or why it is not trusted (it has none, one
/// failed or expects nothing, or two have one name and settings).
pub fn trust(c: &Component) -> Result<usize, String> {
    passed(c).map(|all| all.len())
}

/// The known answers of `c`, every one passed; or why it is not trusted ([`trust`]): one that
/// expects nothing and two of one name and settings are refused too.
fn passed(c: &Component) -> Result<Vec<Known>, String> {
    let all = catch_unwind(AssertUnwindSafe(|| (c.known)())).map_err(|p| format!("giving its known answers panicked: {}", said(&p)))?;
    if all.is_empty() {
        return Err("no known answers".into());
    }
    // Two slips that would count as an answer and prove nothing.
    for (k, known) in all.iter().enumerate() {
        if known.frames.iter().all(|f| f.expect.iter().all(Option::is_none)) {
            return Err(format!("{} expects nothing of any output", named(known)));
        }
        if all[..k].iter().any(|before| named(before) == named(known)) {
            return Err(format!("two known answers are `{}`: one stands twice, or a report cannot tell them apart", named(known)));
        }
    }
    for k in &all {
        run(c, k).map_err(|e| format!("known answer failed: {e}"))?;
    }
    Ok(all)
}

/// The fewest known answers a reference is trusted with: one answer can be planted in another's
/// place, so that a reference checking nothing of its inputs is caught.
pub const FEWEST: usize = 2;

/// [`trust`] for a reference, which something is scored against: it needs [`FEWEST`] known
/// answers at least, and one covering each mode of each corner case it covers
/// ([`crate::Cases::covers`]), else techniques stating that mode would be held to something
/// unproved. The one rule, for the check of every component as for the library's tests.
pub fn trust_reference(c: &Component) -> Result<usize, String> {
    let all = passed(c)?;
    let n = all.len();
    if n < FEWEST {
        return Err(format!("{n} known answer(s): a reference needs {FEWEST} at least, so that one planted in another's place is caught"));
    }
    for crate::Covers { case, knob } in &c.cases.covers {
        let Some(k) = c.knobs.iter().position(|k| k.name == *knob) else {
            return Err(format!("it covers case `{}` by `{knob}`, which is no knob of it", case.name));
        };
        let free = case.any.map(|a| a.value);
        let modes: Vec<crate::Mode> = c.knobs[k].modes.iter().copied().filter(|m| Some(m.value) != free).collect();
        for mode in &modes {
            if !covered(c, &all, k, *mode, &modes)? {
                let (case, mode) = (case.name, mode.name);
                return Err(match modes.len() {
                    1 => format!("case `{case}`, mode `{mode}`: no known answer states it (its only mode, so no answer can be shown to differ in another)"),
                    _ => format!("case `{case}`, mode `{mode}`: no known answer at it differs from what another mode of the case gives"),
                });
            }
        }
    }
    Ok(n)
}

/// Whether one of the answers `all` of `c` (each passed) covers `mode` of the corner case that is
/// its knob `k`: it holds at that mode, stated or the default, and its questions meet the case,
/// shown by running it in each other of `modes` until one fails it; one passing in every mode
/// asks nothing the case decides. Of a case with one mode nothing can be shown so: an answer
/// covers it by stating it.
///
/// A run per other mode of the case and answer, never of modes of several cases together.
fn covered(c: &Component, all: &[Known], k: usize, mode: crate::Mode, modes: &[crate::Mode]) -> Result<bool, String> {
    for known in all {
        let mut own = set(c, known)?;
        if own.knobs[k].default_value() != mode.value {
            continue;
        }
        let met = match modes.len() {
            1 => known.at.iter().any(|(knob, _)| *knob == c.knobs[k].name),
            _ => modes.iter().filter(|o| o.value != mode.value).any(|other| {
                own.knobs[k].default = Some(other.value);
                run_as_set(&own, known).is_err()
            }),
        };
        if met {
            return Ok(true);
        }
    }
    Ok(false)
}

fn said(p: &Box<dyn Any + Send>) -> String {
    p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_else(|| "a panic".into())
}
