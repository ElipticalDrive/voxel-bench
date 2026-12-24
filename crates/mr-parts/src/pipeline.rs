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
//! is asked for frames: the reference runs there, given the values the renderer is given, and
//! compares the outputs the renderer hands back ([`Check::beside`], [`side_by_side`]).
use std::path::{Path, PathBuf};

use mr_core::{Failure, Graph, InputElement, InputValue, Isolated, Options, Program, check::{Adopted, Compared, Stated}, compile::{Output, StoredOutput}};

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
}

/// The reference renderer run beside a pipeline, and how the pipeline's outputs compared.
pub struct Check {
    reference: Program,
    /// What the corner-case modes the pipeline's nodes state did to the reference's knobs.
    pub cases: Adopted,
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

/// How the ends of `pipeline` differ from those of `reference` (both compiled): each input the
/// pipeline reads that the reference reads not with the same type, each input the reference
/// reads that the pipeline does not (it would not be fed the same), and each output of the
/// pipeline the reference lacks with the same type. Empty: the same boundary.
pub fn boundary(pipeline: &Program, reference: &Program) -> Vec<String> {
    let mut said = inputs_differ(&pipeline.inputs(), reference);
    said.extend(outputs_differ(&pipeline.outputs(), reference));
    said
}

/// [`boundary`] of the inputs `pi` (name, type) a pipeline reads.
fn inputs_differ(pi: &[(String, String)], reference: &Program) -> Vec<String> {
    let ri = reference.inputs();
    let mut said = vec![];
    for (n, t) in pi {
        if !ri.contains(&(n.clone(), t.clone())) {
            said.push(format!("the reference has no input node `{n} : {t}`"));
        }
    }
    for (n, t) in &ri {
        if !pi.iter().any(|(m, _)| m == n) {
            said.push(format!("the reference reads input node `{n} : {t}`, the pipeline does not"));
        }
    }
    said
}

/// [`boundary`] of the outputs `po` (name, type) a pipeline gives.
fn outputs_differ(po: &[(String, String)], reference: &Program) -> Vec<String> {
    let ro = reference.outputs();
    po.iter()
        .filter(|o| !ro.contains(o))
        .map(|(n, t)| format!("the reference has no output node `{n} : {t}`"))
        .collect()
}

impl Checked {
    /// `pipeline` (compiled from `graph`) checked against the reference graph `reference`, or
    /// not checked when `None`. The reference is compiled unfused with the real library, each
    /// of its input nodes given the value the pipeline's graph gives the input node of the same
    /// name and type. Not checked, saying why ([`Checked::not_checked`]), when the reference
    /// does not compile or when the ends differ ([`boundary`]).
    pub fn new(pipeline: Fed, graph: &Graph, reference: Option<&Graph>) -> Checked {
        match reference.map(|r| Check::new(&pipeline, graph, r)) {
            None => Checked { pipeline, check: None, not_checked: None },
            Some(Ok(check)) => Checked { pipeline, check: Some(check), not_checked: None },
            Some(Err(why)) => Checked { pipeline, check: None, not_checked: Some(why) },
        }
    }

    /// The check, when on.
    pub fn check(&self) -> Option<&Check> {
        self.check.as_ref()
    }

    /// The program of each side run: the pipeline's, then the reference's when on.
    fn both(&mut self) -> impl Iterator<Item = &mut Program> {
        std::iter::once(&mut self.pipeline.program).chain(self.check.as_mut().map(|c| &mut c.reference))
    }

    /// [`Program::set_input`] on both.
    pub fn set_input(&mut self, name: &str, element: &InputElement, words: Vec<u32>) -> Result<(), String> {
        self.both().try_for_each(|p| p.set_input(name, element, words.clone()))
    }

    /// [`Program::set_input_field`] on both.
    pub fn set_input_field(&mut self, name: &str, field: &str, value: f64) -> Result<(), String> {
        self.both().try_for_each(|p| p.set_input_field(name, field, value))
    }

    /// [`crate::set_size`] on both.
    pub fn set_size(&mut self, size: [u32; 2]) -> Result<(), String> {
        self.both().try_for_each(|p| crate::set_size(p, size))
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
        if let Some(c) = &mut self.check
            && let Err(why) = c.compare(values, &ours)
        {
            (self.check, self.not_checked) = (None, Some(why));
        }
        Ok(ours)
    }
}

/// `words` (a value made of `from`) as a value made of `to`: of the same type, `to` holding
/// fewer of its parts, those it holds kept and the others left out. None where nothing is to be
/// left out, or `to` holds a part `from` does not (no value of it can be made from `words`).
fn as_held(from: &InputElement, to: &InputElement, words: &[u32]) -> Option<Vec<u32>> {
    let within = to.parts.iter().all(|p| from.parts.contains(p));
    if from.ty != to.ty || !within || to.parts.len() == from.parts.len() {
        return None;
    }
    let port = mr_core::input::stored_type(&crate::library(), &from.ty).ok()?;
    let parts = port.parts.as_ref()?;
    let bits = |e: &InputElement| parts.bits(e.parts.iter().map(String::as_str));
    let stored = |e: &InputElement| port.holding(bits(e)).stored;
    let (read, written) = (stored(from)?, stored(to)?);
    Some((written.upload)(&(read.download)(words, None, read.held)))
}

impl Check {
    /// The reference compiled for a pipeline of `graph`: unfused with the real library, each of
    /// its input nodes given the value `graph` gives the input node of the same name and type,
    /// the corner cases set as its derivation set them ([`Graph::derived`]), else as the
    /// pipeline's nodes state them (`stated`, [`mr_core::check::adopt`]). A refusal at one of
    /// its input nodes names it as one.
    fn reference(graph: &Graph, stated: &[Stated], reference: &Graph) -> Result<(Program, Adopted), String> {
        let lib = crate::library();
        let (mut reference, cases) = mr_core::check::adopt(&lib, stated, reference);
        for i in &mut reference.inputs {
            if let Some(p) = graph.inputs.iter().find(|p| p.name == i.name && p.ty == i.ty) {
                i.fields = p.fields.clone();
            }
        }
        let options = Options { fuse: false, ..Options::default() };
        // A refusal at an input node (a feature the pipeline's value requests that none of the
        // reference's readers supports) or at an output node (asked a feature the value requests
        // that the reference does not support there) is at the ends, and said so.
        let at = |e: &mr_core::Invalid| {
            if reference.inputs.iter().any(|i| i.name == e.at) {
                format!("input node `{}`: {}", e.at, e.reason)
            } else if reference.outputs.iter().any(|(name, _)| *name == e.at) {
                format!("output node `{}`: {}", e.at, e.reason)
            } else {
                e.to_string()
            }
        };
        let program = Program::compile_with(&reference, &lib, options).map_err(|errs| {
            let errs: Vec<String> = errs.iter().map(at).collect();
            format!("the reference graph is invalid: {}", errs.join("; "))
        })?;
        Ok((program, cases))
    }

    fn new(pipeline: &Program, graph: &Graph, reference: &Graph) -> Result<Check, String> {
        let (reference, cases) = Check::reference(graph, &pipeline.stated(), reference)?;
        let differ = boundary(pipeline, &reference);
        if !differ.is_empty() {
            return Err(format!("not checked: {}", differ.join("; ")));
        }
        Ok(Check { reference, cases, compared: vec![], frames: 0, failed: None, theirs: vec![], outputs_known: true })
    }

    /// The check of a pipeline compiled from `graph` where its program is out of reach (a
    /// renderer isolated by a thread or a worker process): its inputs are the input nodes
    /// `graph` declares, its outputs those its first frame compared gives ([`Check::compare`]),
    /// the corner cases its nodes state those its status gives ([`mr_core::Status::stated`]).
    /// Why not, when the reference does not compile or reads other inputs.
    pub fn beside(graph: &Graph, stated: &[Stated], reference: &Graph) -> Result<Check, String> {
        let (reference, cases) = Check::reference(graph, stated, reference)?;
        // The input nodes the pipeline reads: those an edge reads once its features are traced
        // (an input read only where a feature is left out is dropped, as any unread one), an
        // input of a type of members standing as its members read ([`mr_core::members`]).
        let lib = crate::library();
        let read = mr_core::members::as_compiled(graph, &lib).unwrap_or_else(|_| graph.clone());
        let inputs: Vec<(String, String)> = read
            .inputs
            .iter()
            .filter(|i| read.edges.iter().any(|e| e.from.node == i.name))
            .map(|i| (i.name.clone(), i.ty.clone()))
            .collect();
        let differ = inputs_differ(&inputs, &reference);
        if !differ.is_empty() {
            return Err(format!("not checked: {}", differ.join("; ")));
        }
        Ok(Check { reference, cases, compared: vec![], frames: 0, failed: None, theirs: vec![], outputs_known: false })
    }

    /// Compares the outputs `ours` of one frame of the pipeline with the reference's frame,
    /// the reference given first the input values `given` (those the pipeline was given for
    /// that frame beyond what it was given before; one the reference has not is passed over).
    /// Not checked, saying why, when the outputs of the first frame compared are not the
    /// reference's (the check is then of no use).
    pub fn compare(&mut self, given: Vec<InputValue>, ours: &[Output]) -> Result<(), String> {
        if !self.outputs_known {
            let po: Vec<(String, String)> = ours.iter().map(|o| (o.name.clone(), o.ty.clone())).collect();
            let differ = outputs_differ(&po, &self.reference);
            if !differ.is_empty() {
                return Err(format!("not checked: {}", differ.join("; ")));
            }
            self.outputs_known = true;
        }
        self.give(given).map_err(|e| format!("not checked: {e}"))?;
        self.compare_frame(ours);
        Ok(())
    }

    /// One frame of the reference, compared with nothing: given `given`, a value the pipeline
    /// was given before the frame compared. Why it failed, if it did.
    pub fn feed(&mut self, given: Vec<InputValue>) -> Result<(), Failure> {
        self.give(given)?;
        self.reference.next_values().map(drop)
    }

    /// The reference given the values `given`, those of inputs it has not passed over, each
    /// made of what the reference's input holds where it holds fewer parts ([`as_held`]).
    fn give(&mut self, given: Vec<InputValue>) -> Result<(), Failure> {
        for (name, element, words) in given {
            if let Ok(held) = self.reference.input_element(&name) {
                let held = held.clone();
                let (element, words) = match as_held(&element, &held, &words) {
                    Some(words) => (held, words),
                    None => (element, words),
                };
                let set = self.reference.set_input(&name, &element, words);
                crate::feed::taken(set, &self.reference)?;
            }
        }
        Ok(())
    }

    fn compare_frame(&mut self, ours: &[Output]) {
        // The stored form by the reference's own ports (the same types as the pipeline's, by
        // name), the parts each holds counted: a type holding fewer than all has no name of its own.
        let theirs = match self.reference.next_stored() {
            Ok(t) => t,
            Err(f) => {
                self.failed = Some(f.to_string());
                return;
            }
        };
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

    /// The frames compared, what was done for each corner case stated, and every output's
    /// comparison, one per line.
    pub fn said(&self) -> String {
        let mut lines = vec![format!("{} frames compared with the reference renderer", self.frames)];
        lines.extend(self.cases.lines().into_iter().map(|l| format!("  corner case {l}")));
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
/// graph ([`Check::beside`]) and given the same values: one check per renderer, in the order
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
                    let mut c = Check::beside(graph, &status.stated, r)?;
                    c.compare(inputs.clone(), ours)?;
                    Ok(c)
                })),
                _ => None,
            };
            Shown { outputs, check }
        })
        .collect()
}
