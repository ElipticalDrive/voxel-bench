//! A producer: its part's program made, changed, compiled anew and stopped.
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use crate::{
    Library, Port,
    compile::{Checked, EdgeShown, Engine, Failure, Invalid, Mapping, Program, Since, panic_text},
    gate::Gate,
    structure::{EdgeSpec, End, BuiltStructure, NodeSpec},
    far::Lost,
    input::{InputElement, InputSet},
    scheduler::{Scheduler, Work},
};
use super::{open::Gift, parts::{Part, invalid}, queue::Reader, run::{Arrival, Feed, Given, Gives, PartProgram, Shared, Stopped, drop_contained}};

/// The producers of a program ([`Program::asked_in_runs`]).
pub struct AskedInRuns(Vec<Arc<Shared>>);

impl AskedInRuns {
    /// How many changes (a knob, a compiling anew) were asked of them so far while a
    /// run of theirs was under way: each counted once it waits for that run to end.
    pub fn count(&self) -> u64 {
        self.0.iter().map(|s| s.lock().asked_in_runs).sum()
    }
}

/// [`AskedInRuns`] of `producers`.
pub(crate) fn asked_in_runs(producers: &[Producer]) -> AskedInRuns {
    AskedInRuns(producers.iter().map(|p| p.shared.clone()).collect())
}

/// The producers of a running program made to wait ([`Line::paused`]) until dropped.
pub(crate) struct Paused(Vec<Arc<Shared>>);

impl Paused {
    pub(super) fn new(producers: &[Producer]) -> Paused {
        let lines: Vec<Arc<Shared>> = producers.iter().map(|p| p.shared.clone()).collect();
        lines.iter().for_each(|s| s.lock().paused = true);
        Paused(lines)
    }
}

impl Drop for Paused {
    fn drop(&mut self) {
        for s in &self.0 {
            let mut line = s.lock();
            line.paused = false;
            s.rouse(&line);
        }
    }
}

/// Per far machine's run a program is to do without, by its node, the nodes there: they stand in
/// its place in the program compiled anew.
pub(crate) type Instead = HashMap<String, Vec<String>>;

/// A part's `nodes` with those standing in for its far runs.
pub(crate) fn standing(nodes: &Arc<BTreeSet<String>>, instead: &Instead) -> Arc<BTreeSet<String>> {
    if !nodes.iter().any(|n| instead.contains_key(n)) {
        return nodes.clone();
    }
    Arc::new(nodes.iter().flat_map(|n| instead.get(n).cloned().unwrap_or_else(|| vec![n.clone()])).collect())
}

/// Producers whose parts have other nodes in place of far runs from now on ([`stand_in`]): all of
/// the program wait until it is dropped.
pub(crate) struct StoodIn {
    _paused: Paused,
    /// The lines that had failed by a machine lost, and that failure.
    failed: Vec<(Arc<Shared>, Failure)>,
}

impl StoodIn {
    /// No program with those nodes took over: what had failed has.
    pub(crate) fn refused(self) {
        self.failed.into_iter().for_each(|(line, f)| line.lock().failed = Some(f));
    }
}

/// Each of `producers` holding a far run of `instead` is the producer of the nodes standing in for
/// it, the queues it reads and gives (the caller's part's too, `gives`) its still; one that failed
/// by the machine lost has not, its run left ([`Program::leave_lost`]): a program compiled anew
/// with those nodes takes over what else runs there.
pub(crate) fn stand_in(producers: &mut [Producer], mut gives: Option<&mut Gives>, instead: &Instead) -> StoodIn {
    let mut out = StoodIn { _paused: Paused::new(producers), failed: vec![] };
    for p in producers.iter_mut().filter(|p| p.nodes.iter().any(|n| instead.contains_key(n))) {
        if let Some(r) = p.shared.program().as_mut() {
            r.program.leave_lost();
        }
        let mut line = p.shared.lock();
        if line.lost().is_some() {
            out.failed.extend(line.failed.take().map(|f| (p.shared.clone(), f)));
        }
        p.nodes = standing(&p.nodes, instead);
    }
    let named = |r: &Reader| r.as_ref().map(|nodes| standing(nodes, instead));
    let read = |sources: &mut [Given]| sources.iter_mut().flat_map(|s| &mut s.readers).for_each(|r| *r = named(r));
    for p in producers.iter_mut() {
        read(&mut p.sources);
        if let Some(r) = p.shared.program().as_mut() {
            read(&mut r.sources);
        }
    }
    gives.iter_mut().for_each(|g| read(&mut g.sources));
    for shared in producers.iter().map(|p| &p.shared).chain(gives.iter().map(|g| &g.shared)) {
        let mut line = shared.lock();
        line.queues = std::mem::take(&mut line.queues).into_iter().map(|((node, r), q)| ((node, named(&r)), q)).collect();
    }
    out
}

/// A part of the structure run by the scheduler, producing values for asynchronous edges.
pub(crate) struct Producer {
    /// The nodes of its part ([`Part::nodes`]).
    pub(super) nodes: Arc<BTreeSet<String>>,
    /// The nodes of other programs its open functions arriving are made over.
    pub(super) called: HashSet<String>,
    pub(super) shared: Arc<Shared>,
    /// The gates' links its program opened: closed when it is dropped, so a value
    /// crossing holds no drop.
    pub(super) links: Arc<crate::gate::Links>,
    /// Its edges, as its program compiled them, each with its index in the structure split.
    pub(crate) edges: Vec<(usize, EdgeShown)>,
    /// Its input nodes: name and what each holds.
    pub(crate) inputs: Vec<(String, InputElement)>,
    /// Their ports, by name.
    pub(super) ports: HashMap<String, Port>,
    /// Its input nodes filling its nodes' state ([`Program::state_inputs`]).
    pub(crate) state_inputs: Vec<String>,
    /// A part made only of input nodes runs nothing: the caller's values are its values. Per
    /// such input node, its type's port and its value now.
    pub(super) fed: HashMap<String, (Port, Vec<u32>)>,
    pub(super) sources: Vec<Given>,
    /// What its program takes from other parts ([`Program::feeds`]).
    feeds: Vec<Feed>,
    /// Its nodes read asynchronously within it, in lockstep.
    pub(super) inside: Vec<String>,
    /// What its program was compiled for.
    compiled: Compiled,
    /// The engines its program runs on (opened where its part was checked).
    pub(super) engines: Vec<Engine>,
}

/// What open functions handed on are made over: nodes by id, and the stored values they read (node,
/// input).
type MadeOver = (Vec<String>, Vec<(String, usize)>);

/// What the program of a part of given nodes is compiled for, compiled anew where any of it
/// differs: its structure's edges and what they observe, its outputs, what ports hold
/// ([`crate::parts`]), per arriving node the line it takes from (another once the producer
/// there started fresh), its nodes as stated (their knobs as set), per input node the values of
/// its knobs, what its far runs ask of their machines, and what the open functions it hands on are
/// made over (nodes, and the values they read), whose state it keeps up.
struct Compiled {
    edges: Vec<EdgeSpec>,
    outputs: Vec<(String, End)>,
    held: Vec<(String, crate::parts::Held)>,
    arriving: Vec<(String, Arc<Shared>)>,
    nodes: Vec<NodeSpec>,
    knobs: Vec<Vec<f64>>,
    far: Vec<crate::far::Run>,
    handed: BTreeSet<MadeOver>,
}

impl Compiled {
    fn of(structure: &BuiltStructure, arrivals: &[Arrival], gates: &[Gate], inputs: &[crate::input::Input], sources: &[Given]) -> Compiled {
        let has = |node: &str| structure.nodes.iter().any(|n| n.id == node);
        Compiled {
            edges: structure.edges.clone(),
            outputs: structure.outputs.clone(),
            held: structure.held.clone(),
            arriving: arrivals.iter().map(|a| (a.node.clone(), a.shared.clone())).collect(),
            nodes: structure.nodes.clone(),
            knobs: inputs.iter().filter(|i| has(&i.node)).map(|i| i.knob_values()).collect(),
            far: gates.iter().filter(|g| has(&g.node)).filter_map(Gate::far).cloned().collect(),
            handed: sources.iter().flat_map(|s| &s.gifts).filter_map(|g| match g {
                Gift::Open(nodes, values, _) => Some((nodes.clone(), values.clone())),
                Gift::Stored(_) => None,
            }).collect(),
        }
    }
}

impl PartialEq for Compiled {
    fn eq(&self, other: &Compiled) -> bool {
        self.edges == other.edges
            && self.outputs == other.outputs
            && self.held == other.held
            && self.nodes == other.nodes
            && self.knobs == other.knobs
            && self.handed == other.handed
            && self.arriving.len() == other.arriving.len()
            && self.arriving.iter().zip(&other.arriving).all(|((a, s), (b, t))| a == b && Arc::ptr_eq(s, t))
            && self.far.len() == other.far.len()
            && self.far.iter().zip(&other.far).all(|(a, b)| a.asks_alike(b))
    }
}

/// A producer's part in a program compiled anew ([`Producer::remake`]), ready to take over from
/// what runs.
pub(super) struct Remade {
    /// Its edges, each with its index in the structure split, and its sources, read by the parts
    /// that read them now.
    edges: Vec<(usize, EdgeShown)>,
    sources: Vec<Given>,
    /// Its program, where the one that runs is not what the part makes.
    pub(super) anew: Option<Anew>,
}

/// A producer's program compiled anew.
pub(super) struct Anew {
    made: (Program, Mapping),
    /// What it was compiled for.
    seen: Compiled,
    /// The sources whose values hold other parts than before.
    changed: HashSet<String>,
}

/// The lines a program's parts run on: those of a running program's producers and of the
/// caller's part as their producer, for a program compiled anew from the same structure (other
/// observations) to go on with them, and the scheduler of them all.
pub(crate) struct Lines {
    pub(super) parts: Vec<(Arc<BTreeSet<String>>, Arc<Shared>)>,
    pub(super) callers: Option<Arc<Shared>>,
    pub(super) scheduler: Arc<Scheduler>,
}

impl Lines {
    /// Whether they are `now`'s: what was split on them can go on with what runs on those.
    pub(crate) fn are(&self, now: &Lines) -> bool {
        let same = |a: &Arc<Shared>, b: &Arc<Shared>| Arc::ptr_eq(a, b);
        let callers = match (&self.callers, &now.callers) {
            (Some(a), Some(b)) => same(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        let has = |(_, a): &(_, Arc<Shared>)| now.parts.iter().any(|(_, b)| same(a, b));
        callers && self.parts.len() == now.parts.len() && self.parts.iter().all(has)
    }

    /// Those `producers` and `gives` run on, and those to come, on `scheduler`.
    pub(crate) fn of(producers: &[Producer], gives: Option<&Gives>, scheduler: Arc<Scheduler>) -> Lines {
        let parts = producers.iter().map(|p| (p.nodes.clone(), p.shared.clone())).collect();
        Lines { parts, callers: gives.map(|g| g.shared.clone()), scheduler }
    }

    pub(crate) fn scheduler(&self) -> &Arc<Scheduler> {
        &self.scheduler
    }

    /// The lines with, in place of far runs, the nodes standing in for them.
    pub(crate) fn standing(mut self, instead: &Instead) -> Lines {
        self.parts.iter_mut().for_each(|(nodes, _)| *nodes = standing(nodes, instead));
        self
    }
}

/// Whether every one of `producers` runs nothing until something changes for it: each waits
/// (for room, a value, a reader's run, a failure taken), seen at one moment.
pub(crate) fn settled(producers: &[Producer]) -> bool {
    producers.first().is_none_or(|p| p.shared.scheduler.settled(producers.iter().map(|p| &p.shared.task)))
}

/// Deterministic, runs each of `producers` once at most ([`Scheduler::round`]).
pub(crate) fn round(producers: &[Producer]) {
    if let Some(p) = producers.first() {
        p.shared.scheduler.round(producers.iter().map(|p| &*p.shared as &dyn Work).collect());
    }
}

/// Marks every queue of the lines of `producers` and of the caller's part (`gives`) read or not
/// ([`Queue::unread`](super::queue::Queue::unread)): read is what the caller's program takes
/// (`callers`) and what a producer takes, one of whose own queues is read. What only parts nobody
/// reads take, a ring of them too, is unread, and those parts run nothing. Changes given meanwhile
/// join what waits, none lost to a part read again; of any other type the newest waits.
pub(crate) fn mark_read(callers: &[Feed], producers: &[Producer], gives: Option<&Gives>) {
    let mut read: Vec<&Feed> = vec![];
    let mut todo: Vec<&Feed> = callers.iter().collect();
    while let Some(feed) = todo.pop() {
        if !read.iter().any(|r| Arc::ptr_eq(&r.0, &feed.0)) {
            todo.extend(producers.iter().filter(|p| Arc::ptr_eq(&p.shared, &feed.0)).flat_map(|p| &p.feeds));
        }
        read.push(feed);
    }
    for shared in producers.iter().map(|p| &p.shared).chain(gives.map(|g| &g.shared)) {
        for (key, queue) in &mut shared.lock().queues {
            queue.unread = !read.iter().any(|f| Arc::ptr_eq(&f.0, shared) && f.1.contains(key));
        }
    }
}

impl Producer {
    /// Whether `node` is one of its nodes or input nodes.
    pub(crate) fn has(&self, node: &str) -> bool {
        self.nodes.contains(node) || self.inputs.iter().any(|(n, _)| n == node)
    }

    /// Per source node, the values every part reading it took so far; of one read in lockstep
    /// within it, one a run.
    pub(crate) fn arrived(&self) -> Vec<(String, u64)> {
        let begun = self.shared.lock().begun;
        let inside = self.inside.iter().map(|n| (n.clone(), begun));
        self.shared.arrived().into_iter().chain(inside).collect()
    }

    /// The far machine lost that it failed by, where that names a fallback.
    pub(crate) fn lost(&self) -> Option<Lost> {
        self.shared.lock().lost().cloned()
    }

    /// Given what the caller set at one of its input nodes, as a producer begun since: whole, then
    /// its fields. Changes are not: what they changed is given whole ([`Program::restarted`]).
    pub(crate) fn given_before(&mut self, set: &InputSet) {
        if self.ports.get(&set.name).is_none_or(|p| p.changes.is_some()) {
            return;
        }
        if let Some((element, words)) = &set.words
            && let Ok(words) = self.takes(&set.name, element, &words.one())
        {
            let _ = self.set_input(&set.name, words, true);
        }
        for (field, value) in &set.fields {
            let _ = self.set_input_field(&set.name, field, *value);
        }
    }

    /// Whether the scheduler runs it: not a part made only of input nodes.
    pub(crate) fn is_task(&self) -> bool {
        self.fed.is_empty()
    }

    /// Changes a knob of one of its nodes, between two of its runs; the input nodes whose
    /// readers' state started over ([`Program::restarted`]).
    pub(crate) fn set_knob(&mut self, node: &str, knob: &str, value: f64) -> Result<Vec<String>, String> {
        let restarted = self.change(node, |p| p.set_knob(node, knob, value).map(|()| p.restarted()))?;
        // As the structure states it with the knobs set ([`crate::compile`]'s stages).
        if let Some(n) = self.compiled.nodes.iter_mut().find(|n| n.id == node) {
            n.knobs.retain(|(k, _)| k != knob);
            n.knobs.push((knob.into(), value));
        }
        Ok(restarted)
    }

    /// Starts one of its nodes over ([`Program::start_over`]), between two of its runs; the input
    /// nodes whose readers' state did.
    pub(crate) fn start_over(&self, node: &str) -> Result<Vec<String>, String> {
        self.change(node, |p| p.start_over(node).map(|()| p.restarted()))
    }

    /// The input nodes filling state it started over as a value arrived, since last asked.
    pub(crate) fn take_restarted(&self) -> Vec<String> {
        std::mem::take(&mut self.shared.lock().restarted)
    }

    /// Refuses a knob of another program's node with a value its code calling open functions
    /// over that node as they arrived does not build with ([`Program::try_knob`]), between two
    /// of its runs.
    pub(crate) fn try_knob(&self, node: &str, knob: &str, value: f64) -> Result<(), String> {
        match self.called.contains(node) {
            true => self.change(node, |p| p.try_knob(node, knob, value)),
            false => Ok(()),
        }
    }

    /// `words`, a value of `element`, as its input node `node` takes it, or why it is none.
    pub(crate) fn takes(&self, node: &str, element: &InputElement, words: &Arc<[u32]>) -> Result<Arc<[u32]>, String> {
        let (port, held) = self.input(node)?;
        crate::input::taken(port, held, node, element, words)
    }

    /// The port of its input node `node` and what it holds.
    fn input(&self, node: &str) -> Result<(&Port, &InputElement), String> {
        let held = self.inputs.iter().find(|(n, _)| n == node).map(|(_, e)| e);
        self.ports.get(node).zip(held).ok_or(format!("no input node `{node}`"))
    }

    /// Sets one of its input nodes to `words` ([`Producer::takes`]) from its next run on, never
    /// waiting for a run under way. Changes join those set since its last run began, as its run
    /// takes them, but where `whole`: they are all it takes.
    pub(crate) fn set_input(&mut self, node: &str, words: Arc<[u32]>, whole: bool) -> Result<(), String> {
        if self.fed.contains_key(node) {
            return self.give(node, &words);
        }
        let (port, element) = self.input(node)?;
        let waits = (!whole).then_some(port);
        self.set(node, |set| crate::input::set_whole(set, node, element, words, waits))
    }

    /// The port of its input node `node`, of a type of changes, where changes set there wait for
    /// a run to take them.
    pub(crate) fn waiting(&self, node: &str) -> Option<Port> {
        let fed = self.fed.get(node).map(|f| &f.0);
        let port = fed.or_else(|| self.ports.get(node)).filter(|p| p.changes.is_some())?;
        let line = self.shared.lock();
        let waits = match fed {
            Some(_) => line.queues.iter().any(|((from, _), q)| from == node && !q.values.is_empty()),
            None => line.set.iter().any(|i| i.name == node),
        };
        waits.then(|| port.clone())
    }

    /// `set` joins what the caller set for its next run ([`Line::set`]).
    fn set(&self, node: &str, set: impl FnOnce(&mut Vec<InputSet>)) -> Result<(), String> {
        let mut line = self.shared.lock();
        match &line.failed {
            Some(f) => Err(f.to_string()),
            None if !line.has_program => Err(Stopped::Ended.said(node)),
            None => {
                set(&mut line.set);
                Ok(())
            }
        }
    }

    /// A value the caller set at input node `node` of a part made only of input nodes: it joins
    /// the values waiting for each part reading it, the caller never waiting; where as many as
    /// may wait are waiting, it replaces the oldest, counted (as the caller's part's are).
    pub(super) fn give(&mut self, node: &str, words: &[u32]) -> Result<(), String> {
        let (port, now) = self.fed.get_mut(node).expect("an input fed by the caller");
        let stored = port.stored.expect("an input's type is stored");
        if !words.len().is_multiple_of(stored.words) {
            return Err(format!("{} words are not whole elements of {} words", words.len(), stored.words));
        }
        *now = words.to_vec();
        if let Some(f) = &self.shared.lock().failed {
            return Err(f.to_string());
        }
        self.put(node, words);
        Ok(())
    }

    /// `words` join the values of input node `node` waiting for each part reading it.
    fn put(&self, node: &str, words: &[u32]) {
        let mut line = self.shared.lock();
        for source in self.sources.iter().filter(|s| s.node == node) {
            for r in &source.readers {
                let queue = line.queues.get_mut(&(node.to_string(), r.clone())).expect("made with the producer");
                queue.put(vec![(Arc::from(words), None)], Since::default(), true);
            }
        }
        self.shared.rouse(&line);
        drop(line);
        self.shared.joined();
    }

    /// Per source node, the most values any part reading it lost, replaced untaken.
    pub(crate) fn replaced(&self) -> Vec<(String, u64)> {
        self.shared.per_node(|q| Some(q.replaced), u64::max)
    }

    /// Sets a field of one of its input nodes ([`Program::set_input_field`]) from its next
    /// run on.
    pub(crate) fn set_input_field(&mut self, node: &str, field: &str, value: f64) -> Result<(), String> {
        if let Some((port, now)) = self.fed.get(node) {
            let words = crate::input::with_fields(port, Some(now.clone()), &[(field.to_string(), value)])?.expect("fields given");
            return self.give(node, &words);
        }
        // Refused here, so that its run takes it.
        crate::input::with_fields(self.input(node)?.0, None, &[(field.to_string(), value)])?;
        self.set(node, |set| crate::input::set_field(set, node, field, value))
    }

    /// Makes `change` to its program, between two of its runs.
    fn change<T>(&self, node: &str, change: impl FnOnce(&mut Program) -> Result<T, String>) -> Result<T, String> {
        self.shared.change(|r| change(&mut r.program)).unwrap_or_else(|e| Err(e.said(node)))
    }

    /// Its nodes and the engines its program runs on.
    pub(crate) fn runs_on(&self) -> (Arc<BTreeSet<String>>, Vec<Engine>) {
        (self.nodes.clone(), self.engines.clone())
    }

    /// `part`, of its nodes, and its program compiled anew from it, between two of its runs,
    /// where the one that runs was compiled for something else ([`Compiled`]); ready to take over
    /// what runs (its nodes' state, slots, what it finished) where told
    /// ([`Producer::take_over`]). `changed`: the sources whose values hold other parts than before.
    pub(super) fn remake(&self, part: Part, lib: &Library, gates: &[Gate], inputs: &[crate::input::Input], changed: HashSet<String>) -> Result<Remade, Vec<Invalid>> {
        let Part { structure, edges, arrivals, sources, checked, .. } = part;
        let seen = Compiled::of(&structure, &arrivals, gates, inputs, &sources);
        // A part made only of input nodes runs nothing.
        if seen == self.compiled || !self.fed.is_empty() {
            let edges = edges.into_iter().zip(self.edges.iter().map(|(_, e)| e.clone())).collect();
            return Ok(Remade { edges, sources, anew: None });
        }
        let make = checked.expect("checked in the gathering").make;
        let made = self.shared.change(|r| {
            contained_compiler(|| r.program.anew(&structure, lib, (&arrivals, gates, inputs), make))
        });
        let made = made.unwrap_or_else(|e| {
            Err(vec![match e {
                Stopped::Failed(f) => invalid(&f.at, &f.reason),
                Stopped::Ended => invalid("a producer", "its thread ended"),
            }])
        })?;
        let edges = edges.into_iter().zip(made.0.edges().to_vec()).collect();
        Ok(Remade { edges, sources, anew: Some(Anew { made, seen, changed }) })
    }

    /// From now on it gives what it finishes to the parts reading it in `remade`, its program
    /// compiled anew, if one was, taking over what runs; what it finished and has not given yet
    /// is given to the sources still there whose values are made of the same. A crash there
    /// (what it ran before dropped) is its failure, as one in a run. The input nodes whose
    /// readers' state started over ([`Program::restarted`]). What it makes otherwise is made since
    /// `switch`.
    pub(super) fn take_over(&mut self, remade: Remade, switch: u64) -> Vec<String> {
        let mut restarted = vec![];
        let Remade { edges, sources, anew } = remade;
        let read = |sources: &[Given]| sources.iter().map(|s| (s.node.clone(), s.readers.clone())).collect::<Vec<_>>();
        if let Some(Anew { made, seen, changed }) = anew {
            self.feeds = made.0.feeds().to_vec();
            let named = self.shared.change(|r| {
                r.sources = sources.clone();
                r.finished.iter_mut().for_each(|f| f.retain(|(node, ..)| !changed.contains(node)));
                if r.on_arrival {
                    seen.arriving.iter().for_each(|(_, from)| from.read_by(&self.shared));
                }
                r.program.become_anew(made, switch);
                r.program.restarted()
            });
            restarted = named.unwrap_or_default();
            self.compiled = seen;
        } else if self.fed.is_empty() && read(&sources) != read(&self.sources) {
            let _ = self.shared.change(|r| r.sources = sources.clone());
        }
        (self.edges, self.sources) = (edges, sources);
        restarted
    }

    /// Its input nodes as `inputs` now hold; one of them the caller is the producer of, whose
    /// value holds other parts than before, has the value the text gives.
    pub(super) fn hold(&mut self, inputs: &[crate::input::Input]) {
        let own = || inputs.iter().filter(|i| self.nodes.contains(&i.node));
        self.inputs = own().map(|i| (i.node.clone(), i.element().clone())).collect();
        self.ports = own().map(|i| (i.node.clone(), i.port().clone())).collect();
        let mut given = vec![];
        for i in own() {
            if let Some((port, now)) = self.fed.get_mut(&i.node).filter(|f| f.0.ty != i.port().ty) {
                *port = i.port().clone();
                *now = i.given().cloned().unwrap_or_else(|| crate::input::empty(i.port()));
                given.extend(i.given().map(|w| (i.node.clone(), w.clone())));
            }
        }
        given.iter().for_each(|(node, words)| self.put(node, words));
    }
}

/// `make`, a crash in it a refusal of the compiler's.
fn contained_compiler<T>(make: impl FnOnce() -> Result<T, Vec<Invalid>>) -> Result<T, Vec<Invalid>> {
    let made = catch_unwind(AssertUnwindSafe(make));
    made.unwrap_or_else(|panic| Err(vec![invalid("the compiler", format!("panicked: {}", panic_text(&*panic)))]))
}

impl Drop for Producer {
    /// Its part stops: a run under way ends (at once where it waits at a gate), none follows.
    fn drop(&mut self) {
        self.shared.lock().has_program = false;
        self.links.close();
        let program = self.shared.program().take();
        drop_contained(program);
    }
}

/// Starts one producer: its program compiled and handed to the scheduler, which runs it once a
/// part reading it runs.
pub(super) fn start(part: Part, lib: &Library, gates: &[Gate], inputs: &[crate::input::Input]) -> Result<Producer, Vec<Invalid>> {
    let Part { structure, edges, arrivals, sources, inside, shared, nodes, checked } = part;
    let Checked { engines, make } = checked.expect("checked in the gathering");
    let called = arrivals.iter().flat_map(|a| a.opened.iter().flatten().flat_map(|c| &c.nodes)).map(|c| c.origin.clone()).collect();
    let arriving: HashSet<String> = arrivals.iter().map(|a| a.node.clone()).collect();
    // Made only of input nodes: nothing to run, the caller's values are its values.
    let fed: HashMap<String, (Port, Vec<u32>)> = match structure.nodes.iter().all(|n| inputs.iter().any(|i| i.node == n.id)) {
        true => inputs
            .iter()
            .filter(|i| nodes.contains(&i.node))
            .map(|i| (i.node.clone(), (i.port().clone(), i.given().cloned().unwrap_or_else(|| crate::input::empty(i.port())))))
            .collect(),
        false => HashMap::new(),
    };
    // Made only of gates (and the nodes standing for what they read): an asynchronous node,
    // run only on a value arriving, roused when one joins what it reads.
    let on_arrival = !arrivals.is_empty() && structure.nodes.iter().all(|n| arriving.contains(&n.id) || gates.iter().any(|g| g.node == n.id && g.far().is_none()));
    let links = Arc::new(crate::gate::Links::default());
    let program = contained_compiler(|| {
        crate::gate::opening_into(&links, || make(&structure, lib, (&arrivals, gates, inputs)))
    })?;
    let mut producer = Producer {
        inputs: program.input_elements().into_iter().filter(|(n, _)| !arriving.contains(n)).collect(),
        ports: inputs.iter().filter(|i| nodes.contains(&i.node)).map(|i| (i.node.clone(), i.port().clone())).collect(),
        state_inputs: program.state_inputs(),
        nodes,
        called,
        links: links.clone(),
        edges: edges.into_iter().zip(program.edges().to_vec()).collect(),
        fed,
        sources: sources.clone(),
        feeds: program.feeds().to_vec(),
        inside,
        compiled: Compiled::of(&structure, &arrivals, gates, inputs, &sources),
        engines,
        shared,
    };
    if producer.fed.is_empty() {
        let shared = &producer.shared;
        // The machine giving no thread: a failure of the start, no fault of the structure.
        shared.scheduler.staffed(&shared.task).map_err(|e| vec![invalid("a producer", e)])?;
        if on_arrival {
            arrivals.iter().for_each(|a| a.shared.read_by(shared));
        }
        *shared.program() = Some(PartProgram { program, sources, on_arrival, finished: None, links });
        let mut line = shared.lock();
        line.has_program = true;
        shared.rouse(&line);
    }
    // A value the text gives is the first: whole elements, as made of its fields; refused only
    // where the producer failed already, at run time.
    let own = inputs.iter().filter(|i| producer.fed.contains_key(&i.node));
    let given: Vec<_> = own.filter_map(|i| Some((&i.node, i.given()?))).collect();
    for (node, words) in given {
        producer.give(node, words).map_err(|e| vec![invalid(node, e)])?;
    }
    Ok(producer)
}
