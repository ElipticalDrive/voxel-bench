//! The check of a compiled pipeline as a black box, by its ends only: the pipeline and a
//! reference renderer (a graph of reference components, with the same input and output nodes
//! by name and type) are fed the same values through their input nodes, frame by frame, and
//! each output of the pipeline is compared with the reference's output of the same name in its
//! type's own measure ([`Compared`]): how many elements are equal and the others' kinds of
//! difference, never pass or fail. Nothing inside either graph is looked at. The check can be
//! turned off (no reference given): then the reference is neither compiled nor run. The
//! reference's outputs are given the knobs of the pipeline's of the same names: the features
//! each is built with. A reference derived from the pipeline ([`reference_of`]) has each node set
//! to the corner-case modes of the technique it stands in for; one named is set to the modes the
//! pipeline's nodes state where they agree ([`mr_core::check::adopt`]). The check says which.
//!
//! A pipeline run where its program is out of reach (a renderer isolated by a thread or a
//! worker process, several side by side, the one flown) is checked the same way from where it
//! is asked for frames: the reference is given the values the renderer is given, and its
//! outputs are compared with those the renderer hands back ([`side_by_side`]).
//!
//! The reference is a renderer too, run where the code of its components is ([`Place`]): a
//! program's own components exist only in its process, so the reference of a pipeline holding
//! one runs in a worker of that program, handed the reference graph, while the check, which
//! needs only their declarations, is made here.
use std::{
    path::{Path, PathBuf},
    process::Command,
};

use mr_core::{Failure, Graph, InputElement, InputValue, Isolated, Library, Options, Program, Renderer, Worker, check::{Adopted, Compared, Stated}, compile::{Output, StoredOutput}};

use crate::Fed;

/// The reference graph of the pipeline `graph`, derived from it, one rule by declared facts and
/// never by a name: its ends, edges and groups as they are, each node a reference of its node
/// type ([`mr_core::check::references_of`]) in place of its component, on the default unit and
/// API, keeping the knobs that reference declares. A node that is a reference already, or
/// that nothing is compared with (a source, a generator, a probe), stays as it is. Each port
/// is the reference's of the same name and type, else its only one of that type; edges are
/// marked as the pipeline's, but none asynchronous (a reference runs every value in turn), so
/// with none of the knobs of that timing. A part splitting a value or joining its pieces
/// ([`mr_core::split::passing`]) changes no value: it is left out, what reads it reading what it
/// reads. Of a type with several references, a node's is the one its component is checked
/// against where it is placed ([`mr_core::check::policy`]: the one deciding the most of the
/// corner cases it keeps), its knobs of those cases set to the modes kept, as that check sets
/// them, so that nodes keeping different modes of one case are each set to their own. What it
/// set, left free or found undecided, per node where they differ, is the graph's
/// [`Graph::derived`], which [`mr_core::check::adopt`] leaves as it is and says.
/// What the pipeline is checked against where no reference graph is named for it.
/// A node whose type has no reference, or a port the reference lacks, is an error naming it.
pub fn reference_of(lib: &mr_core::Library, graph: &Graph) -> Result<Graph, String> {
    use mr_core::Meaning;
    let made = lib.made();
    let mut out = Graph { topology: Default::default(), ..graph.clone() };
    for (id, [takes, _]) in mr_core::split::passing(graph, lib) {
        let at = |e: &mr_core::graph::End, port: &str| e.node == id && e.port == port;
        let into = out.edges.iter().position(|e| at(&e.to, takes)).ok_or(format!("node `{id}`: nothing is bound to its input `{takes}`"))?;
        let read = out.edges.remove(into).from;
        let through = |e: &mut mr_core::graph::End| {
            if e.node == id {
                *e = read.clone();
            }
        };
        out.edges.iter_mut().for_each(|e| through(&mut e.from));
        out.groups.iter_mut().flat_map(|g| &mut g.members).for_each(|(_, end)| through(end));
        out.outputs.iter_mut().for_each(|(_, end)| through(end));
        out.stated.iter_mut().for_each(|(end, _)| through(end));
        out.edges.retain(|e| e.to.node != id);
        out.nodes.retain(|n| n.id != id);
    }
    // Per node swapped: its id and, per port name of the pipeline's, the reference's.
    let mut ports: Vec<(String, Vec<(&'static str, &'static str)>)> = vec![];
    let mut did = Adopted::default();
    for n in &mut out.nodes {
        let c = mr_core::parts::component(lib, graph, n).ok_or(format!("node `{}`: no component `{}`", n.id, n.component))?;
        let kept = c.inputs.is_empty() || mr_core::meta::meaning(lib, &c) != Some(Meaning::Compared);
        let api = n.api.take();
        (n.unit, n.on) = (None, vec![]);
        if kept {
            continue;
        }
        let Some(policy) = mr_core::check::policy(lib, &c, api.as_deref()) else { return Err(format!("node `{}` ({}): no reference of its type", n.id, n.component)) };
        let name = policy.reference;
        let r = made.parts.iter().find(|p| p.name == name).map(|p| &p.component).expect("a reference is a part");
        let mut map = vec![];
        for (ours, theirs) in [(&c.inputs, &r.inputs), (&c.outputs, &r.outputs)] {
            for p in ours.iter() {
                let same = theirs.iter().find(|q| q.name == p.name && q.ty == p.ty);
                let of_type: Vec<_> = theirs.iter().filter(|q| q.ty == p.ty).collect();
                match same.or((of_type.len() == 1).then(|| of_type[0])) {
                    Some(q) => map.push((p.name, q.name)),
                    None => map.push((p.name, "")),
                }
            }
        }
        n.knobs.retain(|(k, _)| r.knobs.iter().any(|d| d.name == k));
        for (&(case, mode), &(_, value)) in policy.kept.iter().zip(&policy.setting) {
            if policy.free.contains(&case) {
                if !did.free.iter().any(|(k, m)| k == case && m == mode) {
                    did.free.push((case.into(), mode.into()));
                }
                continue;
            }
            n.knobs.retain(|(k, _)| k != case);
            n.knobs.push((case.into(), value));
            match did.set.iter_mut().find(|(k, m, _)| k == case && m == mode) {
                Some((.., nodes)) => nodes.push(n.id.clone()),
                None => did.set.push((case.into(), mode.into(), vec![n.id.clone()])),
            }
        }
        for &(case, mode) in &policy.uncovered {
            if !did.undeclared.iter().any(|(k, m)| k == case && m == mode) {
                did.undeclared.push((case.into(), mode.into()));
            }
        }
        ports.push((n.id.clone(), map));
        n.component = name.to_string();
    }
    let mut lacking = None;
    let mut port = |e: &mut mr_core::graph::End| {
        let Some((_, map)) = ports.iter().find(|(id, _)| *id == e.node) else { return };
        match map.iter().find(|(p, _)| *p == e.port) {
            Some((_, q)) if !q.is_empty() => e.port = q.to_string(),
            _ => lacking = lacking.take().or(Some(e.to_string())),
        }
    };
    for e in out.edges.iter_mut() {
        // Made synchronous, an edge loses the knobs of its timing.
        if e.asynchronous {
            (e.asynchronous, e.knobs) = (false, vec![]);
        }
        port(&mut e.from);
        port(&mut e.to);
    }
    out.groups.iter_mut().flat_map(|g| &mut g.members).for_each(|(_, end)| port(end));
    out.outputs.iter_mut().for_each(|(_, end)| port(end));
    out.stated.iter_mut().for_each(|(end, _)| port(end));
    out.derived = Some(did);
    match lacking {
        Some(end) => Err(format!("`{end}`: the reference of its node has no port of its name and type")),
        None => Ok(out),
    }
}

/// Where the shipped file or directory `name` is: beside the executable, else in the source tree
/// it was built from.
pub fn shipped(name: &str) -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|me| Some(me.parent()?.join(name)));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("a crate of the workspace");
    beside.filter(|p| p.exists()).unwrap_or_else(|| source.join(name))
}

/// A pipeline, with its check against the reference renderer when on.
pub struct Checked {
    pub pipeline: Fed,
    check: Option<Check>,
    /// Why a reference given could not check the pipeline, if it could not.
    pub not_checked: Option<String>,
    /// The values the reference is given with the next frame's ([`Checked::set_input`]).
    pending: Vec<InputValue>,
}

/// Where a reference renderer runs ([`Check::start`]): on a thread of this process, compiled
/// with the library the check is given (a test harness's, or one holding the code of every
/// component the reference names); or in a worker process started by the command made with the
/// reference's options (the one its pipeline runs by: the program's own worker, a host's),
/// handed the reference and the source its pipeline is of, and compiling with the library that
/// program assembles. A program's own components have their code there only.
pub enum Place {
    Here,
    Worker { command: Starts, source: String },
}

/// The command starting a worker that compiles with the options given ([`Place::Worker`]).
pub type Starts = Box<dyn FnOnce(&Options) -> Result<Command, String> + Send>;

/// The reference renderer run beside a pipeline, and how the pipeline's outputs compared.
pub struct Check {
    reference: Box<dyn Isolated + Send>,
    /// The reference graph it runs, set as its corner cases are.
    graph: Graph,
    /// The library its values are fed and read by.
    lib: Library,
    /// The input nodes it reads, with what each holds.
    inputs: Vec<(String, InputElement)>,
    /// What the corner-case modes the pipeline's nodes state did to the reference's knobs.
    pub cases: Adopted,
    /// The nodes of the reference that are the pipeline's as they are (a source, a generator,
    /// a reference): given, as its inputs are, nothing judging them.
    pub given: Vec<String>,
    /// Per output of the pipeline, over every frame compared.
    pub compared: Vec<Compared>,
    /// Frames compared.
    pub frames: usize,
    /// Why the reference's last frame failed, if it did (that frame not compared).
    pub failed: Option<String>,
    /// The reference's outputs of the last frame compared, with their stored forms (empty
    /// before one).
    pub theirs: Vec<StoredOutput>,
    /// Whether the pipeline's outputs are known to be the reference's (else they are looked
    /// at in the first frame compared).
    outputs_known: bool,
}

/// The input nodes `graph` reads, name and type: those an edge reads once its features are
/// traced with `lib` (an input read only where a feature is left out is dropped, as any unread
/// one), an input of a type of members standing as its members read ([`mr_core::members`]);
/// and the graph so traced, which declares them, with its library (none where it does not
/// compile: the graph as written is read).
fn read_inputs(graph: &Graph, lib: &Library) -> (Vec<(String, String)>, Option<mr_core::members::AsCompiled>) {
    let traced = mr_core::members::as_compiled(graph, lib).ok();
    let read = traced.as_ref().map_or(graph, |t| &t.graph);
    let inputs = read.inputs.iter().filter(|i| read.edges.iter().any(|e| e.from.node == i.name));
    (inputs.map(|i| (i.name.clone(), i.ty.clone())).collect(), traced)
}

/// How the inputs `pi` (name, type) a pipeline reads differ from those `ri` its reference
/// reads: each the pipeline reads that the reference reads not with the same type, and each the
/// reference reads that the pipeline does not (it would not be fed the same). Empty: the same.
fn inputs_differ(pi: &[(String, String)], ri: &[(String, String)]) -> Vec<String> {
    let mut said = vec![];
    for (n, t) in pi {
        if !ri.contains(&(n.clone(), t.clone())) {
            said.push(format!("the reference has no input node `{n} : {t}`"));
        }
    }
    for (n, t) in ri {
        if !pi.iter().any(|(m, _)| m == n) {
            said.push(format!("the reference reads input node `{n} : {t}`, the pipeline does not"));
        }
    }
    said
}

/// Each of the outputs `po` (name, type) a pipeline gives that its reference's `ro` lack.
fn outputs_differ(po: &[(String, String)], ro: &[(String, String)]) -> Vec<String> {
    po.iter()
        .filter(|o| !ro.contains(o))
        .map(|(n, t)| format!("the reference has no output node `{n} : {t}`"))
        .collect()
}

/// Name and type of each of `outputs`.
fn ends(outputs: &[Output]) -> Vec<(String, String)> {
    outputs.iter().map(|o| (o.name.clone(), o.ty.clone())).collect()
}

impl Checked {
    /// `pipeline` (compiled from `graph`) checked against the reference graph `reference`, or
    /// not checked when `None`: the reference run here ([`Place::Here`], [`Check::start`]),
    /// with this library. Not checked, saying why ([`Checked::not_checked`]), when the
    /// reference does not compile or its ends differ.
    pub fn new(pipeline: Fed, graph: &Graph, reference: Option<&Graph>) -> Checked {
        let lib = crate::library();
        let started = reference.map(|r| Check::start(graph, &pipeline.program.stated(), r, &lib, Place::Here));
        let pending = vec![];
        match started {
            None => Checked { pipeline, check: None, not_checked: None, pending },
            Some(Ok(check)) => Checked { pipeline, check: Some(check), not_checked: None, pending },
            Some(Err(why)) => Checked { pipeline, check: None, not_checked: Some(why), pending },
        }
    }

    /// The check, when on.
    pub fn check(&self) -> Option<&Check> {
        self.check.as_ref()
    }

    /// [`Program::set_input`] on the pipeline; the reference given the same with its next
    /// frame.
    pub fn set_input(&mut self, name: &str, element: &InputElement, words: Vec<u32>) -> Result<(), String> {
        self.pipeline.program.set_input(name, element, words.clone())?;
        self.pending.push((name.into(), element.clone(), words));
        Ok(())
    }

    /// [`crate::set_size`] on the pipeline; the reference given the inputs of its graph so
    /// sized ([`crate::sized`]) with its next frame.
    pub fn set_size(&mut self, size: [u32; 2]) -> Result<(), String> {
        crate::set_size(&mut self.pipeline.program, size)?;
        if let Some(c) = &self.check {
            self.pending.extend(crate::sized(&c.graph, size)?);
        }
        Ok(())
    }

    /// One frame of the pipeline, its fed inputs given their next values first; when on, the
    /// reference given the same values and run too, and each output compared; not checked from
    /// then on, saying why, when the reference refuses a value. Gives the pipeline's outputs,
    /// or why its frame failed (refusing a value among the reasons).
    pub fn frame(&mut self) -> Result<Vec<Output>, Failure> {
        let restarted = self.pipeline.program.restarted();
        self.pipeline.feeder.restart_inputs(&restarted);
        let values = self.pipeline.feeder.values();
        for (name, element, words) in &values {
            let set = self.pipeline.program.set_input(name, element, words.clone());
            crate::feed::taken(set, &self.pipeline.program)?;
        }
        let ours = self.pipeline.program.next_values()?;
        let given: Vec<InputValue> = self.pending.drain(..).chain(values).collect();
        if let Some(c) = &mut self.check
            && let Err(why) = c.compare(given, &ours)
        {
            (self.check, self.not_checked) = (None, Some(why));
        }
        Ok(ours)
    }
}

/// `words` (a value made of `from`) as a value made of `to`: of the same type, `to` holding
/// fewer of its parts, those it holds kept and the others left out. None where nothing is to be
/// left out, or `to` holds a part `from` does not (no value of it can be made from `words`).
fn as_held(lib: &Library, from: &InputElement, to: &InputElement, words: &[u32]) -> Option<Vec<u32>> {
    let within = to.parts.iter().all(|p| from.parts.contains(p));
    if from.ty != to.ty || !within || to.parts.len() == from.parts.len() {
        return None;
    }
    let port = mr_core::input::stored_type(lib, &from.ty).ok()?;
    let parts = port.parts.as_ref()?;
    let bits = |e: &InputElement| parts.bits(e.parts.iter().map(String::as_str));
    let stored = |e: &InputElement| port.holding(bits(e)).stored;
    let (read, written) = (stored(from)?, stored(to)?);
    Some((written.upload)(&(read.download)(words, None, read.held)))
}

impl Check {
    /// The reference renderer for a pipeline compiled from `graph`, run at `place`: the
    /// reference graph `reference` compiled unfused, each of its input nodes given the value
    /// `graph` gives the input node of the same name and type, the corner cases set as its
    /// derivation set them ([`Graph::derived`]), else as the pipeline's nodes state them
    /// (`stated`, [`mr_core::check::adopt`]); fed and read by `lib`, which holds the
    /// declarations of the pipeline's components (a program's own among them). Its inputs are
    /// those the pipeline reads, its outputs those the first frame compared gives
    /// ([`Check::compare`]). Why not, when the reference does not compile (a refusal at one of
    /// its input or output nodes named as one), cannot be started there, or reads other inputs.
    pub fn start(graph: &Graph, stated: &[Stated], reference: &Graph, lib: &Library, place: Place) -> Result<Check, String> {
        let (mut reference, cases) = mr_core::check::adopt(lib, stated, reference);
        for i in &mut reference.inputs {
            if let Some(p) = graph.inputs.iter().find(|p| p.name == i.name && p.ty == i.ty) {
                i.fields = p.fields.clone();
            }
        }
        // Said by `cases`: the graph run is the one set.
        reference.derived = None;
        let options = Options { fuse: false, ..Options::default() };
        let renderer: Box<dyn Isolated + Send> = match place {
            Place::Here => {
                let (g, lib) = (reference.clone(), lib.clone());
                Box::new(Renderer::start("the reference", move || Program::compile_with(&g, &lib, options)))
            }
            Place::Worker { command, source } => {
                let started = Worker::start_graph("the reference", command(&options)?, &source, &reference);
                Box::new(started.map_err(|e| format!("the reference cannot be handed to its worker: {e}"))?)
            }
        };
        let status = renderer.status().wait().map_err(|f| format!("the reference failed: {f}"))?;
        if !status.made {
            // A refusal at an input node (a feature the pipeline's value requests that none of
            // the reference's readers supports) or at an output node (asked a feature the value
            // requests that the reference does not support there) is at the ends, and said so.
            let at = |e: &mr_core::Invalid| {
                if reference.inputs.iter().any(|i| i.name == e.at) {
                    format!("input node `{}`: {}", e.at, e.reason)
                } else if reference.outputs.iter().any(|(name, _)| *name == e.at) {
                    format!("output node `{}`: {}", e.at, e.reason)
                } else {
                    e.to_string()
                }
            };
            if !status.invalid.is_empty() {
                let errs: Vec<String> = status.invalid.iter().map(at).collect();
                return Err(format!("the reference graph is invalid: {}", errs.join("; ")));
            }
            let why = status.failure.map_or("it was not made".into(), |f| f.to_string());
            return Err(format!("the reference failed: {why}"));
        }
        let (read, traced) = read_inputs(&reference, lib);
        let differ = inputs_differ(&read_inputs(graph, lib).0, &read);
        if !differ.is_empty() {
            return Err(format!("not checked: {}", differ.join("; ")));
        }
        let held = |(name, _): &(String, String)| {
            let held = traced.as_ref().map_or_else(|| crate::input_held(&reference, lib, name), |t| t.input_held(name));
            held.map(|(e, _)| (name.clone(), e))
        };
        let inputs = read.iter().map(held).collect::<Result<_, _>>()?;
        let as_given = |n: &&mr_core::graph::NodeSpec| graph.nodes.iter().any(|m| m.id == n.id && m.component == n.component);
        let given = reference.nodes.iter().filter(as_given).map(|n| n.id.clone()).collect();
        let lib = lib.clone();
        Ok(Check { reference: renderer, graph: reference, lib, inputs, cases, given, compared: vec![], frames: 0, failed: None, theirs: vec![], outputs_known: false })
    }

    /// Compares the outputs `ours` of one frame of the pipeline with the reference's frame,
    /// the reference given first the input values `given` (those the pipeline was given for
    /// that frame beyond what it was given before; one the reference has not is passed over).
    /// Not checked, saying why, when the outputs of the first frame compared are not the
    /// reference's (the check is then of no use), or it refuses a value.
    pub fn compare(&mut self, given: Vec<InputValue>, ours: &[Output]) -> Result<(), String> {
        let theirs = self.run(given).map_err(|e| format!("not checked: {e}"))?;
        let theirs = match theirs {
            Ok(theirs) => theirs,
            Err(f) => {
                self.failed = Some(f.to_string());
                return Ok(());
            }
        };
        if !self.outputs_known {
            let differ = outputs_differ(&ends(ours), &ends(&theirs));
            if !differ.is_empty() {
                return Err(format!("not checked: {}", differ.join("; ")));
            }
            self.outputs_known = true;
        }
        self.compare_frame(ours, theirs);
        Ok(())
    }

    /// One frame of the reference, compared with nothing: given `given`, a value the pipeline
    /// was given before the frame compared. Why it failed, if it did.
    pub fn feed(&mut self, given: Vec<InputValue>) -> Result<(), Failure> {
        self.run(given)?.map(drop)
    }

    /// One frame of the reference, given the values `given` first, those of inputs it has not
    /// passed over, each made of what the reference's input holds where it holds fewer parts
    /// ([`as_held`]): its outputs or why its frame failed; why not, where it refused a value.
    fn run(&mut self, given: Vec<InputValue>) -> Result<Result<Vec<Output>, Failure>, Failure> {
        let mut held = vec![];
        for (name, element, words) in given {
            let Some((_, input)) = self.inputs.iter().find(|(n, _)| *n == name) else { continue };
            held.push(match as_held(&self.lib, &element, input, &words) {
                Some(words) => (name, input.clone(), words),
                None => (name, element, words),
            });
        }
        let shot = self.reference.shoot_with(vec![], held, true).wait()?;
        if !shot.refused.is_empty() {
            return Err(Failure { at: "the reference's inputs".into(), reason: shot.refused.join("; ") });
        }
        Ok(shot.outputs)
    }

    fn compare_frame(&mut self, ours: &[Output], theirs: Vec<Output>) {
        // The stored form by the reference's own outputs (the same types as the pipeline's, by
        // name), the parts each holds counted: a type holding fewer than all has no name of its own.
        let stored = |o: &Output| mr_core::input::stored_type(&self.lib, &o.ty).ok()?.holding_parts(&o.parts)?.stored;
        let mut stored_all = vec![];
        for o in theirs {
            match stored(&o) {
                Some(s) => stored_all.push((o.name, o.words, s)),
                None => {
                    self.failed = Some(format!("output `{}`: the library has no stored form of `{}` holding {:?}", o.name, o.ty, o.parts));
                    return;
                }
            }
        }
        let theirs: Vec<StoredOutput> = stored_all;
        self.failed = None;
        for o in ours {
            let (_, words, stored) = theirs.iter().find(|t| t.0 == o.name).expect("checked: the same outputs");
            if !self.compared.iter().any(|c| c.output == o.name) {
                self.compared.push(Compared::new(&o.name, stored));
            }
            let c = self.compared.iter_mut().find(|c| c.output == o.name).expect("added");
            c.add(&o.words, words);
        }
        self.frames += 1;
        self.theirs = theirs;
    }

    /// The frames compared, what was done for each corner case stated, the nodes given and
    /// judged by nothing, and every output's comparison, one per line.
    pub fn said(&self) -> String {
        let mut lines = vec![format!("{} frames compared with the reference renderer", self.frames)];
        lines.extend(self.cases.lines().into_iter().map(|l| format!("  corner case {l}")));
        if !self.given.is_empty() {
            lines.push(format!("  given as the pipeline's, judged by nothing: {}", self.given.join(", ")));
        }
        lines.extend(self.compared.iter().map(|c| format!("  {c}")));
        if let Some(f) = &self.failed {
            lines.push(format!("  the reference's last frame failed: {f}"));
        }
        lines.join("\n")
    }
}

/// What [`side_by_side`] gives of one renderer: its frame's outputs or why it failed, and,
/// when the check is on, the check (or why it was not made).
pub struct Shown {
    pub outputs: Result<Vec<Output>, Failure>,
    pub check: Option<Result<Check, String>>,
}

/// One frame of each renderer (isolated by a thread or a worker process), each given its input
/// values: every frame asked for before any is waited for. When `reference` is given, each
/// renderer's frame is checked against it here, the reference compiled for that renderer's
/// graph ([`Check::start`], here) and given the same values: one check per renderer, in the order
/// given. A renderer that failed is not checked.
pub fn side_by_side(renderers: &[(&dyn Isolated, &Graph, Vec<InputValue>)], reference: Option<&Graph>) -> Vec<Shown> {
    let each: Vec<_> = renderers.iter().map(|(r, g, i)| (*r, *g, i.clone(), reference)).collect();
    side_by_side_each(&each)
}

/// A renderer asked for a frame: its graph, its input values and its reference (`None`: not
/// checked).
pub type Asked<'a> = (&'a dyn Isolated, &'a Graph, Vec<InputValue>, Option<&'a Graph>);

/// As [`side_by_side`], each renderer with the reference graph of its own (`None`: not
/// checked): what a pipeline is checked against is named for that pipeline.
pub fn side_by_side_each(renderers: &[Asked]) -> Vec<Shown> {
    let replies: Vec<_> = renderers.iter().map(|(r, _, inputs, _)| r.shoot_with(vec![], inputs.clone(), true)).collect();
    renderers
        .iter()
        .zip(replies)
        .map(|((renderer, graph, inputs, reference), reply)| {
            let outputs = reply.wait().and_then(|shot| shot.outputs);
            let check = match (&outputs, reference) {
                (Ok(ours), Some(r)) => Some(renderer.status().wait().map_err(|f| f.to_string()).and_then(|status| {
                    let mut c = Check::start(graph, &status.stated, r, &crate::library(), Place::Here)?;
                    c.compare(inputs.clone(), ours)?;
                    Ok(c)
                })),
                _ => None,
            };
            Shown { outputs, check }
        })
        .collect()
}
