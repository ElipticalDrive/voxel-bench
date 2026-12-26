//! The compiler: checks a structure against what its parts declare, orders every node's functions
//! from the facts they state, places them on back ends (an API on one of its unit's devices),
//! fuses what the general rules allow, and runs the rest with every output stored.
//!
//! The order is the general rule: a function runs after the writers of what it reads (the
//! producers of its inputs; within a node, the functions writing the state it reads). A cycle
//! of such dependencies that no iterated edge breaks makes the structure invalid.
//!
//! Placement: a node's functions run on its back end. An open function runs where its caller
//! does, compiled into it, so its provider needs code for the caller's API; its state reaches
//! the caller through the node's own words ([`crate::DynNode::words`]) when the caller's API
//! holds words. A stored value read by another back end than wrote it crosses through its
//! type's stored form; Rust values need no crossing between native APIs.
//!
//! Control on the device: consecutive calls on one back end holding words run as one batch,
//! driven from its device. A count the device wrote (items emitted) is read there by the next
//! call, with no wait for the host; the checks (did an emission outgrow its room, does a state
//! need to grow) are made once at the batch's end, in one wait, and the batch runs again from the
//! state it started with when one fails. The host waits only at a batch's end and where a value
//! crosses to it.
//!
//! What nothing reads is left out: a pure function writing only values (no state, no open
//! function) of which no function that runs reads one, and none is an output, observed or fed
//! back by rounds, is neither built nor run, in every form and on every back end. Of a function
//! that runs, an output nothing reads is written nowhere ([`Write::Unread`]): built code binds,
//! gathers and joins nothing for it, and a node's own code is told ([`crate::Io::wants`]).
//!
//! Fusion (on unless [`Options::fuse`] is off; every valid structure runs either way): a function
//! over a grid reading an input at its own index computes it in place, calling the writer
//! compiled in, when the writer is a pure function over the same grid (its extent stated by the
//! same shape from the same value, or from the knobs of the one node both are of) writing that one value and reading nothing but at its own
//! index or by calling, both run on the same one back end and the same unit's cores, and
//! its API states it can (`ApiFacts::fuses`). A fused value is still stored for every other
//! reader and output; a writer whose every read is fused is not run. The structure decides per
//! edge (`fuse`, `apart`, or the rule's choice), and [`Program::edges`] shows the outcome.
//!
//! Rounds: an edge marked `iterated` (carrying a set of emitted items) closes a cycle in the
//! run. Its body (the functions on a path from a reader of the input it binds to the writer
//! of its value) runs as one block, repeated: the input takes first the value of the input it
//! starts as ([`crate::Port::starts_as`](fn@crate::Port::starts_as)), then the value the round
//! before wrote, until a round writes no items. Bodies sharing
//! a function are one block, repeated until none of its iterated edges carries items, each fed
//! input taking its own edge's value. An output of the block read after it holds every
//! round's value joined (emitted items one after the other, a unique scatter each index from
//! the round that wrote it, a nearest-wins scatter the nearest over all rounds, by the keys
//! its writer hands when asked, [`Bind::Keys`]); one value at its own index and state are the
//! last round's.
//!
//! Late edges: an edge marked `late` binds its input to a slot of its own, given at the start
//! of each run the value its output (its source) held at the end of the run before; the
//! input's readers do not wait for the source's writer, so a cycle it closes is valid and runs
//! once per run. In the first run the slot holds the empty value of its type (no items), and
//! a grid whose grid changed size since (its writer's extent now) holds a grid of empty
//! elements of the new size where it is read; both made through its stored form. A late edge
//! carrying open functions binds its input to a shadow of its source ([`Plan::shadow`]): the
//! same functions over the source's state as it stood at the end of the run before (and so
//! for every node they call), the state given at each run's start, copied only where it is
//! written in place before a caller runs; natively the source's own value of the run before,
//! which holds the state it was made over. In the first run it is the empty value its type
//! states ([`crate::Empty`]). A type with neither an empty value nor a stored form, or open
//! functions whose type states none, is a type mismatch on a late edge.
//!
//! Asynchronous edges: an edge marked `async` hands its input each value its producer (the
//! part of the structure joined to its source by other edges, run as a program of its own by the
//! scheduler) finished, in one run each, oldest first, and the empty value of its
//! type in a run in which none arrived; the reader never waits for it. A producer takes
//! asynchronous edges as the caller's part does, one value a run of its program. The input must
//! declare it takes one. Open functions arrive as the state words of the nodes they are made
//! over, which the reading program makes again (`arrived_shadows`). See the `asynchronous`
//! module. Two producers provably in lockstep are one part, the edges between them ordinary ones
//! inside it, which the rules above then fuse or store; [`EdgeShown::lockstep`] shows the outcome,
//! or why the two stay apart (the `lockstep` module).
//!
//! Observed edges (`observe NAME` in the structure, or [`Program::observe`] on a running
//! program): the slot an observed edge's input reads (a late edge's own slot, an arriving
//! value, the last gate's; an iterated edge's source, joined after the rounds) is an output of
//! the program like an output node's, so it is stored even where its reader fuses it. An
//! observed open function is called each run on a native engine its node runs on and its
//! callable value handed out ([`Program::handle`]); where its node runs only in an API holding
//! words, why not is said. An observed value knows the grid its writer wrote it over, past
//! gates, arrivals and late edges too. An edge a producer reads is observed by the producer's
//! program, each value it finished reaching the caller as an asynchronous edge's does
//! (the value arrived this run, else the empty value), never holding the producer.
//!
//! Every rule is stated over the facts of an API (`ApiFacts`); no device kind or API is named
//! here.

mod arrived;
mod asked;
mod bind;
mod builds;
mod carry;
mod diverted;
mod edges;
mod engines;
mod extents;
mod failure;
mod fuse;
mod handed;
mod keep;
mod late;
mod native;
mod nodes;
mod options;
mod order;
mod over_gates;
mod place;
mod program;
mod rounds;
mod run;
mod settings;
mod share;
mod shown;
mod swap_checks;
mod switch;
mod system;
mod since;
mod take_over;
mod unchanged;
mod batch;
mod values;
#[cfg(test)]
mod tests;

use std::{collections::{HashMap, HashSet}, sync::Arc};

use crate::{
    DynNode, Library, Value,
    asynchronous::{self, Feed, Producer},
    backend::{Bind, Buf, Built, Plan, PlanNode},
    structure::BuiltStructure,
    input::InputSet,
    renderer::Knob,
    scheduler::{Placed, Scheduler},
};
use self::{
    arrived::Arriving,
    builds::FusedBuild,
    over_gates::OverGate,
    rounds::{Keys, Rounds},
    swap_checks::Checking,
};

pub use asked::Asking;
pub use builds::{BuildCost, BuildWhen};
pub use edges::{EdgeHow, EdgeShown, FnGiven, Given, REPLACES};
pub use failure::{Failure, Invalid, REQUIRE_GPU, not_opened, refuse, said, unfinished, unreachable};
pub use keep::Keep;
pub use options::{Builds, Merge, OptionDecl, Options};
pub use run::{Lives, Output, StoredOutput};
pub use share::{Format, Shared};
pub use swap_checks::SwapCheck;
pub use switch::{Combination, Member, SWITCHABLE, Switching};
pub use unchanged::SKIP_UNCHANGED;
pub(crate) use arrived::arrived_id;
pub(crate) use program::{featured, stages};
pub(crate) use engines::Engine;
pub(crate) use nodes::{check_declaration, plan_nodes};
pub(crate) use program::Checked;
pub(crate) use failure::{panic_text, unrefused};
pub(crate) use late::{carried_late, late_id};
pub(crate) use handed::has as handed_has;
pub(crate) use since::{Known, Since, another};
pub(crate) use take_over::Mapping;

/// A node as the compiler places it.
type Node = PlanNode;

/// A function of a node: (node, function).
type Call = (usize, usize);

/// A slot's stored form on an engine: (engine, buffer, number of elements).
type Held = (usize, Buf, usize);

/// Words the host puts on a device for a slot: its value's stored form, its number of elements,
/// or whether it holds the empty value.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum HostWords {
    Value(usize),
    Length(usize),
    Empty(usize),
}

/// What a slot holds this run: the Rust value, its stored form on back ends holding words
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
    /// Buffers kept for a batch's next start copies (see [`Program::batch`]), with their length.
    spare: Vec<(Buf, usize)>,
    /// Per binding, the words last sent from the host into its buffer, where they still are
    /// what it holds (a copy following its node's words or another back end's copy): only
    /// those differing from them are written when the state changes.
    sent: Vec<Vec<u32>>,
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

/// What a program's caller set and asked for since compilation: a program taking over from it
/// takes it whole ([`Program::take_over`]).
#[derive(Default)]
struct CallerSet {
    /// The knobs set ([`Program::knobs_set`]).
    knobs: Vec<Knob>,
    /// The inputs set ([`Program::inputs_set`]).
    inputs: Vec<InputSet>,
    /// The input nodes read by a node a knob remade or a switch started over, not yet asked
    /// ([`Program::restarted`]).
    restarted: Vec<String>,
    /// Those named so, not given since: what is set there next is all they hold.
    whole: HashSet<String>,
    /// While it is compiled anew as a far machine: the input nodes given values made otherwise
    /// from then on ([`Program::told_anew`]).
    otherwise: Vec<String>,
    /// A feature was switched, not yet asked ([`Program::switched`]).
    switched: bool,
    /// The outputs a run gives, by name: all when none are named ([`Program::want_outputs`]).
    wanted: Option<HashSet<String>>,
    /// The format each output is given in, by name: any not here as its words
    /// ([`Program::give_as`]).
    formats: HashMap<String, Format>,
    /// The structure to take over ([`Program::take_structure`]), while it is compiled.
    handed: Option<handed::Handed>,
    /// Whether one took over, or why not, not yet asked ([`Program::took_structure`]).
    took: Option<Result<(), String>>,
    /// One that took over, not yet kept by the renderer making it again at a restart
    /// ([`Program::makes_again`]).
    taken: Option<Box<BuiltStructure>>,
}

/// What a program counted: a program taking over from it goes on counting there
/// ([`Program::take_over`]).
#[derive(Default)]
struct Counted {
    /// What its gates' relays did ([`Program::traffic`]).
    traffic: Arc<crate::gate::Traffic>,
    /// Calls through open values' dynamic forms its nodes' values make ([`Program::open_calls`]).
    open_calls: Arc<crate::OpenCalls>,
    /// Every build made for the program, in order, and what it cost.
    build_costs: Vec<BuildCost>,
    /// How many runs began.
    runs_begun: u64,
}

/// What a program was compiled from.
enum Source {
    /// The structure as given: the program holding the run, compiled anew from it
    /// ([`Program::observe`]).
    BuiltStructure(Box<BuiltStructure>),
    /// A part of one: a producer's program, compiled anew by the program holding the run.
    Part,
}

impl Program {
    /// The plan its code is built from: its nodes (the checked node of a check's structure is
    /// `c`), their functions and the slots between them.
    pub fn plan(&self) -> &Plan {
        &self.plan
    }
}

/// A structure ready to run: nodes made, functions ordered and placed, a slot for every output.
pub struct Program {
    plan: Plan,
    dynamic: Vec<Box<dyn DynNode>>,
    /// Per node, the engines its functions run on: one, or several sharing its calls (split).
    exec: Vec<Vec<usize>>,
    /// Per node, where its calls run (none: a node of the system's own, where the part runs).
    places: Vec<Option<Placed>>,
    /// Per node on a work group, where each member runs its share, in the order of its engines;
    /// empty for any other.
    members: Vec<Vec<Placed>>,
    /// Per node on a work group, an object of it for each member, made when first run: it holds
    /// no state, so its knobs are all they are.
    mates: HashMap<usize, Vec<Box<dyn DynNode>>>,
    /// Per slot written in pieces and read by a joining part alone, the pieces, each with the cells
    /// it holds, until it joins them.
    pieces: HashMap<usize, Vec<(crate::Cells, Value)>>,
    /// What runs its producers, and its nodes' calls on their units' cores.
    scheduler: std::sync::Arc<Scheduler>,
    engines: Vec<Engine>,
    /// (node, function) in the order a run calls them.
    schedule: Vec<(usize, usize)>,
    /// The cycles run in rounds; their bodies are blocks of the schedule.
    rounds: Vec<Rounds>,
    /// The keys of the nearest-wins scatters whose grids are joined, by slot, as the last run of
    /// its writer handed them.
    keys: HashMap<usize, Keys>,
    /// Open functions whose callable value a native caller reads, with the caller's engine;
    /// the others are only compiled into callers.
    native_open: HashMap<(usize, usize), usize>,
    /// Per shadow ([`Plan::shadow`]), the engines holding words its open functions are
    /// compiled into callers on: its state is given there at each run's start.
    shadow_engines: HashMap<usize, HashSet<usize>>,
    /// The (shadow, engine) whose state is given as a copy: its original's state lives there
    /// and is written before a caller runs. Elsewhere the original's words of the run's
    /// start are the shadow's.
    shadow_copy: HashSet<(usize, usize)>,
    /// The slots of [`Plan::empty`] holding their type's empty value this run.
    empty_now: HashSet<usize>,
    /// The late slots that hold no change in the next run whatever their source held
    /// ([`Program::filled_again`]).
    emptied: HashSet<usize>,
    /// Open functions arriving from another program: where their words arrive, the slot they
    /// are read from and the nodes made again for them (`arrived_shadows`).
    arriving: Vec<Arriving>,
    /// Per node made again for arriving open functions, the slot of those functions.
    arrived_root: HashMap<usize, usize>,
    /// Functions of nodes made again with only some of their component's functions, or made
    /// without a feature, each with its index among the component's own (by which the node
    /// object is called).
    own_fn: HashMap<Call, usize>,
    /// What each output node supports and leaves out ([`crate::features`]).
    features: Vec<crate::features::Supported>,
    /// The inputs expected to be of the same data that nothing guarantees to be
    /// ([`crate::identity`]).
    apart: Vec<crate::identity::Apart>,
    /// Open functions carried across gates (`crossed_shadows`).
    over_gates: Vec<OverGate>,
    /// Open functions entering and leaving the far runs among its nodes ([`crate::far`]).
    far_open: Vec<arrived::FarOpen>,
    /// Of a far machine's part of a program: per output by which open functions leave it, what
    /// is handed on for them, given with the outputs' values ([`Program::next_values`]).
    hands: Vec<(String, asynchronous::Gift)>,
    /// Per node made again for open functions that crossed (a gate, or from another program),
    /// the state words it was last given.
    given: HashMap<usize, Vec<Vec<u32>>>,
    /// Per node made again for open functions, the knobs the state it holds was made with,
    /// where it was given any.
    given_knobs: HashMap<usize, Vec<f64>>,
    /// Nodes made as their original ended the run before whose words cross (a gate's, or
    /// handed to another program), and those whose words of the run before these are: given
    /// their original's words at each run's start.
    kept_nodes: HashSet<usize>,
    slots: Vec<Slot>,
    /// The late slots no value came for before this run, until given what they start as
    /// ([`Program::fit_late`]).
    starting: HashSet<usize>,
    /// The last run's slots: memory a value of the same size may take again this run when
    /// nothing else holds it (buffers, Rust values).
    last: Vec<Slot>,
    /// Per slot, the words it was last read back into on the host (memory kept).
    scratch: Vec<Vec<u32>>,
    /// Per slot read back for an output or a producer, its writer's runs when it was read and
    /// the run it was read in ([`Program::runs_begun`]) and the words read: given again in
    /// that run and while no run wrote it ([`Program::output_words`]).
    read: HashMap<usize, (u64, u64, std::sync::Arc<[u32]>)>,
    /// How many values this run read back for its outputs and producers.
    outputs_read: usize,
    /// How many words this run copied into the values it read back for its outputs and
    /// producers.
    words_copied: usize,
    /// Per output given in memory other processes open, by name, what was made for it, the last
    /// given last ([`Program::share`]).
    shares: HashMap<String, Vec<share::Kept>>,
    /// The slots of outputs not given that no given output reads: a batch writing one does not
    /// read it back at its end; asked for later, it is read then.
    unwanted: HashSet<usize>,
    /// Slots whose value the host reads (outputs, inputs of native calls): a batch writing one
    /// reads it back in the wait that checks the batch's end.
    host_reads: HashSet<usize>,
    /// The system's outputs: name and slot.
    outputs: Vec<(String, usize)>,
    /// The system's nodes handing their one input on as their one output (gates).
    hands_on: HashSet<usize>,
    /// Observed edges carrying open functions: name, and the slot whose callable value is
    /// handed out, or why none can be.
    handles: Vec<(String, Result<usize, String>)>,
    /// What it was compiled from.
    source: Source,
    built: HashMap<(usize, usize, usize), (Built, Vec<Bind>)>,
    states: Vec<NodeState>,
    /// Per slot written by emission in an API that cannot allocate while it runs, and round of
    /// its block (0 outside rounds), the room its buffer is given (in items): what the last
    /// call in that round emitted, grown by readback when a call emits more.
    emit_room: HashMap<(usize, usize), usize>,
    /// The round of the block running in rounds now (from 0; 0 outside rounds).
    round: usize,
    /// How many times this run waited for a device.
    waits: usize,
    /// How many bytes this run wrote from the host to devices.
    uploaded: usize,
    /// How many bytes this run read back from devices to the host.
    downloaded: usize,
    /// How many rounds this run made, over every block run in rounds.
    rounds_run: usize,
    /// How many batches this run made (one made again counted again).
    batches_run: usize,
    /// Per function called this run, in the order first called, its wall time summed over its runs
    /// (none: not measured); kept only with `Options::time_functions`.
    times: Vec<((usize, usize), Option<std::time::Duration>)>,
    /// Per part of the last shot outside the functions, by name in the order first run, its
    /// wall time; kept only with `Options::time_functions`.
    parts: Vec<(&'static str, std::time::Duration)>,
    /// The wall time of the last shot asking for values; kept only with `Options::time_functions`.
    shot: Option<std::time::Duration>,
    /// Per words the host puts on a device and engine, the buffer last written and the words sent
    /// into it, kept across runs: the next write sends only the words differing from them.
    host_words: HashMap<(HostWords, usize), (Buf, Vec<u32>)>,
    /// Every edge of the structure, in its order, and how it came out.
    edges: Vec<EdgeShown>,
    /// Per shown edge, the index of the edge of the structure given it comes from (each edge of the
    /// structure is shown at most once: none where a feature its view does not request left it
    /// out).
    edge_of: Vec<usize>,
    /// Its joining parts ([`crate::groups`]).
    joins: Vec<crate::groups::Join>,
    /// The fused form being built in the background, while the dynamic form runs.
    fused_build: Option<FusedBuild>,
    /// That it is there, for the builds left by those that are not.
    #[expect(dead_code, reason = "held for its drop")]
    alive: builds::Alive,
    /// Why the fused form could not be built (the dynamic form runs on).
    build_failures: Vec<Invalid>,
    /// Built code being compared with the dynamic form it replaces.
    checking: Option<Checking>,
    swap_checks: u32,
    /// The options compiled with (those read while running: joining, writing).
    options: Options,
    checks: Vec<SwapCheck>,
    /// While checking: the state each compared state-writing function's node had before it
    /// ran this run (or why it could not be copied).
    starts: HashMap<usize, Result<Vec<Vec<u32>>, String>>,
    /// The calls running now (node, function), so a crash names them.
    running: Vec<(usize, usize)>,
    /// Per engine holding words, the calls submitted to its device since the last read of it,
    /// each once: what a device that does not finish is said not to have finished.
    submitted: Vec<(usize, Call)>,
    /// The node the system is calling into now outside its functions (its words, growth),
    /// so a crash there names it.
    inside: Option<usize>,
    /// Why a run failed; every later run gives it again.
    failed: Option<Failure>,
    /// The parts of the structure producing values for asynchronous edges, each a
    /// task of the scheduler, at any depth: owned by the caller's program.
    producers: Vec<Producer>,
    /// The producers whose values this program's arriving nodes hand on.
    feeds: Vec<Feed>,
    /// What the caller's part gives the producers reading it, and the slots of the outputs it
    /// gives.
    gives: Option<(asynchronous::Gives, Vec<(String, usize)>)>,
    /// The switches its values, and those it reads, were made since ([`since`]).
    known: Known,
    /// What the caller set and asked for.
    caller: CallerSet,
    /// What is counted across the programs compiled from it.
    counted: Counted,
    /// The library it was compiled with, for naming types.
    lib: Library,
    /// What need not run again ([`unchanged`]).
    unchanged: unchanged::Unchanged,
    /// The features of the system its views request ([`crate::of_system`]), shared by its parts.
    requests: Arc<crate::of_system::Requests>,
    /// The switchable set its structure states, and what is compiled for it ([`switch`]); none
    /// where it states none.
    switch: Option<Box<switch::Switches>>,
    /// The outputs it computes, by name: all where none are named ([`asked`]).
    computes: asked::Asked,
    /// The programs compiled for other outputs asked for ([`asked`]).
    asking: asked::Asks,
    /// The far machines lost that it runs without ([`diverted`]).
    diverted: Vec<crate::far::Lost>,
    /// What is compiled to run without those lost since.
    diverting: Option<diverted::Diverting>,
}

/// `calls` in order, each once.
fn each_once(calls: impl IntoIterator<Item = Call>) -> Vec<Call> {
    let mut all: Vec<Call> = calls.into_iter().collect();
    all.sort();
    all.dedup();
    all
}
