//! The compiler: checks a graph against what its parts declare, orders every node's functions
//! from the facts they state, places them on back ends (an API on one of its kernel's devices),
//! fuses what the general rules allow, and runs the rest with every output stored.
//!
//! The order is the general rule: a function runs after the writers of what it reads (the
//! producers of its inputs; within a node, the functions writing the state it reads). A cycle
//! of such dependencies that no iterated edge breaks makes the graph invalid.
//!
//! Placement: a node's functions run on its back end. An open function runs where its caller
//! does, compiled into it, so its provider needs code for the caller's API; its state reaches
//! the caller through the node's own words ([`crate::DynNode::words`]) when the caller's API
//! holds words. A stored value read by another back end than wrote it crosses through its
//! type's stored form; Rust values need no crossing between native APIs.
//!
//! Control on the device: consecutive calls on one back end holding words run as one unit,
//! driven from its device. A count the device wrote (items emitted) is read there by the next
//! call, with no wait for the host; the checks (did an emission outgrow its room, does a state
//! need to grow) are made once at the unit's end, in one wait, and the unit runs again from the
//! state it started with when one fails. The host waits only at a unit's end and where a value
//! crosses to it.
//!
//! Fusion (on unless [`Options::fuse`] is off; every valid graph runs either way): a function
//! over a grid reading an input at its own index computes it in place, calling the writer
//! compiled in, when the writer is a pure function over the same grid (its extent stated by the
//! same shape from the same value) writing that one value and reading nothing but at its own
//! index or by calling, both run on the same one back end, and
//! its API states it can ([`ApiFacts::fuses`]). A fused value is still stored for every other
//! reader and output; a writer whose every read is fused is not run. The graph decides per
//! edge (`fuse`, `apart`, or the rule's choice), and [`Program::edges`] shows the outcome.
//!
//! Rounds: an edge marked `iterated` (carrying a set of emitted items) closes a cycle in the
//! frame. Its body (the functions on a path from a reader of the input it binds to the writer
//! of its value) runs as one block, repeated: the input takes its first value from its other
//! edge, then the value the round before wrote, until a round writes no items. Bodies sharing
//! a function are one block, repeated until none of its iterated edges carries items, each fed
//! input taking its own edge's value. An output of the block read after it holds every
//! round's value joined (emitted items one after the other, a unique scatter each index from
//! the round that wrote it, a nearest-wins scatter the nearest over all rounds, by the keys
//! its writer hands when asked, [`Bind::Keys`]); one value at its own index and state are the
//! last round's.
//!
//! Late edges: an edge marked `late` binds its input to a slot of its own, given at the start
//! of each frame the value its output (its source) held at the end of the frame before; the
//! input's readers do not wait for the source's writer, so a cycle it closes is valid and runs
//! once per frame. In the first frame the slot holds the empty value of its type (no items), and
//! a grid whose grid changed size since (its writer's extent now) holds a grid of empty
//! elements of the new size where it is read; both made through its stored form. A late edge
//! carrying open functions binds its input to a shadow of its source ([`Plan::shadow`]): the
//! same functions over the source's state as it stood at the end of the frame before (and so
//! for every node they call), the state given at each frame's start, copied only where it is
//! written in place before a caller runs; natively the source's own value of the frame before,
//! which holds the state it was made over. In the first frame it is the empty value its type
//! states ([`crate::Empty`]). A type with neither an empty value nor a stored form, or open
//! functions whose type states none, is a type mismatch on a late edge.
//!
//! Asynchronous edges: an edge marked `async` hands its input each value its producer (the
//! part of the graph joined to its source by other edges, run as a program of its own on a
//! thread of its own) finished, in one frame each, oldest first, and the empty value of its
//! type in a frame in which none arrived; the frame never waits for it. A producer takes
//! asynchronous edges as the frame does, one value a run of its program. The input must
//! declare it takes one. Open functions arrive as the state words of the nodes they are made
//! over, which the reading program makes again ([`arrived_shadows`]). See the `asynchronous`
//! module.
//!
//! Observed edges (`observe NAME` in the graph, or [`Program::observe`] on a running
//! program): the slot an observed edge's input reads (a late edge's own slot, an arriving
//! value, the last gate's; an iterated edge's source, joined after the rounds) is an output of
//! the program like an output node's, so it is stored even where its reader fuses it. An
//! observed open function is called each frame on a native engine its node runs on and its
//! callable value handed out ([`Program::handle`]); where its node runs only in an API holding
//! words, why not is said. An observed value knows the grid its writer wrote it over, past
//! gates, arrivals and late edges too. An edge a producer reads is observed by the producer's
//! program, each value it finished reaching the frame's caller as an asynchronous edge's does
//! (the value arrived this frame, else the empty value), never holding the producer.
//!
//! Every rule is stated over the facts of an API ([`ApiFacts`]); no device kind or API is named
//! here.
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::{
    asynchronous::{self, Arrival, Feed, Producer},
    gate,
    DynNode, Extent, Group, Io, Knobs, Library, Value,
    backend::{ApiFacts, Backend, Bind, Buf, Built, Calls, Plan, PlanNode},
    check::Stated,
    graph::{End, Graph},
    input::InputSet,
    model::{Access, Bound, Combine, Domain, Need, Out, Read, Write},
    renderer::Knob,
};

type Node = PlanNode;
/// A function of a node: (node, function).
type Call = (usize, usize);
/// The open functions whose callable value a native caller reads, with that caller's engine,
/// and per shadow the engines holding words code calling it runs on.
type Placed = (HashMap<Call, usize>, HashMap<usize, HashSet<usize>>);
/// A block run in rounds: its body and the iterated edges closing it (indices into the edges
/// given to `order`).
type Block = (HashSet<Call>, Vec<usize>);
/// The functions in the order they run, and each block run in rounds.
type Ordered = (Vec<Call>, Vec<Block>);

/// Why a graph cannot run, attached to the node or edge at fault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invalid {
    pub at: String,
    pub reason: String,
}

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}: {}", self.at, self.reason)
    }
}

/// A frame that failed (a crash in a node's call or in the system itself): where, and why.
/// Defined behaviour: the program lives on and keeps giving this failure for every later
/// frame, since its state may be half-written; compiling the graph again starts it anew (a
/// held renderer restarts: [`crate::Isolated::restart`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// Where it failed: the node the system was calling into, the calls running
    /// (`node.function`), or "the system".
    pub at: String,
    pub reason: String,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} failed: {}", self.at, self.reason)
    }
}

/// The message a panic carried.
/// A node's refusal of an input, carried out of the frame as a contained crash is (by
/// [`refuse`]), read there as `refused: REASON`.
struct Refusal(String);

/// For a node's native code (any form it runs in: the node's own calls, unfused, or fused into
/// a generated build): refuses an input outside what the node accepts, with `reason`, and
/// never returns. The frame fails as a crash does, naming the node the system was calling into
/// (or the calls running), with the reason `refused: REASON`, the very text a refusal marked
/// by code in an API holding words gives ([`crate::DynNode::refused`]); the program stays
/// failed. Nothing is printed: the panic hook is not run. A plain panic stays `panicked: ...`.
pub fn refuse(reason: impl Into<String>) -> ! {
    std::panic::resume_unwind(Box::new(Refusal(reason.into())))
}

pub(crate) fn panic_text(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_default()
}

/// A slot of the run's device configuration and the APIs (indices into the library's) that
/// can run on it.
struct DeviceSlot {
    name: &'static str,
    apis: Vec<usize>,
}

/// The run's device configuration: every device slot some API of the library reaches on this
/// host, and the host's own.
struct Devices {
    slots: Vec<DeviceSlot>,
    host: Option<usize>,
}

impl Devices {
    fn of(lib: &Library) -> Devices {
        let mut d = Devices {
            slots: vec![],
            host: None,
        };
        for (a, (_, api)) in lib.apis.iter().enumerate() {
            for reach in (api.reaches)() {
                let i = match d.slots.iter().position(|s| s.name == reach.device) {
                    Some(i) => i,
                    None => {
                        d.slots.push(DeviceSlot {
                            name: reach.device,
                            apis: vec![],
                        });
                        d.slots.len() - 1
                    }
                };
                d.slots[i].apis.push(a);
                if reach.host && d.host.is_none() {
                    d.host = Some(i);
                }
            }
        }
        d
    }
}

/// A back end opened for this program: an API on a device.
#[derive(Clone)]
pub(crate) struct Engine {
    device: &'static str,
    api: &'static str,
    facts: ApiFacts,
    backend: Arc<dyn Backend>,
}

impl Engine {
    /// `the API on the device`, for messages.
    fn on(&self) -> String {
        format!("`{}` on `{}`", self.api, self.device)
    }
}

/// All rows of a grid, whatever its height.
const ALL: [u32; 2] = [0, u32::MAX];

/// One output of a frame: the output node's name, its type ([`crate::input::type_name`]), its
/// value in its stored form and, when its writer wrote it over a grid, that grid's width and
/// height. The program outside decides how to show or save it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub name: String,
    pub ty: String,
    pub words: Vec<u32>,
    pub extent: Option<[u32; 2]>,
}

/// A slot's stored form on an engine: (engine, buffer, number of elements).
type Held = (usize, Buf, usize);

/// What a slot holds this frame: the Rust value, its stored form on back ends holding words
/// (with its number of elements), or both.
#[derive(Default)]
struct Slot {
    native: Option<Value>,
    held: Vec<Held>,
    /// The width and height of the grid its writer wrote it over, if it did.
    extent: Option<[u32; 2]>,
}

/// A node's state as words on one back end, and the version of its words they hold.
#[derive(Default)]
struct StateCopy {
    version: Option<u64>,
    /// Each binding's buffer and length in words.
    buffers: Vec<(Buf, usize)>,
    /// Buffers kept for a unit's next start copies (see [`Program::unit`]), with their length.
    spare: Vec<(Buf, usize)>,
}

/// Where a node's state lives. With an owner (a back end holding words where its
/// state-writing functions run), the owner's copy is the state: uploaded once, then replaced
/// only when it grows; a copy on another back end holding words follows it through the host.
/// Without, the node itself holds it and copies follow its words.
#[derive(Default)]
struct NodeState {
    owner: Option<usize>,
    copies: HashMap<usize, StateCopy>,
    /// With an owner: the owner's copy changed since the node last took its words back.
    stale: bool,
    /// With an owner: how many times its state-writing functions ran there (the version the
    /// copies on other back ends follow).
    changes: u64,
}

/// An edge marked `iterated`, while compiling: the input it binds (node, input) and the slot
/// it carries.
struct Iterated {
    at: String,
    input: (usize, usize),
    slot: usize,
}

/// Cycles closed by iterated edges and sharing functions, run in rounds: their body (functions
/// run as one block of the schedule), the inputs fed from the second round on, and the outputs
/// of the body read after it, with how each joins its rounds.
#[derive(Clone)]
struct Rounds {
    body: HashSet<(usize, usize)>,
    fed: Vec<Fed>,
    collect: Vec<(usize, Out)>,
}

/// A nearest-wins scatter's keys ([`Bind::Keys`]), handed by native code or held on an engine
/// (engine, buffer, words).
enum Keys {
    Handed(Vec<u32>),
    Held(usize, Buf, usize),
}

/// An input an iterated edge feeds: (node, input), its first value's slot and the slot fed.
#[derive(Clone, Copy)]
struct Fed {
    input: (usize, usize),
    first: usize,
    slot: usize,
    /// The slot whose value `first` is given before the first round ([`Plan::copies`]).
    copy: Option<usize>,
}

/// A graph ready to run: nodes made, functions ordered and placed, a slot for every output.
pub struct Program {
    plan: Plan,
    dynamic: Vec<Box<dyn DynNode>>,
    /// Per node, the engines its functions run on: one, or several sharing its calls (split).
    exec: Vec<Vec<usize>>,
    engines: Vec<Engine>,
    /// (node, function) in the order they run each frame.
    schedule: Vec<(usize, usize)>,
    /// The cycles run in rounds; their bodies are blocks of the schedule.
    rounds: Vec<Rounds>,
    /// The keys of the nearest-wins scatters the rounds join, by slot, as the last run of its
    /// writer handed them.
    keys: HashMap<usize, Keys>,
    /// Open functions whose callable value a native caller reads, with the caller's engine;
    /// the others are only compiled into callers.
    native_open: HashMap<(usize, usize), usize>,
    /// Per shadow ([`Plan::shadow`]), the engines holding words its open functions are
    /// compiled into callers on: its state is given there at each frame's start.
    shadow_engines: HashMap<usize, HashSet<usize>>,
    /// The (shadow, engine) whose state is given as a copy: its original's state lives there
    /// and is written before a caller runs. Elsewhere the original's words of the frame's
    /// start are the shadow's.
    shadow_copy: HashSet<(usize, usize)>,
    /// How many frames began.
    frames_run: u64,
    /// The slots of [`Plan::empty`] holding their type's empty value this frame.
    empty_now: HashSet<usize>,
    /// Open functions arriving from another program: where their words arrive, the slot they
    /// are read from and the nodes made again for them ([`arrived_shadows`]).
    arriving: Vec<Arriving>,
    /// Per node made again for arriving open functions, the slot of those functions.
    arrived_root: HashMap<usize, usize>,
    /// Functions of nodes made again with only some of their component's functions, or made
    /// without a feature, each with its index among the component's own (by which the node
    /// object is called).
    own_fn: HashMap<Call, usize>,
    /// What each output node supports and leaves out ([`crate::features`]).
    features: Vec<crate::features::Supported>,
    /// Open functions carried across gates ([`crossed_shadows`]).
    crossings: Vec<Crossed>,
    /// Per node made again for open functions that crossed (a gate, or from another program),
    /// the state words it was last given.
    given: HashMap<usize, Vec<Vec<u32>>>,
    /// Nodes made as their original ended the frame before whose words cross (a gate's, or
    /// handed to another program): given their original's words at each frame's start.
    kept: HashSet<usize>,
    slots: Vec<Slot>,
    /// Last frame's slots: memory a value of the same size may take again this frame when
    /// nothing else holds it (buffers, Rust values).
    last: Vec<Slot>,
    /// Per slot, the words it was last read back into on the host (memory kept).
    scratch: Vec<Vec<u32>>,
    /// Slots whose value the host reads (outputs, inputs of native calls): a unit writing one
    /// reads it back in the wait that checks the unit's end.
    host_reads: HashSet<usize>,
    /// The system's outputs: name, slot, how to show it.
    outputs: Vec<(String, usize)>,
    /// The system's nodes handing their one input on as their one output (gates).
    hands_on: HashSet<usize>,
    /// Observed edges carrying open functions: name, and the slot whose callable value is
    /// handed out, or why none can be.
    handles: Vec<(String, Result<usize, String>)>,
    /// The graph as given and the options it was compiled with, for compiling it anew
    /// ([`Program::observe`]); `None` for a producer's program.
    source: Option<(Graph, Options)>,
    built: HashMap<(usize, usize, usize), (Built, Vec<Bind>)>,
    states: Vec<NodeState>,
    /// Per slot written by emission in an API that cannot allocate while it runs, the room its
    /// buffer is given (in items): what the last call emitted, grown by readback when a call
    /// emits more.
    emit_room: HashMap<usize, usize>,
    /// How many times this frame waited for a device.
    waits: usize,
    /// Every edge of the graph, in its order, and how it came out.
    edges: Vec<EdgeShown>,
    /// Per shown edge, the index of the edge of the graph given it comes from (a node made once
    /// per way makes an edge once per copy of its reader), if it comes from one.
    edge_of: Vec<Option<usize>>,
    /// The fused form being built in the background, while the dynamic form runs.
    pending: Option<Pending>,
    /// Why the fused form could not be built (the dynamic form runs on).
    build_failures: Vec<Invalid>,
    /// Every build made for the program, in order, and what it cost.
    build_costs: Vec<BuildCost>,
    /// Counts knob changes, so a build begun before one is not swapped in.
    knob_changes: u64,
    /// Built code being compared with the dynamic form it replaces.
    checking: Option<Checking>,
    swap_checks: u32,
    checks: Vec<SwapCheck>,
    /// While checking: the state each compared state-writing function's node had before it
    /// ran this frame (or why it could not be copied).
    starts: HashMap<usize, Result<Vec<Vec<u32>>, String>>,
    /// The calls running now (node, function), so a crash names them.
    running: Vec<(usize, usize)>,
    /// The node the system is calling into now outside its functions (its words, growth),
    /// so a crash there names it.
    inside: Option<usize>,
    /// Why a frame failed; every later frame gives it again.
    failed: Option<Failure>,
    /// The parts of the graph producing values for asynchronous edges, each on a thread of
    /// its own, at any depth: owned by the program holding the frame.
    producers: Vec<Producer>,
    /// The producers whose values this program's arriving nodes hand on.
    feeds: Vec<Feed>,
    /// What the frame gives the producers reading it, and the slots of the outputs it gives.
    gives: Option<(asynchronous::Gives, Vec<(String, usize)>)>,
    /// The knobs set since compilation ([`Program::knobs_set`]).
    knobs_set: Vec<Knob>,
    /// The inputs set since compilation ([`Program::inputs_set`]).
    inputs_set: Vec<InputSet>,
    /// The library it was compiled with, for naming types.
    lib: Library,
}

/// A program dropped while its fused form is being built waits for the build: a build left
/// running past the program can still be using a device when the process ends and the
/// device's driver is torn down under it.
impl Drop for Program {
    fn drop(&mut self) {
        if let Some(p) = self.pending.take() {
            let _ = p.thread.join();
        }
    }
}

/// Built code being compared beside the dynamic form it replaces: the functions compared,
/// which form the frame runs, and the frames left to compare on.
struct Checking {
    functions: Vec<(usize, usize)>,
    shown: Shown,
    left: u32,
}

/// Which form a frame runs while built code is checked; the other runs beside it.
enum Shown {
    /// The dynamic form (built in the background): the built form `form`, with its builds
    /// `made`, runs beside and replaces it after the last frame checked.
    Dynamic { form: Form, made: Made },
    /// The built form (built before the first frame, or rebuilt for a knob change): the
    /// dynamic form runs beside, with `made` its builds on APIs that are not native.
    Built { made: Made },
}

/// How a built function's outputs compared with the dynamic form's, on the frames checked
/// where it replaced that form: when built in the background, when built before the first
/// frame, when rebuilt for a knob change.
#[derive(Clone, Debug, PartialEq)]
pub struct SwapCheck {
    /// `node.function`.
    pub function: String,
    /// Frames compared.
    pub frames: u32,
    /// The smallest share of elements equal in one frame, 0 to 1: of each output (grid
    /// elements, items) and, for a function writing state, of the state it wrote (words). `Err`: why it
    /// could not be compared.
    pub equal: Result<f64, String>,
}

/// One build made for the program (at compilation, in the background, for a knob change),
/// and what it cost.
#[derive(Clone, Debug, PartialEq)]
pub struct BuildCost {
    /// `node.function`.
    pub function: String,
    /// The API it was built in.
    pub api: &'static str,
    pub when: BuildWhen,
    /// The wall time the build took.
    pub seconds: f64,
    /// What making it took, as its back end says (compiled, found in a cache), or why it
    /// failed.
    pub how: Result<String, String>,
    /// The size of what it made, as its back end counts it, where it says.
    pub bytes: Option<u64>,
}

/// When a build was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildWhen {
    /// While the graph was compiled, before its first frame.
    Compile,
    /// In the background, while the dynamic form ran.
    Background,
    /// For a knob change, its code holding the knob's value.
    Knob,
}

impl std::fmt::Display for BuildCost {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let when = match self.when {
            BuildWhen::Compile => "at compilation",
            BuildWhen::Background => "in the background",
            BuildWhen::Knob => "for a knob change",
        };
        let how = match &self.how {
            Ok(how) => how.clone(),
            Err(why) => format!("failed: {}", why.lines().next().unwrap_or("")),
        };
        write!(f, "{} ({}, {when}): {:.3} s, {how}", self.function, self.api, self.seconds)
    }
}

/// Builds function `f` of node `n` on `backend` (of API `api`), timed.
fn build_timed(
    backend: &dyn Backend,
    api: &'static str,
    plan: &Plan,
    (n, f): (usize, usize),
    when: BuildWhen,
) -> (Result<(Built, Vec<Bind>), Invalid>, BuildCost) {
    let start = std::time::Instant::now();
    let made = backend.build(plan, n, f);
    let seconds = start.elapsed().as_secs_f64();
    let how = match &made {
        Ok((built, _)) => Ok(backend.build_note(built)),
        Err(e) => Err(e.reason.clone()),
    };
    let bytes = made.as_ref().ok().and_then(|(built, _)| backend.build_size(built));
    let cost = BuildCost {
        function: plan.name(n, f),
        api,
        when,
        seconds,
        how,
        bytes,
    };
    (made, cost)
}

/// What a frame runs: the reads fused, the functions in order, the slots the host reads.
struct Form {
    inline: HashSet<(usize, usize, usize)>,
    schedule: Vec<(usize, usize)>,
    host_reads: HashSet<usize>,
}

type Made = Vec<((usize, usize, usize), (Built, Vec<Bind>))>;

/// The share of elements (`per` words each) of `a` equal to `b`'s, over the longer.
fn equal_share(a: &[u32], b: &[u32], per: usize) -> f64 {
    let (x, y) = (a.chunks(per), b.chunks(per));
    let total = x.len().max(y.len()).max(1);
    x.zip(y).filter(|(p, q)| p == q).count() as f64 / total as f64
}

/// The fused form and the builds it waits for, made on a thread of their own.
struct Pending {
    form: Form,
    keys: Vec<(usize, usize, usize)>,
    knob_changes: u64,
    thread: std::thread::JoinHandle<Apart>,
}

/// What a build thread gives: its builds, or why some failed, and what each cost.
type Apart = (Result<Made, Vec<Invalid>>, Vec<BuildCost>);

/// Builds `keys` (node, function, engine) of `plan` on a thread of its own, with the back end
/// and API name of each engine.
fn build_apart(
    plan: Plan,
    backends: Vec<(Arc<dyn Backend>, &'static str)>,
    keys: Vec<(usize, usize, usize)>,
) -> std::thread::JoinHandle<Apart> {
    std::thread::spawn(move || {
        let (mut done, mut failed, mut costs) = (vec![], vec![], vec![]);
        for (n, f, e) in keys {
            let (backend, api) = &backends[e];
            let (made, cost) = build_timed(&**backend, api, &plan, (n, f), BuildWhen::Background);
            costs.push(cost);
            match made {
                Ok(b) => done.push(((n, f, e), b)),
                Err(err) => failed.push(err),
            }
        }
        (if failed.is_empty() { Ok(done) } else { Err(failed) }, costs)
    })
}

/// A count of items a unit's call wrote on the device, for the unit's later calls: the counter
/// (one word), the room it may not exceed, and which of the unit's emissions it is.
#[derive(Clone)]
struct Counted {
    counter: Buf,
    room: usize,
    emission: usize,
}

/// The extent of the grid function `f` writes output `port` over, if it does: its own grid
/// for one value at its own index, a scatter's grid.
fn grid_of(f: &crate::FnDecl, port: usize) -> Option<Extent> {
    f.writes.iter().find_map(|w| match (*w, f.domain) {
        (Write::Output { port: p, how: Out::One }, Domain::Grid(e)) if p == port => Some(e),
        (Write::Output { port: p, how: Out::Scatter(_, e) }, _) if p == port => Some(e),
        _ => None,
    })
}

fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid {
        at: at.to_string(),
        reason: reason.to_string(),
    }
}

/// How a graph is compiled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// Apply the fusion rules (on by default). Off, every function runs with its outputs
    /// stored, whatever the graph's edges ask: the dynamic form fused builds are checked
    /// against.
    pub fuse: bool,
    /// When fused code is built ([`Builds`]).
    pub builds: Builds,
    /// On how many frames built code is run beside the dynamic form it replaces and their
    /// outputs compared ([`Program::swap_checks`]): built in the background (before the swap),
    /// built before the first frame (from it), rebuilt for a knob change (from the next frame).
    /// 0: none, at no cost. A difference is shown, not refused.
    pub swap_checks: u32,
    /// Build for the machine the program runs on, with its own instruction set (on by
    /// default). Off, an API that chooses an instruction set builds for any machine of this
    /// one's architecture. Every valid graph runs either way.
    pub for_machine: bool,
    /// Make every gated in-frame edge asynchronous where its input takes asynchronous edges
    /// (off by default); the edge report says which edges it changed and which it could not.
    pub gates_async: bool,
}

/// When the code fusion asks for is built. Either way the outputs are those of the same graph;
/// only when the fused form starts running differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builds {
    /// In the background: the graph runs at once in its dynamic form (fusion's reads stored),
    /// and the fused form replaces it between two frames when every build is ready
    /// ([`Program::building`], [`Program::finish_builds`]). A build that fails leaves the
    /// dynamic form running, the failure shown ([`Program::build_failures`]).
    Background,
    /// Before [`Program::compile`] returns, which fails if a build does.
    Wait,
}

/// How an edge of the graph came out of compilation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EdgeHow {
    /// Its reader computes the value in place, calling the writer compiled in.
    Fused,
    /// Its value is stored and read; `.0` says why it is not fused.
    Stored(String),
    /// An open function, compiled into its caller (the caller's API compiles code together).
    CompiledIn,
    /// An open function, called through its value at run time (a native caller).
    Called,
    /// Marked `iterated`: stored, read in the next round of its cycle.
    Iterated,
    /// Marked `late`: stored, read in the next frame.
    Late,
    /// Marked `async`: each value its producer (on a thread of its own) finishes, read in one
    /// frame, at most `waiting` of them finished and not yet read (`None`: any number).
    Asynchronous { waiting: Option<u64> },
}

/// An edge of the graph (`from -> to`, as written) and how it came out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgeShown {
    pub edge: String,
    pub how: EdgeHow,
    /// The gates on it, each as its knobs say, in the order what crosses passes them.
    pub gates: Vec<String>,
    /// For a gated in-frame edge when [`Options::gates_async`] is on: made asynchronous, or
    /// why it could not be.
    pub forced: Option<Result<(), String>>,
    /// An asynchronous edge from the frame into a producer: when `waiting` values wait
    /// untaken, the frame's newest replaces the oldest, counted ([`Program::replaced`]).
    pub replaces: bool,
    /// Observed under this name ([`Program::observe`]).
    pub observed: Option<String>,
    /// Per optional function of its type its reader uses ([`crate::Use`]), how it is given.
    pub functions: Vec<FnGiven>,
    /// The parts of its type its value holds ([`crate::Parts`]), by name.
    pub parts: Vec<&'static str>,
}

/// How an optional function of an edge's type is given to its reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FnGiven {
    pub name: &'static str,
    pub how: Given,
}

/// Which code an optional function of an edge's type comes to, chosen at compile time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Given {
    /// The provider offers it: its own, and the reader's code using it.
    Own,
    /// The provider does not offer it: the reader's code without it.
    Without,
    /// The provider does not offer it and the reader requires it: the type's adapter, built
    /// from the type's other functions, which costs (slower than a provider's own).
    Adapter,
}

impl std::fmt::Display for FnGiven {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let name = self.name;
        match self.how {
            Given::Own => write!(f, "`{name}` offered: the provider's own, the reader's code using it"),
            Given::Without => write!(f, "`{name}` not offered: the reader's code without it"),
            Given::Adapter => write!(
                f,
                "`{name}` not offered, required: its type's adapter, from the type's other functions (slower than a provider's own)"
            ),
        }
    }
}

impl std::fmt::Display for EdgeShown {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.how_shown(f)?;
        if self.replaces {
            write!(f, "; {REPLACES}")?;
        }
        for g in &self.functions {
            write!(f, "; {g}")?;
        }
        if !self.parts.is_empty() {
            write!(f, "; holds {}", self.parts.join(", "))?;
        }
        for g in &self.gates {
            write!(f, "; through {g}")?;
        }
        match &self.forced {
            Some(Ok(())) => write!(f, "; made asynchronous by the option")?,
            Some(Err(why)) => write!(f, "; not made asynchronous: {why}")?,
            None => {}
        }
        match &self.observed {
            Some(name) => write!(f, "; observed as `{name}`"),
            None => Ok(()),
        }
    }
}

/// What an asynchronous edge from the frame into a producer does with values left untaken.
pub const REPLACES: &str =
    "from the frame: when `waiting` values wait untaken, its newest replaces the oldest, the number replaced counted";

impl EdgeShown {
    fn how_shown(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match &self.how {
            EdgeHow::Fused => write!(f, "{}: fused", self.edge),
            EdgeHow::Stored(why) => write!(f, "{}: stored ({why})", self.edge),
            EdgeHow::CompiledIn => write!(f, "{}: compiled into its caller", self.edge),
            EdgeHow::Called => write!(f, "{}: called at run time", self.edge),
            EdgeHow::Iterated => write!(f, "{}: iterated, read in the next round", self.edge),
            EdgeHow::Late => write!(f, "{}: late, read in the next frame", self.edge),
            EdgeHow::Asynchronous { waiting } => write!(
                f,
                "{}: asynchronous, each value read in the frame it arrives, waiting={}",
                self.edge,
                waiting.map_or("inf".into(), |n| n.to_string())
            ),
        }
    }
}

impl Default for Options {
    fn default() -> Options {
        Options {
            fuse: true,
            builds: Builds::Background,
            swap_checks: 1,
            for_machine: true,
            gates_async: false,
        }
    }
}

const OFF_ON: &[crate::Mode] = &[crate::Mode { value: 0.0, name: "off" }, crate::Mode { value: 1.0, name: "on" }];

/// An option as a knob.
#[derive(Clone, Debug)]
pub struct OptionDecl {
    /// What it is called where it is shown.
    pub words: &'static str,
    pub knob: crate::KnobDecl,
}

impl Options {
    /// Each option as a knob, for who shows and sets them by name ([`Options::get`],
    /// [`Options::with`]), with what it is called in words.
    pub const KNOBS: &'static [OptionDecl] = &[
        OptionDecl {
            words: "fuse",
            knob: crate::KnobDecl {
                name: "fuse",
                default: 1.0,
                doc: "apply the fusion rules; off, every function runs with its outputs stored, whatever the graph's edges ask",
                modes: OFF_ON,
            },
        },
        OptionDecl {
            words: "builds",
            knob: crate::KnobDecl {
                name: "builds",
                default: 0.0,
                doc: "when fused code is built: in the background (the dynamic form runs until it is ready), or before the first frame",
                modes: &[crate::Mode { value: 0.0, name: "background" }, crate::Mode { value: 1.0, name: "wait" }],
            },
        },
        OptionDecl {
            words: "swap checks",
            knob: crate::KnobDecl {
                name: "swap_checks",
                default: 1.0,
                doc: "on how many frames built code is run beside the dynamic form it replaces and their outputs compared; 0: none",
                modes: &[],
            },
        },
        OptionDecl {
            words: "for this machine",
            knob: crate::KnobDecl {
                name: "for_machine",
                default: 1.0,
                doc: "build for this machine, with its own instruction set; off, for any of its architecture",
                modes: OFF_ON,
            },
        },
        OptionDecl {
            words: "gates async",
            knob: crate::KnobDecl {
                name: "gates_async",
                default: 0.0,
                doc: "make every gated edge in the frame asynchronous where its input takes asynchronous edges",
                modes: OFF_ON,
            },
        },
    ];

    /// The option named `name` ([`Options::KNOBS`]).
    pub fn get(&self, name: &str) -> Option<f64> {
        Some(match name {
            "fuse" => self.fuse as u8 as f64,
            "builds" => (self.builds == Builds::Wait) as u8 as f64,
            "swap_checks" => self.swap_checks as f64,
            "for_machine" => self.for_machine as u8 as f64,
            "gates_async" => self.gates_async as u8 as f64,
            _ => return None,
        })
    }

    /// With the option named `name` set to `value`, or why it cannot be.
    pub fn with(self, name: &str, value: f64) -> Result<Options, String> {
        let names = || Options::KNOBS.iter().map(|k| k.knob.name).collect::<Vec<_>>().join(", ");
        let decl = Options::KNOBS.iter().map(|k| &k.knob).find(|k| k.name == name).ok_or_else(|| format!("no option `{name}` (there are: {})", names()))?;
        let one = |m: &crate::Mode| format!("{} ({})", m.value, m.name);
        if !decl.modes.is_empty() && !decl.modes.iter().any(|m| m.value == value) {
            return Err(format!("option `{name}` is {}, not {value}", decl.modes.iter().map(one).collect::<Vec<_>>().join(" or ")));
        }
        let on = value == 1.0;
        let mut to = self;
        match name {
            "fuse" => to.fuse = on,
            "builds" => to.builds = if on { Builds::Wait } else { Builds::Background },
            "for_machine" => to.for_machine = on,
            "gates_async" => to.gates_async = on,
            _ if value.fract() == 0.0 && (0.0..=u32::MAX as f64).contains(&value) => to.swap_checks = value as u32,
            _ => return Err(format!("option `{name}` is a whole number from 0, not {value}")),
        }
        Ok(to)
    }
}

impl Program {
    /// Checks `graph` and prepares it to run on the devices the library's APIs reach on this
    /// host, with the default [`Options`]. Every problem found is returned, each on the node or
    /// edge at fault.
    pub fn compile(graph: &Graph, lib: &Library) -> Result<Program, Vec<Invalid>> {
        Program::compile_with(graph, lib, Options::default())
    }

    /// [`Program::compile`] with `options`. A crash while compiling (in the compiler, or in a
    /// part it calls into) is returned as a problem of "the compiler"; the caller lives on.
    pub fn compile_with(
        graph: &Graph,
        lib: &Library,
        options: Options,
    ) -> Result<Program, Vec<Invalid>> {
        Program::compile_from(graph, lib, options, None)
    }

    /// [`Program::compile_with`]; given a running program of the same graph but for what is
    /// observed (`old`), the new one is compiled on its engines and takes over what runs:
    /// its node objects (their state), its slots (late values among them), its producers.
    fn compile_from(
        graph: &Graph,
        lib: &Library,
        options: Options,
        old: Option<&mut Program>,
    ) -> Result<Program, Vec<Invalid>> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let (featured, features, origins) = crate::features::apply_with_origins(graph, lib)?;
            let featured = crate::parts::apply(&featured, lib)?;
            let (expanded, inputs) = &crate::input::expand(&featured, lib)?;
            let gated = gate::expand(expanded, lib, options.gates_async, inputs)?;
            let said = |mut errors: Vec<Invalid>| {
                gated.rename(&mut errors);
                errors
            };
            // Compiled anew, the program goes on with the running one's producers' lines.
            let lines = old.as_ref().map_or_else(Default::default, |o| asynchronous::lines(&o.producers, o.gives.as_ref().map(|g| &g.0)));
            let mut split = asynchronous::split(&gated.graph, lib, &gated.gates, inputs, &lines).map_err(said)?;
            let reuse = old.as_ref().map_or(vec![], |o| o.engines.clone());
            let mut program =
                Program::compile_unguarded(&split.frame, lib, options, &split.arrivals, &gated.gates, inputs, &reuse)
                    .map_err(said)?;
            let gives = split.gives.take();
            let old_gives = match old {
                Some(old) => {
                    // Nothing changed where it cannot take over: then the queues an
                    // observation adds, each producer compiled anew on its thread, what the
                    // frame runs, and the queues no observation needs any more removed.
                    let map = program.mapping(old).map_err(|e| vec![invalid("the program", e)])?;
                    split.install();
                    split.remake(&mut old.producers).map_err(said)?;
                    program.take_over(old, &map);
                    split.prune();
                    program.gives.take()
                }
                None => {
                    program.producers = split.start(lib, options, &gated.gates, inputs).map_err(said)?;
                    None
                }
            };
            for p in &program.producers {
                program.edges.extend(p.edges.iter().cloned());
            }
            if let Some(gives) = gives {
                // Taken over, the old program's queues to its producers go on.
                let gives = old_gives.map_or(gives, |(g, _)| g);
                // The outputs it gives are no outputs of the graph.
                let names: HashSet<&String> = gives.names().collect();
                let (given, outputs) = program.outputs.drain(..).partition(|(n, _)| names.contains(n));
                program.outputs = outputs;
                let given: Vec<(String, usize)> = given;
                let from_frame: HashSet<String> = gated
                    .graph
                    .edges
                    .iter()
                    .filter(|e| {
                        e.asynchronous && gives.gives(&e.from.node) && program.producers.iter().any(|p| p.has(&e.to.node))
                    })
                    .map(|e| format!("{} -> {}", e.from, e.to))
                    .collect();
                for e in program.edges.iter_mut().filter(|e| from_frame.contains(&e.edge)) {
                    e.replaces = true;
                }
                program.gives = Some((gives, given));
            }
            gated.show(&mut program.edges);
            in_graph_order(&mut program.edges, expanded);
            program.edge_of = edge_origins(&program.edges, graph, &featured, &origins);
            program.source = Some((graph.clone(), options));
            program.features = features;
            Ok(program)
        }))
        .unwrap_or_else(|panic| {
            Err(vec![invalid("the compiler", format!("panicked: {}", panic_text(&*panic)))])
        })
    }

    /// Per node and per slot of this program, the same one of `old` (a program of the same
    /// graph but for what is observed, on the same engines), where it has one: nodes by id
    /// (the k-th of an id the k-th), an output's slot by its node and port, a late slot or a
    /// copy by the slot it carries. Refused where engines differ or a node of both has other
    /// outputs.
    fn mapping(&self, old: &Program) -> Result<Mapping, String> {
        if old.engines.len() != self.engines.len() {
            return Err("compiled anew, it has other engines than before".into());
        }
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let mut by_id: HashMap<(&str, usize), usize> = HashMap::new();
        for (m, node) in old.plan.nodes.iter().enumerate() {
            let k = seen.entry(&node.id).or_default();
            by_id.insert((&node.id, *k), m);
            *k += 1;
        }
        seen.clear();
        let mut nodes = vec![None; self.plan.nodes.len()];
        let mut slots = vec![None; self.slots.len()];
        for (n, node) in self.plan.nodes.iter().enumerate() {
            let k = seen.entry(&node.id).or_default();
            let m = by_id.get(&(node.id.as_str(), *k)).copied();
            *k += 1;
            let Some(m) = m else { continue };
            if old.plan.nodes[m].slots.len() != node.slots.len() {
                return Err(format!("compiled anew, node `{}` has other outputs than before", node.id));
            }
            nodes[n] = Some(m);
            for (&s, &o) in node.slots.iter().zip(&old.plan.nodes[m].slots) {
                slots[s] = Some(o);
            }
        }
        // Late slots and copies, by what they carry (late ones carrying late ones in turn).
        loop {
            let mut more = false;
            for carried in [(&self.plan.late, &old.plan.late), (&self.plan.copies, &old.plan.copies)] {
                for (&l, &from) in carried.0 {
                    let Some(o) = slots[from].filter(|_| slots[l].is_none()) else { continue };
                    if let Some((&ol, _)) = carried.1.iter().find(|&(_, &of)| of == o) {
                        slots[l] = Some(ol);
                        more = true;
                    }
                }
            }
            if !more {
                break;
            }
        }
        Ok(Mapping { nodes, slots })
    }

    /// Takes over what runs in `old` by `map` ([`Program::mapping`]): node objects, state
    /// copies, slots (late values among them), the words nodes made again were given,
    /// producers, knobs set, failure. A node or slot `old` has not starts as compiled.
    fn take_over(&mut self, old: &mut Program, map: &Mapping) {
        let mut dynamic: Vec<Option<Box<dyn DynNode>>> = std::mem::take(&mut old.dynamic).into_iter().map(Some).collect();
        let mut states: Vec<Option<NodeState>> = std::mem::take(&mut old.states).into_iter().map(Some).collect();
        let back: HashMap<usize, usize> = map.nodes.iter().enumerate().filter_map(|(n, m)| Some(((*m)?, n))).collect();
        for (n, m) in map.nodes.iter().enumerate() {
            let Some(m) = *m else { continue };
            if let Some(d) = dynamic[m].take() {
                self.dynamic[n] = d;
            }
            if let Some(st) = states[m].take() {
                self.states[n] = st;
            }
        }
        let slot_back: HashMap<usize, usize> = map.slots.iter().enumerate().filter_map(|(s, o)| Some(((*o)?, s))).collect();
        for (s, o) in map.slots.iter().enumerate() {
            let Some(o) = *o else { continue };
            self.slots[s] = std::mem::take(&mut old.slots[o]);
            self.last[s] = std::mem::take(&mut old.last[o]);
            self.scratch[s] = std::mem::take(&mut old.scratch[o]);
        }
        let slot = |o: &usize| slot_back.get(o).copied();
        self.emit_room = old.emit_room.iter().filter_map(|(o, &r)| Some((slot(o)?, r))).collect();
        self.empty_now = old.empty_now.iter().filter_map(slot).collect();
        self.given = std::mem::take(&mut old.given).into_iter().filter_map(|(m, w)| Some((*back.get(&m)?, w))).collect();
        self.kept = old.kept.iter().filter_map(|m| back.get(m).copied()).collect();
        self.producers = std::mem::take(&mut old.producers);
        self.knobs_set = std::mem::take(&mut old.knobs_set);
        self.inputs_set = std::mem::take(&mut old.inputs_set);
        self.failed = old.failed.take();
        self.gives = old.gives.take();
        self.frames_run = old.frames_run;
        let mut costs = std::mem::take(&mut old.build_costs);
        costs.append(&mut self.build_costs);
        self.build_costs = costs;
    }

    /// A producer's program compiled anew from its part `graph` (the same nodes, other
    /// observations) on its engines, taking over what runs; nothing changed where it cannot.
    pub(crate) fn remake(
        &mut self,
        graph: &Graph,
        lib: &Library,
        options: Options,
        arrivals: &[Arrival],
        gates: &[gate::Gate],
        inputs: &[crate::input::Input],
    ) -> Result<(), Vec<Invalid>> {
        let mut program = Program::compile_unguarded(graph, lib, options, arrivals, gates, inputs, &self.engines)?;
        let map = program.mapping(self).map_err(|e| vec![invalid("the producer's program", e)])?;
        program.take_over(self, &map);
        *self = program;
        Ok(())
    }

    /// Observes edge `edge` (`A.x -> B.y`, as the graph names it) under `name`, or, given
    /// `None`, observes it no longer: the program is compiled anew where that changes what it
    /// stores (a fused value is then also written for the observer), on the same engines, and
    /// takes over what runs (node objects and their state, slots, late values, producers,
    /// knobs set, input values; a producer reading the edge compiled anew on its thread and
    /// taking over its own), so frames go on as before. Refused, nothing changed, where
    /// the graph has no such edge or the observation cannot be (as in the graph's text).
    pub fn observe(&mut self, edge: &str, name: Option<&str>) -> Result<(), String> {
        let Some((mut graph, options)) = self.source.clone() else {
            return Err("a producer's program is observed through the program holding the frame".into());
        };
        let e = graph
            .edges
            .iter_mut()
            .find(|e| format!("{} -> {}", e.from, e.to) == edge)
            .ok_or(format!("no edge `{edge}`"))?;
        e.observe = name.map(str::to_string);
        // The knobs as set since: the nodes made anew take the values the old ones run with.
        for (node, knob, value) in &self.knobs_set {
            if let Some(n) = graph.nodes.iter_mut().find(|n| n.id == *node) {
                n.knobs.retain(|(k, _)| k != knob);
                n.knobs.push((knob.clone(), *value));
            }
        }
        let lib = self.lib.clone();
        let program = Program::compile_from(&graph, &lib, options, Some(self)).map_err(|errors| {
            errors.iter().map(|e| format!("{}: {}", e.at, e.reason)).collect::<Vec<_>>().join("; ")
        })?;
        let mut program = program;
        // The graph as given keeps the observation, not the knobs.
        if let Some((g, _)) = &mut program.source {
            *g = self.source.take().expect("checked").0;
            g.edges.iter_mut().find(|e| format!("{} -> {}", e.from, e.to) == edge).expect("found").observe =
                name.map(str::to_string);
        }
        *self = program;
        Ok(())
    }

    /// The callable value of the open function observed as `name` in the last frame (the
    /// edge type's Rust value, as its native readers get it), or why there is none: no such
    /// observation, no frame yet, or the facts of where the function runs.
    pub fn handle(&self, name: &str) -> Result<&Value, String> {
        let (_, slot) = self
            .handles
            .iter()
            .find(|(n, _)| n == name)
            .ok_or(format!("no observed open function `{name}`"))?;
        let slot = *slot.as_ref().map_err(Clone::clone)?;
        match &self.slots[slot].native {
            Some(v) => Ok(v),
            None if self.empty_now.contains(&slot) => {
                Err(format!("`{name}`: nothing arrived from its producer this frame, and its type states no empty value"))
            }
            None => Err(format!("`{name}` has no value before a frame")),
        }
    }

    /// The observed open functions: name, and whether a handle is handed out or why not.
    pub fn handles(&self) -> Vec<(String, Result<(), String>)> {
        self.handles.iter().map(|(n, h)| (n.clone(), h.as_ref().map(|_| ()).map_err(Clone::clone))).collect()
    }

    pub(crate) fn compile_unguarded(
        graph: &Graph,
        lib: &Library,
        options: Options,
        arrivals: &[Arrival],
        gates: &[gate::Gate],
        inputs: &[crate::input::Input],
        reuse: &[Engine],
    ) -> Result<Program, Vec<Invalid>> {
        let devices = Devices::of(lib);
        let mut errors = vec![];
        let device_names = || {
            devices
                .slots
                .iter()
                .map(|d| d.name)
                .collect::<Vec<_>>()
                .join(", ")
        };
        // Kernels by name, with their devices; the default kernel has no name.
        let mut kernels: HashMap<Option<&str>, Vec<usize>> = HashMap::new();
        kernels.insert(None, devices.host.into_iter().collect());
        for (name, list) in &graph.kernels {
            let mut ds = vec![];
            for d in list {
                match devices.slots.iter().position(|s| s.name == d) {
                    Some(i) if !ds.contains(&i) => ds.push(i),
                    Some(_) => errors.push(invalid(name, format!("device `{d}` given twice"))),
                    None => errors.push(invalid(
                        name,
                        format!(
                            "no device `{d}` in this run (there are: {})",
                            device_names()
                        ),
                    )),
                }
            }
            if kernels.insert(Some(name), ds).is_some() {
                errors.push(invalid(name, "a second kernel with this name"));
            }
        }
        let mut nodes: Vec<Node> = vec![];
        let mut dynamic = vec![];
        // Per node, whether its component made it (its node object chooses code by what its
        // inputs offer, so it is made again once they are known).
        let mut made = vec![];
        let mut exec = vec![];
        let mut engines: Vec<Engine> = reuse.to_vec();
        let mut slot_count = 0;
        let mut feature_own: Vec<(Call, usize)> = vec![];
        for spec in &graph.nodes {
            if nodes.iter().any(|n| n.id == spec.id) {
                errors.push(invalid(&spec.id, "a second node with this id"));
                continue;
            }
            let arrival = arrivals.iter().find(|a| a.node == spec.id);
            let gate = gates.iter().find(|g| g.node == spec.id);
            let input = inputs.iter().find(|i| i.node == spec.id);
            let Some(decl) = arrival
                .map(|a| a.component(lib))
                .or_else(|| gate.map(|g| g.component(lib)))
                .or_else(|| input.map(|i| i.component(lib)))
                .or_else(|| crate::parts::component(lib, graph, spec))
            else {
                errors.push(invalid(
                    &spec.id,
                    format!("no component `{}` in the library", spec.component),
                ));
                continue;
            };
            if let Err(e) = check_declaration(&decl, lib) {
                errors.push(invalid(
                    &spec.id,
                    format!(
                        "component `{}` declares itself wrongly: {e}",
                        spec.component
                    ),
                ));
                continue;
            }
            // As made without the features traced off for it: its node object is called by
            // its component's own function indices.
            let (decl, own) = crate::features::strip(decl, &graph.without(&spec.id));
            feature_own.extend(own.iter().enumerate().filter(|&(f, &k)| f != k).map(|(f, &k)| ((nodes.len(), f), k)));
            let Some(kernel) = kernels.get(&spec.kernel.as_deref()) else {
                errors.push(invalid(
                    &spec.id,
                    format!("no kernel `{}`", spec.kernel.as_deref().unwrap_or_default()),
                ));
                continue;
            };
            let chosen = match choose(lib, &devices, kernel, spec, &decl) {
                Ok(c) => c,
                Err(e) => {
                    errors.push(invalid(&spec.id, e));
                    continue;
                }
            };
            if chosen.len() > 1
                && let Err(e) = splits(&decl)
            {
                errors.push(invalid(&spec.id, e));
                continue;
            }
            let mut parts = vec![];
            for (device, api) in chosen {
                let (device, (api_name, api)) = (devices.slots[device].name, &lib.apis[api]);
                match engines
                    .iter()
                    .position(|e| e.device == device && e.api == *api_name)
                {
                    Some(e) => parts.push(e),
                    None => match (api.open)(device) {
                        Ok(backend) => {
                            engines.push(Engine {
                                device,
                                api: api_name,
                                facts: api.facts,
                                backend: Arc::from(backend),
                            });
                            parts.push(engines.len() - 1);
                        }
                        Err(err) => errors.push(invalid(
                            device,
                            format!("cannot be opened for `{api_name}`: {err}"),
                        )),
                    },
                }
            }
            if !errors.is_empty() {
                continue;
            }
            let mut knobs = crate::parts::knobs(
                Knobs {
                    values: decl.knobs.iter().map(|k| (k.name, k.default)).collect(),
                    without: graph.without(&spec.id),
                    ..Knobs::default()
                },
                &decl,
                &graph.held(&spec.id),
            );
            for (name, value) in &spec.knobs {
                match knobs.values.iter_mut().find(|(n, _)| n == name) {
                    Some(k) => k.1 = *value,
                    None => errors.push(invalid(
                        &spec.id,
                        format!("`{}` has no knob `{name}`", spec.component),
                    )),
                }
            }
            // As the declaration: an input node a producer reads arrives here as its values.
            dynamic.push(match (arrival, input, gate) {
                (Some(a), _, _) => a.receiver(),
                (_, Some(i), _) => i.giver(),
                (_, _, Some(g)) => match g.crossing() {
                    Ok(node) => node,
                    Err(e) => {
                        errors.push(invalid(&spec.id, e));
                        continue;
                    }
                },
                _ => (decl.new)(&knobs),
            });
            made.push(input.is_none() && arrival.is_none() && gate.is_none());
            exec.push(parts);
            let slots = (slot_count..slot_count + decl.outputs.len()).collect();
            slot_count += decl.outputs.len();
            let bound = vec![None; decl.inputs.len()];
            nodes.push(Node {
                id: spec.id.clone(),
                decl,
                knobs,
                bound,
                slots,
            });
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        // Edges marked `iterated`, bound apart from the rest (see `Iterated`).
        let mut iterated: Vec<Iterated> = vec![];
        // Inputs bound by edges marked `late`, each with its source's slot (a stored value) or
        // its source (an open one): bound once every edge is.
        let mut late_stored: Vec<((usize, usize), LateOf)> = vec![];
        let mut late_open: Vec<((usize, usize), (usize, usize))> = vec![];
        // Per edge of the graph, the input it binds (node, input), once bound.
        let mut ends: Vec<Option<(usize, usize)>> = vec![None; graph.edges.len()];
        for (k, edge) in graph.edges.iter().enumerate() {
            let at = format!("{} -> {}", edge.from, edge.to);
            let declared = edge.declared_knobs();
            for (name, _) in &edge.knobs {
                if !declared.iter().any(|k| k.name == name) {
                    let has: Vec<_> = declared.iter().map(|k| k.name).collect();
                    errors.push(invalid(&at, format!(
                        "the edge has no knob `{name}` (its timing, {}, declares {})",
                        edge.timing(),
                        if has.is_empty() { "none".to_string() } else { has.join(", ") }
                    )));
                }
            }
            let (from, to) = match (
                find(&nodes, &edge.from, true),
                find(&nodes, &edge.to, false),
            ) {
                (Ok(f), Ok(t)) => (f, t),
                (f, t) => {
                    errors.extend([f.err(), t.err()].into_iter().flatten());
                    continue;
                }
            };
            let (out, inp) = (
                &nodes[from.0].decl.outputs[from.1],
                &nodes[to.0].decl.inputs[to.1],
            );
            if out.ty != inp.ty {
                errors.push(invalid(
                    &at,
                    format!(
                        "mismatched types: {} carries {}, {} takes {}",
                        edge.from, crate::input::type_name(lib, out), edge.to, crate::input::type_name(lib, inp)
                    ),
                ));
            } else if edge.iterated {
                if iterated.iter().any(|it: &Iterated| it.input == to) {
                    errors.push(invalid(&at, format!("{} already has an iterated edge", edge.to)));
                } else {
                    iterated.push(Iterated {
                        at,
                        input: to,
                        slot: nodes[from.0].slots[from.1],
                    });
                    ends[k] = Some(to);
                }
            } else if nodes[to.0].bound[to.1].is_some() {
                errors.push(invalid(&at, format!("{} is already bound", edge.to)));
            } else if edge.late
                || (edge.asynchronous && !arrivals.iter().any(|a| a.node == edge.from.node))
            {
                let open = nodes[from.0].decl.functions.iter().any(|f| {
                    f.writes.contains(&Write::Output { port: from.1, how: Out::Callable })
                });
                if let Some(reason) = carried_late(lib, out, open) {
                    errors.push(invalid(&at, format!("mismatched types: {} carries {reason}", edge.from)));
                }
                // Bound once every edge is: an open value to the node of the source's state as
                // it ended the frame before, a stored one to a slot of its own.
                if open {
                    late_open.push((to, from));
                } else {
                    late_stored.push((to, LateOf::Slot(nodes[from.0].slots[from.1])));
                }
                nodes[to.0].bound[to.1] = Some(usize::MAX);
                ends[k] = Some(to);
            } else {
                nodes[to.0].bound[to.1] = Some(nodes[from.0].slots[from.1]);
                ends[k] = Some(to);
            }
        }
        for it in &iterated {
            let (n, i) = it.input;
            if nodes[n].bound[i].is_none() {
                errors.push(invalid(
                    &it.at,
                    format!(
                        "{}.{} has no value for the first round: bind it by an edge that is not iterated too",
                        nodes[n].id, nodes[n].decl.inputs[i].name
                    ),
                ));
            }
        }
        for n in &nodes {
            errors.extend(missing_inputs(n));
        }
        // Per node made again for what arrives, late or across a gate, its original (itself
        // where it is given words); per slot that may hold its type's empty value, the node of
        // that value. What arrived first: open functions crossing a gate may call it; then the
        // gates, making the late edges' nodes their open functions call; then the other late
        // edges'.
        let (mut shadow, mut empty) = (HashMap::new(), HashMap::new());
        let arriving = arrived_shadows(&mut nodes, &mut exec, &mut dynamic, &mut slot_count, arrivals, lib, &mut shadow, &mut empty)
            .unwrap_or_else(|e| {
                errors.extend(e);
                vec![]
            });
        let arrived_own: HashMap<Call, usize> = arriving.iter().flat_map(|a| a.own.iter().copied()).collect();
        let (mut late_of, mut late_done) = (HashMap::new(), vec![false; late_open.len()]);
        let (crossings, crossed_own, crossed_root) = crossed_shadows(
            &mut nodes,
            &mut exec,
            &mut dynamic,
            &mut slot_count,
            gates,
            arrivals,
            &mut late_open,
            &mut late_done,
            &mut late_stored,
            &mut late_of,
            &mut empty,
            &arrived_own,
            lib,
        )
        .unwrap_or_else(|e| {
            errors.extend(e);
            Default::default()
        });
        let rest: Vec<usize> = (0..late_open.len()).filter(|&l| !late_done[l]).collect();
        if let Err(e) = shadows_in_order(
            &mut nodes,
            &mut exec,
            &mut dynamic,
            &mut slot_count,
            &mut late_stored,
            (&late_open, &mut late_done, &rest),
            lib,
            &mut late_of,
            &mut empty,
        ) {
            errors.extend(e);
        }
        shadow.extend(late_of.iter().map(|(&o, &s)| (s, o)));
        for c in &crossings {
            shadow.extend(c.shadows.iter().map(|&s| (s, s)));
        }
        // The nodes the system made for late and asynchronous edges and gates are made by
        // their components too.
        made.resize(nodes.len(), true);
        // Slots of edges marked `late`, after every output's, each with its source's slot (an
        // output's, or another late input's once that has its own).
        let mut late: HashMap<usize, usize> = HashMap::new();
        let mut todo = late_stored.clone();
        while !todo.is_empty() {
            let before = todo.len();
            let mut k = 0;
            while k < todo.len() {
                let ((n, i), of) = todo[k];
                let source = match of {
                    LateOf::Slot(s) => s,
                    LateOf::Input(m, j) => match nodes[m].bound[j].filter(|s| late.contains_key(s)) {
                        Some(s) => s,
                        None => {
                            k += 1;
                            continue;
                        }
                    },
                };
                let slot = slot_count + late.len();
                late.insert(slot, source);
                nodes[n].bound[i] = Some(slot);
                todo.remove(k);
            }
            // One carrying an input an error left unbound binds nothing.
            if todo.len() == before {
                break;
            }
        }
        let mut ports: Vec<crate::Port> = nodes
            .iter()
            .flat_map(|n| n.decl.outputs.iter().cloned())
            .collect();
        let mut writer = writers(&nodes);
        let mut lates: Vec<(usize, usize)> = late.iter().map(|(&l, &s)| (l, s)).collect();
        lates.sort();
        for &(l, source) in &lates {
            ports.push(ports[source].clone());
            writer.insert(l, writer[&source]);
        }
        let mut slot_count = slot_count + late.len();
        // A fed input whose node reads its first value's slot on another input too: a slot of
        // its own, given that value before the first round.
        let mut copies: HashMap<usize, usize> = HashMap::new();
        for it in &iterated {
            let (n, i) = it.input;
            let Some(first) = nodes[n].bound[i].filter(|&s| s < slot_count) else { continue };
            if nodes[n].bound.iter().enumerate().any(|(j, b)| j != i && *b == Some(first)) {
                copies.insert(slot_count, first);
                ports.push(ports[first].clone());
                writer.insert(slot_count, writer[&first]);
                nodes[n].bound[i] = Some(slot_count);
                slot_count += 1;
            }
        }
        // What each input's provider offers of its type's optional functions; a node object
        // made again with it chooses its code (never while running); a reader requiring a
        // function its provider lacks gets the type's adapter, or is refused without one.
        for n in 0..nodes.len() {
            let mut offered = vec![];
            for (i, inp) in nodes[n].decl.inputs.iter().enumerate() {
                // A late edge left unbound by an error found already binds nothing.
                let Some(slot) = nodes[n].bound[i].filter(|&s| s < ports.len()) else { continue };
                let given = &ports[slot].offers;
                offered.extend(given.iter().map(|&name| (i, name)));
                for &(name, how) in &inp.uses {
                    let adapter = inp.type_fn_named(name).is_some_and(|f| !f.adapter.is_empty());
                    if how == crate::Use::Requires && !given.contains(&name) && !adapter {
                        errors.push(invalid(
                            &nodes[n].id,
                            format!(
                                "requires `{name}` of {}.{}, which its provider does not offer and its type has no adapter for",
                                nodes[n].id, inp.name
                            ),
                        ));
                    }
                }
            }
            if !offered.is_empty() {
                nodes[n].knobs.offered = offered;
                if made[n] {
                    dynamic[n] = (nodes[n].decl.new)(&nodes[n].knobs);
                }
            }
        }

        let mut outputs = vec![];
        for (name, e) in &graph.outputs {
            match find(&nodes, e, true) {
                Ok((n, p)) => {
                    let port = &nodes[n].decl.outputs[p];
                    if port.stored.is_none() {
                        errors.push(invalid(e, format!("mismatched types: output `{name}` carries {}, which has no stored form", crate::input::type_name(lib, port))));
                    }
                    outputs.push((name.clone(), nodes[n].slots[p]));
                    for &x in &exec[n] {
                        let engine = &engines[x];
                        if !engine.facts.native && port.stored.is_none() {
                            errors.push(invalid(
                                e,
                                format!(
                                    "output `{name}` is in {} and {} has no stored form to bring it back",
                                    engine.on(),
                                    crate::input::type_name(lib, port)
                                ),
                            ));
                        }
                    }
                }
                Err(err) => errors.push(err),
            }
        }
        // Observed edges: the value their input takes, handed out as an output node's is (an
        // iterated edge's: its source's, joined after the rounds); an open one as a handle.
        let mut open_observed: Vec<(String, (usize, usize), usize)> = vec![];
        for (k, edge) in graph.edges.iter().enumerate() {
            let (Some(name), Some(to)) = (&edge.observe, ends[k]) else {
                continue;
            };
            let at = format!("{} -> {}", edge.from, edge.to);
            if graph.outputs.iter().any(|(n, _)| n == name)
                || graph.edges[..k].iter().any(|e| e.observe.as_ref() == Some(name))
            {
                errors.push(invalid(&at, format!("observed as `{name}`, a name another output has")));
                continue;
            }
            let Ok((n, p)) = find(&nodes, &edge.from, true) else {
                continue;
            };
            // Open functions that crossed a gate: those of the nodes made again past it.
            let (n, p) = crossed_root.get(&n).copied().unwrap_or((n, p));
            let slot = match iterated.iter().find(|it| it.input == to) {
                Some(it) if edge.iterated => it.slot,
                _ => nodes[to.0].bound[to.1].expect("a bound edge"),
            };
            let port = &nodes[n].decl.outputs[p];
            let open = nodes[n].decl.functions.iter().any(|f| f.writes.contains(&Write::Output { port: p, how: Out::Callable }));
            if open {
                open_observed.push((name.clone(), (n, p), slot));
            } else if port.stored.is_none() {
                errors.push(invalid(&at, format!(
                    "observed, and it carries {}, which has no stored form to hand out",
                    crate::input::type_name(lib, port)
                )));
            } else {
                outputs.push((name.clone(), slot));
            }
        }
        // Open functions observed where a producer reads them: those of the nodes made again
        // for what arrived, read from their first node's output.
        for a in arriving.iter().filter(|a| a.observed.is_some()) {
            let first = a.shadows[0];
            let p = nodes[first].slots.iter().position(|&s| s == a.root).expect("the first node's output");
            open_observed.push((a.observed.clone().expect("filtered"), (first, p), a.root));
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        let plan_gates: HashSet<usize> =
            nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| gates.iter().any(|g| g.node == n.id) && !arrivals.iter().any(|a| a.node == n.id))
            .map(|(i, _)| i)
            .collect();
        let mut plan = Plan {
            nodes,
            writer,
            late,
            copies,
            ports,
            shadow,
            empty,
            inline: HashSet::new(),
            for_machine: options.for_machine,
            caches: lib.apis.iter().map(|(_, api)| api.cache).collect(),
        };
        let states: Vec<NodeState> = plan
            .nodes
            .iter()
            .enumerate()
            .map(|(n, node)| NodeState {
                // A node writing state is never split: its one engine.
                owner: (!engines[exec[n][0]].facts.native
                    && node.decl.functions.iter().any(|f| f.writes_state()))
                .then_some(exec[n][0]),
                copies: HashMap::new(),
                stale: false,
                changes: 0,
            })
            .collect();
        let (mut native_open, mut shadow_engines) = place(&plan, &engines, &exec, &states, &dynamic, &mut errors);
        // A shadow of a node made again for what crossed or arrived, or of another shadow,
        // takes its words on the engines it is called on: that node is given them there too
        // (along a chain of shadows, each).
        loop {
            let mut grew = false;
            for (s, es) in shadow_engines.clone() {
                let o = plan.shadow[&s];
                if o != s && plan.shadow.contains_key(&o) {
                    let to = shadow_engines.entry(o).or_default();
                    let before = to.len();
                    to.extend(es);
                    grew |= to.len() > before;
                }
            }
            if !grew {
                break;
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let handles = handles(&plan, &engines, &exec, &states, &dynamic, &mut native_open, open_observed);
        // A gate carrying open functions runs after the nodes they are made over are written,
        // and what it carries is given to the nodes made again past it before they are called.
        let mut given_after: Vec<(Call, Call)> = vec![];
        for c in &crossings {
            given_after.push(((c.gate, 0), plan.writer[&c.source]));
            for &s in c.shadows.iter().chain(&c.carried) {
                given_after.extend((0..plan.nodes[s].decl.functions.len()).map(|f| ((s, f), (c.gate, 0))));
            }
            // The stored values read cross as they are this frame (a late one: as it was).
            for &(m, i) in &c.values {
                if let Some(slot) = plan.nodes[m].bound[i].filter(|s| !plan.late.contains_key(s))
                    && let Some(&w) = plan.writer.get(&slot)
                {
                    given_after.push(((c.gate, 0), w));
                }
            }
        }
        let (mut schedule, blocks) = order(&plan, &iterated, &given_after)?;
        let rounds = rounds_of(lib, &plan, &iterated, blocks, &outputs)?;
        let marks: HashMap<(usize, usize), bool> = graph
            .edges
            .iter()
            .zip(&ends)
            .filter_map(|(e, end)| Some(((*end)?, e.fuse?)))
            .collect();
        let (inline, why) = fusions(&plan, &engines, &exec, &marks, options.fuse);
        let edges = edge_report(&plan, &engines, &exec, graph, &ends, &inline, &why);
        for (e, shown) in graph.edges.iter().zip(&edges) {
            match (&shown.how, e.fuse) {
                (EdgeHow::Stored(reason), Some(true)) if options.fuse => {
                    errors.push(invalid(&shown.edge, format!("marked `fuse`, and it cannot be: {reason}")))
                }
                (EdgeHow::CompiledIn | EdgeHow::Called, Some(_)) => errors.push(invalid(
                    &shown.edge,
                    "marked `fuse` or `apart`, and it carries an open function, which always runs where its caller runs",
                )),
                _ => {}
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        // The dynamic form: every function run, every output stored.
        let full = schedule.clone();
        let shadow_copy = shadow_copies(&plan, &full, &rounds, &states, &shadow_engines);
        if options.fuse {
            plan.inline = inline.clone();
            let needed = needed(&plan, outputs.iter().map(|o| o.1));
            plan.inline = HashSet::new();
            let fused: HashSet<usize> = inline
                .iter()
                .map(|&(n, _, i)| plan.nodes[n].bound[i].expect("a fused read is bound"))
                .collect();
            // A writer whose every read was fused is not run (the rule made it pure, writing
            // that one output).
            schedule.retain(|&(n, f)| {
                let decl = &plan.nodes[n].decl.functions[f];
                let slots: Vec<usize> = (0..plan.nodes[n].slots.len())
                    .filter(|&p| decl.writes_output(p))
                    .map(|p| plan.nodes[n].slots[p])
                    .collect();
                !(slots.iter().any(|s| fused.contains(s))
                    && slots.iter().all(|s| !needed.contains(s)))
            });
        }
        // What a function needs built on engine `e`: code of an API that is not native, or of
        // one that is, for a function with fused reads.
        let wants = |inline: &HashSet<(usize, usize, usize)>, n: usize, f: usize, e: usize| {
            let fused = inline.iter().any(|&(m, g, _)| (m, g) == (n, f));
            (!engines[e].facts.native || fused)
                && plan.nodes[n].decl.functions[f].domain != Domain::Open
        };
        let keys = |inline: &HashSet<(usize, usize, usize)>,
                    schedule: &[(usize, usize)]|
         -> Vec<(usize, usize, usize)> {
            schedule
                .iter()
                .flat_map(|&(n, f)| exec[n].iter().map(move |&e| (n, f, e)))
                .filter(|&(n, f, e)| wants(inline, n, f, e))
                .collect()
        };
        let reads = |schedule: &[(usize, usize)]| {
            host_reads(&plan, &exec, &engines, schedule, &native_open, &outputs, &rounds)
        };
        let fused_keys: Vec<(usize, usize, usize)> = keys(&inline, &schedule)
            .into_iter()
            .filter(|&(n, f, _)| inline.iter().any(|&(m, g, _)| (m, g) == (n, f)))
            .collect();
        let later = options.builds == Builds::Background && !fused_keys.is_empty();
        let (now, form, pending) = if later {
            // Run at once in the dynamic form; the fused one is built apart.
            let form = Form {
                inline: inline.clone(),
                host_reads: reads(&schedule),
                schedule,
            };
            let pending = (form, fused_keys.clone());
            (
                keys(&HashSet::new(), &full),
                Form {
                    inline: HashSet::new(),
                    host_reads: reads(&full),
                    schedule: full,
                },
                Some(pending),
            )
        } else {
            let inline = if options.fuse { inline } else { HashSet::new() };
            (
                keys(&inline, &schedule),
                Form {
                    host_reads: reads(&schedule),
                    inline,
                    schedule,
                },
                None,
            )
        };
        plan.inline = form.inline.clone();
        let mut built = HashMap::new();
        let mut build_costs = vec![];
        for (n, f, e) in now {
            let engine = &engines[e];
            let (made, cost) =
                build_timed(&*engine.backend, engine.api, &plan, (n, f), BuildWhen::Compile);
            build_costs.push(cost);
            match made {
                Ok(b) => {
                    built.insert((n, f, e), b);
                }
                Err(e) => errors.push(e),
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let mut program = Program {
            plan,
            dynamic,
            exec,
            engines,
            schedule: form.schedule,
            rounds,
            keys: HashMap::new(),
            native_open,
            shadow_engines,
            shadow_copy,
            frames_run: 0,
            empty_now: HashSet::new(),
            own_fn: arriving.iter().flat_map(|a| a.own.iter().copied()).chain(crossed_own).chain(feature_own).collect(),
            crossings,
            given: HashMap::new(),
            kept: HashSet::new(),
            arrived_root: arriving.iter().flat_map(|a| a.shadows.iter().map(move |&s| (s, a.root))).collect(),
            arriving,
            slots: (0..slot_count).map(|_| Slot::default()).collect(),
            last: (0..slot_count).map(|_| Slot::default()).collect(),
            scratch: vec![vec![]; slot_count],
            host_reads: form.host_reads,
            outputs,
            hands_on: plan_gates,
            handles,
            source: None,
            features: vec![],
            edge_of: vec![],
            built,
            states,
            emit_room: HashMap::new(),
            waits: 0,
            edges,
            pending: None,
            build_failures: vec![],
            build_costs,
            knob_changes: 0,
            checking: None,
            swap_checks: options.swap_checks,
            checks: vec![],
            starts: HashMap::new(),
            running: vec![],
            inside: None,
            failed: None,
            producers: vec![],
            feeds: asynchronous::feeds(arrivals),
            gives: None,
            knobs_set: vec![],
            inputs_set: vec![],
            lib: lib.clone(),
        };
        if let Some((form, keys)) = pending {
            program.build_later(form, keys);
        } else if program.swap_checks > 0 {
            let mut functions: Vec<(usize, usize)> = fused_keys.iter().map(|&(n, f, _)| (n, f)).collect();
            functions.sort();
            functions.dedup();
            program.check_beside(functions, BuildWhen::Compile);
        }
        Ok(program)
    }

    /// Starts building `keys` for `form` apart, with the knobs as they are now.
    fn build_later(&mut self, form: Form, keys: Vec<(usize, usize, usize)>) {
        let plan = Plan {
            nodes: self.plan.nodes.clone(),
            writer: self.plan.writer.clone(),
            late: self.plan.late.clone(),
            copies: self.plan.copies.clone(),
            ports: self.plan.ports.clone(),
            shadow: self.plan.shadow.clone(),
            empty: self.plan.empty.clone(),
            inline: form.inline.clone(),
            for_machine: self.plan.for_machine,
            caches: self.plan.caches.clone(),
        };
        let backends = self.engines.iter().map(|e| (e.backend.clone(), e.api)).collect();
        let thread = build_apart(plan, backends, keys.clone());
        self.pending = Some(Pending {
            form,
            keys,
            knob_changes: self.knob_changes,
            thread,
        });
    }

    /// Swaps in the fused form if its builds are done (or, with `wait`, once they are). A
    /// build begun before a knob changed is begun again.
    fn take_builds(&mut self, wait: bool) {
        while let Some(p) = self.pending.take_if(|p| wait || p.thread.is_finished()) {
            let (made, costs) = p.thread.join().unwrap_or_else(|panic| {
                let why = format!("panicked: {}", panic_text(&*panic));
                (Err(vec![invalid("the fused build", why)]), vec![])
            });
            self.build_costs.extend(costs);
            if p.knob_changes != self.knob_changes {
                self.build_later(p.form, p.keys);
                continue;
            }
            match made {
                Ok(made) if self.swap_checks > 0 => {
                    self.checks.clear();
                    let mut functions: Vec<(usize, usize)> = made.iter().map(|&((n, f, _), _)| (n, f)).collect();
                    functions.sort();
                    functions.dedup();
                    self.checking = Some(Checking {
                        functions,
                        shown: Shown::Dynamic { form: p.form, made },
                        left: self.swap_checks,
                    });
                }
                Ok(made) => self.swap(p.form, made),
                Err(failed) => self.build_failures = failed,
            }
        }
    }

    /// Runs the fused form from now on.
    fn swap(&mut self, form: Form, made: Made) {
        self.built.extend(made);
        self.plan.inline = form.inline;
        self.schedule = form.schedule;
        self.host_reads = form.host_reads;
    }

    /// Starts comparing `functions`, built code the frame runs, with the dynamic form beside
    /// it for the next frames checked: builds the dynamic form of each (its fused writers and
    /// itself, reads apart) on the APIs that are not native. One whose dynamic form does not
    /// build is shown as not compared, and why.
    fn check_beside(&mut self, functions: Vec<(usize, usize)>, when: BuildWhen) {
        self.checks.clear();
        let inline = std::mem::take(&mut self.plan.inline);
        let mut made: Made = vec![];
        let mut compared = vec![];
        for (n, f) in functions {
            let mut why = None;
            for (m, g) in self.beside(n, f, &inline) {
                for e in self.exec[m].clone() {
                    if self.engines[e].facts.native || made.iter().any(|(k, _)| *k == (m, g, e)) {
                        continue;
                    }
                    let engine = &self.engines[e];
                    let (b, cost) = build_timed(&*engine.backend, engine.api, &self.plan, (m, g), when);
                    self.build_costs.push(cost);
                    match b {
                        Ok(b) => made.push(((m, g, e), b)),
                        Err(err) => why = Some(format!("its dynamic form did not build: {err}")),
                    }
                }
            }
            match why {
                Some(why) => self.checks.push(SwapCheck { function: self.plan.name(n, f), frames: 0, equal: Err(why) }),
                None => compared.push((n, f)),
            }
        }
        self.plan.inline = inline;
        if !compared.is_empty() {
            self.checking = Some(Checking { functions: compared, shown: Shown::Built { made }, left: self.swap_checks });
        }
    }

    /// The dynamic form of function `f` of node `n` under the fused reads `inline`: the
    /// writers its reads fuse (and theirs), then itself, each before what reads it.
    fn beside(&self, n: usize, f: usize, inline: &HashSet<(usize, usize, usize)>) -> Vec<(usize, usize)> {
        let mut reads: Vec<(usize, usize, usize)> = inline.iter().copied().collect();
        reads.sort();
        let mut order = vec![];
        let mut visit = vec![(n, f, false)];
        while let Some((m, g, done)) = visit.pop() {
            if order.contains(&(m, g)) {
                continue;
            }
            if done {
                order.push((m, g));
                continue;
            }
            visit.push((m, g, true));
            for &(a, b, i) in &reads {
                if (a, b) == (m, g) {
                    let slot = self.plan.nodes[a].bound[i].expect("a fused read is bound");
                    let (w, h) = self.plan.writer[&slot];
                    visit.push((w, h, false));
                }
            }
        }
        order
    }

    /// While checking: keeps the state of each node a compared function of `calls` writes, as
    /// it is before they run, once a frame.
    fn keep_starts(&mut self, calls: &[(usize, usize)]) {
        let Some(c) = &self.checking else {
            return;
        };
        let nodes: Vec<usize> = calls
            .iter()
            .filter(|&&(n, f)| c.functions.contains(&(n, f)) && self.plan.nodes[n].decl.functions[f].writes_state())
            .map(|&(n, _)| n)
            .collect();
        for n in nodes {
            if !self.starts.contains_key(&n) {
                let words = self.state_words(n);
                self.starts.insert(n, words);
            }
        }
    }

    /// Node `n`'s state as words: its owner's copy, or its node object's words when it takes
    /// them back; else why it cannot be copied.
    fn state_words(&mut self, n: usize) -> Result<Vec<Vec<u32>>, String> {
        match self.states[n].owner {
            Some(o) => {
                self.state_on(o, n);
                let buffers = self.states[n].copies[&o].buffers.clone();
                Ok(buffers.iter().map(|(b, w)| self.download(o, b, *w)).collect())
            }
            None if self.dynamic[n].takes_words() => {
                self.inside = Some(n);
                let words = self.dynamic[n].words();
                self.inside = None;
                Ok(words)
            }
            None => Err(format!(
                "its state is held in the node object of `{}`, which takes no words, so it cannot be copied",
                self.plan.nodes[n].id
            )),
        }
    }

    /// Makes node `n`'s state `words` (as [`Program::state_words`] gave them).
    fn set_state(&mut self, n: usize, words: Vec<Vec<u32>>) {
        match self.states[n].owner {
            Some(o) => {
                let backend = &self.engines[o].backend;
                let buffers = words.iter().map(|w| (backend.upload(w), w.len())).collect();
                self.states[n].copies.entry(o).or_default().buffers = buffers;
                self.states[n].stale = true;
                self.states[n].changes += 1;
            }
            None => {
                self.inside = Some(n);
                self.dynamic[n].take_words(words);
                self.inside = None;
            }
        }
    }

    /// After a frame while built code is checked: runs each compared function's other form
    /// beside the one the frame ran, on that frame's values and from the state the function
    /// started with, and compares their outputs and written state; the frame's own are put
    /// back. When the last frame to check is done, the built form replaces the dynamic one if
    /// that ran.
    fn check_built(&mut self) {
        let Some(mut c) = self.checking.take() else {
            return;
        };
        let dynamic = matches!(c.shown, Shown::Built { .. });
        let list = match &mut c.shown {
            Shown::Dynamic { made, .. } | Shown::Built { made } => made,
        };
        let mut made: HashMap<(usize, usize, usize), (Built, Vec<Bind>)> = std::mem::take(list).into_iter().collect();
        for &(n, f) in &c.functions {
            let name = self.plan.name(n, f);
            let k = match self.checks.iter().position(|x| x.function == name) {
                Some(k) => k,
                None => {
                    self.checks.push(SwapCheck { function: name, frames: 0, equal: Ok(1.0) });
                    self.checks.len() - 1
                }
            };
            let got = self.compare_beside(n, f, dynamic, &mut made);
            let x = &mut self.checks[k];
            match got {
                Ok(share) => {
                    x.frames += 1;
                    if let Ok(min) = &mut x.equal {
                        *min = min.min(share);
                    }
                }
                Err(why) => x.equal = Err(why),
            }
        }
        *list = made.into_iter().collect();
        self.starts.clear();
        c.left -= 1;
        if c.left > 0 {
            self.checking = Some(c);
        } else if let Shown::Dynamic { form, made } = c.shown {
            self.swap(form, made);
        }
    }

    /// Runs function `f` of node `n` again in its other form (the dynamic form if `dynamic`,
    /// else the built one), with `made` its builds swapped in, and gives the smallest share of
    /// elements equal to the frame's; or why it cannot be compared.
    fn compare_beside(
        &mut self,
        n: usize,
        f: usize,
        dynamic: bool,
        made: &mut HashMap<(usize, usize, usize), (Built, Vec<Bind>)>,
    ) -> Result<f64, String> {
        if self.rounds.iter().any(|r| r.body.contains(&(n, f))) {
            return Err("runs in the rounds of an iterated edge, of which only the last round's values remain".into());
        }
        let run = if dynamic { self.beside(n, f, &self.plan.inline) } else { vec![(n, f)] };
        if let Some(&(m, g)) =
            run.iter().find(|&&(m, g)| (m, g) != (n, f) && self.plan.nodes[m].decl.functions[g].writes_state())
        {
            return Err(format!("its fused writer {} writes state", self.plan.name(m, g)));
        }
        let outs_of = |p: &Program, m: usize, g: usize| -> Vec<usize> {
            (0..p.plan.nodes[m].slots.len())
                .filter(|&q| p.plan.nodes[m].decl.functions[g].writes_output(q))
                .map(|q| p.plan.nodes[m].slots[q])
                .collect()
        };
        let outs = outs_of(self, n, f);
        if let Some(&slot) = outs.iter().find(|&&s| self.plan.ports[s].stored.is_none()) {
            return Err(format!("output slot {slot} has no stored form to compare"));
        }
        let state = self.plan.nodes[n].decl.functions[f].writes_state();
        let start = match (state, self.starts.get(&n)) {
            (false, _) => None,
            (true, Some(Ok(words))) => Some(words.clone()),
            (true, Some(Err(why))) => return Err(why.clone()),
            (true, None) => return Err("it did not run this frame".into()),
        };
        let shown: Vec<Vec<u32>> = outs.iter().map(|&s| self.words_of(s)).collect();
        let shown_state = match start {
            Some(_) => Some(self.state_words(n)?),
            None => None,
        };
        let mut touched: Vec<usize> = run.iter().flat_map(|&(m, g)| outs_of(self, m, g)).collect();
        touched.sort();
        touched.dedup();
        let kept: Vec<Slot> = touched.iter().map(|&s| std::mem::take(&mut self.slots[s])).collect();
        if let Some(words) = start {
            self.set_state(n, words);
        }
        let keys: Vec<(usize, usize, usize)> =
            run.iter().flat_map(|&(m, g)| self.exec[m].iter().map(move |&e| (m, g, e))).collect();
        let old: Vec<_> = keys
            .iter()
            .map(|k| match made.remove(k) {
                Some(b) => self.built.insert(*k, b),
                None => self.built.remove(k),
            })
            .collect();
        for &(m, g) in &run {
            // A fused function runs on one back end (the fusion rule), as its writers do.
            let e = self.exec[m][0];
            self.running = vec![(m, g)];
            self.run_on(m, g, e, ALL);
        }
        self.running.clear();
        for (k, old) in keys.iter().zip(old) {
            if let Some(b) = self.built.remove(k) {
                made.insert(*k, b);
            }
            if let Some(old) = old {
                self.built.insert(*k, old);
            }
        }
        let mut share = 1.0f64;
        for (j, &s) in outs.iter().enumerate() {
            let other = self.words_of(s);
            let per = self.plan.ports[s].stored.expect("checked").words.max(1);
            share = share.min(equal_share(&other, &shown[j], per));
        }
        if let Some(words) = shown_state {
            let other = self.state_words(n)?;
            for (a, b) in other.iter().zip(&words) {
                share = share.min(equal_share(a, b, 1));
            }
            if other.len() != words.len() {
                share = 0.0;
            }
            self.set_state(n, words);
        }
        for (&s, slot) in touched.iter().zip(kept) {
            self.slots[s] = slot;
        }
        Ok(share)
    }

    /// Slot `slot`'s value this frame in its stored form (read back from a device if held
    /// there only).
    fn words_of(&mut self, slot: usize) -> Vec<u32> {
        let stored = self.plan.ports[slot].stored.expect("a stored form");
        if let Some(v) = &self.slots[slot].native {
            return (stored.upload)(v);
        }
        let (e, buf, count) = self.slots[slot]
            .held
            .first()
            .cloned()
            .expect("the slot was written");
        self.download(e, &buf, count * stored.words)
    }

    /// How the fused functions compared with the dynamic form before the swap (empty when no
    /// check was made, or not yet).
    pub fn swap_checks(&self) -> &[SwapCheck] {
        &self.checks
    }

    /// The functions (`node.function`) whose fused form is still being built, or checked
    /// before it replaces the dynamic form (which runs meanwhile); none: no build is under way.
    pub fn building(&self) -> Vec<String> {
        let mut functions: Vec<(usize, usize)> = match (&self.pending, &self.checking) {
            (Some(p), _) => p.keys.iter().map(|&(n, f, _)| (n, f)).collect(),
            (None, Some(Checking { functions, shown: Shown::Dynamic { .. }, .. })) => functions.clone(),
            _ => vec![],
        };
        functions.sort();
        functions.dedup();
        functions.into_iter().map(|(n, f)| self.plan.name(n, f)).collect()
    }

    /// Waits for the fused form's builds; it runs from the next frame, or after the frames
    /// that check it ([`Options::swap_checks`]). Does nothing if none is being built.
    pub fn finish_builds(&mut self) {
        self.take_builds(true);
    }

    /// Why the fused form could not be built, if it could not; the dynamic form runs on.
    pub fn build_failures(&self) -> &[Invalid] {
        &self.build_failures
    }

    /// Every build made for the program so far (at compilation, in the background, for knob
    /// changes; failed ones too), in order, with what each cost. A background build shows
    /// once it is taken in, between frames or by [`Program::finish_builds`].
    pub fn builds(&self) -> &[BuildCost] {
        &self.build_costs
    }

    /// The names of the devices the program opened back ends on, where a device has a name of
    /// its own ([`Backend::device_name`]), each once, in the order opened.
    pub fn device_names(&self) -> Vec<String> {
        let mut names: Vec<String> = vec![];
        for e in &self.engines {
            let name = e.backend.device_name();
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// Where each node runs: its id and its engines (`API on DEVICE`, several when split).
    pub fn placement(&self) -> Vec<(String, Vec<String>)> {
        self.plan
            .nodes
            .iter()
            .zip(&self.exec)
            .map(|(n, e)| (n.id.clone(), e.iter().map(|&e| format!("{} on {}", self.engines[e].api, self.engines[e].device)).collect()))
            .collect()
    }

    /// The modes its nodes keep of corner cases, as each states them where it is placed
    /// ([`crate::check::stated`]); those its producers run too.
    pub fn stated(&self) -> Vec<Stated> {
        let mut out: Vec<Stated> = vec![];
        for (n, node) in self.plan.nodes.iter().enumerate() {
            // A shadow is another node's, which states them itself.
            if self.plan.shadow.contains_key(&n) {
                continue;
            }
            for &e in &self.exec[n] {
                let api = self.engines[e].api;
                let kept = crate::check::stated(&self.lib, &node.decl, Some(api));
                out.extend(kept.into_iter().map(|(c, m)| Stated { node: node.id.clone(), api: api.into(), case: c.into(), mode: m.into() }));
            }
        }
        for p in &self.producers {
            out.extend(p.stated.iter().cloned());
        }
        // A node split over devices of one API states each once.
        let mut once: Vec<Stated> = vec![];
        for s in out {
            if !once.contains(&s) {
                once.push(s);
            }
        }
        once
    }

    /// Makes one frame and gives every output ([`Output`]), or why the frame failed.
    pub fn frame(&mut self) -> Result<Vec<Output>, Failure> {
        self.feed_producers();
        self.contained(|p| {
            p.run();
            p.give();
            let outputs = p.outputs.clone();
            outputs
                .into_iter()
                .map(|(name, slot)| {
                    let stored = p.plan.ports[slot].stored.expect("checked: an output is stored");
                    p.bring_native(slot);
                    let value = p.slots[slot].native.as_ref().expect("an output was not produced");
                    let ty = crate::input::type_name(&p.lib, &p.plan.ports[slot]);
                    Output { name, ty, words: (stored.upload)(value), extent: p.slots[slot].extent }
                })
                .collect()
        })
    }

    /// Runs one frame and gives every output in it: its words and its type's stored form
    /// (words of one element, measure); or why the frame failed.
    pub fn frame_stored(&mut self) -> Result<Vec<(String, Vec<u32>, crate::Stored)>, Failure> {
        self.feed_producers();
        self.contained(|p| {
            p.run();
            p.give();
            let outputs = p.outputs.clone();
            outputs
                .into_iter()
                .filter_map(|(name, slot)| {
                    let stored = p.plan.ports[slot].stored?;
                    p.bring_native(slot);
                    let value = p.slots[slot].native.as_ref().expect("an output was not produced");
                    Some((name, (stored.upload)(value), stored))
                })
                .collect()
        })
    }

    /// After a frame: what it gives the producers reading it joins what waits for them.
    fn give(&mut self) {
        let Some((gives, given)) = self.gives.take() else { return };
        let mut words: HashMap<&str, asynchronous::Words> = HashMap::new();
        for (name, slot) in &given {
            let stored = self.plan.ports[*slot].stored.expect("checked: an asynchronous edge is stored");
            self.bring_native(*slot);
            let value = self.slots[*slot].native.as_ref().expect("a given output was not produced");
            words.insert(name, ((stored.upload)(value), self.slots[*slot].extent));
        }
        gives.give(|g| match g {
            asynchronous::Gift::Stored(n) => words.remove(n.as_str()).expect("every given output is kept"),
            asynchronous::Gift::Open(ids, values, empties) => (self.closure_state(ids, values, empties), None),
        });
        self.gives = Some((gives, given));
    }

    /// Per source node in the frame read by a producer, or input node alone on its side of an
    /// asynchronous edge, the most values a part reading it never took because a newer value
    /// (the frame's, the caller's) replaced them as they waited.
    pub fn replaced(&self) -> Vec<(String, u64)> {
        let mut all = self.gives.as_ref().map_or(vec![], |(g, _)| g.replaced());
        all.extend(self.producers.iter().flat_map(|p| p.replaced()));
        all.sort();
        all
    }

    /// Tells every producer this program reads that it runs; a producer that failed
    /// fails the program with its failure. The frame and a producer reading producers alike.
    fn feed_producers(&mut self) {
        if self.failed.is_some() {
            return;
        }
        self.failed = self.feeds.iter().find_map(|f| f.frame());
    }

    /// Per source node of an asynchronous edge, how many of its values have arrived in frames
    /// so far (each in one frame; a frame in which none arrived holds the empty value).
    pub fn arrived(&self) -> Vec<(String, u64)> {
        let mut all: Vec<(String, u64)> = self.producers.iter().flat_map(|p| p.arrived()).collect();
        all.extend(self.gives.iter().flat_map(|(g, _)| g.arrived()));
        all.sort();
        all
    }

    /// Why a frame failed, if one did: every later frame gives the same failure.
    pub fn failure(&self) -> Option<&Failure> {
        self.failed.as_ref()
    }

    /// Runs `frame` with a crash in it contained: it becomes this program's failure, naming
    /// the calls running then (or the system), and the program lives on, failed.
    fn contained<T>(&mut self, frame: impl FnOnce(&mut Self) -> T) -> Result<T, Failure> {
        if let Some(f) = &self.failed {
            return Err(f.clone());
        }
        self.running.clear();
        self.inside = None;
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| frame(&mut *self)));
        out.map_err(|panic| {
            let running = self
                .running
                .iter()
                .map(|&(n, f)| {
                    let node = &self.plan.nodes[n];
                    format!("{}.{}", node.id, node.decl.functions[f].name)
                })
                .collect::<Vec<_>>()
                .join(", ");
            let at = match (self.inside, running.is_empty()) {
                (Some(m), true) => self.plan.nodes[m].id.clone(),
                (Some(m), false) => format!("{} (during {running})", self.plan.nodes[m].id),
                (None, false) => running,
                (None, true) => "the system".to_string(),
            };
            let reason = match panic.downcast_ref::<Refusal>() {
                Some(Refusal(why)) => format!("refused: {why}"),
                None => format!("panicked: {}", panic_text(&*panic)),
            };
            let failure = Failure { at, reason };
            self.failed = Some(failure.clone());
            failure
        })
    }

    /// Runs one frame: every function of the schedule.
    fn run(&mut self) {
        self.take_builds(false);
        // Last frame's values are gone before this frame starts: nothing reads them, and a node
        // updating its state in place then owns it alone.
        for (s, l) in self.slots.iter_mut().zip(&mut self.last) {
            *l = std::mem::take(s);
        }
        self.waits = 0;
        self.carry_late();
        self.carry_open();
        self.carry_arrived();
        let len = self.schedule.len();
        let in_rounds = |p: &Program, i: usize| p.rounds.iter().position(|r| r.body.contains(&p.schedule[i]));
        let mut i = 0;
        while i < len {
            let start = i;
            match in_rounds(self, i) {
                Some(k) => {
                    while i < len && in_rounds(self, i) == Some(k) {
                        i += 1;
                    }
                    self.run_rounds(k, start..i);
                }
                None => {
                    while i < len && in_rounds(self, i).is_none() {
                        i += 1;
                    }
                    self.run_span(start..i);
                }
            }
        }
        if self.checking.is_some() {
            self.check_built();
        }
    }

    /// Gives each late slot the value its source held at the end of the frame before, or the
    /// empty value of its type in the first frame. A grid's that changed size is made empty
    /// where it is read ([`Program::fit_late`]).
    fn carry_late(&mut self) {
        let mut late: Vec<(usize, usize)> = self.plan.late.iter().map(|(&l, &s)| (l, s)).collect();
        late.sort();
        // Per source, the late slot given its value first: another late slot of the same source
        // takes the same value (its stored form shared, its Rust value made again from words).
        let mut given: HashMap<usize, usize> = HashMap::new();
        for (l, source) in late {
            let stored = self.plan.ports[l].stored.expect("checked: a late edge has a stored form");
            if let Some(&first) = given.get(&source) {
                self.copy_slot(first, l);
                continue;
            }
            given.insert(source, l);
            let before = std::mem::take(&mut self.last[source]);
            if before.native.is_some() || !before.held.is_empty() {
                self.slots[l] = before;
                continue;
            }
            self.slots[l] = Slot { native: Some((stored.download)(&[], None)), ..Slot::default() };
        }
    }

    /// Gives each slot a late edge carrying open functions binds ([`Plan::empty`]) the value its
    /// source gave at the end of the frame before (natively: that value, which holds the state
    /// it was made over), its type's empty value in the first frame or where its source held
    /// that value as the frame before ended; and each shadow its
    /// original's state as it stands now, at the frame's start, on every engine code calling it
    /// runs on: those words themselves, or a copy where they are written in place before a
    /// caller runs ([`Program::shadow_copy`]).
    fn carry_open(&mut self) {
        let first = self.frames_run == 0;
        self.frames_run += 1;
        let held_empty = std::mem::take(&mut self.empty_now);
        let mut kept: Vec<usize> = self.kept.iter().copied().collect();
        kept.sort();
        for s in kept {
            let words = self.words_now(self.plan.shadow[&s]);
            self.given.insert(s, words);
        }
        let mut slots: Vec<(usize, usize)> = self.plan.empty.iter().map(|(&s, &z)| (s, z)).collect();
        slots.sort();
        for (slot, z) in slots {
            let (s, _) = self.plan.writer[&slot];
            if self.plan.shadow[&s] == s {
                continue;
            }
            let port = self.plan.nodes[s].slots.iter().position(|&x| x == slot).expect("its writer's slot");
            let source = self.plan.nodes[self.plan.shadow[&s]].slots[port];
            let before = std::mem::take(&mut self.last[source]).native;
            let empty = self.plan.nodes[z].decl.outputs[0].empty.expect("a type with an empty value");
            let native = match before {
                Some(v) if !first => v,
                _ => (empty.native)(),
            };
            if first || held_empty.contains(&source) {
                self.empty_now.insert(slot);
            }
            self.slots[slot] = Slot { native: Some(native), ..Slot::default() };
        }
        let mut given: Vec<(usize, usize)> = self.shadow_engines.iter().flat_map(|(&s, es)| es.iter().map(move |&e| (s, e))).collect();
        // Latest made first: a shadow of a shadow (made after it) takes that one's words as
        // they stood the frame before, before that one is given this frame's.
        given.sort_by(|a, b| b.cmp(a));
        given.retain(|&(s, _)| self.plan.shadow[&s] != s);
        for (s, e) in given {
            let o = self.plan.shadow[&s];
            self.state_on(e, o);
            if !self.states[o].copies.contains_key(&e) {
                // Made again for what crosses or arrives, and given nothing yet: its node's own.
                self.inside = Some(o);
                let words = self.dynamic[o].words();
                self.inside = None;
                let backend = &self.engines[e].backend;
                self.states[o].copies.entry(e).or_default().buffers = words.iter().map(|w| (backend.upload(w), w.len())).collect();
            }
            let words = self.states[o].copies[&e].buffers.clone();
            let words = if self.shadow_copy.contains(&(s, e)) {
                let backend = &self.engines[e].backend;
                let spare = std::mem::take(&mut self.states[s].copies.entry(e).or_default().buffers);
                words
                    .iter()
                    .map(|(b, w)| {
                        let into = spare.iter().find(|x| x.1 == *w && Arc::strong_count(&x.0) == 1).map(|x| x.0.clone());
                        (backend.copy(b, *w, into), *w)
                    })
                    .collect()
            } else {
                words
            };
            let copy = self.states[s].copies.entry(e).or_default();
            copy.buffers = words;
            copy.version = Some(self.frames_run);
        }
    }

    /// Gives the nodes made again for open functions that arrive from another program
    /// ([`arrived_shadows`]) the state words that arrived this run: natively taken by the node
    /// object, on each engine holding words calling them uploaded there. Where none arrived,
    /// the slot holds its type's empty value and they are not called natively.
    fn carry_arrived(&mut self) {
        for k in 0..self.arriving.len() {
            let (root, shadows) = (self.arriving[k].root, self.arriving[k].shadows.clone());
            let arrived = self.arriving[k].tap.take();
            let states = arrived.as_deref().map(decode_states);
            if states.is_none() {
                self.empty_now.insert(root);
                // An observation of a type with no empty value holds no value then.
                let native = self.plan.empty.get(&root).map(|&z| {
                    let empty = self.plan.nodes[z].decl.outputs[0].empty.expect("a type with an empty value");
                    (empty.native)()
                });
                self.slots[root] = Slot { native, ..Slot::default() };
            }
            self.give_states(&shadows, states.as_deref());
            if let Some(states) = &states {
                let (carried, empties) = (self.arriving[k].carried.clone(), self.arriving[k].empties.clone());
                self.give_carried(&carried, states, shadows.len());
                self.take_empties(&empties, states, shadows.len() + carried.len());
            }
        }
    }

    /// Gives `shadows`, nodes made again for open functions, the state words that crossed or
    /// arrived for them (per node, in their order): natively taken by the node object, on each
    /// engine holding words calling them uploaded there. Given none, each not given words yet
    /// takes its node object's own where it is called.
    fn give_states(&mut self, shadows: &[usize], states: Option<&[Vec<Vec<u32>>]>) {
        for (i, &s) in shadows.iter().enumerate() {
            let words = match states {
                Some(states) => states[i].clone(),
                None if self.states[s].copies.is_empty() => {
                    self.inside = Some(s);
                    let w = self.dynamic[s].words();
                    self.inside = None;
                    w
                }
                None => continue,
            };
            if states.is_some() && self.dynamic[s].takes_words() {
                self.inside = Some(s);
                self.dynamic[s].take_words(words.clone());
                self.inside = None;
            }
            let engines: Vec<usize> = self.shadow_engines.get(&s).map_or(vec![], |e| e.iter().copied().collect());
            for e in engines {
                let backend = &self.engines[e].backend;
                let copy = self.states[s].copies.entry(e).or_default();
                copy.buffers = words.iter().map(|w| (backend.upload(w), w.len())).collect();
                copy.version = Some(self.frames_run);
            }
            if states.is_some() {
                self.given.insert(s, words);
            }
        }
    }

    /// Runs function `f` of gate `crossings[k]` on engine `e`: the state words of the nodes the
    /// open functions it carries are made over, as they stand now, cross it, and the nodes made
    /// again past it take what arrived.
    fn cross_closure(&mut self, k: usize, f: usize, e: usize) {
        let Crossed { gate, closure, shadows, values, carried, empties, .. } = self.crossings[k].clone();
        let (near, far): (Vec<usize>, Vec<usize>) = empties.into_iter().unzip();
        let (layout, words) = laid_out(&self.closure_of(&closure, &values, &near));
        self.inside = Some(gate);
        self.dynamic[gate].take_words(vec![layout, words]);
        self.inside = None;
        self.run_on(gate, f, e, ALL);
        self.inside = Some(gate);
        let [layout, words] = &self.dynamic[gate].words()[..] else { unreachable!("a gate of open functions") };
        let states = taken_apart(layout, words);
        self.inside = None;
        self.give_states(&shadows, Some(&states));
        self.give_carried(&carried, &states, shadows.len());
        self.take_empties(&far, &states, shadows.len() + carried.len());
    }

    /// Gives each of `carried` ([`Carried`]) its value's words, the entries of `states` after
    /// the first `after` (the nodes').
    fn give_carried(&mut self, carried: &[usize], states: &[Vec<Vec<u32>>], after: usize) {
        for (j, &c) in carried.iter().enumerate() {
            let words = states[after + j][0].clone();
            self.dynamic[c].take_words(vec![words]);
        }
    }

    /// The state words of nodes `ids`, as they stand after a run, then the stored words of the
    /// values `values` their open functions read (node id, input), then whether each output
    /// `empties` (node id, output) holds its type's empty value, in one sequence the program
    /// reading them takes apart ([`decode_states`]): how open functions over them cross to
    /// another program.
    pub(crate) fn closure_words(&mut self, ids: &[String], values: &[(String, usize)], empties: &[(String, usize)]) -> Result<Vec<u32>, Failure> {
        self.contained(|p| p.closure_state(ids, values, empties))
    }

    fn closure_state(&mut self, ids: &[String], values: &[(String, usize)], empties: &[(String, usize)]) -> Vec<u32> {
        let at = |id: &str| self.plan.nodes.iter().position(|n| n.id == id).expect("a node of the program");
        let nodes: Vec<usize> = ids.iter().map(|id| at(id)).collect();
        let values: Vec<(usize, usize)> = values.iter().map(|(id, i)| (at(id), *i)).collect();
        let empties: Vec<usize> = empties.iter().map(|(id, o)| self.plan.nodes[at(id)].slots[*o]).collect();
        encode_states(&self.closure_of(&nodes, &values, &empties))
    }

    /// The state words of node `m` as they stand now; a node made again for open functions that
    /// crossed or arrived, or as its original ended the frame before: the words it was given.
    fn words_now(&mut self, m: usize) -> Vec<Vec<u32>> {
        match self.states[m].owner {
            _ if self.given.contains_key(&m) => self.given[&m].clone(),
            Some(o) => {
                self.state_on(o, m);
                let buffers = self.states[m].copies[&o].buffers.clone();
                buffers.iter().map(|(b, w)| self.download(o, b, *w)).collect()
            }
            None => {
                self.inside = Some(m);
                let w = self.dynamic[m].words();
                self.inside = None;
                w
            }
        }
    }

    /// The state words of `nodes`, each as [`Program::words_now`] has them. After them, each as one more entry of one binding,
    /// the stored words of the values the inputs `values` (node, input) read this run; then
    /// per slot of `empties`, 1 where it holds its type's empty value, else 0.
    fn closure_of(&mut self, nodes: &[usize], values: &[(usize, usize)], empties: &[usize]) -> Vec<Vec<Vec<u32>>> {
        let mut out = vec![];
        for &m in nodes {
            // Made as its original ended the frame before: given those words from the next
            // frame on (in this one, the first, it holds the empty value: words unused).
            if self.plan.shadow.get(&m).is_some_and(|&o| o != m) {
                self.kept.insert(m);
            }
            out.push(self.words_now(m));
        }
        for &(m, i) in values {
            let slot = self.plan.nodes[m].bound[i].expect("a value read is bound");
            out.push(vec![self.words_of(slot)]);
        }
        for slot in empties {
            out.push(vec![vec![self.empty_now.contains(slot) as u32]]);
        }
        out
    }

    /// Gives each slot of `empties` ([`Plan::empty`]) its type's empty value where the entry of
    /// `states` after the first `after` says it held it where it was sent (one lost is a zero:
    /// it did not), else lets its writer write it.
    fn take_empties(&mut self, empties: &[usize], states: &[Vec<Vec<u32>>], after: usize) {
        for (j, &slot) in empties.iter().enumerate() {
            if states[after + j][0][0] != 0 {
                self.empty_now.insert(slot);
                let z = self.plan.empty[&slot];
                let empty = self.plan.nodes[z].decl.outputs[0].empty.expect("a type with an empty value");
                self.slots[slot] = Slot { native: Some((empty.native)()), ..Slot::default() };
            } else {
                self.empty_now.remove(&slot);
            }
        }
    }

    /// Before function `f` of node `n` runs: each late slot it reads holding a grid of another
    /// size than its grid has now (or none yet) holds the empty grid of that size. Its grid: the
    /// one its writer writes it over, else, read at its own index by a function over a grid,
    /// that function's.
    fn fit_late(&mut self, n: usize, f: usize) {
        for i in 0..self.plan.nodes[n].bound.len() {
            let Some(l) = self.plan.nodes[n].bound[i] else { continue };
            let Some(&source) = self.plan.late.get(&l) else { continue };
            let reader = &self.plan.nodes[n].decl.functions[f];
            if !reader.reads_input(i) {
                continue;
            }
            let own = match reader.domain {
                Domain::Grid(e) if reader.reads.contains(&Read::Input { input: i, how: Access::AtOwn }) => Some((n, e)),
                _ => None,
            };
            let source = self.plan.late_source(source);
            let written = self.plan.writer.get(&source).and_then(|&(p, g)| {
                let port = self.plan.nodes[p].slots.iter().position(|&s| s == source)?;
                Some((p, grid_of(&self.plan.nodes[p].decl.functions[g], port)?))
            });
            let Some((m, e)) = written.or(own) else { continue };
            let Some(now) = self.extent_now(m, e) else { continue };
            let stored = self.plan.ports[l].stored.expect("checked: a late edge has a stored form");
            let fits = match (self.slots[l].extent, &self.slots[l].native, self.slots[l].held.first()) {
                (Some(x), ..) => x == now,
                (None, Some(v), _) => (stored.upload)(v).len() == now[0] as usize * now[1] as usize * stored.words,
                (None, None, Some(h)) => h.2 == now[0] as usize * now[1] as usize,
                (None, None, None) => false,
            };
            if fits {
                self.slots[l].extent = Some(now);
                continue;
            }
            let words = vec![0; now[0] as usize * now[1] as usize * stored.words];
            self.slots[l] = Slot { native: Some((stored.download)(&words, None)), held: vec![], extent: Some(now) };
        }
    }

    /// The width and height of the grid extent `e` of node `n` states now, from the value bound
    /// to its input (this frame's once written, else the last frame's); `None` without one.
    fn extent_now(&mut self, n: usize, e: Extent) -> Option<[u32; 2]> {
        let slot = self.plan.nodes[n].bound[e.input]?;
        let stored = self.plan.nodes[n].decl.inputs[e.input].stored?;
        if self.slots[slot].native.is_none() && !self.slots[slot].held.is_empty() {
            self.bring_native(slot);
        }
        let v = self.slots[slot].native.as_ref().or(self.last[slot].native.as_ref())?;
        Some((e.shape)(&(stored.upload)(v)))
    }

    /// The values function `f` of node `n` (over a grid `extent` wide and high) reads at its own
    /// index that hold another number of elements than its grid has indices, fitted to it
    /// through their stored form: an index past a value's end holds the empty element, elements
    /// past the grid's end are not seen. (input, value), to bind in place of the slot's.
    fn fitted(&mut self, n: usize, f: usize, extent: [u32; 2]) -> Vec<(usize, Value)> {
        let decl = &self.plan.nodes[n].decl.functions[f];
        if !matches!(decl.domain, Domain::Grid(_)) {
            return vec![];
        }
        let want = extent[0] as usize * extent[1] as usize;
        let own: Vec<usize> = decl
            .reads
            .iter()
            .filter_map(|r| match *r {
                Read::Input { input, how: Access::AtOwn } => Some(input),
                _ => None,
            })
            .collect();
        let mut out = vec![];
        for i in own {
            let Some(slot) = self.plan.nodes[n].bound[i] else { continue };
            let Some(stored) = self.plan.ports[slot].stored else { continue };
            if self.slots[slot].extent.is_some_and(|[w, h]| w as usize * h as usize == want) {
                continue;
            }
            let Some(v) = self.slots[slot].native.as_ref() else { continue };
            let mut words = (stored.upload)(v);
            if words.len() == want * stored.words {
                continue;
            }
            words.resize(want * stored.words, 0);
            out.push((i, (stored.download)(&words, None)));
        }
        out
    }

    /// The grid function `f` of node `n` knows ([`Io::extent`]), `[0, 0]` for none.
    fn known_extent(&mut self, n: usize, f: usize) -> [u32; 2] {
        match self.plan.nodes[n].decl.functions[f].known_extent() {
            Some(e) => self.extent_now(n, e).unwrap_or([0, 0]),
            None => [0, 0],
        }
    }

    /// After function `f` of node `n` ran: each slot it wrote over a grid knows that grid; a
    /// value handed on knows the grid it was written over: a gate's its input's, an arriving
    /// one what its node says ([`DynNode::extents`]).
    fn mark_extents(&mut self, n: usize, f: usize) {
        if self.hands_on.contains(&n)
            && let (Some(from), &[to]) = (self.plan.nodes[n].bound[0], &self.plan.nodes[n].slots[..])
        {
            self.slots[to].extent = self.slots[from].extent;
        }
        for (port, extent) in self.dynamic[n].extents().into_iter().enumerate() {
            let slot = self.plan.nodes[n].slots[port];
            self.slots[slot].extent = extent;
        }
        for port in 0..self.plan.nodes[n].slots.len() {
            if let Some(e) = grid_of(&self.plan.nodes[n].decl.functions[f], port) {
                let extent = self.extent_now(n, e);
                let slot = self.plan.nodes[n].slots[port];
                self.slots[slot].extent = extent;
            }
        }
    }

    /// Runs the functions of `span` of the schedule once, in order.
    fn run_span(&mut self, span: std::ops::Range<usize>) {
        let all = ALL;
        let mut i = span.start;
        while i < span.end {
            let (n, f) = self.schedule[i];
            i += 1;
            if let Some(e) = self.unit_engine(n, f) {
                // An open function no native caller reads does nothing here (it is compiled
                // into its callers), so it does not end the unit.
                let mut calls = vec![(n, f)];
                while i < span.end {
                    let (m, g) = self.schedule[i];
                    if self.unit_engine(m, g) == Some(e) {
                        calls.push((m, g));
                    } else if !self.compiled_in(m, g) {
                        break;
                    }
                    i += 1;
                }
                for &(m, g) in &calls {
                    self.fit_late(m, g);
                }
                self.keep_starts(&calls);
                self.running = calls.clone();
                self.unit(e, &calls, all);
            } else if self.plan.nodes[n].decl.functions[f].domain == Domain::Open {
                // Holding its type's empty value (or made for what arrived, none having
                // arrived), it is not called.
                let empty = self.arrived_root.get(&n).is_some_and(|r| self.empty_now.contains(r))
                    || self.plan.nodes[n].slots.iter().any(|s| self.empty_now.contains(s));
                if let Some(&caller) = self.native_open.get(&(n, f)).filter(|_| !empty) {
                    self.running = vec![(n, f)];
                    self.take_back(n);
                    self.native_call(n, f, caller, all);
                }
            } else if let [e] = self.exec[n][..] {
                self.fit_late(n, f);
                self.keep_starts(&[(n, f)]);
                self.running = vec![(n, f)];
                match self.crossings.iter().position(|c| c.gate == n) {
                    Some(k) => self.cross_closure(k, f, e),
                    None => self.run_on(n, f, e, all),
                }
            } else {
                self.fit_late(n, f);
                self.running = vec![(n, f)];
                self.split_call(n, f);
            }
            self.running.clear();
        }
    }

    /// Runs the block `span` of the schedule, cycles closed by iterated edges, in rounds: each
    /// input fed takes its first value, then what its edge carried the round before, until no
    /// iterated edge carries items; each output read after the rounds joins every round's
    /// value (emitted items one after the other, unique scatters each index from the round
    /// writing it, nearest-wins scatters the nearest by their keys, among equally near ones
    /// the earlier round's), through its stored form; any other holds the last round's.
    fn run_rounds(&mut self, k: usize, span: std::ops::Range<usize>) {
        let mut joined: HashMap<usize, Vec<u32>> = HashMap::new();
        // Per nearest-wins scatter: the values joined and the key each index holds.
        let mut nearest: HashMap<usize, (Vec<u32>, Vec<u32>)> = HashMap::new();
        for f in self.rounds[k].fed.clone() {
            if let Some(source) = f.copy {
                self.copy_slot(source, f.first);
            }
        }
        loop {
            self.run_span(span.clone());
            for c in 0..self.rounds[k].collect.len() {
                let (slot, how) = self.rounds[k].collect[c];
                // Read back at the round's end check where held as words (a host read).
                self.bring_native(slot);
                let stored = self.plan.ports[slot].stored.expect("checked: a stored form");
                let size = stored.words;
                let words = (stored.upload)(self.slots[slot].native.as_ref().expect("brought"));
                if let Out::Scatter(Combine::Nearest, _) = how {
                    let mut keys = self.take_keys(slot);
                    keys.resize(words.len() / size, 0);
                    let (acc, best) = nearest.entry(slot).or_insert_with(|| (vec![0; words.len()], vec![0; keys.len()]));
                    assert_eq!(acc.len(), words.len(), "a scatter's grid changed size between rounds");
                    for (i, &k) in keys.iter().enumerate() {
                        // Strictly nearer only: among equally near ones the earlier round's.
                        if k > best[i] {
                            best[i] = k;
                            acc[i * size..(i + 1) * size].copy_from_slice(&words[i * size..(i + 1) * size]);
                        }
                    }
                    continue;
                }
                match (how, joined.entry(slot)) {
                    (Out::Emit, entry) => entry.or_default().extend(words),
                    (_, std::collections::hash_map::Entry::Vacant(v)) => {
                        v.insert(words);
                    }
                    (_, std::collections::hash_map::Entry::Occupied(mut o)) => {
                        let acc = o.get_mut();
                        assert_eq!(acc.len(), words.len(), "a scatter's grid changed size between rounds");
                        for (a, w) in acc.chunks_mut(size).zip(words.chunks(size)) {
                            if a.iter().all(|&x| x == 0) {
                                a.copy_from_slice(w);
                            }
                        }
                    }
                }
            }
            let fed = self.rounds[k].fed.clone();
            if fed.iter().all(|f| self.is_empty(f.slot)) {
                break;
            }
            for f in &fed {
                self.plan.nodes[f.input.0].bound[f.input.1] = Some(f.slot);
            }
        }
        for f in self.rounds[k].fed.clone() {
            self.plan.nodes[f.input.0].bound[f.input.1] = Some(f.first);
        }
        joined.extend(nearest.into_iter().map(|(slot, (words, _))| (slot, words)));
        for (slot, words) in joined {
            // The joined value replaces every form of the last round's.
            self.slots[slot].held.clear();
            self.host_value(slot, words);
        }
    }

    /// Gives slot `to` the value slot `from` holds now: its stored form shared where held as
    /// words, its Rust value made again from words.
    fn copy_slot(&mut self, from: usize, to: usize) {
        let stored = self.plan.ports[from].stored.expect("checked: an iterated edge's value has a stored form");
        let s = &self.slots[from];
        let native = s.native.as_ref().map(|v| (stored.download)(&(stored.upload)(v), None));
        self.slots[to] = Slot { native, held: s.held.clone(), extent: s.extent };
    }

    /// Whether the rounds ask for the keys of the nearest-wins scatter into `slot`.
    fn keyed(&self, slot: usize) -> bool {
        self.rounds.iter().any(|r| r.collect.iter().any(|&(s, how)| s == slot && matches!(how, Out::Scatter(Combine::Nearest, _))))
    }

    /// The keys the last run of `slot`'s writer handed, one per index of its grid.
    fn take_keys(&mut self, slot: usize) -> Vec<u32> {
        let (n, f) = self.plan.writer[&slot];
        match self.keys.remove(&slot) {
            Some(Keys::Handed(keys)) => keys,
            Some(Keys::Held(e, buf, words)) => self.download(e, &buf, words),
            None => panic!("{} handed no keys of its nearest-wins scatter, which rounds join", self.plan.name(n, f)),
        }
    }

    /// Whether the items in `slot` are none: by the count of its value held as words (known
    /// after its unit's end check), else of its Rust value through its stored form.
    fn is_empty(&self, slot: usize) -> bool {
        let s = &self.slots[slot];
        match (&s.native, s.held.first()) {
            (Some(v), _) => {
                let stored = self.plan.ports[slot].stored.expect("checked: a stored form");
                (stored.upload)(v).is_empty()
            }
            (None, Some(h)) => h.2 == 0,
            (None, None) => panic!("the iterated value was not produced"),
        }
    }

    /// The value `word` gives knob `knob` of node `node`: a number, or the name of one of the
    /// modes the knob declares.
    pub fn knob_value(&self, node: &str, knob: &str, word: &str) -> Result<f64, String> {
        let n = self.plan.nodes.iter().find(|p| p.id == node).ok_or(format!("no node `{node}`"))?;
        crate::model::knob_value(&n.decl.knobs, knob, word)
    }

    /// Sets knob `knob` of node `node` to `value`, live: the node is made anew from its knobs
    /// (its state starts over, as at the first frame), its words are uploaded again where
    /// used, and code holding knob values (by [`Backend::bakes_knobs`]) is rebuilt on its
    /// engine. If that code does not build with the new value, the change is refused and the
    /// program runs on as before. A crash while changing it fails the program
    /// ([`Program::failure`]), as a crash in a frame does; a failed program refuses changes.
    pub fn set_knob(&mut self, node: &str, knob: &str, value: f64) -> Result<(), String> {
        self.change_knob(node, knob, value)?;
        self.knobs_set.retain(|(n, k, _)| (n.as_str(), k.as_str()) != (node, knob));
        self.knobs_set.push((node.into(), knob.into(), value));
        Ok(())
    }

    /// Sets input node `name`'s value (in its type's stored form) from the next frame on, until
    /// set again. Unlike a knob it remakes no node and builds nothing. Refused, with nothing
    /// changed, when there is no such input (one nothing reads is dropped), when the words are
    /// not whole elements of its type, or when the program has failed.
    pub fn set_input(&mut self, name: &str, words: Vec<u32>) -> Result<(), String> {
        let words = Arc::new(words);
        self.give_input(name, words.clone())?;
        self.inputs_set.retain(|i| i.name != name);
        self.inputs_set.push(InputSet { name: name.into(), words: Some(words), fields: vec![] });
        Ok(())
    }

    /// [`Program::set_input`], without keeping what was set.
    pub(crate) fn give_input(&mut self, name: &str, words: Arc<Vec<u32>>) -> Result<(), String> {
        if let Some(f) = &self.failed {
            return Err(f.to_string());
        }
        if let Some(p) = self.producers.iter_mut().find(|p| p.has(name)) {
            return p.set_input(name, words);
        }
        self.giver(name)?.set(words)
    }

    /// Sets field `field` of input node `name`'s value (in its first element) to `value`, the
    /// rest as it was ([`crate::Field`]); refused as [`Program::set_input`] is, or when the
    /// type has no such field.
    pub fn set_input_field(&mut self, name: &str, field: &str, value: f64) -> Result<(), String> {
        self.give_input_field(name, field, value)?;
        let at = self.inputs_set.iter().position(|i| i.name == name);
        let mut set = at.map_or_else(|| InputSet { name: name.into(), words: None, fields: vec![] }, |i| self.inputs_set.remove(i));
        set.fields.retain(|(f, _)| f != field);
        set.fields.push((field.into(), value));
        self.inputs_set.push(set);
        Ok(())
    }

    /// Sets an input node as `set` says: its whole value, then its fields, as given before.
    pub fn set_input_again(&mut self, set: &InputSet) -> Result<(), String> {
        if let Some(words) = &set.words {
            self.set_input(&set.name, words.to_vec())?;
        }
        set.fields.iter().try_for_each(|(f, v)| self.set_input_field(&set.name, f, *v))
    }

    /// What the caller set at its input nodes since compilation, each once, in the order of
    /// their latest change: what a program compiled anew needs to be given as this one is.
    pub fn inputs_set(&self) -> &[InputSet] {
        &self.inputs_set
    }

    fn give_input_field(&mut self, name: &str, field: &str, value: f64) -> Result<(), String> {
        if let Some(f) = &self.failed {
            return Err(f.to_string());
        }
        if let Some(p) = self.producers.iter_mut().find(|p| p.has(name)) {
            return p.set_input_field(name, field, value);
        }
        let giver = self.giver(name)?;
        let words = crate::input::with_fields(&giver.port, giver.value.as_ref().map(|v| v.to_vec()), &[(field.to_string(), value)])?;
        giver.set(Arc::new(words.expect("fields given")))
    }

    /// Per output node, the features it supports, those left out and those of the library
    /// nothing on its path gives ([`crate::features`]).
    pub fn features(&self) -> &[crate::features::Supported] {
        &self.features
    }

    /// The output nodes: name and type ([`crate::input::type_name`]).
    pub fn outputs(&self) -> Vec<(String, String)> {
        self.outputs.iter().map(|(name, slot)| (name.clone(), crate::input::type_name(&self.lib, &self.plan.ports[*slot]))).collect()
    }

    /// The input nodes it reads: name and type ([`crate::input::type_name`]).
    pub fn inputs(&self) -> Vec<(String, String)> {
        let mut all = vec![];
        for (n, d) in self.dynamic.iter().enumerate() {
            let id = &self.plan.nodes[n].id;
            // An input node a producer reads is the producer's: here it stands for its values.
            if let Some(g) = d.as_any().downcast_ref::<crate::input::Giver>()
                && !self.producers.iter().any(|p| p.has(id))
            {
                all.push((id.clone(), g.ty.clone()));
            }
        }
        all.extend(self.producers.iter().flat_map(|p| p.inputs.iter().cloned()));
        all
    }

    fn giver(&mut self, name: &str) -> Result<&mut crate::input::Giver, String> {
        let n = self.plan.nodes.iter().position(|p| p.id == name);
        n.and_then(|n| self.dynamic[n].as_any_mut().downcast_mut::<crate::input::Giver>())
            .ok_or(format!("no input node `{name}`"))
    }

    /// The knobs [`Program::set_knob`] set since compilation, each once with its latest value,
    /// in the order of their latest change: what a program compiled anew needs to be set as
    /// this one is.
    pub fn knobs_set(&self) -> &[Knob] {
        &self.knobs_set
    }

    fn change_knob(&mut self, node: &str, knob: &str, value: f64) -> Result<(), String> {
        if let Some(f) = &self.failed {
            return Err(f.to_string());
        }
        if let Some(p) = self.producers.iter().find(|p| p.has(node)) {
            return p.set_knob(node, knob, value);
        }
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.set_knob_unguarded(node, knob, value)
        }));
        out.unwrap_or_else(|panic| {
            let failure = Failure {
                at: node.to_string(),
                reason: format!("panicked while knob `{knob}` changed: {}", panic_text(&*panic)),
            };
            let text = failure.to_string();
            self.failed = Some(failure);
            Err(text)
        })
    }

    fn set_knob_unguarded(&mut self, node: &str, knob: &str, value: f64) -> Result<(), String> {
        let n = self
            .plan
            .nodes
            .iter()
            .position(|p| p.id == node)
            .ok_or(format!("no node `{node}`"))?;
        let k = self.plan.nodes[n]
            .knobs
            .values
            .iter()
            .position(|(name, _)| *name == knob)
            .ok_or(format!("`{node}` has no knob `{knob}`"))?;
        let old = self.plan.nodes[n].knobs.values[k].1;
        if old == value {
            return Ok(());
        }
        // The node's shadow ([`Plan::shadow`]) is made with its knobs.
        let mut set: Vec<usize> = self.plan.shadow.iter().filter(|&(_, &o)| o == n).map(|(&s, _)| s).collect();
        set.push(n);
        for &m in &set {
            self.plan.nodes[m].knobs.values[k].1 = value;
        }
        // Code holding knob values is built with the new one first: if any fails, the change
        // is refused with nothing else changed.
        let mut rebuild = HashSet::new();
        for e in self.built.keys().map(|k| k.2) {
            if set.iter().any(|&m| self.engines[e].backend.bakes_knobs(&self.plan, m)) {
                rebuild.insert(e);
            }
        }
        let mut remade = vec![];
        for &key @ (m, f, e) in self.built.keys() {
            if rebuild.contains(&e) {
                let engine = &self.engines[e];
                let (b, cost) =
                    build_timed(&*engine.backend, engine.api, &self.plan, (m, f), BuildWhen::Knob);
                self.build_costs.push(cost);
                match b {
                    Ok(b) => remade.push((key, b)),
                    Err(err) => {
                        for &m in &set {
                            self.plan.nodes[m].knobs.values[k].1 = old;
                        }
                        return Err(format!("knob `{knob}` of `{node}` refused: {err}"));
                    }
                }
            }
        }
        // Built code rebuilt (a function with fused reads) is compared with the dynamic form of
        // the remade node.
        let mut functions: Vec<(usize, usize)> = remade
            .iter()
            .map(|&((m, f, _), _)| (m, f))
            .filter(|&(m, f)| self.plan.inline.iter().any(|&(a, b, _)| (a, b) == (m, f)))
            .collect();
        self.built.extend(remade);
        self.knob_changes += 1;
        let p = &self.plan.nodes[n];
        self.dynamic[n] = (p.decl.new)(&p.knobs);
        self.states[n].copies.clear();
        self.states[n].stale = false;
        // A fused form built or being checked holds code made with the old value: built again.
        match self.checking.take() {
            Some(Checking { shown: Shown::Dynamic { form, made }, .. }) => {
                let keys = made.iter().map(|(k, _)| *k).collect();
                self.build_later(form, keys);
            }
            Some(Checking { functions: before, shown: Shown::Built { .. }, .. }) => functions.extend(before),
            None => {}
        }
        functions.sort();
        functions.dedup();
        if self.swap_checks > 0 && !functions.is_empty() {
            self.check_beside(functions, BuildWhen::Knob);
        }
        Ok(())
    }

    /// The functions run each frame, in order, as `node.function` (fused writers are not
    /// among them unless something reads their output stored).
    pub fn calls(&self) -> Vec<String> {
        self.schedule
            .iter()
            .map(|&(n, f)| self.plan.name(n, f))
            .collect()
    }

    /// Every edge of the graph, in the graph's order, and how it came out: fused, stored (and
    /// why), or an open function compiled in or called.
    pub fn edges(&self) -> &[EdgeShown] {
        &self.edges
    }

    /// The edges shown that are made from edge `i` of the graph compiled: one, one per copy
    /// of its reader when that is made once per way, none when a feature left it out.
    pub fn edges_of(&self, i: usize) -> impl Iterator<Item = &EdgeShown> {
        self.edges.iter().zip(&self.edge_of).filter(move |(_, o)| **o == Some(i)).map(|(e, _)| e)
    }

    /// How many times the last frame waited for a device (to read a value back, or to check a
    /// unit's end).
    pub fn waits(&self) -> usize {
        self.waits
    }

    /// Whether function `f` of node `n` is an open function only compiled into its callers.
    fn compiled_in(&self, n: usize, f: usize) -> bool {
        self.plan.nodes[n].decl.functions[f].domain == Domain::Open
            && !self.native_open.contains_key(&(n, f))
    }

    /// The engine function `f` of node `n` runs on as part of a unit: one engine holding words
    /// (not split, not an open function).
    fn unit_engine(&self, n: usize, f: usize) -> Option<usize> {
        if self.plan.nodes[n].decl.functions[f].domain == Domain::Open {
            return None;
        }
        match self.exec[n][..] {
            [e] if !self.engines[e].facts.native => Some(e),
            _ => None,
        }
    }

    /// The first `words` words of `buf` on engine `e` (a wait for its device).
    fn download(&mut self, e: usize, buf: &Buf, words: usize) -> Vec<u32> {
        self.waits += 1;
        self.engines[e].backend.download(buf, words)
    }

    /// Runs function `f` of node `n` (not an open function) on engine `e`, over `rows` of its
    /// grid if it is a function over a grid.
    fn run_on(&mut self, n: usize, f: usize, e: usize, rows: [u32; 2]) {
        if !self.engines[e].facts.native {
            return self.unit(e, &[(n, f)], rows);
        }
        if self.built.contains_key(&(n, f, e)) {
            self.group_call(n, f, e, rows);
            return self.mark_extents(n, f);
        }
        for r in self.plan.nodes[n].decl.functions[f].reads.clone() {
            if let Read::Input { input, how } = r
                && how != Access::Calls
                && let Some(slot) = self.plan.nodes[n].bound[input]
            {
                self.bring_native(slot);
            }
        }
        self.native_call(n, f, e, rows);
        self.mark_extents(n, f);
    }

    /// Runs function `f` of node `n` over a grid, split across its engines: each runs an equal
    /// share of the grid's rows, and the shares are joined through each output's stored form
    /// (one value per index, row by row) into the whole grid's value.
    fn split_call(&mut self, n: usize, f: usize) {
        let parts = self.exec[n].clone();
        let outs: Vec<usize> = (0..self.plan.nodes[n].slots.len())
            .filter(|&p| self.plan.nodes[n].decl.functions[f].writes_output(p))
            .map(|p| self.plan.nodes[n].slots[p])
            .collect();
        let mut joined: Vec<Vec<u32>> = vec![vec![]; outs.len()];
        let h = self.known_extent(n, f)[1];
        for (k, &e) in parts.iter().enumerate() {
            let share = |k: usize| (h as usize * k / parts.len()) as u32;
            self.run_on(n, f, e, [share(k), share(k + 1)]);
            for (j, &slot) in outs.iter().enumerate() {
                let stored = self.plan.ports[slot]
                    .stored
                    .expect("checked: split outputs are stored");
                let s = std::mem::take(&mut self.slots[slot]);
                joined[j].extend(match (s.native, s.held.first()) {
                    (Some(v), _) => (stored.upload)(&v),
                    (None, Some((o, buf, count))) => self.download(*o, buf, count * stored.words),
                    (None, None) => panic!("a share was not produced"),
                });
            }
        }
        for (j, &slot) in outs.iter().enumerate() {
            let stored = self.plan.ports[slot].stored.expect("checked");
            let reuse = self.last[slot].native.take();
            self.slots[slot].native = Some((stored.download)(&joined[j], reuse));
        }
        self.mark_extents(n, f);
    }

    /// Runs the code native engine `e` built for function `f` of node `n` (it has fused reads):
    /// its bindings bound to node objects, slots' Rust values and outputs to write.
    fn group_call(&mut self, n: usize, f: usize, e: usize, rows: [u32; 2]) {
        let binds = self.built[&(n, f, e)].1.clone();
        for b in &binds {
            if let Bind::Input(slot) = *b
                && !self.slots[slot].held.is_empty()
            {
                self.bring_native(slot);
            }
        }
        let extent = self.known_extent(n, f);
        let rows = [rows[0].min(extent[1]), rows[1].min(extent[1])];
        let stated: Vec<Extent> = self.plan.nodes[n].decl.functions[f].extents().collect();
        let extents = stated.into_iter().map(|x| self.extent_now(n, x).unwrap_or([0, 0])).collect();
        let fitted: Vec<(usize, Value)> = self
            .fitted(n, f, extent)
            .into_iter()
            .filter_map(|(i, v)| Some((self.plan.nodes[n].bound[i]?, v)))
            .collect();
        let wanted: Vec<bool> = binds.iter().map(|b| matches!(*b, Bind::Keys(s) if self.keyed(s))).collect();
        // Each node is bound once at most (a build binds what it needs once).
        let mut objects: Vec<Option<&mut Box<dyn DynNode>>> =
            self.dynamic.iter_mut().map(Some).collect();
        let mut group = Group {
            binds: binds
                .iter()
                .enumerate()
                .map(|(k, b)| match *b {
                    // Through the trait object, not the box: the node's own type.
                    Bind::State(m, _) => Bound::Node(crate::AsAny::as_any_mut(
                        &mut **objects[m].take().expect("a node bound once"),
                    )),
                    Bind::Input(slot) => Bound::Input(
                        fitted.iter().find(|x| x.0 == slot).map(|x| &x.1).or(self.slots[slot].native.as_ref()),
                    ),
                    Bind::Output(_) => Bound::Output(None),
                    Bind::Keys(_) => Bound::Keys(wanted[k], None),
                    _ => Bound::Other,
                })
                .collect(),
            extent,
            extents,
            rows,
        };
        self.engines[e]
            .backend
            .call_built(&self.built[&(n, f, e)].0, &mut group);
        let mut outs: Vec<(usize, Option<Value>)> = vec![];
        for (b, v) in binds.iter().zip(group.binds) {
            match (*b, v) {
                (Bind::Output(slot), Bound::Output(v)) => outs.push((slot, v)),
                (Bind::Keys(slot), Bound::Keys(true, keys)) => {
                    let keys = keys.unwrap_or_else(|| panic!("{} did not hand the keys of its nearest-wins scatter", self.plan.name(n, f)));
                    self.keys.insert(slot, Keys::Handed(keys));
                }
                _ => {}
            }
        }
        for (slot, v) in outs {
            let v = v.unwrap_or_else(|| panic!("{} did not write slot {slot}", self.plan.name(n, f)));
            self.slots[slot] = Slot { native: Some(v), ..Slot::default() };
        }
    }

    /// Calls function `f` of node `n` through native engine `e`.
    fn native_call(&mut self, n: usize, f: usize, e: usize, rows: [u32; 2]) {
        let extent = self.known_extent(n, f);
        let rows = [rows[0].min(extent[1]), rows[1].min(extent[1])];
        let fitted = self.fitted(n, f, extent);
        let node = &self.plan.nodes[n];
        let mut io = Io {
            inputs: node
                .bound
                .iter()
                .enumerate()
                .map(|(i, s)| fitted.iter().find(|x| x.0 == i).map(|x| &x.1).or_else(|| s.and_then(|s| self.slots[s].native.as_ref())))
                .collect(),
            outputs: (0..node.slots.len()).map(|_| None).collect(),
            extent,
            rows,
            keys_wanted: node.slots.iter().enumerate().map(|(p, &s)| {
                matches!(node.decl.functions[f].writes.iter().find(|w| matches!(w, Write::Output { port, .. } if *port == p)),
                    Some(Write::Output { how: Out::Scatter(Combine::Nearest, _), .. })) && self.keyed(s)
            }).collect(),
            keys: (0..node.slots.len()).map(|_| None).collect(),
        };
        self.engines[e]
            .backend
            .call(self.dynamic[n].as_mut(), self.own_fn.get(&(n, f)).copied().unwrap_or(f), &mut io);
        let wanted = std::mem::take(&mut io.keys_wanted);
        for (p, keys) in std::mem::take(&mut io.keys).into_iter().enumerate() {
            if wanted[p] {
                let keys = keys.unwrap_or_else(|| panic!("{} did not hand the keys of its nearest-wins scatter `{}`", node.id, node.decl.outputs[p].name));
                self.keys.insert(node.slots[p], Keys::Handed(keys));
            }
        }
        for (p, v) in io.outputs.into_iter().enumerate() {
            if let Some(v) = v {
                assert!(
                    node.decl.functions[f].writes_output(p),
                    "{} wrote output {p}, which `{}` does not declare",
                    node.id,
                    node.decl.functions[f].name
                );
                // A value written replaces every form of the slot's last one (a round's).
                self.slots[node.slots[p]] = Slot { native: Some(v), ..Slot::default() };
            }
        }
    }

    /// Gives node `n` back its state from its owner's words if they changed since (a wait for
    /// the device), so a native call of its open functions sees what the owner wrote.
    fn take_back(&mut self, n: usize) {
        let state = &mut self.states[n];
        let Some(owner) = state.owner else {
            return;
        };
        if !state.stale {
            return;
        }
        state.stale = false;
        let buffers = state.copies[&owner].buffers.clone();
        let words = buffers
            .iter()
            .map(|(buf, w)| self.download(owner, buf, *w))
            .collect();
        self.inside = Some(n);
        self.dynamic[n].take_words(words);
        self.inside = None;
    }

    /// Makes the Rust value of `slot` from its stored form if only that is there.
    fn bring_native(&mut self, slot: usize) {
        if self.slots[slot].native.is_some() {
            return;
        }
        let stored = self.plan.ports[slot]
            .stored
            .expect("placement checked crossings");
        let (e, buf, count) = self.slots[slot]
            .held
            .first()
            .cloned()
            .expect("a value was not produced");
        let mut words = std::mem::take(&mut self.scratch[slot]);
        self.waits += 1;
        self.engines[e].backend.read(
            &[(&buf, count * stored.words)],
            std::slice::from_mut(&mut words),
        );
        self.host_value(slot, words);
    }

    /// Sets the Rust value of `slot` from its stored form, read back into `words` (memory kept
    /// for the next read), in last frame's value's memory if nothing else holds it.
    fn host_value(&mut self, slot: usize, words: Vec<u32>) {
        let stored = self.plan.ports[slot]
            .stored
            .expect("read back through its stored form");
        let reuse = self.last[slot].native.take();
        self.slots[slot].native = Some((stored.download)(&words, reuse));
        self.scratch[slot] = words;
    }

    /// Last frame's buffer of `slot` on engine `e` if it held `count` elements and nothing else
    /// holds it.
    fn spare(&mut self, slot: usize, e: usize, count: usize) -> Option<Buf> {
        let held = &mut self.last[slot].held;
        let k = held
            .iter()
            .position(|h| h.0 == e && h.2 == count && Arc::strong_count(&h.1) == 1)?;
        Some(held.swap_remove(k).1)
    }

    /// Puts the value in `slot` on engine `e` if it is not there; returns its number of
    /// elements.
    fn put_on(&mut self, e: usize, slot: usize) -> usize {
        if let Some(h) = self.slots[slot].held.iter().find(|h| h.0 == e) {
            return h.2;
        }
        let stored = self.plan.ports[slot]
            .stored
            .expect("placement checked crossings");
        let words = match (
            &self.slots[slot].native,
            self.slots[slot].held.first().cloned(),
        ) {
            (Some(value), _) => (stored.upload)(value),
            (None, Some((o, buf, count))) => self.download(o, &buf, count * stored.words),
            (None, None) => panic!("a value was not produced"),
        };
        let count = words.len() / stored.words;
        // No elements: one of zeros uploaded all the same (the count says none), since code
        // holding words may bind no less than one element.
        let buf = if count == 0 {
            self.engines[e].backend.upload(&vec![0; stored.words.max(1)])
        } else {
            self.engines[e].backend.upload(&words)
        };
        self.slots[slot].held.push((e, buf, count));
        count
    }

    /// Makes node `m`'s state current as words on engine `e`: from its words when they
    /// changed, or once where `e` owns its state; where another engine owns it, from the
    /// owner's copy through the host (one wait) whenever the owner's functions changed it
    /// since.
    fn state_on(&mut self, e: usize, m: usize) {
        // A shadow's state is given at the frame's start ([`Program::carry_open`]).
        if self.plan.shadow.contains_key(&m) {
            return;
        }
        if let Some(o) = self.states[m].owner
            && o != e
        {
            self.state_on(o, m);
            let version = self.states[m].changes;
            if self.states[m].copies.get(&e).and_then(|c| c.version) == Some(version) {
                return;
            }
            let from = self.states[m].copies[&o].buffers.clone();
            let mut words: Vec<Vec<u32>> = from.iter().map(|_| vec![]).collect();
            self.waits += 1;
            let refs: Vec<(&Buf, usize)> = from.iter().map(|(b, w)| (b, *w)).collect();
            self.engines[o].backend.read(&refs, &mut words);
            let backend = &self.engines[e].backend;
            let copy = self.states[m].copies.entry(e).or_default();
            copy.buffers = words.iter().map(|w| (backend.upload(w), w.len())).collect();
            copy.version = Some(version);
            return;
        }
        let owned = self.states[m].owner == Some(e);
        self.inside = Some(m);
        let version = if owned {
            0
        } else {
            self.dynamic[m].words_version()
        };
        let copy = self.states[m].copies.entry(e).or_default();
        if copy.version != Some(version) {
            let backend = &self.engines[e].backend;
            copy.buffers = self.dynamic[m]
                .words()
                .iter()
                .map(|w| (backend.upload(w), w.len()))
                .collect();
            copy.version = Some(version);
        }
        self.inside = None;
    }

    /// Runs `calls` (functions of nodes, none open) on engine `e`, which holds words, as one
    /// unit driven from its device: counts the device wrote stay there, and the checks are made
    /// at the end in one wait. When an emission outgrew its room or a state grew, the unit runs
    /// again: from each state it wrote as it started, except the grown ones, whose own code
    /// moved their contents across.
    fn unit(&mut self, e: usize, calls: &[(usize, usize)], rows: [u32; 2]) {
        let mut writers: Vec<usize> = vec![];
        for &(n, f) in calls {
            if self.plan.nodes[n].decl.functions[f].writes_state() && !writers.contains(&n) {
                writers.push(n);
            }
        }
        // Every state the unit binds made current here first, so none crosses from another
        // engine (a wait) between its calls.
        for &(n, f) in calls {
            for b in self.built[&(n, f, e)].1.clone() {
                if let Bind::State(m, _) = b {
                    self.state_on(e, m);
                }
            }
        }
        // A slot the unit reads as it holds a value already and writes (a value fed back to
        // the next round) is read as it was before the unit when the unit runs again.
        let nodes = &self.plan.nodes;
        let mut both: Vec<usize> = calls
            .iter()
            .flat_map(|&(n, f)| {
                (0..nodes[n].slots.len())
                    .filter(move |&p| nodes[n].decl.functions[f].writes_output(p))
                    .map(move |p| nodes[n].slots[p])
            })
            .filter(|&slot| {
                calls.iter().any(|&(m, g)| {
                    let other = &nodes[m];
                    (0..other.bound.len()).any(|i| other.bound[i] == Some(slot) && other.decl.functions[g].reads_input(i))
                })
            })
            .collect();
        both.dedup();
        both.retain(|&s| self.slots[s].native.is_some() || !self.slots[s].held.is_empty());
        let mut fed: Vec<(usize, Vec<Held>)> = vec![];
        for slot in both {
            self.put_on(e, slot);
            fed.push((slot, self.slots[slot].held.clone()));
        }
        loop {
            for (slot, held) in &fed {
                let extent = self.slots[*slot].extent;
                self.slots[*slot] = Slot { native: None, held: held.clone(), extent };
            }
            let start: Vec<Vec<(Buf, usize)>> = writers
                .iter()
                .map(|&n| {
                    self.state_on(e, n);
                    let backend = &self.engines[e].backend;
                    let copy = self.states[n].copies.get_mut(&e).expect("made current");
                    copy.buffers
                        .iter()
                        .map(|(b, w)| {
                            let k = copy
                                .spare
                                .iter()
                                .position(|s| s.1 == *w && Arc::strong_count(&s.0) == 1);
                            let into = k.map(|k| copy.spare.swap_remove(k).0);
                            (backend.copy(b, *w, into), *w)
                        })
                        .collect()
                })
                .collect();
            let mut counted: HashMap<usize, Counted> = HashMap::new();
            let mut emissions: Vec<(usize, Buf)> = vec![];
            for &(n, f) in calls {
                self.words_call(n, f, e, rows, &mut counted, &mut emissions);
                self.mark_extents(n, f);
            }
            // The checks, in one wait: each emission's count and the bindings each state's
            // growth decides on; with them, the values written here that the host reads.
            let mut reads: Vec<(Buf, usize)> =
                emissions.iter().map(|(_, c)| (c.clone(), 1)).collect();
            let mut decides: Vec<(usize, usize)> = vec![];
            for &n in &writers {
                for k in self.dynamic[n].grow_reads() {
                    let (buf, words) = self.states[n].copies[&e].buffers[k].clone();
                    reads.push((buf, words));
                    decides.push((n, k));
                }
            }
            // And the bindings a node's code marks a refusal in.
            let mut refusers: Vec<usize> = vec![];
            for &(n, _) in calls {
                let ks = self.dynamic[n].refusal_reads();
                if ks.is_empty() || refusers.contains(&n) {
                    continue;
                }
                refusers.push(n);
                for k in ks {
                    let (buf, words) = self.states[n].copies[&e].buffers[k].clone();
                    reads.push((buf, words));
                    decides.push((n, k));
                }
            }
            let checks = reads.len();
            let mut hosts: Vec<usize> = vec![];
            for &(n, f) in calls {
                let decl = &self.plan.nodes[n].decl.functions[f];
                for (p, &slot) in self.plan.nodes[n].slots.iter().enumerate() {
                    if decl.writes_output(p)
                        && self.host_reads.contains(&slot)
                        && !counted.contains_key(&slot)
                        && let Some(stored) = self.plan.ports[slot].stored
                        && let Some(h) = self.slots[slot].held.iter().find(|h| h.0 == e)
                    {
                        reads.push((h.1.clone(), h.2 * stored.words));
                        hosts.push(slot);
                    }
                }
            }
            let mut got: Vec<Vec<u32>> = (0..checks).map(|_| vec![]).collect();
            got.extend(hosts.iter().map(|&s| std::mem::take(&mut self.scratch[s])));
            if !reads.is_empty() {
                self.waits += 1;
                let refs: Vec<(&Buf, usize)> = reads.iter().map(|(b, w)| (b, *w)).collect();
                self.engines[e].backend.read(&refs, &mut got);
            }
            let host_words = got.split_off(checks);
            let mut again = false;
            let mut emitted = vec![0; emissions.len()];
            for (j, (slot, _)) in emissions.iter().enumerate() {
                let n = got[j][0] as usize;
                let room = self.emit_room.get_mut(slot).expect("given room");
                again |= n > (*room).max(1);
                *room = n;
                emitted[j] = n;
            }
            let mut cache: HashMap<(usize, usize), Vec<u32>> = decides
                .into_iter()
                .zip(got.drain(emissions.len()..))
                .collect();
            for &n in &refusers {
                let backend = &self.engines[e].backend;
                let copy = &self.states[n].copies[&e];
                let mut read = |k: usize| {
                    cache.get(&(n, k)).cloned().unwrap_or_else(|| {
                        let (buf, words) = &copy.buffers[k];
                        backend.download(buf, *words)
                    })
                };
                self.inside = Some(n);
                if let Some(reason) = self.dynamic[n].refused(&mut read) {
                    refuse(reason);
                }
                self.inside = None;
            }
            let mut grown = vec![];
            for &n in &writers {
                self.states[n].stale = true;
                self.states[n].changes += 1;
                let mut waited = 0;
                let backend = &self.engines[e].backend;
                let copy = &self.states[n].copies[&e];
                let mut read = |k: usize| {
                    cache.remove(&(n, k)).unwrap_or_else(|| {
                        waited += 1;
                        let (buf, words) = &copy.buffers[k];
                        backend.download(buf, *words)
                    })
                };
                self.inside = Some(n);
                let more = self.dynamic[n].grow(&mut read);
                self.inside = None;
                self.waits += waited;
                if let Some(more) = more {
                    let backend = &self.engines[e].backend;
                    self.states[n].copies.get_mut(&e).unwrap().buffers =
                        more.iter().map(|w| (backend.upload(w), w.len())).collect();
                    grown.push(n);
                }
            }
            if !again && grown.is_empty() {
                for (slot, c) in counted {
                    let n = emitted[c.emission];
                    self.slots[slot]
                        .held
                        .iter_mut()
                        .filter(|h| h.0 == e)
                        .for_each(|h| h.2 = n);
                }
                for (slot, words) in hosts.into_iter().zip(host_words) {
                    self.host_value(slot, words);
                }
                for (&n, start) in writers.iter().zip(start) {
                    self.states[n].copies.get_mut(&e).unwrap().spare = start;
                }
                return;
            }
            for (slot, words) in hosts.into_iter().zip(host_words) {
                self.scratch[slot] = words;
            }
            for (&n, start) in writers.iter().zip(start) {
                if !grown.contains(&n) {
                    let copy = self.states[n].copies.get_mut(&e).unwrap();
                    copy.spare = std::mem::replace(&mut copy.buffers, start);
                }
            }
        }
    }

    /// Runs function `f` of node `n`, built for engine `e`, which holds words, as part of a
    /// unit: an items input counted on the device in this unit is read there, and each counter
    /// of what it emits is added to `emissions`.
    #[allow(clippy::too_many_arguments)]
    fn words_call(
        &mut self,
        n: usize,
        f: usize,
        e: usize,
        rows: [u32; 2],
        counted: &mut HashMap<usize, Counted>,
        emissions: &mut Vec<(usize, Buf)>,
    ) {
        let binds = self.built[&(n, f, e)].1.clone();
        let extent = self.known_extent(n, f);
        let rows = [rows[0].min(extent[1]), rows[1].min(extent[1])];
        let decl = &self.plan.nodes[n].decl.functions[f];
        let domain = decl.domain;
        // The slots it scatters into: grids, filled even when nothing lands.
        let scatters: Vec<(usize, Extent)> = decl
            .writes
            .iter()
            .filter_map(|w| match *w {
                Write::Output { port, how: Out::Scatter(_, x) } => Some((self.plan.nodes[n].slots[port], x)),
                _ => None,
            })
            .collect();
        let scattered: Vec<(usize, usize)> = scatters
            .into_iter()
            .map(|(slot, x)| (slot, self.extent_now(n, x).map_or(0, |[w, h]| w as usize * h as usize)))
            .collect();
        let mut on_device = None;
        let count = match domain {
            Domain::Items { input } => {
                let slot = self.plan.nodes[n].bound[input].expect("an items input is needed");
                match counted.get(&slot) {
                    Some(c) => {
                        on_device = Some(c.clone());
                        c.room
                    }
                    None => self.put_on(e, slot),
                }
            }
            Domain::Once => 1,
            Domain::Grid(_) => extent[0] as usize * (rows[1] - rows[0]) as usize,
            Domain::Open => unreachable!("an open function is compiled into its callers"),
        };
        if count == 0 && scattered.is_empty() {
            // Nothing to call: what it emits is no items, what it writes per call none.
            for b in &binds {
                if let Bind::Emit(slot) | Bind::Output(slot) = *b {
                    let buf = self.engines[e].backend.alloc(1);
                    self.slots[slot] = Slot { native: None, held: vec![(e, buf, 0)], extent: None };
                }
            }
            return;
        }
        // Built code binds the slots bound when it was built: an iterated input, rebound to the
        // value fed after the first round, is bound to that value instead of its first one.
        let fed: Vec<(usize, usize)> = self
            .rounds
            .iter()
            .flat_map(|r| &r.fed)
            .filter(|f| f.input.0 == n && self.plan.nodes[n].bound[f.input.1] == Some(f.slot))
            .map(|f| (f.first, f.slot))
            .collect();
        let mut outs = vec![];
        let mut emitted: Vec<(usize, Buf, usize)> = vec![];
        let mut owned: Vec<Option<Buf>> = vec![];
        for b in &binds {
            owned.push(match *b {
                Bind::System => None,
                Bind::State(m, k) => {
                    self.state_on(e, m);
                    Some(
                        self.states[m].copies[&e]
                            .buffers
                            .get(k)
                            .map(|b| b.0.clone())
                            .unwrap_or_else(|| {
                                panic!(
                                    "{} gives no words for its binding {k}",
                                    self.plan.nodes[m].id
                                )
                            }),
                    )
                }
                Bind::Input(slot) => {
                    let slot = fed.iter().find(|f| f.0 == slot).map_or(slot, |f| f.1);
                    self.put_on(e, slot);
                    let h = self.slots[slot].held.iter().find(|h| h.0 == e).unwrap();
                    Some(h.1.clone())
                }
                Bind::Output(slot) => {
                    let stored = self.plan.ports[slot].stored.expect("checked");
                    // A scatter fills its grid; any other output holds one per call.
                    let grid = scattered.iter().find(|s| s.0 == slot).map(|s| s.1);
                    let scatters = grid.is_some();
                    let len = grid.unwrap_or(count);
                    let buf = match self.spare(slot, e, len) {
                        Some(buf) => buf,
                        None => self.engines[e].backend.alloc(len * stored.words),
                    };
                    outs.push((slot, buf.clone(), len, scatters));
                    Some(buf)
                }
                Bind::Emit(slot) => {
                    let words = self.plan.ports[slot].stored.expect("checked").words;
                    let room = (*self.emit_room.entry(slot).or_insert(64)).max(1);
                    let buf = self.engines[e].backend.alloc(room * words);
                    emitted.push((slot, buf.clone(), room));
                    Some(buf)
                }
                Bind::Length(slot) => {
                    let slot = fed.iter().find(|f| f.0 == slot).map_or(slot, |f| f.1);
                    match counted.get(&slot) {
                        Some(c) => Some(c.counter.clone()),
                        None => {
                            let len = self.put_on(e, slot);
                            Some(self.engines[e].backend.upload(&[len as u32]))
                        }
                    }
                }
                Bind::Keys(slot) if self.keyed(slot) => {
                    let len = scattered.iter().find(|s| s.0 == slot).expect("a scatter's keys").1;
                    let buf = self.engines[e].backend.alloc(len.max(1));
                    self.keys.insert(slot, Keys::Held(e, buf.clone(), len));
                    Some(buf)
                }
                Bind::Keys(_) => None,
                Bind::Empty(slot) => Some(self.engines[e].backend.upload(&[self.empty_now.contains(&slot) as u32])),
                Bind::Count(slot) => {
                    let buf = self.engines[e].backend.alloc(1);
                    let (_, items, room) = emitted
                        .iter()
                        .find(|x| x.0 == slot)
                        .expect("emit first")
                        .clone();
                    self.slots[slot] = Slot { native: None, held: vec![(e, items, room)], extent: None };
                    counted.insert(
                        slot,
                        Counted {
                            counter: buf.clone(),
                            room,
                            emission: emissions.len(),
                        },
                    );
                    emissions.push((slot, buf.clone()));
                    Some(buf)
                }
            });
        }
        let refs: Vec<Option<&Buf>> = owned.iter().map(Option::as_ref).collect();
        let calls = match (&on_device, domain) {
            (Some(c), _) => Calls::Counted(&c.counter, c.room),
            (None, Domain::Items { .. }) => Calls::Items(count),
            (None, Domain::Grid(_)) => Calls::Grid { extent, rows },
            (None, _) => Calls::Once,
        };
        self.engines[e]
            .backend
            .run(&self.built[&(n, f, e)].0, &refs, calls, extent);
        for (slot, buf, len, scatters) in outs {
            self.slots[slot] = Slot { native: None, held: vec![(e, buf, len)], extent: None };
            // One output per item: as many as the items counted on the device.
            if let Some(c) = &on_device
                && !scatters
            {
                counted.insert(slot, c.clone());
            }
        }
    }
}

/// The devices and APIs (indices) node `spec` runs on in a kernel of `kernel`'s devices: as it
/// states them, each defaulting only where one choice exists; one pair per device it names
/// (several split it), or one among all of its kernel's.
fn choose(
    lib: &Library,
    devices: &Devices,
    kernel: &[usize],
    spec: &crate::graph::NodeSpec,
    decl: &crate::Component,
) -> Result<Vec<(usize, usize)>, String> {
    if kernel.is_empty() {
        return Err("its kernel has no device (no API of the library reaches the host)".into());
    }
    if spec.on.is_empty() {
        return choose_among(lib, devices, kernel.to_vec(), spec, decl).map(|c| vec![c]);
    }
    let mut chosen = vec![];
    for d in &spec.on {
        let Some(&i) = kernel.iter().find(|&&i| devices.slots[i].name == d) else {
            return Err(format!("device `{d}` is not one of its kernel's"));
        };
        if chosen.iter().any(|&(c, _)| c == i) {
            return Err(format!("device `{d}` given twice"));
        }
        chosen.push(choose_among(lib, devices, vec![i], spec, decl)?);
    }
    Ok(chosen)
}

/// The device and API (indices) among devices `ds` for node `spec`.
fn choose_among(
    lib: &Library,
    devices: &Devices,
    ds: Vec<usize>,
    spec: &crate::graph::NodeSpec,
    decl: &crate::Component,
) -> Result<(usize, usize), String> {
    let described = |ds: &[usize]| {
        ds.iter()
            .map(|&d| {
                let apis: Vec<_> = devices.slots[d]
                    .apis
                    .iter()
                    .map(|&a| lib.apis[a].0)
                    .collect();
                format!("`{}` supports {}", devices.slots[d].name, apis.join(", "))
            })
            .collect::<Vec<_>>()
            .join("; ")
    };
    let mut pairs = vec![];
    for &d in &ds {
        for &a in &devices.slots[d].apis {
            if spec.api.as_deref().is_none_or(|x| x == lib.apis[a].0) {
                pairs.push((d, a));
            }
        }
    }
    if let (Some(api), true) = (&spec.api, pairs.is_empty()) {
        let which = if !spec.on.is_empty() {
            "its device"
        } else {
            "no device of its kernel"
        };
        return Err(format!("{which} supports API `{api}` ({})", described(&ds)));
    }
    let fitting: Vec<_> = pairs
        .iter()
        .copied()
        .filter(|&(_, a)| lib.has_code(decl, lib.apis[a].0))
        .collect();
    match (fitting.as_slice(), pairs.as_slice()) {
        ([one], _) | ([], [one]) => Ok(*one),
        ([], _) => Err(format!(
            "`{}` has code in none of the APIs of its kernel's devices ({})",
            spec.component,
            described(&ds)
        )),
        (many, _) => Err(format!(
            "several back ends fit; say which with `api` or `on` ({})",
            many.iter()
                .map(|&(d, a)| format!("`{}` on `{}`", lib.apis[a].0, devices.slots[d].name))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// The node and port index of `e`, among outputs or inputs.
fn find(nodes: &[Node], e: &End, outputs: bool) -> Result<(usize, usize), Invalid> {
    let n = nodes
        .iter()
        .position(|n| n.id == e.node)
        .ok_or(invalid(e, format!("no node `{}`", e.node)))?;
    let ports = if outputs {
        &nodes[n].decl.outputs
    } else {
        &nodes[n].decl.inputs
    };
    let p = ports.iter().position(|p| p.name == e.port).ok_or_else(|| {
        let names: Vec<_> = ports.iter().map(|p| p.name).collect();
        invalid(
            e,
            format!(
                "no {} `{}` (it has: {})",
                if outputs { "output" } else { "input" },
                e.port,
                names.join(", ")
            ),
        )
    })?;
    Ok((n, p))
}

/// Why `n` lacks inputs it needs: each one it always needs, and each group of alternatives
/// with none connected.
fn missing_inputs(n: &Node) -> Vec<Invalid> {
    let mut errors = vec![];
    let mut groups: Vec<&str> = vec![];
    for (i, port) in n.decl.inputs.iter().enumerate() {
        match port.need {
            Need::Always if n.bound[i].is_none() => errors.push(invalid(
                &n.id,
                format!("needs input `{}`, which is not connected", port.name),
            )),
            Need::OneOf(g) if !groups.contains(&g) => groups.push(g),
            _ => {}
        }
    }
    for g in groups {
        let group = (0..n.bound.len()).filter(|&i| n.decl.inputs[i].need == Need::OneOf(g));
        if group.clone().all(|i| n.bound[i].is_none()) {
            let names: Vec<_> = group
                .map(|i| format!("`{}`", n.decl.inputs[i].name))
                .collect();
            errors.push(invalid(
                &n.id,
                format!(
                    "needs one of its inputs {} connected ({g})",
                    names.join(", ")
                ),
            ));
        }
    }
    errors
}

/// Per slot, the (node, function) writing it.
fn writers(nodes: &[Node]) -> HashMap<usize, (usize, usize)> {
    // A shadow's outputs other than its open functions' are written by none.
    nodes
        .iter()
        .enumerate()
        .flat_map(|(n, node)| {
            node.slots.iter().enumerate().filter_map(move |(p, &s)| {
                let f = node.decl.functions.iter().position(|f| f.writes_output(p))?;
                Some((s, (n, f)))
            })
        })
        .collect()
}

/// Why a late or asynchronous edge cannot carry what output `out` gives (open functions if
/// `open`): it holds the empty value of its type in a frame with no value, so an open type
/// states one, and any other has a stored form to make it from and to keep it in.
pub(crate) fn carried_late(lib: &Library, out: &crate::Port, open: bool) -> Option<String> {
    match (open, out.empty.is_some(), out.stored.is_some()) {
        (true, false, _) => Some(format!(
            "{}, open functions whose type states no empty value (what a late or asynchronous edge holds in a frame with no value)",
            crate::input::type_name(lib, out)
        )),
        (false, _, false) => Some(format!(
            "{}, which has neither an empty value nor a stored form (one of which a late or asynchronous edge needs)",
            crate::input::type_name(lib, out)
        )),
        _ => None,
    }
}

/// The (shadow, engine) of `shadow_engines` whose state must be copied at a frame's start: its
/// original's state lives on that engine (so its writers write it in place) and one of them
/// runs before a function whose code calls the shadow, or in the same rounds. Code calling it
/// is followed through open functions and through reads a writer may be fused into.
fn shadow_copies(
    plan: &Plan,
    schedule: &[Call],
    rounds: &[Rounds],
    states: &[NodeState],
    shadow_engines: &HashMap<usize, HashSet<usize>>,
) -> HashSet<(usize, usize)> {
    let nodes = &plan.nodes;
    // The nodes whose code function (n, f) may hold.
    let reached = |n: usize, f: usize| {
        let (mut seen, mut todo) = (HashSet::from([(n, f)]), vec![(n, f)]);
        while let Some((m, g)) = todo.pop() {
            for r in &nodes[m].decl.functions[g].reads {
                let Read::Input { input, how } = *r else { continue };
                let Some(slot) = nodes[m].bound[input] else { continue };
                let Some(&(p, h)) = plan.writer.get(&slot).filter(|_| !plan.late.contains_key(&slot)) else { continue };
                let w = &nodes[p].decl.functions[h];
                let compiled_in = how == Access::Calls || (how == Access::AtOwn && w.pure);
                if compiled_in && seen.insert((p, h)) {
                    todo.push((p, h));
                }
            }
        }
        seen.into_iter().map(|c| c.0).collect::<HashSet<usize>>()
    };
    let in_rounds = |c: Call| rounds.iter().position(|r| r.body.contains(&c));
    let mut copy = HashSet::new();
    for (&s, engines) in shadow_engines {
        let o = plan.shadow[&s];
        for &e in engines {
            if states[o].owner != Some(e) {
                continue;
            }
            let callers: Vec<usize> = (0..schedule.len()).filter(|&i| reached(schedule[i].0, schedule[i].1).contains(&s)).collect();
            let writes = (0..schedule.len()).filter(|&i| {
                let (n, f) = schedule[i];
                n == o && nodes[n].decl.functions[f].writes_state()
            });
            let before = writes.into_iter().any(|w| {
                callers.iter().any(|&c| w < c || (in_rounds(schedule[w]).is_some() && in_rounds(schedule[w]) == in_rounds(schedule[c])))
            });
            if before {
                copy.insert((s, e));
            }
        }
    }
    // A shadow of a shadow holds that one's words of the frame before: copied where those
    // are the words of a node writing its state in place (not a copy of their own), along the
    // chain; earlier made first.
    let mut chained: Vec<(usize, usize)> = shadow_engines
        .iter()
        .filter(|&(&s, _)| plan.shadow[&s] != s && plan.shadow.get(&plan.shadow[&s]).is_some_and(|&o| o != plan.shadow[&s]))
        .flat_map(|(&s, es)| es.iter().map(move |&e| (s, e)))
        .collect();
    chained.sort();
    for (s, e) in chained {
        // Whether shadow `x`'s words on `e` are those of a node writing them in place.
        let mut x = plan.shadow[&s];
        let aliases = loop {
            if copy.contains(&(x, e)) {
                break false;
            }
            let o = plan.shadow[&x];
            match plan.shadow.get(&o) {
                Some(&y) if y != o => x = o,
                // Made again for what crossed or arrived: its words are given, copied to be safe.
                Some(_) => break true,
                None => break states[o].owner == Some(e),
            }
        };
        if aliases {
            copy.insert((s, e));
        }
    }
    copy
}

/// The id of the node made again as node `id` ended the frame before ([`shadows`]).
pub(crate) fn late_id(id: &str) -> String {
    format!("{id} as the frame before ended")
}

/// The id of the node made again for node `id` of another program, as it arrived
/// ([`arrived_shadows`]).
pub(crate) fn arrived_id(id: &str) -> String {
    format!("{id} as it arrived")
}

/// Makes the node of the empty value of the type of `port` (which states one) for `slot`, run
/// where node `beside` runs, and records it in `empty`; once per slot.
#[allow(clippy::too_many_arguments)]
fn empty_for(
    nodes: &mut Vec<Node>,
    exec: &mut Vec<Vec<usize>>,
    dynamic: &mut Vec<Box<dyn DynNode>>,
    slot_count: &mut usize,
    empty: &mut HashMap<usize, usize>,
    slot: usize,
    port: &crate::Port,
    beside: usize,
    lib: &Library,
) {
    let Some(value) = port.empty else { return };
    if empty.contains_key(&slot) {
        return;
    }
    empty.insert(slot, nodes.len());
    nodes.push(Node {
        id: format!("the empty {}", port.ty_name),
        decl: empty_node(port, value, lib),
        knobs: Knobs::default(),
        bound: vec![],
        slots: vec![*slot_count],
    });
    *slot_count += 1;
    exec.push(exec[beside].clone());
    dynamic.push(Box::new(NotCalled));
}

/// Open functions arriving from another program, as a reading program holds them.
/// Per node and per slot of a program compiled anew, the same one of the running program it
/// takes over from ([`Program::mapping`]).
struct Mapping {
    nodes: Vec<Option<usize>>,
    slots: Vec<Option<usize>>,
}

struct Arriving {
    /// For an observed edge a producer reads: the observation's name, whose handle these
    /// open functions are.
    observed: Option<String>,
    tap: asynchronous::Tap,
    /// The slot they are read from: the first node's output.
    root: usize,
    /// The nodes made again, in the order their words arrive.
    shadows: Vec<usize>,
    /// The nodes giving the stored values their open functions read ([`Carried`]), in the
    /// order their words arrive after the nodes'.
    carried: Vec<usize>,
    /// The slots of the nodes made again that may hold their type's empty value, in the order
    /// whether each does arrives after the values ([`asynchronous::empties`]).
    empties: Vec<usize>,
    /// Each of their functions with its index among its component's own, by which the node
    /// object is called.
    own: Vec<(Call, usize)>,
}

/// The state words of several nodes ([`Program::closure_of`]) as their layout (per entry its
/// count of bindings and each one's length) and all their words after each other.
fn laid_out(states: &[Vec<Vec<u32>>]) -> (Vec<u32>, Vec<u32>) {
    let (mut layout, mut words) = (vec![], vec![]);
    for bindings in states {
        layout.push(bindings.len() as u32);
        layout.extend(bindings.iter().map(|w| w.len() as u32));
        words.extend(bindings.iter().flatten());
    }
    (layout, words)
}

/// What [`laid_out`] laid out: per entry, its bindings' contents.
fn taken_apart(layout: &[u32], mut words: &[u32]) -> Vec<Vec<Vec<u32>>> {
    let (mut states, mut lengths) = (vec![], layout.iter().map(|&n| n as usize));
    while let Some(bindings) = lengths.next() {
        let binding = |len| {
            let (w, rest) = words.split_at(len);
            words = rest;
            w.to_vec()
        };
        states.push(lengths.by_ref().take(bindings).map(binding).collect());
    }
    states
}

/// The state words of several nodes as one sequence ([`Program::closure_words`]): their
/// layout's length, their layout, their words.
fn encode_states(states: &[Vec<Vec<u32>>]) -> Vec<u32> {
    let (layout, words) = laid_out(states);
    [vec![layout.len() as u32], layout, words].concat()
}

/// What [`encode_states`] made one sequence of.
fn decode_states(words: &[u32]) -> Vec<Vec<Vec<u32>>> {
    let (layout, words) = words[1..].split_at(words[0] as usize);
    taken_apart(layout, words)
}

/// For each output of an arriving node carrying open functions: the nodes they are made over
/// in the program they come from, made again here as shadows of themselves ([`Plan::shadow`]:
/// the same component and knobs, open functions only, each calling the next as there), their
/// state given at each run's start from the words that arrived ([`Program::carry_arrived`]);
/// every input bound to the output bound to the first one's instead, with the empty value of
/// the type for a run in which none arrived ([`Plan::empty`]). A stored value they read
/// arrives beside their words and is given by a node of its own ([`Carried`]).
#[allow(clippy::too_many_arguments)]
fn arrived_shadows(
    nodes: &mut Vec<Node>,
    exec: &mut Vec<Vec<usize>>,
    dynamic: &mut Vec<Box<dyn DynNode>>,
    slot_count: &mut usize,
    arrivals: &[Arrival],
    lib: &Library,
    shadow: &mut HashMap<usize, usize>,
    empty: &mut HashMap<usize, usize>,
) -> Result<Vec<Arriving>, Vec<Invalid>> {
    let mut errors = vec![];
    let mut arriving = vec![];
    for a in arrivals {
        let Some(n) = nodes.iter().position(|x| x.id == a.node) else { continue };
        for (port, called, tap) in a.opened() {
            let first = nodes.len();
            let mut own = vec![];
            for c in &called {
                let Some(mut decl) = lib.component(&c.component).map(|d| crate::parts::declared(d, &c.held)) else {
                    errors.push(invalid(&c.id, format!("no component `{}` in the library", c.component)));
                    continue;
                };
                let mut knobs = crate::parts::knobs(
                    Knobs { values: decl.knobs.iter().map(|k| (k.name, k.default)).collect(), ..Knobs::default() },
                    &decl,
                    &c.held,
                );
                for (name, value) in &c.knobs {
                    if let Some(k) = knobs.values.iter_mut().find(|(k, _)| k == name) {
                        k.1 = *value;
                    }
                }
                own.extend(
                    (0..decl.functions.len())
                        .filter(|&f| decl.functions[f].domain == Domain::Open)
                        .enumerate()
                        .map(|(g, f)| ((nodes.len(), g), f)),
                );
                decl.functions.retain(|f| f.domain == Domain::Open);
                let slots = (*slot_count..*slot_count + decl.outputs.len()).collect();
                *slot_count += decl.outputs.len();
                shadow.insert(nodes.len(), nodes.len());
                dynamic.push((decl.new)(&knobs));
                exec.push(exec[n].clone());
                nodes.push(Node {
                    id: arrived_id(&c.id),
                    bound: vec![None; decl.inputs.len()],
                    decl,
                    knobs,
                    slots,
                });
            }
            if !errors.is_empty() {
                continue;
            }
            for (i, c) in called.iter().enumerate() {
                for &(input, k, out) in &c.calls {
                    let slot = nodes[first + k].slots[out];
                    nodes[first + i].bound[input] = Some(slot);
                }
            }
            // Each stored value read, given by a node of its own to every input reading it.
            let mut carried: Vec<usize> = vec![];
            for (v, (id, input)) in asynchronous::values(&called).into_iter().enumerate() {
                let i = called.iter().position(|c| c.id == id).expect("a node made again");
                let port = nodes[first + i].decl.inputs[input].clone();
                let id = format!("{id}.{} as it arrived", port.name);
                carried.push(carried_node(nodes, exec, dynamic, slot_count, id, port, n, lib));
                debug_assert_eq!(carried.len(), v + 1);
            }
            for (i, c) in called.iter().enumerate() {
                for &(input, v) in &c.reads {
                    nodes[first + i].bound[input] = Some(nodes[carried[v]].slots[0]);
                }
            }
            let root = nodes[first].slots[port_of(&nodes[n], &nodes[first], port)];
            let from = nodes[n].slots[port];
            for node in nodes.iter_mut() {
                for b in node.bound.iter_mut().filter(|b| **b == Some(from)) {
                    *b = Some(root);
                }
            }
            let out = nodes[n].decl.outputs[port].clone();
            // Checked when the graph was split for an asynchronous edge; an observation of a
            // type with no empty value holds none in a frame in which nothing arrived.
            assert!(out.empty.is_some() || a.observed.is_some(), "checked when the graph was split");
            if out.empty.is_some() {
                empty_for(nodes, exec, dynamic, slot_count, empty, root, &out, n, lib);
            }
            // Open functions they call that may hold the empty value of their type there.
            let mut empties = vec![];
            for (id, o) in asynchronous::empties(&called) {
                let i = called.iter().position(|c| c.id == id).expect("a node made again");
                let (slot, out) = (nodes[first + i].slots[o], nodes[first + i].decl.outputs[o].clone());
                empty_for(nodes, exec, dynamic, slot_count, empty, slot, &out, n, lib);
                empties.push(slot);
            }
            arriving.push(Arriving { observed: a.observed.clone(), tap, root, shadows: (first..first + called.len()).collect(), carried, empties, own });
        }
    }
    if errors.is_empty() { Ok(arriving) } else { Err(errors) }
}

/// Open functions carried across a gate, as the program holds them.
#[derive(Clone)]
struct Crossed {
    /// The gate's node.
    gate: usize,
    /// The slot it is bound to: the open functions on the near side.
    source: usize,
    /// The nodes they are made over on the near side, in the order their words cross.
    closure: Vec<usize>,
    /// The nodes made again on the far side, in the same order.
    shadows: Vec<usize>,
    /// The stored values their open functions read, each once: (node, input) on the near side,
    /// their words crossing after the nodes'.
    values: Vec<(usize, usize)>,
    /// The nodes giving each of them on the far side ([`Carried`]), in the same order.
    carried: Vec<usize>,
    /// The slots of the nodes they are made over that may hold their type's empty value (open
    /// functions called through a late or asynchronous edge): (near side, far side), whether
    /// each does crossing after the values.
    empties: Vec<(usize, usize)>,
}

/// How far the walk over the nodes open functions carried across a gate are made over came.
enum Walk {
    /// Those nodes, the stored values they read (node, input) and the outputs that may hold
    /// their type's empty value (node, output).
    Ready(Vec<usize>, Vec<(usize, usize)>, Vec<(usize, usize)>),
    /// They call open functions carried across a gate not crossed yet.
    Wait,
    /// They call the open functions of the late edge `late_open[k]`, not made yet.
    Late(usize),
}

/// Per gate carrying open functions ([`gate::Gate::open`]): the nodes those functions are
/// made over (their node, then every node they call, at any depth: through a late edge the
/// nodes made as its source ended the frame before ([`shadows`], made here when a gate needs
/// them, `of` and `late_done`), through an asynchronous one those made as they arrived
/// ([`arrived_shadows`])), made again past the gate ([`gate::across`]: the same component and
/// knobs, open functions only, each calling the next as there), their state given whenever
/// the gate has carried their words ([`Program::cross_closure`]); a stored value they read
/// crosses beside those words, each once, and is given on the far side by a node of its own
/// ([`Carried`]); an output that may hold its type's empty value is made so past the gate where
/// it held it ([`Crossed::empties`]); every input bound to the gate, in this frame or late
/// (`late_open`), bound to the first one's output instead. Returns the gates, the functions of
/// the nodes made again with their index among their component's own (`arrived_own`: those of
/// the nodes made for what arrived), and per gate the node and output its readers call now.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn crossed_shadows(
    nodes: &mut Vec<Node>,
    exec: &mut Vec<Vec<usize>>,
    dynamic: &mut Vec<Box<dyn DynNode>>,
    slot_count: &mut usize,
    gates: &[gate::Gate],
    arrivals: &[Arrival],
    late_open: &mut [((usize, usize), (usize, usize))],
    late_done: &mut [bool],
    late_stored: &mut Vec<((usize, usize), LateOf)>,
    of: &mut HashMap<usize, usize>,
    empty: &mut HashMap<usize, usize>,
    arrived_own: &HashMap<Call, usize>,
    lib: &Library,
) -> Result<(Vec<Crossed>, HashMap<Call, usize>, HashMap<usize, (usize, usize)>), Vec<Invalid>> {
    let arrived = |nodes: &[Node], n: usize| arrivals.iter().any(|a| a.node == nodes[n].id);
    let mut pending: Vec<usize> = (0..nodes.len())
        .filter(|&n| gates.iter().any(|g| g.open && g.node == nodes[n].id) && !arrived(nodes, n))
        .collect();
    let (mut errors, mut crossed, mut own, mut root_of) = (vec![], vec![], HashMap::new(), HashMap::new());
    // A gate whose open functions call ones carried across another gate waits for that one.
    while !pending.is_empty() {
        let before = pending.len();
        let mut k = 0;
        while k < pending.len() {
            let g = pending[k];
            let Some(source) = nodes[g].bound[0].filter(|&s| s != usize::MAX) else {
                pending.remove(k);
                continue;
            };
            // Whether the open functions of node `o` call, at any depth, ones not crossed yet.
            let calls_pending = |nodes: &[Node], o: usize| {
                let (mut seen, mut todo) = (HashSet::from([o]), vec![o]);
                while let Some(m) = todo.pop() {
                    if pending.contains(&m) {
                        return true;
                    }
                    for f in nodes[m].decl.functions.iter().filter(|f| f.domain == Domain::Open) {
                        for r in &f.reads {
                            let Read::Input { input, how: Access::Calls } = *r else { continue };
                            let Some(slot) = nodes[m].bound[input].filter(|&s| s != usize::MAX) else { continue };
                            let p = output_of(nodes, slot).expect("an output's slot").0;
                            if seen.insert(p) {
                                todo.push(p);
                            }
                        }
                    }
                }
                false
            };
            let walk = |nodes: &[Node]| -> Result<Walk, String> {
                let (first, port) = output_of(nodes, source).expect("an output's slot");
                let mut list = vec![first];
                let mut values: Vec<(usize, usize)> = vec![];
                let mut picks: Vec<(usize, usize)> = vec![];
                if empty.contains_key(&source) {
                    picks.push((first, port));
                }
                let mut i = 0;
                while i < list.len() {
                    let m = list[i];
                    for f in nodes[m].decl.functions.iter().filter(|f| f.domain == Domain::Open) {
                        for r in &f.reads {
                            let Read::Input { input, how } = *r else { continue };
                            let name = nodes[m].decl.inputs[input].name;
                            if how != Access::Calls {
                                let port = &nodes[m].decl.inputs[input];
                                if nodes[m].bound[input].is_some() && port.stored.is_none() {
                                    return Err(format!(
                                        "mismatched types: open functions carried across a gate read {}, which has no stored form to cross beside their state ({}.{name})",
                                        crate::input::type_name(lib, port), nodes[m].id
                                    ));
                                }
                                if nodes[m].bound[input].is_some() && !values.contains(&(m, input)) {
                                    values.push((m, input));
                                }
                                continue;
                            }
                            let slot = match nodes[m].bound[input] {
                                None => continue,
                                Some(usize::MAX) => {
                                    // Through a late edge: the nodes made as its source ended
                                    // the frame before, once what they call has crossed.
                                    let l = late_open.iter().position(|l| l.0 == (m, input)).expect("a late input of open functions");
                                    return Ok(if calls_pending(nodes, late_open[l].1.0) { Walk::Wait } else { Walk::Late(l) });
                                }
                                Some(slot) => slot,
                            };
                            let (p, port) = output_of(nodes, slot).expect("an output's slot");
                            if pending.contains(&p) {
                                return Ok(Walk::Wait);
                            }
                            if empty.contains_key(&slot) && !picks.contains(&(p, port)) {
                                picks.push((p, port));
                            }
                            if !list.contains(&p) {
                                list.push(p);
                            }
                        }
                    }
                    i += 1;
                }
                Ok(Walk::Ready(list, values, picks))
            };
            let (list, reads, picks) = match walk(nodes) {
                Ok(Walk::Ready(list, values, picks)) => (list, values, picks),
                Ok(Walk::Wait) => {
                    k += 1;
                    continue;
                }
                Ok(Walk::Late(l)) => {
                    let late = (&*late_open, &mut *late_done, &[l][..]);
                    if let Err(e) = shadows_in_order(nodes, exec, dynamic, slot_count, late_stored, late, lib, of, empty) {
                        errors.extend(e);
                        pending.remove(k);
                    }
                    continue;
                }
                Err(reason) => {
                    errors.push(invalid(&nodes[g].id, reason));
                    pending.remove(k);
                    continue;
                }
            };
            pending.remove(k);
            // The index among its component's own of function `f` of node `c` (a node made
            // again as another ended the frame before: that one's).
            let theirs = |own: &HashMap<Call, usize>, nodes: &[Node], mut c: usize, mut f: usize| loop {
                if let Some(&t) = own.get(&(c, f)).or(arrived_own.get(&(c, f))) {
                    return t;
                }
                match of.iter().find(|&(_, &s)| s == c) {
                    Some((&o, _)) => {
                        f = (0..nodes[o].decl.functions.len()).filter(|&h| nodes[o].decl.functions[h].domain == Domain::Open).nth(f).expect("its shadow's");
                        c = o;
                    }
                    None => return f,
                }
            };
            let first = nodes.len();
            for &c in &list {
                let mut decl = nodes[c].decl.clone();
                let opens: Vec<usize> = (0..decl.functions.len()).filter(|&f| decl.functions[f].domain == Domain::Open).collect();
                for (h, &f) in opens.iter().enumerate() {
                    let t = theirs(&own, nodes, c, f);
                    own.insert((nodes.len(), h), t);
                }
                decl.functions.retain(|f| f.domain == Domain::Open);
                let slots = (*slot_count..*slot_count + decl.outputs.len()).collect();
                *slot_count += decl.outputs.len();
                dynamic.push((nodes[c].decl.new)(&nodes[c].knobs));
                exec.push(exec[c].clone());
                let id = gate::across(&nodes[c].id, &nodes[g].id);
                let (knobs, inputs) = (nodes[c].knobs.clone(), decl.inputs.len());
                nodes.push(Node { id, bound: vec![None; inputs], decl, knobs, slots });
            }
            for (i, &c) in list.iter().enumerate() {
                let called: Vec<usize> = nodes[first + i]
                    .decl
                    .functions
                    .iter()
                    .flat_map(|f| f.reads.iter())
                    .filter_map(|r| match *r {
                        Read::Input { input, how: Access::Calls } => Some(input),
                        _ => None,
                    })
                    .collect();
                for input in called {
                    let Some(slot) = nodes[c].bound[input] else { continue };
                    let (p, port) = output_of(nodes, slot).expect("an output's slot");
                    let k = list.iter().position(|&x| x == p).expect("in the closure");
                    nodes[first + i].bound[input] = Some(nodes[first + k].slots[port]);
                }
            }
            // Each stored value read crosses once (the same slot read by several inputs), given
            // past the gate by a node of its own to every input reading it there.
            let (mut values, mut carried): (Vec<(usize, usize)>, Vec<usize>) = (vec![], vec![]);
            for (m, input) in reads {
                let bound = nodes[m].bound[input];
                let k = match values.iter().position(|&(a, b)| bound != Some(usize::MAX) && nodes[a].bound[b] == bound) {
                    Some(k) => k,
                    None => {
                        let port = nodes[m].decl.inputs[input].clone();
                        let id = gate::across(&format!("{}.{}", nodes[m].id, port.name), &nodes[g].id);
                        carried.push(carried_node(nodes, exec, dynamic, slot_count, id, port, g, lib));
                        values.push((m, input));
                        values.len() - 1
                    }
                };
                let i = list.iter().position(|&x| x == m).expect("in the closure");
                nodes[first + i].bound[input] = Some(nodes[carried[k]].slots[0]);
            }
            let port = nodes[list[0]].slots.iter().position(|&x| x == source).expect("its output");
            let (from, root) = (nodes[g].slots[0], nodes[first].slots[port]);
            for node in nodes.iter_mut() {
                for b in node.bound.iter_mut().filter(|b| **b == Some(from)) {
                    *b = Some(root);
                }
            }
            for l in late_open.iter_mut().filter(|l| l.1 == (g, 0)) {
                l.1 = (first, port);
            }
            root_of.insert(g, (first, port));
            // Each output that may hold its type's empty value holds it past the gate where it
            // held it on the near side.
            let mut empties = vec![];
            for (p, o) in picks {
                let far = first + list.iter().position(|&x| x == p).expect("in the closure");
                let (slot, out) = (nodes[far].slots[o], nodes[far].decl.outputs[o].clone());
                empty_for(nodes, exec, dynamic, slot_count, empty, slot, &out, g, lib);
                empties.push((nodes[p].slots[o], slot));
            }
            crossed.push(Crossed {
                gate: g,
                source,
                closure: list.clone(),
                shadows: (first..first + list.len()).collect(),
                values,
                carried,
                empties,
            });
        }
        if pending.len() == before {
            for &g in &pending {
                errors.push(invalid(&nodes[g].id, "its open functions call themselves across gates"));
            }
            break;
        }
    }
    if errors.is_empty() { Ok((crossed, own, root_of)) } else { Err(errors) }
}

/// The index among `made`'s outputs of output `port` of `arrival` (same name).
fn port_of(arrival: &Node, made: &Node, port: usize) -> usize {
    let name = arrival.decl.outputs[port].name;
    made.decl.outputs.iter().position(|p| p.name == name).expect("the source's own output")
}

/// The node and output whose slot `slot` is, among `nodes`.
fn output_of(nodes: &[Node], slot: usize) -> Option<(usize, usize)> {
    nodes
        .iter()
        .enumerate()
        .find_map(|(n, node)| Some((n, node.slots.iter().position(|&s| s == slot)?)))
}

/// A node made only by the system and never called natively: what native code needs of it,
/// the system gives without it.
struct NotCalled;

impl DynNode for NotCalled {
    fn call(&mut self, _: usize, _: &mut Io) {
        unreachable!("the system gives this node's value itself")
    }
}

fn made_by_the_system(_: &Knobs) -> Box<dyn DynNode> {
    Box::new(NotCalled)
}

/// A stored value open functions read, given where they are made again over words that
/// crossed or arrived: the words given last, in its type's stored form (whole elements of it;
/// none: the value of no words).
struct Carried {
    port: crate::Port,
    words: Vec<u32>,
}

impl DynNode for Carried {
    fn call(&mut self, _: usize, io: &mut Io) {
        let stored = self.port.stored.expect("a carried value is stored");
        let whole = self.words.len() - self.words.len() % stored.words.max(1);
        io.outputs[0] = Some((stored.download)(&self.words[..whole], None));
    }

    fn takes_words(&self) -> bool {
        true
    }

    fn words(&self) -> Vec<Vec<u32>> {
        vec![self.words.clone()]
    }

    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.words = words.into_iter().next().unwrap_or_default();
    }
}

/// Makes the node giving a stored value that crossed or arrived ([`Carried`]) as node `id`, of
/// the type of `port`, run where node `beside` runs (the gate or arriving node, any native
/// API); returns it. Its one function, once a run, writes the value whole.
#[allow(clippy::too_many_arguments)]
fn carried_node(
    nodes: &mut Vec<Node>,
    exec: &mut Vec<Vec<usize>>,
    dynamic: &mut Vec<Box<dyn DynNode>>,
    slot_count: &mut usize,
    id: String,
    port: crate::Port,
    beside: usize,
    lib: &Library,
) -> usize {
    let decl = crate::Component {
        doc: "Gives a stored value open functions read, as it crossed or arrived.",
        inputs: vec![],
        outputs: vec![crate::Port { need: Need::Always, asynchronous: false, within: vec![], ..port.clone() }],
        knobs: vec![],
        functions: vec![crate::FnDecl {
            name: "give",
            domain: Domain::Once,
            reads: vec![],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: false,
            apis: lib.apis.iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
        }],
        new: made_by_the_system,
        code: vec![],
        meta: &[],
        known: crate::known::none,
        cases: Default::default(),
    };
    dynamic.push(Box::new(Carried { port, words: vec![] }));
    exec.push(exec[beside].clone());
    nodes.push(Node { id, decl, knobs: Knobs::default(), bound: vec![], slots: vec![*slot_count] });
    *slot_count += 1;
    nodes.len() - 1
}

/// The system's node of the empty value of the type of `port` (stated as `empty`): one open
/// function writing an output named `value`, its code the type's, for every native API and
/// every API the type states code for.
fn empty_node(port: &crate::Port, empty: crate::Empty, lib: &Library) -> crate::Component {
    let mut apis: Vec<&'static str> = lib.apis.iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect();
    for &(a, _) in empty.code {
        if !apis.contains(&a) {
            apis.push(a);
        }
    }
    crate::Component {
        doc: "The empty value of a type of open functions.",
        inputs: vec![],
        outputs: vec![crate::Port {
            name: "value",
            need: Need::Always,
            asynchronous: false,
            within: vec![],
            // The optional functions its code defines; the others are its type's default.
            offers: port
                .type_fns
                .iter()
                .map(|f| f.name)
                .filter(|name| empty.code.iter().any(|(_, c)| c.contains(&format!("$self.value.{name}("))))
                .collect(),
            ..port.clone()
        }],
        knobs: vec![],
        functions: vec![crate::FnDecl {
            name: "empty",
            domain: Domain::Open,
            reads: vec![],
            writes: vec![Write::Output { port: 0, how: Out::Callable }],
            pure: true,
            apis,
        }],
        new: made_by_the_system,
        code: empty.code.to_vec(),
        meta: &[],
        known: crate::known::none,
        cases: Default::default(),
    }
}

/// What an input bound late carries as it stood at the end of the frame before: an output's
/// slot, or what another input bound late (node, input) held then.
#[derive(Clone, Copy)]
enum LateOf {
    Slot(usize),
    Input(usize, usize),
}

/// Makes the nodes of the late edges `which` (indices into `all`, `done` marking those made)
/// as [`shadows`] does, each once the open functions of its source, at any depth, call none
/// through a late edge not made yet: that one is made first, so the nodes made as the source
/// ended the frame before call the nodes made as that edge's source's did (functions two
/// frames old, and so on along a chain of late edges). Late edges calling each other in a
/// cycle would need as many frames as have run, and are refused by [`shadows`].
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn shadows_in_order(
    nodes: &mut Vec<Node>,
    exec: &mut Vec<Vec<usize>>,
    dynamic: &mut Vec<Box<dyn DynNode>>,
    slot_count: &mut usize,
    late_stored: &mut Vec<((usize, usize), LateOf)>,
    (all, done, which): (&[((usize, usize), (usize, usize))], &mut [bool], &[usize]),
    lib: &Library,
    of: &mut HashMap<usize, usize>,
    empty: &mut HashMap<usize, usize>,
) -> Result<(), Vec<Invalid>> {
    let mut errors = vec![];
    let mut stack: Vec<usize> = which.iter().rev().copied().collect();
    while let Some(&l) = stack.last() {
        if done[l] {
            stack.pop();
            continue;
        }
        // A late edge not made yet that the source's open functions call through.
        let mut waits = None;
        let (mut seen, mut todo) = (HashSet::from([all[l].1.0]), vec![all[l].1.0]);
        while let Some(m) = todo.pop() {
            for f in nodes[m].decl.functions.iter().filter(|f| f.domain == Domain::Open) {
                for r in &f.reads {
                    let Read::Input { input, how: Access::Calls } = *r else { continue };
                    match nodes[m].bound[input] {
                        None => {}
                        Some(usize::MAX) => {
                            if let Some(j) = all.iter().position(|x| x.0 == (m, input)).filter(|&j| !done[j]) {
                                waits.get_or_insert(j);
                            }
                        }
                        Some(slot) => {
                            if let Some((p, _)) = output_of(nodes, slot)
                                && seen.insert(p)
                            {
                                todo.push(p);
                            }
                        }
                    }
                }
            }
        }
        match waits {
            Some(j) if !stack.contains(&j) => stack.push(j),
            // In a cycle: made as far as it can be, the call through the cycle refused.
            _ => {
                done[l] = true;
                stack.pop();
                if let Err(e) = shadows(nodes, exec, dynamic, slot_count, late_stored, &[all[l]], lib, of, empty) {
                    errors.extend(e);
                }
            }
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

/// Binds each input of a late edge carrying open functions (`late_open`: input, source node
/// and output) to the output of a node the system makes as its source's state as it ended the
/// frame before ([`Plan::shadow`]): the same component, its open functions only. Every node
/// those functions call, at any depth, gets one too, called by it in its original's place;
/// a stored value they read is read late (`late_stored`): as it stood at the end of the frame
/// before, so one read late itself is given as it was two frames before. Records each shadow by its original
/// in `of` (made once, however many late edges reach it), and per slot so bound the node of
/// its type's empty value, the value in the first frame, in `empty`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn shadows(
    nodes: &mut Vec<Node>,
    exec: &mut Vec<Vec<usize>>,
    dynamic: &mut Vec<Box<dyn DynNode>>,
    slot_count: &mut usize,
    late_stored: &mut Vec<((usize, usize), LateOf)>,
    late_open: &[((usize, usize), (usize, usize))],
    lib: &Library,
    of: &mut HashMap<usize, usize>,
    empty: &mut HashMap<usize, usize>,
) -> Result<(), Vec<Invalid>> {
    let mut errors = vec![];
    let mut todo: Vec<usize> = late_open.iter().map(|&(_, (o, _))| o).collect();
    let mut made = vec![];
    while let Some(o) = todo.pop() {
        if of.contains_key(&o) {
            continue;
        }
        of.insert(o, nodes.len());
        made.push(o);
        let original = &nodes[o];
        let mut decl = original.decl.clone();
        decl.functions.retain(|f| f.domain == Domain::Open);
        for f in &decl.functions {
            for r in &f.reads {
                let Read::Input { input, how } = *r else { continue };
                match original.bound[input] {
                    // Made first unless the late edges call each other in a cycle.
                    Some(usize::MAX) if how == Access::Calls => errors.push(invalid(
                        format!("{}.{}", original.id, original.decl.inputs[input].name),
                        format!(
                            "a self-reference: the late edge into {}.{} carries open functions that call (through late edges) the open functions of {}, each call around the cycle asking for a frame further back, without end",
                            original.id, original.decl.inputs[input].name, original.id
                        ),
                    )),
                    Some(slot) if how == Access::Calls && slot != usize::MAX => {
                        todo.extend(output_of(nodes, slot).map(|(p, _)| p));
                    }
                    _ => {}
                }
            }
        }
        let slots = (*slot_count..*slot_count + decl.outputs.len()).collect();
        *slot_count += decl.outputs.len();
        let shadow = Node {
            id: late_id(&original.id),
            bound: vec![None; decl.inputs.len()],
            knobs: original.knobs.clone(),
            decl,
            slots,
        };
        dynamic.push((original.decl.new)(&original.knobs));
        nodes.push(shadow);
        exec.push(exec[o].clone());
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    for &o in &made {
        let s = of[&o];
        let reads: Vec<Read> = nodes[s].decl.functions.iter().flat_map(|f| f.reads.clone()).collect();
        for r in reads {
            let Read::Input { input, how } = r else { continue };
            let Some(slot) = nodes[o].bound[input] else { continue };
            if how == Access::Calls {
                let (p, port) = output_of(nodes, slot).expect("an output's slot");
                nodes[s].bound[input] = Some(nodes[of[&p]].slots[port]);
            } else if nodes[s].bound[input].is_none() {
                let of = if slot == usize::MAX { LateOf::Input(o, input) } else { LateOf::Slot(slot) };
                late_stored.push(((s, input), of));
                nodes[s].bound[input] = Some(usize::MAX);
            }
        }
    }
    // An output that may hold its type's empty value may hold it as the frame before ended.
    for &o in &made {
        for p in 0..nodes[o].slots.len() {
            if empty.contains_key(&nodes[o].slots[p]) {
                let (slot, out) = (nodes[of[&o]].slots[p], nodes[o].decl.outputs[p].clone());
                empty_for(nodes, exec, dynamic, slot_count, empty, slot, &out, o, lib);
            }
        }
    }
    for &((n, i), (o, port)) in late_open {
        let slot = nodes[of[&o]].slots[port];
        nodes[n].bound[i] = Some(slot);
        let out = nodes[o].decl.outputs[port].clone();
        empty_for(nodes, exec, dynamic, slot_count, empty, slot, &out, o, lib);
    }
    Ok(())
}

/// Checks that every function has code for the engine it runs on, that the engine offers what
/// it does, and that every value read on another engine can cross; returns the open functions
/// whose callable value a native caller reads, with that caller's engine.
fn place(
    plan: &Plan,
    engines: &[Engine],
    exec: &[Vec<usize>],
    states: &[NodeState],
    dynamic: &[Box<dyn DynNode>],
    errors: &mut Vec<Invalid>,
) -> Placed {
    let nodes = &plan.nodes;
    let mut native_open = HashMap::new();
    let mut shadow_engines: HashMap<usize, HashSet<usize>> = HashMap::new();
    // (node, function, engine it runs on) still to visit: every non-open function, then the
    // open functions they call, on their callers' engines.
    let mut todo: Vec<(usize, usize, usize)> = vec![];
    for (n, node) in nodes.iter().enumerate() {
        for (f, decl) in node.decl.functions.iter().enumerate() {
            if decl.domain != Domain::Open {
                todo.extend(exec[n].iter().map(|&e| (n, f, e)));
            }
        }
    }
    let mut seen = HashSet::new();
    while let Some((n, f, e)) = todo.pop() {
        if !seen.insert((n, f, e)) {
            continue;
        }
        let node = &nodes[n];
        let decl = &node.decl.functions[f];
        let engine = &engines[e];
        let (api, native) = (engine.api, engine.facts.native);
        if let Some(&o) = plan.shadow.get(&n) {
            // A shadow called by code holding words: its state is given on the caller's
            // engine, and the empty value's code is compiled in beside it. Called natively,
            // its value is its original's of the frame before (a native value of open
            // functions holds the state it was made over), so the original's function runs.
            let empty = (0..node.slots.len())
                .filter(|&p| decl.writes_output(p))
                .find_map(|p| plan.empty.get(&node.slots[p]));
            // A shadow of what arrived from another program is called natively as any node.
            if native && o != n {
                if let Some(g) = empty.and_then(|_| nodes[o].decl.functions.iter().position(|x| x.name == decl.name)) {
                    todo.push((o, g, e));
                }
                continue;
            }
            if native && !node.decl.functions.iter().any(|g| g.reads_state()) {
                // Its state is not read: nothing to give.
            } else if native && !dynamic[n].takes_words() {
                // Its open functions run where their caller runs, over its state in a form its
                // component gives: natively, from those words.
                errors.push(invalid(
                    plan.name(n, f),
                    format!("invalid in {api}: this node's functions are asked to run here, called natively by the node using them, but they arrive from another program together with the node's state, which its component keeps in a layout only the component knows, and the component has no code to rebuild that state here; so this connection is invalid"),
                ));
                continue;
            }
            if !native {
                shadow_engines.entry(n).or_default().insert(e);
            }
            if let Some(&z) = empty.filter(|_| !native) {
                todo.push((z, 0, e));
            }
        }
        if !decl.apis.contains(&api) || (!native && node.decl.code(api).is_none()) {
            errors.push(invalid(
                plan.name(n, f),
                format!("runs on `{}` and has no `{api}` code", engine.device),
            ));
            continue;
        }
        if decl.domain == Domain::Open {
            if native {
                native_open.insert((n, f), e);
            }
            // Called elsewhere than where its state lives: a caller holding words gets the
            // owner's words through the host (see `Program::state_on`), a native caller gets
            // them back as the node's state when the node can take them.
            if let Some(owner) = states[n].owner
                && owner != e
                && native
                && !dynamic[n].takes_words()
            {
                errors.push(invalid(
                    plan.name(n, f),
                    format!(
                        "invalid in {api}: this node's functions are asked to run in {}, called natively by the node using them, but its state lives in {}, kept in a layout only its component knows, and the component has no code to rebuild that state here; so this connection is invalid",
                        engine.on(),
                        engines[owner].on()
                    ),
                ));
                continue;
            }
        } else if !native {
            if let Err(reason) = engine.backend.offers(plan, n, f) {
                errors.push(invalid(plan.name(n, f), reason));
                continue;
            }
            for w in &decl.writes {
                if let Write::Output { port, .. } = *w {
                    let p = &node.decl.outputs[port];
                    if p.stored.and_then(|s| s.element(api)).is_none() {
                        errors.push(invalid(
                            plan.name(n, f),
                            format!("its output {} has no stored form in `{api}`", p.ty_name),
                        ));
                    }
                }
            }
        }
        for r in &decl.reads {
            let Read::Input { input, how } = *r else {
                continue;
            };
            // An unconnected input is not read: the node sees it is not there.
            let Some(slot) = node.bound[input] else {
                continue;
            };
            let (p, g) = plan.writer[&slot];
            let port = plan.writer_port(slot);
            let callable = plan.out_kind(p, g, port) == Out::Callable;
            let at = format!("{}.{}", node.id, node.decl.inputs[input].name);
            match (how, callable) {
                (Access::Calls, true) => todo.push((p, g, e)),
                (Access::Calls, false) => errors.push(invalid(
                    at,
                    "is called, and what is bound to it is stored, not open",
                )),
                (_, true) => errors.push(invalid(
                    at,
                    "is read as stored, and what is bound to it is open",
                )),
                (_, false) => {
                    // Rust values pass between native engines as they are; anything else
                    // crosses as words, which code holding words also needs a type for.
                    let from = &engines[exec[p][0]];
                    let stored = node.decl.inputs[input].stored;
                    let ok = if !native {
                        stored.and_then(|s| s.element(api)).is_some()
                    } else {
                        exec[p].iter().all(|&x| engines[x].facts.native) || stored.is_some()
                    };
                    if !ok {
                        errors.push(invalid(
                            at,
                            format!(
                                "{} is written in {}, read in {}, and has no stored form to cross",
                                node.decl.inputs[input].ty_name,
                                from.on(),
                                engine.on()
                            ),
                        ));
                    }
                }
            }
        }
    }
    (native_open, shadow_engines)
}

/// Whether a node of component `c` can be split across devices: every function it runs is
/// per index of a grid (each call's result depends on its own index only, so shares of the
/// rows can run anywhere) and writes no state, and each output can be joined through its
/// stored form.
fn splits(c: &crate::Component) -> Result<(), String> {
    for f in &c.functions {
        let per_index = matches!(f.domain, Domain::Grid(_))
            && !f.writes_state()
            && f.writes
                .iter()
                .all(|w| matches!(w, Write::Output { how: Out::One, .. }));
        if f.domain != Domain::Open && !per_index {
            return Err(format!(
                "is split across devices, and `{}` is not a function over a grid writing one value per index and no state",
                f.name
            ));
        }
        for w in &f.writes {
            if let Write::Output {
                port,
                how: Out::One,
            } = *w
                && c.outputs[port].stored.is_none()
            {
                return Err(format!(
                    "is split across devices, and its output {} has no stored form to join the shares",
                    c.outputs[port].ty_name
                ));
            }
        }
    }
    Ok(())
}

/// What a component must say of itself for the system to drive it (in `lib`'s APIs).
fn check_declaration(c: &crate::Component, lib: &Library) -> Result<(), String> {
    for (p, port) in c.outputs.iter().enumerate() {
        let writers = c.functions.iter().filter(|f| f.writes_output(p)).count();
        if writers != 1 {
            return Err(format!(
                "output `{}` is written by {writers} functions, not one",
                port.name
            ));
        }
    }
    for f in &c.functions {
        for r in &f.reads {
            if let Read::Input { input, .. } = r
                && *input >= c.inputs.len()
            {
                return Err(format!(
                    "`{}` reads input {input}, which does not exist",
                    f.name
                ));
            }
        }
        for w in &f.writes {
            if let Write::Output { port, .. } = w
                && *port >= c.outputs.len()
            {
                return Err(format!(
                    "`{}` writes output {port}, which does not exist",
                    f.name
                ));
            }
        }
        for e in f.extents() {
            match c.inputs.get(e.input) {
                None => return Err(format!("`{}` states a grid's extent from input {}, which does not exist", f.name, e.input)),
                Some(p) if p.stored.is_none() => {
                    return Err(format!("`{}` states a grid's extent from input `{}`, whose type has no stored form", f.name, p.name));
                }
                _ => {}
            }
        }
        if f.domain == Domain::Once
            && let Some(input) = f.reads.iter().find_map(|r| match *r {
                Read::Input { input, how: Access::AtOwn } => Some(input),
                _ => None,
            })
        {
            return Err(format!(
                "mismatch of facts: `{}` runs once a frame and has no index, but states it reads input `{}` at its own index (it reads the whole of an input: at any index)",
                f.name, c.inputs[input].name
            ));
        }
        // A scatter of a combine its API runs the function several times per call for: the
        // function writes nothing but scatters.
        for api in &f.apis {
            let Some((_, decl)) = lib.apis.iter().find(|(n, _)| n == api) else { continue };
            let repeated = f.writes.iter().find_map(|w| match *w {
                Write::Output { port, how: Out::Scatter(k, _) } if decl.facts.repeats.contains(&k) => Some((port, k)),
                _ => None,
            });
            let other = f.writes.iter().find(|w| !matches!(w, Write::Output { how: Out::Scatter(..), .. }));
            if let (Some((port, k)), Some(other)) = (repeated, other) {
                let other = match *other {
                    Write::Output { port, .. } => format!("output `{}`", c.outputs[port].name),
                    _ => "its state".to_string(),
                };
                return Err(format!(
                    "`{}` scatters into `{}` with {k:?} in `{api}`, which runs such a function several times per call, so it writes nothing but scatters; it writes {other} too",
                    f.name, c.outputs[port].name
                ));
            }
        }
        if let Domain::Items { input } = f.domain
            && !f.reads_input(input)
        {
            return Err(format!(
                "`{}` runs over the items of input {input} without reading it",
                f.name
            ));
        }
    }
    Ok(())
}

/// Observed open functions: each called on a native engine its node runs on, every frame,
/// its callable value handed out; or why it cannot be, from the facts.
fn handles(
    plan: &Plan,
    engines: &[Engine],
    exec: &[Vec<usize>],
    states: &[NodeState],
    dynamic: &[Box<dyn DynNode>],
    native_open: &mut HashMap<(usize, usize), usize>,
    observed: Vec<(String, (usize, usize), usize)>,
) -> Vec<(String, Result<usize, String>)> {
    observed
        .into_iter()
        .map(|(name, (n, p), slot)| {
            let g = plan.nodes[n]
                .decl
                .functions
                .iter()
                .position(|f| f.writes.contains(&Write::Output { port: p, how: Out::Callable }))
                .expect("an open output has its function");
            let native = exec[n].iter().copied().find(|&e| engines[e].facts.native);
            let handle = match (native, states[n].owner) {
                (None, _) => Err(format!(
                    "`{}` runs in {}, which holds words: there an open function is code compiled into its callers, with no value to hand out",
                    plan.name(n, g),
                    engines[exec[n][0]].on()
                )),
                (Some(e), Some(owner)) if owner != e && !dynamic[n].takes_words() => Err(format!(
                    "`{}` is asked to be called in {}, called natively by the node using it, but its state lives in {}, kept in a layout only its component knows, and the component has no code to rebuild its state there; so this connection is invalid",
                    plan.name(n, g),
                    engines[e].on(),
                    engines[owner].on()
                )),
                (Some(e), _) => {
                    native_open.entry((n, g)).or_insert(e);
                    Ok(slot)
                }
            };
            (name, handle)
        })
        .collect()
}

/// The slots whose value the host reads when `schedule` runs: the outputs, and what native
/// or split functions read stored.
fn host_reads(
    plan: &Plan,
    exec: &[Vec<usize>],
    engines: &[Engine],
    schedule: &[(usize, usize)],
    native_open: &HashMap<(usize, usize), usize>,
    outputs: &[(String, usize)],
    rounds: &[Rounds],
) -> HashSet<usize> {
    let mut reads: HashSet<usize> = outputs.iter().map(|o| o.1).collect();
    // Joined after each round through the stored form.
    reads.extend(rounds.iter().flat_map(|r| r.collect.iter().map(|c| c.0)));
    for &(n, f) in schedule.iter().chain(native_open.keys()) {
        if exec[n].len() > 1 || exec[n].iter().any(|&e| engines[e].facts.native) {
            let decl = &plan.nodes[n].decl.functions[f];
            for r in &decl.reads {
                if let Read::Input { input, how } = *r
                    && how != Access::Calls
                    && let Some(slot) = plan.nodes[n].bound[input]
                {
                    reads.insert(slot);
                }
            }
            // The values grids' extents are stated from, read on the host.
            reads.extend(decl.extents().filter_map(|e| plan.nodes[n].bound[e.input]));
        }
    }
    reads
}

/// Whether functions `a` and `b` (node, function) run over the same grid: both over a grid
/// stated by the same shape from the same value.
fn same_grid(plan: &Plan, a: (usize, usize), b: (usize, usize)) -> bool {
    let grid = |(n, f): (usize, usize)| match plan.nodes[n].decl.functions[f].domain {
        Domain::Grid(e) => Some((e.shape, plan.nodes[n].bound[e.input])),
        _ => None,
    };
    match (grid(a), grid(b)) {
        (Some((x, s)), Some((y, t))) => std::ptr::fn_addr_eq(x, y) && s == t && s.is_some(),
        _ => false,
    }
}

/// Why read (node, input) is not fused, for a read at its own index the rule refuses.
type Refusals = HashMap<(usize, usize), String>;

/// The general fusion rule (module doc): every read (node, function, input) computed in place,
/// and why each other read at its own index of a bound input is not. `marks` are the graph's
/// `fuse` (true) and `apart` (false) per input bound; with `on` false nothing is fused.
fn fusions(
    plan: &Plan,
    engines: &[Engine],
    exec: &[Vec<usize>],
    marks: &HashMap<(usize, usize), bool>,
    on: bool,
) -> (HashSet<(usize, usize, usize)>, Refusals) {
    let mut out = HashSet::new();
    let mut why = Refusals::new();
    for (n, node) in plan.nodes.iter().enumerate() {
        for (f, decl) in node.decl.functions.iter().enumerate() {
            for r in &decl.reads {
                let Read::Input {
                    input,
                    how: Access::AtOwn,
                } = *r
                else {
                    continue;
                };
                let Some(slot) = node.bound[input] else {
                    continue;
                };
                let (p, g) = plan.writer[&slot];
                let w = &plan.nodes[p].decl.functions[g];
                let pointwise = w.reads.iter().all(|r| {
                    matches!(
                        r,
                        Read::Input {
                            how: Access::AtOwn | Access::Calls,
                            ..
                        }
                    )
                });
                let refused = if plan.late.contains_key(&slot) {
                    Some("late: its value is the previous frame's".to_string())
                } else if plan.copies.contains_key(&slot) {
                    Some("fed by an iterated edge: its first value is a copy".to_string())
                } else if !on {
                    Some("fusion is off".to_string())
                } else if marks.get(&(n, input)) == Some(&false) {
                    Some("marked `apart`".to_string())
                } else if !matches!(decl.domain, Domain::Grid(_)) {
                    Some(format!("`{}` is not a function over a grid", plan.name(n, f)))
                } else if exec[n].len() != 1 || exec[p] != exec[n] {
                    Some("reader and writer do not run on the same one back end".to_string())
                } else if !engines[exec[n][0]].facts.fuses {
                    Some(format!(
                        "API `{}` cannot compile code together",
                        engines[exec[n][0]].api
                    ))
                } else if !same_grid(plan, (n, f), (p, g)) {
                    Some(format!(
                        "the writer `{}` is not over the same grid",
                        plan.name(p, g)
                    ))
                } else if !w.pure {
                    Some(format!("the writer `{}` is not pure", plan.name(p, g)))
                } else if !pointwise {
                    Some(format!(
                        "the writer `{}` reads other than at its own index",
                        plan.name(p, g)
                    ))
                } else if w.writes
                    != [Write::Output {
                        port: plan.writer_port(slot),
                        how: Out::One,
                    }]
                {
                    Some(format!(
                        "the writer `{}` writes more than that one value",
                        plan.name(p, g)
                    ))
                } else {
                    engines[exec[n][0]]
                        .backend
                        .can_fuse(plan, (n, f), (p, g))
                        .err()
                };
                match refused {
                    None => {
                        out.insert((n, f, input));
                    }
                    Some(reason) => {
                        why.entry((n, input)).or_insert(reason);
                    }
                }
            }
        }
    }
    (out, why)
}

/// Puts the edges shown, gathered from the parts a graph was split into, in the graph's order.
fn in_graph_order(edges: &mut Vec<EdgeShown>, graph: &Graph) {
    let mut gathered = std::mem::take(edges);
    for e in &graph.edges {
        let shown = format!("{} -> {}", e.from, e.to);
        if let Some(k) = gathered.iter().position(|s| s.edge == shown) {
            edges.push(gathered.remove(k));
        }
    }
}

/// Per edge shown, the index of the edge of `graph` it is made from: `featured` is `graph`
/// with its nodes made once per way (`origins` names the node each copy copies).
fn edge_origins(shown: &[EdgeShown], graph: &Graph, featured: &Graph, origins: &HashMap<String, String>) -> Vec<Option<usize>> {
    let original = |end: &End| format!("{}.{}", origins.get(&end.node).unwrap_or(&end.node), end.port);
    let text = |e: &crate::graph::EdgeSpec| format!("{} -> {}", e.from, e.to);
    let from: HashMap<String, usize> = featured
        .edges
        .iter()
        .filter_map(|e| {
            let key = format!("{} -> {}", original(&e.from), original(&e.to));
            graph.edges.iter().position(|g| text(g) == key).map(|i| (text(e), i))
        })
        .collect();
    shown.iter().map(|s| from.get(&s.edge).copied()).collect()
}

/// How each edge of `graph` came out (see [`EdgeHow`]); `ends` gives the input each binds.
fn edge_report(
    plan: &Plan,
    engines: &[Engine],
    exec: &[Vec<usize>],
    graph: &Graph,
    ends: &[Option<(usize, usize)>],
    inline: &HashSet<(usize, usize, usize)>,
    why: &Refusals,
) -> Vec<EdgeShown> {
    graph
        .edges
        .iter()
        .zip(ends)
        .map(|(e, end)| {
            let edge = format!("{} -> {}", e.from, e.to);
            let (n, input) = end.expect("every edge is bound once the graph compiles this far");
            let reads = plan.nodes[n].decl.functions.iter().flat_map(|f| &f.reads);
            let calls = reads.clone().any(|r| {
                *r == Read::Input {
                    input,
                    how: Access::Calls,
                }
            });
            let how = if e.iterated {
                EdgeHow::Iterated
            } else if e.late {
                EdgeHow::Late
            } else if e.asynchronous {
                let waiting = asynchronous::waiting(e).expect("checked when the graph was split");
                EdgeHow::Asynchronous { waiting }
            } else if let Some(reason) = why.get(&(n, input)) {
                EdgeHow::Stored(reason.clone())
            } else if inline.iter().any(|&(m, _, i)| (m, i) == (n, input)) {
                EdgeHow::Fused
            } else if calls {
                if exec[n].iter().all(|&x| engines[x].facts.native) {
                    EdgeHow::Called
                } else {
                    EdgeHow::CompiledIn
                }
            } else {
                EdgeHow::Stored(format!(
                    "`{}` reads it other than at its own index",
                    plan.nodes[n].id
                ))
            };
            let port = &plan.nodes[n].decl.inputs[input];
            let offered = |name| plan.nodes[n].knobs.offered(input, name);
            let functions = port
                .uses
                .iter()
                .map(|&(name, how)| FnGiven {
                    name,
                    how: match how {
                        _ if offered(name) => Given::Own,
                        crate::Use::Chooses => Given::Without,
                        crate::Use::Requires => Given::Adapter,
                    },
                })
                .collect();
            let parts = plan.nodes[n].knobs.held_in.iter().filter(|&&(i, _)| i == input).map(|&(_, p)| p).collect();
            EdgeShown {
                edge,
                how,
                gates: vec![],
                forced: None,
                replaces: false,
                observed: e.observe.clone(),
                functions,
                parts,
            }
        })
        .collect()
}

/// The slots some reader reads stored (not fused) or that are the system's outputs.
fn needed(plan: &Plan, outputs: impl Iterator<Item = usize>) -> HashSet<usize> {
    let mut needed: HashSet<usize> = outputs.collect();
    for (n, node) in plan.nodes.iter().enumerate() {
        for (f, decl) in node.decl.functions.iter().enumerate() {
            for (i, slot) in node.bound.iter().enumerate() {
                if let Some(slot) = slot
                    && decl.reads_input(i)
                    && !plan.inline.contains(&(n, f, i))
                {
                    needed.insert(*slot);
                }
            }
        }
    }
    needed
}

/// What each block run in rounds feeds and joins after its rounds; an iterated edge carrying
/// other than emitted items is a type mismatch; refuses what it cannot run yet.
fn rounds_of(
    lib: &Library,
    plan: &Plan,
    iterated: &[Iterated],
    blocks: Vec<Block>,
    outputs: &[(String, usize)],
) -> Result<Vec<Rounds>, Vec<Invalid>> {
    let mut errors = vec![];
    let mut all = vec![];
    let how_written = |n: usize, f: usize, p: usize| {
        plan.nodes[n].decl.functions[f].writes.iter().find_map(|w| match *w {
            Write::Output { port, how } if port == p => Some(how),
            _ => None,
        })
    };
    for (body, edges) in blocks {
        let mut fed = vec![];
        for &e in &edges {
            let it = &iterated[e];
            let port = &plan.ports[it.slot];
            let (wn, wf) = plan.writer[&it.slot];
            let p = plan.nodes[wn].slots.iter().position(|&s| s == it.slot).expect("its writer's");
            let from = it.at.split(" -> ").next().unwrap_or(&it.at);
            if how_written(wn, wf, p) != Some(Out::Emit) {
                errors.push(invalid(
                    &it.at,
                    format!("mismatched types: an iterated edge carries a set of items, and {from} ({}) is not items emitted", crate::input::type_name(lib, port)),
                ));
            } else if port.stored.is_none() {
                errors.push(invalid(
                    &it.at,
                    format!(
                        "mismatched types: an iterated edge needs the stored form of its items (the system counts, copies and joins them only through it), and {from} ({}) has none",
                        crate::input::type_name(lib, port)
                    ),
                ));
            }
            let first = plan.nodes[it.input.0].bound[it.input.1].expect("checked: bound");
            fed.push(Fed { input: it.input, first, slot: it.slot, copy: plan.copies.get(&first).copied() });
        }
        let at = &iterated[edges[0]].at;
        // The body's outputs read after its rounds: by functions outside it, or the system.
        let mut read_after: HashSet<usize> = outputs.iter().map(|o| o.1).collect();
        for (m, node) in plan.nodes.iter().enumerate() {
            for (g, decl) in node.decl.functions.iter().enumerate() {
                if body.contains(&(m, g)) {
                    continue;
                }
                read_after.extend(
                    node.bound
                        .iter()
                        .enumerate()
                        .filter(|&(i, _)| decl.reads_input(i))
                        .filter_map(|(_, s)| *s),
                );
            }
        }
        let mut collect = vec![];
        let mut written: Vec<&(usize, usize)> = body.iter().collect();
        written.sort();
        for &(n, f) in written {
            for (p, &slot) in plan.nodes[n].slots.iter().enumerate() {
                let Some(how) = how_written(n, f, p) else { continue };
                if !read_after.contains(&slot) {
                    continue;
                }
                let gap = match how {
                    // The last round's value is the one the slot holds; open functions run
                    // over their node's state, which is the last round's.
                    Out::One | Out::Callable => continue,
                    Out::Emit | Out::Scatter(..) if plan.ports[slot].stored.is_some() => {
                        collect.push((slot, how));
                        continue;
                    }
                    Out::Emit | Out::Scatter(..) => crate::input::type_name(lib, &plan.ports[slot]),
                };
                errors.push(invalid(
                    format!("{}.{}", plan.nodes[n].id, plan.nodes[n].decl.outputs[p].name),
                    format!(
                        "mismatched types: read after the rounds of {at}, its rounds' values are joined, and the system joins values only through their stored form, of which {gap} has none"
                    ),
                ));
            }
        }
        all.push(Rounds { body, fed, collect });
    }
    if errors.is_empty() { Ok(all) } else { Err(errors) }
}

/// Orders every function after what it reads (see the module's documentation). Each iterated
/// edge closes a cycle: its body (every function on a path from a reader of the input it binds
/// to the writer of its value); bodies sharing a function, directly or through others, are one
/// block, which runs after everything any of it depends on and before everything depending on
/// any of it. Returns the order and each block with its edges.
fn order(plan: &Plan, iterated: &[Iterated], given_after: &[(Call, Call)]) -> Result<Ordered, Vec<Invalid>> {
    let (nodes, writer_of_slot) = (&plan.nodes, &plan.writer);
    let mut ids = vec![];
    let mut index = HashMap::new();
    for (n, node) in nodes.iter().enumerate() {
        for f in 0..node.decl.functions.len() {
            index.insert((n, f), ids.len());
            ids.push((n, f));
        }
    }
    let mut after: Vec<Vec<usize>> = vec![vec![]; ids.len()];
    for (n, node) in nodes.iter().enumerate() {
        for (f, decl) in node.decl.functions.iter().enumerate() {
            let me = index[&(n, f)];
            for (i, slot) in node.bound.iter().enumerate() {
                // A late slot's value was written the frame before: no wait for its writer (nor
                // for a copy of one).
                if let Some(slot) = slot
                    && decl.reads_input(i)
                    && !plan.late.contains_key(plan.copies.get(slot).unwrap_or(slot))
                {
                    after[me].push(index[&writer_of_slot[slot]]);
                }
            }
            if decl.reads_state() || decl.writes_state() {
                for (g, other) in node.decl.functions.iter().enumerate() {
                    // State writers run in declared order, and before the readers.
                    if g != f && other.writes_state() && (!decl.writes_state() || g < f) {
                        after[me].push(index[&(n, g)]);
                    }
                }
            }
        }
    }
    for &(a, b) in given_after {
        after[index[&a]].push(index[&b]);
    }
    let reach = |from: &[usize], links: &[Vec<usize>]| {
        let mut seen: HashSet<usize> = from.iter().copied().collect();
        let mut todo = from.to_vec();
        while let Some(i) = todo.pop() {
            for &j in &links[i] {
                if seen.insert(j) {
                    todo.push(j);
                }
            }
        }
        seen
    };
    let mut errors = vec![];
    let mut before: Vec<Vec<usize>> = vec![vec![]; ids.len()];
    for (me, deps) in after.iter().enumerate() {
        for &d in deps {
            before[d].push(me);
        }
    }
    let mut blocks: Vec<(HashSet<usize>, Vec<usize>)> = vec![];
    for (e, it) in iterated.iter().enumerate() {
        let (n, i) = it.input;
        let readers: Vec<usize> = (0..nodes[n].decl.functions.len())
            .filter(|&f| nodes[n].decl.functions[f].reads_input(i))
            .map(|f| index[&(n, f)])
            .collect();
        let writer = index[&writer_of_slot[&it.slot]];
        let down = reach(&readers, &before);
        let up = reach(&[writer], &after);
        let body: HashSet<usize> = down.intersection(&up).copied().collect();
        if let Some(&r) = readers.iter().find(|r| !body.contains(r)) {
            errors.push(invalid(
                &it.at,
                format!(
                    "it closes no cycle: `{}` reads the input and does not lead to `{}.{}`, which writes the value",
                    nodes[n].decl.functions[ids[r].1].name,
                    nodes[ids[writer].0].id,
                    nodes[ids[writer].0].decl.functions[ids[writer].1].name
                ),
            ));
            continue;
        }
        // Every block sharing a function with this body joins it.
        let (mut body, mut edges) = (body, vec![e]);
        let (shared, apart): (Vec<_>, Vec<_>) = blocks.into_iter().partition(|(b, _)| !b.is_disjoint(&body));
        blocks = apart;
        for (b, es) in shared {
            body.extend(b);
            edges.extend(es);
        }
        edges.sort_unstable();
        blocks.push((body, edges));
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    for (body, _) in &blocks {
        // The block runs as one: whatever any of it depends on comes before all of it, and
        // whatever depends on any of it comes after all of it.
        let outside_deps: HashSet<usize> = body
            .iter()
            .flat_map(|&b| after[b].iter().copied())
            .filter(|d| !body.contains(d))
            .collect();
        for &b in body {
            after[b].extend(outside_deps.iter().copied());
        }
        for (me, deps) in after.iter_mut().enumerate() {
            if !body.contains(&me) && deps.iter().any(|d| body.contains(d)) {
                deps.extend(body.iter().copied());
            }
        }
    }
    for deps in &mut after {
        deps.sort_unstable();
        deps.dedup();
    }
    let mut waiting: Vec<usize> = after.iter().map(Vec::len).collect();
    let mut before: Vec<Vec<usize>> = vec![vec![]; ids.len()];
    for (me, deps) in after.iter().enumerate() {
        for &d in deps {
            before[d].push(me);
        }
    }
    let mut out = vec![];
    let mut ready: Vec<usize> = (0..ids.len()).filter(|&i| waiting[i] == 0).collect();
    while let Some(&i) = ready.iter().min() {
        ready.retain(|&r| r != i);
        out.push(i);
        for &b in &before[i] {
            waiting[b] -= 1;
            if waiting[b] == 0 {
                ready.push(b);
            }
        }
    }
    if out.len() < ids.len() {
        let stuck: Vec<String> = (0..ids.len())
            .filter(|&i| waiting[i] > 0)
            .map(|i| {
                format!(
                    "{}.{}",
                    nodes[ids[i].0].id, nodes[ids[i].0].decl.functions[ids[i].1].name
                )
            })
            .collect();
        return Err(vec![invalid(
            stuck.join(", "),
            "a cycle with no timing to break it",
        )]);
    }
    // Make each block contiguous: what lies between its first and last function depends on
    // none of it and none of it depends on that (the constraints above), so it moves after.
    for (body, _) in &blocks {
        let first = out.iter().position(|i| body.contains(i)).expect("a body is not empty");
        let (inside, rest): (Vec<usize>, Vec<usize>) =
            out[first..].iter().partition(|i| body.contains(i));
        out.truncate(first);
        out.extend(inside);
        out.extend(rest);
    }
    let named = |set: &HashSet<usize>| set.iter().map(|&i| ids[i]).collect();
    Ok((out.into_iter().map(|i| ids[i]).collect(), blocks.iter().map(|(b, es)| (named(b), es.clone())).collect()))
}

#[cfg(test)]
mod tests {
    //! Validity from declarations alone, with stand-in components (a number source, a doubler,
    //! and a sink of another type) and stand-in APIs: `native` on the host's device `host`, and
    //! `text` (holding words) on a device `dev`.
    use super::*;
    use crate::{ApiDecl, Cache, Component, FnDecl, Out, Port, Reach, model::Access};

    struct NativeBackend;
    impl Backend for NativeBackend {
        fn call(&self, node: &mut dyn DynNode, f: usize, io: &mut Io) {
            node.call(f, io);
        }
    }
    struct TextBackend;
    impl Backend for TextBackend {}

    fn apis() -> Vec<(&'static str, ApiDecl)> {
        vec![
            (
                "native",
                ApiDecl {
                    facts: ApiFacts {
                        native: true,
                        allocates: true,
                        fuses: false,
                        ties: &[],
                        repeats: &[],
                    },
                    reaches: || {
                        vec![Reach {
                            device: "host",
                            host: true,
                        }]
                    },
                    open: |_| Ok(Box::new(NativeBackend)),
                    cache: Cache::None("a test's"),
                },
            ),
            (
                "text",
                ApiDecl {
                    facts: ApiFacts {
                        native: false,
                        allocates: false,
                        fuses: true,
                        ties: &[],
                        repeats: &[],
                    },
                    reaches: || {
                        vec![Reach {
                            device: "dev",
                            host: false,
                        }]
                    },
                    open: |_| Ok(Box::new(TextBackend)),
                    cache: Cache::None("a test's"),
                },
            ),
        ]
    }

    struct Num(u32);
    impl DynNode for Num {
        fn call(&mut self, _: usize, io: &mut Io) {
            let v = io.inputs.first().map_or(1, |_| *io.input::<u32>(0) * 2);
            io.put(0, v + self.0);
        }
    }

    fn component(input: bool, out: Port) -> Component {
        Component {
            doc: "",
            inputs: if input {
                vec![Port::of::<u32>("in")]
            } else {
                vec![]
            },
            outputs: vec![out],
            knobs: vec![],
            functions: vec![FnDecl {
                name: "f",
                domain: crate::Domain::Once,
                reads: if input {
                    vec![Read::Input {
                        input: 0,
                        how: Access::AtAny,
                    }]
                } else {
                    vec![]
                },
                writes: vec![Write::Output {
                    port: 0,
                    how: Out::One,
                }],
                pure: true,
                apis: vec!["native"],
            }],
            new: |_| Box::new(Num(0)),
            code: vec![],
            meta: &[],
            known: crate::known::none,
            cases: Default::default(),
        }
    }

    /// Adds what is connected: one of `a` and `b` (alternatives), and `bias` if there.
    struct Sum;
    impl DynNode for Sum {
        fn call(&mut self, _: usize, io: &mut Io) {
            let v: u32 = (0..3).filter_map(|i| io.input_if::<u32>(i)).sum();
            io.put(0, v);
        }
    }

    fn sum() -> Component {
        let read = |input| Read::Input {
            input,
            how: Access::AtAny,
        };
        Component {
            doc: "",
            inputs: vec![
                Port::of::<u32>("a").one_of("operand"),
                Port::of::<u32>("b").one_of("operand"),
                Port::of::<u32>("bias").optional(),
            ],
            outputs: vec![Port::of::<u32>("out")],
            knobs: vec![],
            functions: vec![FnDecl {
                name: "f",
                domain: crate::Domain::Once,
                reads: vec![read(0), read(1), read(2)],
                writes: vec![Write::Output {
                    port: 0,
                    how: Out::One,
                }],
                pure: true,
                apis: vec!["native"],
            }],
            new: |_| Box::new(Sum),
            code: vec![],
            meta: &[],
            known: crate::known::none,
            cases: Default::default(),
        }
    }

    /// Sets of numbers, stored one word each.
    type Set = Vec<u32>;
    fn set_port(name: &'static str) -> Port {
        fn upload(v: &Value) -> Vec<u32> {
            v.downcast_ref::<Set>().unwrap().clone()
        }
        fn download(w: &[u32], _: Option<Value>) -> Value {
            Box::new(w.to_vec())
        }
        Port::of::<Set>(name).stored(crate::Stored {
            words: 1,
            types: &[],
            shared: None,
            upload,
            download,
            measure: None,
            fields: &[],
        })
    }

    /// Work creating work: each number above 1 is split into two halves for the next round;
    /// ones are done.
    struct Halve;
    impl DynNode for Halve {
        fn call(&mut self, _: usize, io: &mut Io) {
            let (mut next, mut done) = (vec![], vec![]);
            for &n in io.input::<Set>(0) {
                if n > 1 {
                    next.extend([n / 2, n - n / 2]);
                } else {
                    done.push(n);
                }
            }
            io.put(0, next);
            io.put(1, done);
        }
    }

    fn halve() -> Component {
        Component {
            doc: "",
            inputs: vec![set_port("in")],
            outputs: vec![set_port("next"), set_port("done")],
            knobs: vec![],
            functions: vec![FnDecl {
                name: "f",
                domain: crate::Domain::Items { input: 0 },
                reads: vec![Read::Input {
                    input: 0,
                    how: Access::AtOwn,
                }],
                writes: vec![
                    Write::Output {
                        port: 0,
                        how: Out::Emit,
                    },
                    Write::Output {
                        port: 1,
                        how: Out::Emit,
                    },
                ],
                pure: true,
                apis: vec!["native"],
            }],
            new: |_| Box::new(Halve),
            code: vec![],
            meta: &[],
            known: crate::known::none,
            cases: Default::default(),
        }
    }

    struct Seeds;
    impl DynNode for Seeds {
        fn call(&mut self, _: usize, io: &mut Io) {
            io.put::<Set>(0, vec![5, 3]);
        }
    }

    struct Count;
    impl DynNode for Count {
        fn call(&mut self, _: usize, io: &mut Io) {
            io.put(0, io.input::<Set>(0).len() as u32);
        }
    }

    fn set_node(input: bool, new: fn(&Knobs) -> Box<dyn DynNode>) -> Component {
        Component {
            doc: "",
            inputs: if input { vec![set_port("in")] } else { vec![] },
            outputs: vec![if input {
                Port::of::<u32>("out")
            } else {
                set_port("out")
            }],
            knobs: vec![],
            functions: vec![FnDecl {
                name: "f",
                domain: crate::Domain::Once,
                reads: if input {
                    vec![Read::Input {
                        input: 0,
                        how: Access::AtAny,
                    }]
                } else {
                    vec![]
                },
                writes: vec![Write::Output {
                    port: 0,
                    how: if input { Out::One } else { Out::Emit },
                }],
                pure: true,
                apis: vec!["native"],
            }],
            new,
            code: vec![],
            meta: &[],
            known: crate::known::none,
            cases: Default::default(),
        }
    }

    fn lib() -> Library {
        Library {
            components: vec![
                ("halve", halve),
                ("seeds", || set_node(false, |_| Box::new(Seeds))),
                ("count", || set_node(true, |_| Box::new(Count))),
                ("sum", sum),
                ("source", || component(false, Port::of::<u32>("out"))),
                ("double", || component(true, Port::of::<u32>("out"))),
                ("other", || component(false, Port::of::<f32>("out"))),
            ],
            types: vec![],
            apis: apis(),
        }
    }

    fn compile(text: &str) -> Result<Program, Vec<Invalid>> {
        Program::compile(&Graph::parse(text).unwrap(), &lib())
    }

    fn reasons(text: &str) -> Vec<String> {
        compile(text)
            .err()
            .expect("expected invalid")
            .into_iter()
            .map(|e| e.to_string())
            .collect()
    }

    /// The value of node `id`'s first output after one frame.
    fn run(text: &str, id: &str) -> u32 {
        let mut p = compile(text).unwrap_or_else(|e| panic!("{e:?}"));
        p.frame().unwrap();
        let n = p.plan.nodes.iter().position(|n| n.id == id).unwrap();
        let slot = p.plan.nodes[n].slots[0];
        *p.slots[slot]
            .native
            .as_ref()
            .unwrap()
            .downcast_ref()
            .unwrap()
    }

    #[test]
    fn a_node_needs_only_the_inputs_it_says_it_needs() {
        let s = "node x = source\nnode s = sum\n";
        assert_eq!(run(&format!("{s}edge x.out -> s.a\n"), "s"), 1);
        assert_eq!(run(&format!("{s}edge x.out -> s.b\n"), "s"), 1);
        let both = format!(
            "{s}node y = source\nedge x.out -> s.a\nedge y.out -> s.b\nedge y.out -> s.bias\n"
        );
        assert_eq!(run(&both, "s"), 3);
        assert_eq!(
            reasons(&format!("{s}edge x.out -> s.bias\n")),
            ["s: needs one of its inputs `a`, `b` connected (operand)"]
        );
    }

    #[test]
    fn a_chain_runs_in_dependency_order_whatever_the_file_order() {
        let p = compile("node b = double\nnode a = source\nedge a.out -> b.in\n").unwrap();
        assert_eq!(p.schedule, vec![(1, 0), (0, 0)]);
    }

    #[test]
    fn an_iterated_edge_runs_its_cycle_in_rounds_until_it_carries_nothing() {
        let g = "node s = seeds\nnode h = halve\nnode c = count\nedge s.out -> h.in\n\
                 edge h.done -> c.in\n";
        let rounds = format!("{g}edge h.next -> h.in iterated\n");
        // 5 and 3 split down to ones: eight, gathered over the rounds.
        assert_eq!(run(&rounds, "c"), 8);
        // Without the iterated edge, one round: nothing is done yet.
        assert_eq!(run(g, "c"), 0);
        // Read after the rounds, the fed value joins them too (the last round's is empty).
        let fed = format!("{rounds}node d = count\nedge h.next -> d.in\n");
        assert_eq!(run(&fed, "d"), 4 + 6 + 2);
        assert_eq!(
            reasons("node h = halve\nnode c = count\nedge h.done -> c.in\nedge h.next -> h.in iterated\n"),
            [
                "h.next -> h.in: h.in has no value for the first round: bind it by an edge that is not iterated too",
                "h: needs input `in`, which is not connected"
            ]
        );
        let r = reasons(&format!("{g}node t = seeds\nedge t.out -> h.in iterated\n"));
        assert_eq!(r, ["t.out -> h.in: it closes no cycle: `f` reads the input and does not lead to `t.f`, which writes the value"]);
        let r = reasons("node a = source\nnode b = double\nedge a.out -> b.in\nedge b.out -> b.in iterated\n");
        assert!(r[0].starts_with("b.out -> b.in: mismatched types: an iterated edge carries a set of items"), "{r:?}");
    }

    #[test]
    fn a_scatter_its_api_runs_several_times_per_call_writes_nothing_but_scatters() {
        // A planted API running a unique scatter's function several times per call.
        let mut lib = lib();
        let mut twice = lib.apis.iter().find(|(n, _)| *n == "text").expect("text").1.clone();
        twice.facts.repeats = &[crate::Combine::Unique];
        lib.apis.push(("twice", twice));
        let node = |apis: Vec<&'static str>, beside: Option<Write>| {
            let mut writes = vec![Write::Output { port: 0, how: Out::Scatter(crate::Combine::Unique, crate::Extent { input: 0, shape: |_| [4, 1] }) }];
            writes.extend(beside);
            let mut c = component(false, set_port("grid"));
            c.inputs = vec![set_port("in")];
            if matches!(beside, Some(Write::Output { .. })) {
                c.outputs.push(Port::of::<u32>("one"));
            }
            c.functions[0].reads = vec![Read::Input { input: 0, how: Access::AtAny }];
            c.functions[0].writes = writes;
            c.functions[0].apis = apis;
            c
        };
        let one = Some(Write::Output { port: 1, how: Out::One });
        let e = check_declaration(&node(vec!["native", "twice"], one), &lib).expect_err("refused");
        assert_eq!(
            e,
            "`f` scatters into `grid` with Unique in `twice`, which runs such a function several times per call, so it writes nothing but scatters; it writes output `one` too"
        );
        let e = check_declaration(&node(vec!["twice"], Some(Write::State)), &lib).expect_err("refused");
        assert!(e.ends_with("it writes its state too"), "{e}");
        // Beside other writes in an API running it once per call, or alone in one repeating it:
        // valid.
        assert_eq!(check_declaration(&node(vec!["native", "text"], one), &lib), Ok(()));
        assert_eq!(check_declaration(&node(vec!["twice"], None), &lib), Ok(()));
    }

    #[test]
    fn invalid_graphs_say_why_where() {
        let r = reasons("node a = other\nnode b = double\nedge a.out -> b.in\n");
        assert!(r[0].starts_with("a.out -> b.in: mismatched types"), "{r:?}");
        assert_eq!(
            reasons("node b = double\n"),
            ["b: needs input `in`, which is not connected"]
        );
        assert_eq!(
            reasons("node a = source k=1\n"),
            ["a: `source` has no knob `k`"]
        );
        assert_eq!(
            reasons("node a = nothing\n"),
            ["a: no component `nothing` in the library"]
        );
        let r =
            reasons("node a = double\nnode b = double\nedge a.out -> b.in\nedge b.out -> a.in\n");
        assert_eq!(r, ["a.f, b.f: a cycle with no timing to break it"]);
        let r = reasons("node a = source\nnode b = double\nedge a.out -> b.in gate latency=0\n");
        assert_eq!(
            r,
            ["a.out -> b.in: mismatched types: a gate on an edge carrying u32, which has no stored form to send: a gate sends what crosses as bytes, and a value is bytes only in its type's stored form"]
        );
        let r = reasons("node a = source\noutput shown = a.out\n");
        assert!(
            r[0].starts_with("a.out: mismatched types: output `shown` carries u32, which has no stored form"),
            "{r:?}"
        );
    }

    #[test]
    fn devices_apis_and_kernels_are_chosen_or_refused_generically() {
        // The default kernel lives on the host's device, whose only API is `native`.
        assert_eq!(run("node a = source api native\n", "a"), 1);
        // An API is refused only for want of a device of the kernel supporting it.
        assert_eq!(
            reasons("node a = source api text\n"),
            ["a: no device of its kernel supports API `text` (`host` supports native)"]
        );
        // On a device supporting it, what is missing is the component's code.
        assert_eq!(
            reasons("kernel k = dev\nnode a = source in k\n"),
            ["a.f: runs on `dev` and has no `text` code"]
        );
        // A kernel of two devices: the API decides the device where only one supports it.
        let both = "kernel k = host,dev\nnode a = source in k";
        assert_eq!(run(&format!("{both}\n"), "a"), 1);
        assert_eq!(run(&format!("{both} on host\n"), "a"), 1);
        assert_eq!(
            reasons(&format!("{both} on dev\n")),
            ["a.f: runs on `dev` and has no `text` code"]
        );
        // Splitting across devices: only per-index work over a grid without state splits.
        assert_eq!(
            reasons(&format!("{both} on host,dev\n")),
            [
                "a: is split across devices, and `f` is not a function over a grid writing one value per index and no state"
            ]
        );
        assert_eq!(
            reasons(&format!("{both} on host,host\n")),
            ["a: device `host` given twice"]
        );
        assert_eq!(
            reasons("kernel k = elsewhere\n"),
            ["k: no device `elsewhere` in this run (there are: host, dev)"]
        );
    }
}

