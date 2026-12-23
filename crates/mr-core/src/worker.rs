//! A renderer isolated by a process: its program made and run in a worker process of its own,
//! asked over a local connection, so any crash there (an abort, a segfault, a lost device
//! ending the process, the process killed) is shown as the renderer's failure while the caller
//! lives on. The cost: the world is made again in the worker and every value crosses the
//! connection as bytes.
//!
//! The caller starts the worker with a command of its choosing ([`Worker::start`]); the
//! worker, told where to connect by the environment ([`ADDRESS`]), connects and serves
//! ([`serve`]), running its program in a [`Renderer`] so that a crash it can contain is
//! contained as in any renderer. The connection is a real local one (TCP on the loopback),
//! carrying [`wire`](crate::wire) messages.
//!
//! A restart ([`Isolated::restart`]) ends the process, whatever its state, starts the command
//! anew and sets the knobs set since the start: the caller's side keeps them, as each answer
//! tells them before any run is made, so a process dying in a run takes none with it. What
//! the program is compiled from is the caller's too ([`Worker::start`]'s `source`), handed to
//! each process started, so a restart compiles from the same.
//!
//! A worker whose program is a structure built by Rust ([`serve_built`]) reports that
//! structure, with the places of its calls ([`Worker::structure`]).
mod report;

pub use report::{Declared, DeclaredPort};

use std::{
    io,
    net::{Ipv4Addr, TcpListener, TcpStream},
    process::{Child, Command},
    sync::{
        Arc, Mutex,
        mpsc::{Sender, channel},
    },
    thread::JoinHandle,
    time::Duration,
};

use crate::{
    check::Stated,
    compile::{
        BuildCost, BuildWhen, EdgeHow, EdgeShown, Failure, FnGiven, Given, Invalid, Output, Program,
        SwapCheck,
    },
    features::Supported,
    groups::Join,
    input::{InputElement, InputSet},
    graph::Graph,
    structure::Assembled,
    renderer::{self, InputValue, Isolated, Knob, Renderer, Reply, Restarted, Shot, Status, Unmade, keep, keep_inputs, lock},
    wire::{In, Out},
};

/// The kinds of request, the first field of each: a shot, the status, the outputs asked for,
/// the structure built.
const SHOT: u32 = 0;
const STATUS: u32 = 1;
const WANT: u32 = 2;
const STRUCTURE: u32 = 3;

/// The environment variable telling a worker process where to connect.
pub(crate) const ADDRESS: &str = "MR_WORKER";

/// Where a failure of the worker process itself is said to be.
const PROCESS: &str = "the worker process";

/// A program in a worker process.
pub struct Worker {
    name: String,
    from: Arc<Mutex<Origin>>,
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

/// What a worker is started from, at first and at every restart.
struct Origin {
    command: Command,
    source: String,
    /// The knobs its program has set, as it last told.
    knobs: Vec<Knob>,
    /// The inputs its program took, as last set.
    inputs: Vec<InputSet>,
    /// The outputs asked for ([`Isolated::want_outputs`]).
    wanted: Option<Vec<String>>,
}

/// The worker process and the connection to it, or why there is none.
type Link = Result<(Child, TcpStream), Failure>;

/// Work for the thread speaking to the worker.
type Job = Box<dyn FnOnce(&mut Link, &mut Origin) + Send>;

fn failure(reason: String) -> Failure {
    Failure {
        at: PROCESS.into(),
        reason,
    }
}

/// Starts `command` with [`ADDRESS`] set, waits for it to connect and hands it `source`; how
/// it ended if it ends first.
fn connect(command: &mut Command, source: &str) -> Link {
    let refused = |e: io::Error| failure(format!("cannot be started: {e}"));
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(refused)?;
    listener.set_nonblocking(true).map_err(refused)?;
    let address = listener.local_addr().map_err(refused)?;
    let mut child = command.env(ADDRESS, address.to_string()).spawn().map_err(refused)?;
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let ready = stream
                    .set_nonblocking(false)
                    .and_then(|_| stream.set_nodelay(true))
                    .and_then(|_| Out::new().str(source).send(&mut stream));
                return match ready {
                    Ok(()) => Ok((child, stream)),
                    Err(e) => Err(ended(child, format!("{e}"))),
                };
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => match child.try_wait() {
                Ok(Some(status)) => return Err(failure(format!("ended before connecting ({status})"))),
                Ok(None) => std::thread::sleep(Duration::from_millis(1)),
                Err(e) => return Err(ended(child, format!("{e}"))),
            },
            Err(e) => return Err(ended(child, format!("{e}"))),
        }
    }
}

/// The failure of a worker whose connection broke (`why`): it is ended, and how it ended said.
fn ended(mut child: Child, why: String) -> Failure {
    let _ = child.kill();
    match child.wait() {
        Ok(status) => failure(format!("ended ({status})")),
        Err(e) => failure(format!("lost ({why}; {e})")),
    }
}

/// Does `talk` on the connection; a broken connection ends the worker and fails the link.
fn exchange<T>(link: &mut Link, talk: impl FnOnce(&mut TcpStream) -> io::Result<T>) -> Result<T, Failure> {
    let (_, stream) = link.as_mut().map_err(|f| f.clone())?;
    talk(stream).map_err(|e| {
        let Ok((child, _)) = std::mem::replace(link, Err(failure(String::new()))) else {
            unreachable!("the link was checked")
        };
        let f = ended(child, format!("{e}"));
        *link = Err(f.clone());
        f
    })
}

/// One shot asked of the worker. It answers twice: first the knobs its program has set, once it
/// set those asked (kept in `from`; nothing from a renderer that failed), and which of `inputs`
/// (those asked) it took (likewise), then the shot.
fn ask(link: &mut Link, asked: Out, from: &mut Origin, inputs: Vec<InputValue>) -> Result<Shot, Failure> {
    let set = exchange(link, |stream| {
        asked.send(stream)?;
        let mut m = In::receive(stream)?;
        match m.u32()? {
            0 => Ok(None),
            _ => Ok(Some((knobs_in(&mut m)?, list(&mut m, In::u32)?))),
        }
    })?;
    if let Some((knobs, taken)) = set {
        keep(&mut from.knobs, &knobs);
        let taken = inputs.into_iter().zip(taken).filter(|(_, t)| *t != 0);
        let set: Vec<InputSet> = taken.map(|((name, element, words), _)| InputSet { name, words: Some((element, words.into())), fields: vec![] }).collect();
        keep_inputs(&mut from.inputs, &set);
    }
    let mut m = exchange(link, In::receive)?;
    answered(&mut m).map_err(|e| failure(format!("answered wrongly: {e}")))?
}

/// Ends the worker process, if there is one: whatever it was doing is dropped with it.
fn kill(link: &mut Link) {
    if let Ok((child, _)) = link {
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Worker {
    /// Starts `command` as the worker named `name`; the command must run [`serve`], whose
    /// `make` is handed `source` (what to compile the program from: a renderer's name, say). If
    /// it cannot be started, or ends, every answer is that as the renderer's failure, until a
    /// restart starts the command again.
    pub fn start(name: &str, command: Command, source: &str) -> Worker {
        let mut worker = Worker {
            name: name.to_string(),
            from: Arc::new(Mutex::new(Origin {
                command,
                source: source.to_string(),
                knobs: vec![],
                wanted: None,
                inputs: vec![],
            })),
            jobs: None,
            thread: None,
        };
        worker.spawn();
        worker.hand(Box::new(|link, from| *link = connect(&mut from.command, &from.source)));
        worker
    }

    /// Hands `job` to the thread speaking to the worker; with no such thread, its reply says
    /// so.
    fn hand(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }

    /// A new thread to speak to a worker process, none started yet.
    fn spawn(&mut self) {
        let (jobs, inbox) = channel::<Job>();
        let from = self.from.clone();
        self.thread = std::thread::Builder::new()
            .name(format!("{} (worker)", self.name))
            .spawn(move || {
                let mut link = Err(failure("not started".into()));
                for job in inbox {
                    job(&mut link, &mut lock(&from));
                }
                // Not wanted any more.
                kill(&mut link);
            })
            .ok();
        self.jobs = self.thread.is_some().then_some(jobs);
    }

    /// Lets the thread answer the work handed to it and end the process, and waits for it.
    fn end(&mut self) {
        self.jobs = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Isolated for Worker {
    fn name(&self) -> &str {
        &self.name
    }

    fn shoot_with(&self, knobs: Vec<Knob>, inputs: Vec<InputValue>, values: bool) -> Reply<Shot> {
        let (tell, answer) = channel();
        let asked = asking(&knobs, &inputs, values);
        self.hand(Box::new(move |link, from| {
            let _ = tell.send(ask(link, asked, from, inputs));
        }));
        Reply { answer }
    }

    fn status(&self) -> Reply<Status> {
        let (tell, answer) = channel();
        self.hand(Box::new(move |link, _| {
            let _ = tell.send(Worker::status_of(link));
        }));
        Reply { answer }
    }

    fn want_outputs(&self, names: Option<Vec<String>>) -> Reply<()> {
        let (tell, answer) = channel();
        self.hand(Box::new(move |link, from| {
            from.wanted = names;
            let _ = tell.send(wanting(link, &from.wanted));
        }));
        Reply { answer }
    }

    /// In a new process, and on a new thread if the one speaking to it died.
    fn restart(&mut self) -> Reply<Restarted> {
        if self.thread.as_ref().is_none_or(|t| t.is_finished()) {
            self.end();
            self.spawn();
        }
        let (tell, answer) = channel();
        self.hand(Box::new(move |link, from| {
            kill(link);
            *link = connect(&mut from.command, &from.source);
            let inputs = from.inputs.iter().filter_map(|i| {
                let (element, words) = i.words.as_ref()?;
                Some((i.name.clone(), element.clone(), words.to_vec()))
            });
            let inputs = inputs.collect::<Vec<_>>();
            let asked = asking(&from.knobs, &inputs, false);
            // The outputs of a shot asking for no values say whether the knobs failed the program.
            let restarted = ask(link, asked, from, inputs).and_then(|shot| shot.outputs.map(|_| shot.refused));
            let wanted = from.wanted.clone();
            let restarted = restarted.and_then(|r| wanting(link, &wanted).map(|()| r));
            // Its program is made anew: the inputs filling its state are named by its status.
            let restarted = restarted.and_then(|refused| {
                let restarted = Self::status_of(link)?.state_inputs;
                Ok(Restarted { refused, restarted })
            });
            let _ = tell.send(restarted);
        }));
        Reply { answer }
    }
}

/// The structure a worker's program built, as the worker reports it ([`Worker::structure`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Reported {
    /// The structure as a graph, with the places of its calls.
    pub graph: Graph,
    /// The components its program defines ([`crate::Structure::own_node`]), added to the
    /// library it was compiled with, as their declarations ([`Declared::added`] adds them to
    /// another library).
    pub own: Vec<Declared>,
}

impl Worker {
    /// The structure its program built, with the places of its calls and the components it
    /// defines, as the worker process reports it once its program is made (or failed); why
    /// there is none: it was built by no structure ([`serve`]), the building failed, or the
    /// process did.
    pub fn structure(&self) -> Reply<Result<Reported, String>> {
        let (tell, answer) = channel();
        self.hand(Box::new(move |link, _| {
            let _ = tell.send(Worker::structure_of(link));
        }));
        Reply { answer }
    }

    fn structure_of(link: &mut Link) -> Result<Result<Reported, String>, Failure> {
        let mut m = exchange(link, |stream| {
            Out::new().u32(STRUCTURE).send(stream)?;
            In::receive(stream)
        })?;
        let reported = |m: &mut In| Ok(Reported { graph: report::graph_in(m)?, own: list(m, report::declared_in)? });
        results(&mut m, reported, |m| m.str()).map_err(|e| failure(format!("answered wrongly: {e}")))
    }

    /// The status asked of the worker process, which answers with its program's (or, with none,
    /// why: see [`Isolated::status`]).
    fn status_of(link: &mut Link) -> Result<Status, Failure> {
        let mut m = exchange(link, |stream| {
            Out::new().u32(STATUS).send(stream)?;
            In::receive(stream)
        })?;
        status_in(&mut m).map_err(|e| failure(format!("answered wrongly: {e}")))
    }
}

/// Asks the worker process for the outputs `names` ([`Isolated::want_outputs`]).
fn wanting(link: &mut Link, names: &Option<Vec<String>>) -> Result<(), Failure> {
    let mut m = exchange(link, |stream| {
        option(Out::new().u32(WANT), names, |m, n| strings_out(m, n)).send(stream)?;
        In::receive(stream)
    })?;
    results(&mut m, |_| Ok(()), failure_in).map_err(|e| failure(format!("answered wrongly: {e}")))?
}

impl Drop for Worker {
    /// Ends the worker once the work handed to it is answered.
    fn drop(&mut self) {
        self.end();
    }
}

fn knobs_out(mut m: Out, knobs: &[Knob]) -> Out {
    m = m.u64(knobs.len() as u64);
    for (node, knob, v) in knobs {
        m = m.str(node).str(knob).f64(*v);
    }
    m
}

pub(crate) fn knobs_in(m: &mut In) -> io::Result<Vec<Knob>> {
    (0..m.u64()?)
        .map(|_| Ok((m.str()?, m.str()?, m.f64()?)))
        .collect()
}

pub(crate) fn asking(knobs: &[Knob], inputs: &[InputValue], values: bool) -> Out {
    let mut m = knobs_out(Out::new().u32(SHOT), knobs).u64(inputs.len() as u64);
    for (name, element, words) in inputs {
        m = strings_out(m.str(name).str(&element.ty), &element.parts).words(words);
    }
    m.u32(values as u32)
}

fn asked(m: &mut In) -> io::Result<(Vec<Knob>, Vec<InputValue>, bool)> {
    let knobs = knobs_in(m)?;
    let inputs = (0..m.u64()?).map(|_| Ok((m.str()?, InputElement { ty: m.str()?, parts: strings_in(m)? }, m.words()?))).collect::<io::Result<_>>()?;
    Ok((knobs, inputs, m.u32()? != 0))
}

fn failed(m: Out, f: &Failure) -> Out {
    m.str(&f.at).str(&f.reason)
}

fn failure_in(m: &mut In) -> io::Result<Failure> {
    Ok(Failure {
        at: m.str()?,
        reason: m.str()?,
    })
}

fn answering(shot: &Result<Shot, Failure>) -> Out {
    let shot = match shot {
        Err(f) => return failed(Out::new().u32(0), f),
        Ok(shot) => shot,
    };
    let mut m = Out::new().u32(1).u64(shot.refused.len() as u64);
    for r in &shot.refused {
        m = m.str(r);
    }
    m = count(m.u64(shot.waits as u64), &shot.restarted, |m, r| m.str(r));
    match &shot.outputs {
        Err(f) => failed(m.u32(0), f),
        Ok(outputs) => {
            m = m.u32(1).u64(outputs.len() as u64);
            for o in outputs {
                m = strings_out(m.str(&o.name).str(&o.ty), &o.parts).words(&o.words);
                m = match o.extent {
                    Some([w, h]) => m.u32(1).u32(w).u32(h),
                    None => m.u32(0),
                };
            }
            m
        }
    }
}

pub(crate) fn answered(m: &mut In) -> io::Result<Result<Shot, Failure>> {
    if m.u32()? == 0 {
        return Ok(Err(failure_in(m)?));
    }
    let refused = (0..m.u64()?).map(|_| m.str()).collect::<io::Result<_>>()?;
    let waits = m.u64()? as usize;
    let restarted = list(m, In::str)?;
    let outputs = match m.u32()? {
        0 => Err(failure_in(m)?),
        _ => Ok((0..m.u64()?)
            .map(|_| {
                let (name, ty, parts, words) = (m.str()?, m.str()?, list(m, In::str)?, m.words()?);
                let extent = match m.u32()? {
                    0 => None,
                    _ => Some([m.u32()?, m.u32()?]),
                };
                Ok(Output { name, ty, parts, words: words.into(), extent, lives: None })
            })
            .collect::<io::Result<_>>()?),
    };
    Ok(Ok(Shot {
        outputs,
        refused,
        waits,
        restarted,
    }))
}

fn count<T>(m: Out, items: &[T], put: impl FnMut(Out, &T) -> Out) -> Out {
    items.iter().fold(m.u64(items.len() as u64), put)
}

pub(crate) fn list<T>(m: &mut In, mut take: impl FnMut(&mut In) -> io::Result<T>) -> io::Result<Vec<T>> {
    (0..m.u64()?).map(|_| take(m)).collect()
}

fn option<T>(m: Out, v: &Option<T>, put: impl FnOnce(Out, &T) -> Out) -> Out {
    match v {
        None => m.u32(0),
        Some(v) => put(m.u32(1), v),
    }
}

fn optional<T>(m: &mut In, take: impl FnOnce(&mut In) -> io::Result<T>) -> io::Result<Option<T>> {
    match m.u32()? {
        0 => Ok(None),
        _ => take(m).map(Some),
    }
}

fn result<T, E>(
    m: Out,
    v: &Result<T, E>,
    ok: impl FnOnce(Out, &T) -> Out,
    err: impl FnOnce(Out, &E) -> Out,
) -> Out {
    match v {
        Ok(v) => ok(m.u32(1), v),
        Err(e) => err(m.u32(0), e),
    }
}

fn results<T, E>(
    m: &mut In,
    ok: impl FnOnce(&mut In) -> io::Result<T>,
    err: impl FnOnce(&mut In) -> io::Result<E>,
) -> io::Result<Result<T, E>> {
    match m.u32()? {
        0 => err(m).map(Err),
        _ => ok(m).map(Ok),
    }
}

fn invalid_out(m: Out, i: &Invalid) -> Out {
    m.str(&i.at).str(&i.reason).u32(i.unreachable as u32).u32(i.unfit as u32).u32(i.parts_not_given as u32)
}

fn invalid_in(m: &mut In) -> io::Result<Invalid> {
    let (at, reason) = (m.str()?, m.str()?);
    Ok(Invalid { at, reason, unreachable: m.u32()? != 0, unfit: m.u32()? != 0, parts_not_given: m.u32()? != 0 })
}

fn strings_out(m: Out, v: &[String]) -> Out {
    count(m, v, |m, s| m.str(s))
}

fn strings_in(m: &mut In) -> io::Result<Vec<String>> {
    list(m, |m| m.str())
}

fn names_out(m: Out, v: &[&'static str]) -> Out {
    count(m, v, |m, s| m.str(s))
}

fn names_in(m: &mut In) -> io::Result<Vec<&'static str>> {
    list(m, |m| m.name())
}

fn counts_out(m: Out, v: &[(String, u64)]) -> Out {
    count(m, v, |m, (s, n)| m.str(s).u64(*n))
}

fn counts_in(m: &mut In) -> io::Result<Vec<(String, u64)>> {
    list(m, |m| Ok((m.str()?, m.u64()?)))
}

fn pairs_out(m: Out, v: &[(String, String)]) -> Out {
    count(m, v, |m, (a, b)| m.str(a).str(b))
}

fn pairs_in(m: &mut In) -> io::Result<Vec<(String, String)>> {
    list(m, |m| Ok((m.str()?, m.str()?)))
}

fn how_out(m: Out, how: &EdgeHow) -> Out {
    match how {
        EdgeHow::Fused => m.u32(0),
        EdgeHow::Stored(why) => m.u32(1).str(why),
        EdgeHow::CompiledIn => m.u32(2),
        EdgeHow::Called(why) => option(m.u32(3), why, |m, w| m.str(w)),
        EdgeHow::Iterated => m.u32(4),
        EdgeHow::Late => m.u32(5),
        EdgeHow::Asynchronous { waiting } => option(m.u32(6), waiting, |m, w| m.u64(*w)),
    }
}

fn edge_out(m: Out, e: &EdgeShown) -> Out {
    let m = m.str(&e.edge);
    let m = how_out(m, &e.how);
    let m = strings_out(m, &e.gates);
    let m = option(m, &e.forced, |m, r| result(m, r, |m, _| m, |m, why| m.str(why)));
    let m = option(m, &e.lockstep, |m, r| result(m, r, how_out, |m, why| m.str(why)));
    let m = option(m.u32(e.replaces as u32), &e.observed, |m, o| m.str(o));
    let m = count(m, &e.functions, |m, f| {
        let how = match f.how {
            Given::Own => 0,
            Given::Without => 1,
            Given::Adapter => 2,
        };
        m.str(f.name).u32(how)
    });
    option(names_out(m, &e.parts), &e.joined, |m, j| m.str(j))
}

fn how_in(m: &mut In) -> io::Result<EdgeHow> {
    Ok(match m.u32()? {
        0 => EdgeHow::Fused,
        1 => EdgeHow::Stored(m.str()?),
        2 => EdgeHow::CompiledIn,
        3 => EdgeHow::Called(optional(m, |m| m.str())?),
        4 => EdgeHow::Iterated,
        5 => EdgeHow::Late,
        6 => EdgeHow::Asynchronous {
            waiting: optional(m, |m| m.u64())?,
        },
        _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "an edge's way")),
    })
}

fn edge_in(m: &mut In) -> io::Result<EdgeShown> {
    let edge = m.str()?;
    let how = how_in(m)?;
    let gates = strings_in(m)?;
    let forced = optional(m, |m| results(m, |_| Ok(()), |m| m.str()))?;
    let lockstep = optional(m, |m| results(m, how_in, |m| m.str()))?;
    let replaces = m.u32()? != 0;
    let observed = optional(m, |m| m.str())?;
    let functions = list(m, |m| {
        let name = m.name()?;
        let how = match m.u32()? {
            0 => Given::Own,
            1 => Given::Without,
            2 => Given::Adapter,
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "how a function is given")),
        };
        Ok(FnGiven { name, how })
    })?;
    let parts = names_in(m)?;
    let joined = optional(m, |m| m.str())?;
    Ok(EdgeShown {
        edge,
        how,
        gates,
        forced,
        replaces,
        lockstep,
        observed,
        functions,
        parts,
        joined,
    })
}

fn build_out(m: Out, b: &BuildCost) -> Out {
    let when = match b.when {
        BuildWhen::Compile => 0,
        BuildWhen::Background => 1,
        BuildWhen::Knob => 2,
    };
    let m = m.str(&b.function).str(b.api).u32(when).f64(b.seconds);
    let m = result(m, &b.how, |m, s| m.str(s), |m, s| m.str(s));
    option(m, &b.bytes, |m, n| m.u64(*n))
}

fn build_in(m: &mut In) -> io::Result<BuildCost> {
    let (function, api) = (m.str()?, m.name()?);
    let when = match m.u32()? {
        0 => BuildWhen::Compile,
        1 => BuildWhen::Background,
        2 => BuildWhen::Knob,
        _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "when a build was made")),
    };
    let seconds = m.f64()?;
    let how = results(m, |m| m.str(), |m| m.str())?;
    let bytes = optional(m, |m| m.u64())?;
    Ok(BuildCost {
        function,
        api,
        when,
        seconds,
        how,
        bytes,
    })
}

fn swap_out(m: Out, c: &SwapCheck) -> Out {
    let m = m.str(&c.function).u32(c.frames);
    result(m, &c.equal, |m, e| m.f64(*e), |m, why| m.str(why))
}

fn swap_in(m: &mut In) -> io::Result<SwapCheck> {
    Ok(SwapCheck {
        function: m.str()?,
        frames: m.u32()?,
        equal: results(m, |m| m.f64(), |m| m.str())?,
    })
}

fn supported_out(m: Out, s: &Supported) -> Out {
    let m = names_out(m.str(&s.output), &s.supported);
    let m = names_out(m, &s.left_out);
    let m = names_out(m, &s.does_not_apply);
    strings_out(names_out(m, &s.unsupported), &s.views)
}

fn supported_in(m: &mut In) -> io::Result<Supported> {
    Ok(Supported {
        output: m.str()?,
        supported: names_in(m)?,
        left_out: names_in(m)?,
        does_not_apply: names_in(m)?,
        unsupported: names_in(m)?,
        views: strings_in(m)?,
    })
}

/// A combination of the switchable set, as a word of `0` and `1`.
fn combination_out(m: Out, c: &crate::compile::Combination) -> Out {
    m.str(&c.iter().map(|&on| if on { '1' } else { '0' }).collect::<String>())
}

fn combination_in(m: &mut In) -> io::Result<crate::compile::Combination> {
    Ok(m.str()?.chars().map(|c| c == '1').collect())
}

/// What is said of a switchable set, every field in the order of its declaration.
fn switching_out(m: Out, s: &crate::compile::Switching) -> Out {
    let m = count(m, &s.set, |m, k| m.str(&k.input).str(&k.feature));
    let m = count(combination_out(m, &s.present), &s.prepared, combination_out);
    let m = option(count(m, &s.preparing, combination_out), &s.waiting, combination_out);
    count(m.u64(s.compiled as u64), &s.refused, |m, (c, why)| combination_out(m, c).str(why))
}

fn switching_in(m: &mut In) -> io::Result<crate::compile::Switching> {
    Ok(crate::compile::Switching {
        set: list(m, |m| Ok(crate::compile::Member { input: m.str()?, feature: m.str()? }))?,
        present: combination_in(m)?,
        prepared: list(m, combination_in)?,
        preparing: list(m, combination_in)?,
        waiting: optional(m, combination_in)?,
        compiled: m.u64()? as usize,
        refused: list(m, |m| Ok((combination_in(m)?, m.str()?)))?,
    })
}

/// A status, every field in the order of its declaration.
fn status_out(m: Out, s: &Status) -> Out {
    let m = count(m.u32(s.made as u32), &s.invalid, invalid_out);
    let m = option(m, &s.failure, failed);
    let m = strings_out(count(m, &s.edges, edge_out), &s.made_from);
    let m = count(m, &s.builds, build_out);
    let m = count(strings_out(m, &s.building), &s.build_failures, invalid_out);
    let m = count(m, &s.swap_checks, swap_out);
    let m = count(m, &s.features, supported_out);
    let m = count(m, &s.placement, |m, (a, b)| strings_out(m.str(a), b));
    let m = count(m, &s.stated, |m, s| m.str(&s.node).str(&s.api).str(&s.case).str(&s.mode));
    let m = counts_out(strings_out(m, &s.device_names), &s.replaced);
    let m = option(strings_out(counts_out(m, &s.arrived), &s.state_inputs), &s.switching, switching_out).u64(s.waits as u64);
    let m = strings_out(m, &s.ran).u64(s.units as u64);
    let nanos = |m: Out, t: &Duration| m.u64(t.as_nanos() as u64);
    let m = count(m, &s.times, |m, (f, t): &(String, Option<Duration>)| option(m.str(f), t, nanos));
    let m = option(count(m, &s.parts, |m, (n, t): &(String, Duration)| nanos(m.str(n), t)), &s.shot, nanos);
    let m = count(m, &s.knobs_set, |m, (node, knob, v)| m.str(node).str(knob).f64(*v));
    let m = pairs_out(pairs_out(m, &s.inputs), &s.outputs);
    let m = count(m, &s.handles, |m, (name, h)| result(m.str(name), h, |m, ()| m, |m, why| m.str(why)));
    let m = count(m, &s.joins, |m, j| strings_out(pairs_out(m.str(&j.name).str(&j.ty), &j.members), &j.readers));
    pairs_out(m, &s.observed).u64(s.relayed).u64(s.dropped)
}

fn status_in(m: &mut In) -> io::Result<Status> {
    Ok(Status {
        made: m.u32()? != 0,
        invalid: list(m, invalid_in)?,
        failure: optional(m, failure_in)?,
        edges: list(m, edge_in)?,
        made_from: strings_in(m)?,
        builds: list(m, build_in)?,
        building: strings_in(m)?,
        build_failures: list(m, invalid_in)?,
        swap_checks: list(m, swap_in)?,
        features: list(m, supported_in)?,
        placement: list(m, |m| Ok((m.str()?, strings_in(m)?)))?,
        stated: list(m, |m| Ok(Stated { node: m.str()?, api: m.str()?, case: m.str()?, mode: m.str()? }))?,
        device_names: strings_in(m)?,
        replaced: counts_in(m)?,
        arrived: counts_in(m)?,
        state_inputs: strings_in(m)?,
        switching: optional(m, switching_in)?,
        waits: m.u64()? as usize,
        ran: strings_in(m)?,
        units: m.u64()? as usize,
        times: list(m, |m| Ok((m.str()?, optional(m, |m| Ok(Duration::from_nanos(m.u64()?)))?)))?,
        parts: list(m, |m| Ok((m.str()?, Duration::from_nanos(m.u64()?))))?,
        shot: optional(m, |m| Ok(Duration::from_nanos(m.u64()?)))?,
        knobs_set: knobs_in(m)?,
        inputs: pairs_in(m)?,
        outputs: pairs_in(m)?,
        handles: list(m, |m| Ok((m.str()?, results(m, |_| Ok(()), |m| m.str())?)))?,
        joins: list(m, |m| Ok(Join { name: m.str()?, ty: m.str()?, members: pairs_in(m)?, readers: strings_in(m)? }))?,
        observed: pairs_in(m)?,
        relayed: m.u64()?,
        dropped: m.u64()?,
    })
}

/// Whether this process was started as a worker ([`ADDRESS`] is set).
pub fn asked_to_serve() -> bool {
    std::env::var_os(ADDRESS).is_some()
}

/// Serves as a worker: connects to [`ADDRESS`], makes the program with `make` from the source
/// it is handed (in a [`Renderer`], so a crash there is the renderer's failure, answered) and
/// answers what is asked until the connection closes. An error only if it cannot connect.
pub fn serve<E: Into<Unmade>>(
    mut make: impl FnMut(&str) -> Result<Program, E> + Send + 'static,
) -> Result<(), String> {
    serving(Arc::default(), move |source| make(source).map_err(Into::into))
}

/// [`serve`], the program a structure `build` builds (a structure made
/// ready to compile, [`crate::Structure::assembled`]), compiled by `compile`; asked, it reports
/// that structure with its places and the components it defines ([`Worker::structure`]), or why
/// it was not built.
pub fn serve_built<E: Into<Unmade>>(
    mut build: impl FnMut() -> Result<Assembled, String> + Send + 'static,
    mut compile: impl FnMut(&Assembled) -> Result<Program, E> + Send + 'static,
) -> Result<(), String> {
    let built: Built = Arc::default();
    let kept = built.clone();
    serving(built, move |_| {
        // Said where the building ends the program's making, a panic say.
        *lock(&kept) = Some(Err("its building did not end: see the program's failure".into()));
        let assembled = build();
        let declared = |a: &Assembled| a.own.iter().filter_map(|n| Some(Declared::of(n, &a.library.component(n)?))).collect();
        let reported = assembled.as_ref().map(|a| Reported { graph: a.graph.clone(), own: declared(a) });
        *lock(&kept) = Some(reported.map_err(Clone::clone));
        compile(&assembled?).map_err(Into::into)
    })
}

/// The structure a worker's program was last built by; `None`: by none.
pub(crate) type Built = Arc<Mutex<Option<Result<Reported, String>>>>;

fn serving(
    built: Built,
    make: impl FnMut(&str) -> Result<Program, Unmade> + Send + 'static,
) -> Result<(), String> {
    let address = std::env::var(ADDRESS).map_err(|_| format!("{ADDRESS} is not set"))?;
    let cannot = |e: io::Error| format!("cannot connect to {address}: {e}");
    let mut stream = TcpStream::connect(&address).map_err(cannot)?;
    let _ = stream.set_nodelay(true);
    let source = In::receive(&mut stream).and_then(|mut m| m.str()).map_err(cannot)?;
    answer(stream, &built, source, make);
    Ok(())
}

/// Answers what is asked over `stream`, the program made with `make` from `source`, until the
/// connection closes or a message is not understood: a worker's whole service, whoever opened
/// the connection (the parent, or a caller from another machine, [`crate::far`]).
pub(crate) fn answer(
    mut stream: TcpStream,
    built: &Built,
    source: String,
    mut make: impl FnMut(&str) -> Result<Program, Unmade> + Send + 'static,
) {
    let renderer = Renderer::start("worker", move || make(&source));
    // A message that is not understood ends it: the caller is not what it expects.
    while let Ok(mut m) = In::receive(&mut stream) {
        match m.u32() {
            Ok(STATUS) => match renderer.status().wait() {
                Ok(status) => {
                    if status_out(Out::new(), &status).send(&mut stream).is_err() {
                        break;
                    }
                    continue;
                }
                Err(_) => break,
            },
            Ok(WANT) => {
                let Ok(names) = optional(&mut m, strings_in) else {
                    break;
                };
                let wanted = renderer.want_outputs(names).wait();
                if result(Out::new(), &wanted, |m, ()| m, failed).send(&mut stream).is_err() {
                    break;
                }
                continue;
            }
            Ok(STRUCTURE) => {
                // Built when its program is made, which every answer waits for.
                if renderer.status().wait().is_err() {
                    break;
                }
                let answer = match &*lock(built) {
                    Some(Ok(r)) => report::graph_out(Out::new().u32(1), &r.graph).map(|m| count(m, &r.own, report::declared_out)),
                    Some(Err(e)) => Err(e.clone()),
                    None => Err("its program was built by no structure".into()),
                };
                let answer = answer.unwrap_or_else(|e| Out::new().u32(0).str(&e));
                if answer.send(&mut stream).is_err() {
                    break;
                }
                continue;
            }
            Ok(SHOT) => {}
            _ => break,
        }
        let Ok((knobs, inputs, values)) = asked(&mut m) else {
            break;
        };
        // The knobs and inputs first, and told before the run: the process may die in it.
        let knobbed = renderer.ask(move |p| renderer::set(p, &knobs, inputs)).wait();
        let set = match &knobbed {
            Ok((_, taken)) => count(knobs_out(Out::new().u32(1), &renderer.knobs_set()), taken, |m, t| m.u32(*t as u32)),
            Err(_) => Out::new().u32(0),
        };
        if set.send(&mut stream).is_err() {
            break;
        }
        let shot = knobbed.and_then(|knobbed| {
            let mut shot = renderer.shoot(vec![], values).wait()?;
            shot.refused = knobbed.0;
            Ok(shot)
        });
        if answering(&shot).send(&mut stream).is_err() {
            break;
        }
    }
}
