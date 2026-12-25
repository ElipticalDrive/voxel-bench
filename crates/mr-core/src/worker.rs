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
//! A restart ([`Isolated::restart`]) ends the process at once, whatever its state (it may never
//! answer; work it has not answered fails), starts the command anew and sets the knobs set since
//! the start: the caller's side keeps them, as each answer tells them before any run is made, so
//! a process dying in a run takes none with it. What the program is compiled from is the
//! caller's too ([`Worker::start`]'s `source`), handed to each process started, so a restart
//! compiles from the same.
//!
//! A worker whose program is a structure built by Rust ([`serve_built`]) reports that
//! structure, with the places of its calls ([`Worker::structure`]).
//!
//! A worker may be handed a structure to compile in place of what its source names
//! ([`Worker::start_built`]), with the library its process holds: the program's structure as its
//! caller changed it, run where its components are ([`serve_given`]). The structure crosses in the
//! form a structure is reported in; so does one handed to a running worker
//! ([`Isolated::take_structure`]).
mod report;

pub use report::{Declared, DeclaredPort};

use std::{
    any::Any,
    io,
    net::{Ipv4Addr, TcpListener, TcpStream},
    process::{Child, Command, ExitStatus},
    sync::{
        Arc, Mutex, Weak,
        mpsc::{Sender, channel},
    },
    thread::JoinHandle,
    time::Duration,
};

use crate::{
    compile::{BuildWhen, EdgeHow, Failure, Format, Given, Output, Program, Shared},
    input::{InputElement, InputSet, SetWords},
    structure::{Assembled, BuiltStructure},
    renderer::{self, Asked, InputValue, Isolated, Knob, Renderer, Reply, Restarted, Shot, Status, Unmade, keep, keep_inputs, lock},
    wire::{In, Out, Wire},
};

/// The kinds of request, the first field of each: a shot, the status, what is asked of the
/// outputs, the structure built, a structure to take over, nodes to start over.
const SHOT: u32 = 0;
const STATUS: u32 = 1;
const WANT: u32 = 2;
const STRUCTURE: u32 = 3;
const TAKE: u32 = 4;
const START_OVER: u32 = 5;
/// What a far machine alone is asked besides ([`crate::far`]): to run as told anew, and to set
/// a knob.
pub(crate) const TOLD: u32 = 6;
pub(crate) const KNOB: u32 = 7;
/// Its program made anew was set as the one before: the inputs filling its state are given
/// whole next ([`crate::Program::begun`]).
const BEGUN: u32 = 8;

/// The environment variable telling a worker process where to connect.
pub(crate) const ADDRESS: &str = "MR_WORKER";

/// Where a failure of the worker process itself is said to be.
const PROCESS: &str = "the worker process";

/// A program in a worker process.
pub struct Worker {
    name: String,
    process: Arc<Mutex<Process>>,
    from: Arc<Mutex<Origin>>,
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

/// What a worker is started from, at first and at every restart.
struct Origin {
    command: Command,
    source: String,
    /// The structure it compiles in place of what `source` names, if one is handed.
    structure: Option<BuiltStructure>,
    /// The structure handed since and not taken over yet, as its shots tell.
    handed: Option<BuiltStructure>,
    /// The knobs its program has set, as it last told.
    knobs: Vec<Knob>,
    /// The inputs its program took, as last set.
    inputs: Vec<InputSet>,
    /// What is asked of its outputs ([`Isolated::want_outputs`], [`Isolated::give_as`]).
    wanted: Asked,
    /// The shared memory its process gave ([`Shared::id`]), with what tells whether anything here
    /// still holds it: each shot asked says which, and the process writes into no other of them.
    given: Vec<(u64, Weak<dyn Any + Send + Sync>)>,
}

/// The worker process, kept where a restart and a drop end it while the thread speaking to it
/// waits for an answer that may never come.
#[derive(Default)]
struct Process {
    /// The process, until that thread takes it to see how it ended.
    child: Option<Child>,
    /// How many times it was called off ([`Worker::call_off`]): one is started only for the count
    /// it was asked for at.
    called_off: u64,
}

/// The connection to the worker process, or why there is none.
type Link = Result<TcpStream, Failure>;

/// Work for the thread speaking to the worker.
type Job = Box<dyn FnOnce(&mut Link, &mut Origin, &Mutex<Process>) + Send>;

fn failure(reason: String) -> Failure {
    Failure {
        at: PROCESS.into(),
        reason,
    }
}

/// Starts the command of `from` with [`ADDRESS`] set as `process`, unless called off since
/// `count`, waits for it to connect and hands it the source and the structure to compile, if
/// one; how it ended if it ends first.
fn connect(from: &mut Origin, process: &Mutex<Process>, count: u64) -> Link {
    let refused = |e: io::Error| failure(format!("cannot be started: {e}"));
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(refused)?;
    listener.set_nonblocking(true).map_err(refused)?;
    let address = listener.local_addr().map_err(refused)?;
    {
        // Under the lock, so that what calls it off finds it, or it is not started.
        let mut p = lock(process);
        if p.called_off != count {
            return Err(failure("called off before it was started".into()));
        }
        p.child = Some(from.command.env(ADDRESS, address.to_string()).spawn().map_err(refused)?);
    }
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let ready = stream
                    .set_nonblocking(false)
                    .and_then(|_| stream.set_nodelay(true))
                    .and_then(|_| handed(&from.source, &from.structure).send(&mut stream));
                return match ready {
                    Ok(()) => Ok(stream),
                    Err(e) => Err(ended(process, format!("{e}"))),
                };
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                let status = lock(process).child.as_mut().map(Child::try_wait);
                match status {
                    Some(Ok(Some(status))) => {
                        lock(process).child = None;
                        return Err(failure(format!("ended before connecting ({status})")));
                    }
                    Some(Ok(None)) => std::thread::sleep(Duration::from_millis(1)),
                    Some(Err(e)) => return Err(ended(process, format!("{e}"))),
                    None => unreachable!("only this thread takes it"),
                }
            }
            Err(e) => return Err(ended(process, format!("{e}"))),
        }
    }
}

/// What a worker is handed when it connects: `source`, and the `structure` if one
/// (checked to be reported when the worker was started, [`Worker::start_built`]).
fn handed(source: &str, structure: &Option<BuiltStructure>) -> Out {
    let m = Out::new().str(source);
    match structure {
        Some(g) => report::built_out(m.u32(1), g).expect("checked when started"),
        None => m.u32(0),
    }
}

/// The failure of a worker whose connection broke (`why`): it is ended, and how it ended said.
fn ended(process: &Mutex<Process>, why: String) -> Failure {
    match kill(process) {
        Some(Ok(status)) => failure(format!("ended ({status})")),
        Some(Err(e)) => failure(format!("lost ({why}; {e})")),
        None => failure(format!("lost ({why})")),
    }
}

/// Does `talk` on the connection; a broken connection ends the worker and fails the link.
fn exchange<T>(
    link: &mut Link,
    process: &Mutex<Process>,
    talk: impl FnOnce(&mut TcpStream) -> io::Result<T>,
) -> Result<T, Failure> {
    let stream = link.as_mut().map_err(|f| f.clone())?;
    talk(stream).map_err(|e| {
        let f = ended(process, format!("{e}"));
        *link = Err(f.clone());
        f
    })
}

/// One shot asked of the worker ([`asking`]). It answers twice: first the knobs its program has set, once it
/// set those asked (kept in `from`; nothing from a renderer that failed), and which of `inputs`
/// (those asked) it took (likewise), then the shot.
fn ask(
    link: &mut Link,
    process: &Mutex<Process>,
    from: &mut Origin,
    knobs: &[Knob],
    inputs: Vec<InputValue>,
    values: bool,
) -> Result<Shot, Failure> {
    // Said now, after the shot before was answered: what that one gave is among it.
    from.given.retain(|(_, holders)| holders.strong_count() > 0);
    let held: Vec<u64> = from.given.iter().map(|g| g.0).collect();
    let asked = asking(knobs, &inputs, values, &held);
    let set = exchange(link, process, |stream| {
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
        let set: Vec<InputSet> = taken.map(|((name, element, words), _)| InputSet { name, words: Some((element, SetWords::of(words.into()))), fields: vec![] }).collect();
        keep_inputs(&mut from.inputs, &set);
    }
    let mut m = exchange(link, process, In::receive)?;
    let shot = answered(&mut m).map_err(|e| failure(format!("answered wrongly: {e}")))??;
    if let Some(took) = &shot.took {
        let handed = from.handed.take();
        if took.is_ok() {
            from.structure = handed.or(from.structure.take());
            if let Some(structure) = &from.structure {
                from.knobs.retain(|k| crate::compile::handed_has(structure, &k.0));
            }
        }
    }
    let shared = shot.outputs.iter().flatten().filter_map(|o| o.shared.as_ref());
    from.given.extend(shared.map(|s| (s.id, s.holders())));
    Ok(shot)
}

/// Ends the worker process, if there is one, whatever it is doing; how it ended.
fn kill(process: &Mutex<Process>) -> Option<io::Result<ExitStatus>> {
    // Waited for with the lock let go: nothing else waits for its end.
    let mut child = lock(process).child.take()?;
    let _ = child.kill();
    Some(child.wait())
}

impl Worker {
    /// Starts `command` as the worker named `name`; the command must run [`serve`], whose
    /// `make` is handed `source` (what to compile the program from: a renderer's name, say). If
    /// it cannot be started, or ends, every answer is that as the renderer's failure, until a
    /// restart starts the command again.
    pub fn start(name: &str, command: Command, source: &str) -> Worker {
        Worker::started(name, command, source, None)
    }

    /// Starts `command` as the worker named `name`, compiling `structure` in place of what
    /// `source` names, with the library the program of `source` holds ([`serve_given`],
    /// [`serve_built`]); why not, when the structure holds what only the system sets.
    pub fn start_built(name: &str, command: Command, source: &str, structure: &BuiltStructure) -> Result<Worker, String> {
        report::built_out(Out::new(), structure)?;
        Ok(Worker::started(name, command, source, Some(structure.clone())))
    }

    fn started(name: &str, command: Command, source: &str, structure: Option<BuiltStructure>) -> Worker {
        let mut worker = Worker {
            name: name.to_string(),
            process: Arc::default(),
            from: Arc::new(Mutex::new(Origin {
                command,
                source: source.to_string(),
                structure,
                handed: None,
                knobs: vec![],
                wanted: Asked::default(),
                given: vec![],
                inputs: vec![],
            })),
            jobs: None,
            thread: None,
        };
        worker.spawn();
        worker.hand(Box::new(|link, from, process| *link = connect(from, process, 0)));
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
        let (from, process) = (self.from.clone(), self.process.clone());
        self.thread = std::thread::Builder::new()
            .name(format!("{} (worker)", self.name))
            .spawn(move || {
                let mut link = Err(failure("not started".into()));
                for job in inbox {
                    job(&mut link, &mut lock(&from), &process);
                }
            })
            .ok();
        self.jobs = self.thread.is_some().then_some(jobs);
    }

    /// Ends the process, whatever it is doing, from outside the thread speaking to it, which may
    /// be waiting for its answer: that and all work handed before fail with its end. The count
    /// a process started from now on is asked for at.
    fn call_off(&self) -> u64 {
        let mut p = lock(&self.process);
        p.called_off += 1;
        if let Some(child) = &mut p.child {
            let _ = child.kill();
        }
        p.called_off
    }

    /// Lets the thread answer the work handed to it, waits for it and ends the process.
    fn end(&mut self) {
        self.jobs = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        kill(&self.process);
    }
}

impl Isolated for Worker {
    fn name(&self) -> &str {
        &self.name
    }

    fn shoot_with(&self, knobs: Vec<Knob>, inputs: Vec<InputValue>, values: bool) -> Reply<Shot> {
        let (tell, answer) = channel();
        self.hand(Box::new(move |link, from, process| {
            let _ = tell.send(ask(link, process, from, &knobs, inputs, values));
        }));
        Reply { answer }
    }

    fn status(&self) -> Reply<Status> {
        let (tell, answer) = channel();
        self.hand(Box::new(move |link, _, process| {
            let _ = tell.send(Worker::status_of(link, process));
        }));
        Reply { answer }
    }

    fn want_outputs(&self, names: Option<Vec<String>>) -> Reply<()> {
        self.asked(|a| a.names = names)
    }

    fn give_as(&self, formats: Vec<(String, Format)>) -> Reply<()> {
        self.asked(|a| a.formats = formats)
    }

    fn take_structure(&self, structure: &BuiltStructure) -> Reply<Result<(), String>> {
        let (tell, answer) = channel();
        let (asked, structure) = (report::built_out(Out::new().u32(TAKE), structure), structure.clone());
        self.hand(Box::new(move |link, from, process| {
            let _ = tell.send(match asked {
                Ok(asked) => told(link, process, asked).inspect(|_| from.handed = Some(structure)),
                Err(e) => Ok(Err(e)),
            });
        }));
        Reply { answer }
    }

    fn start_over(&self, nodes: Vec<String>) -> Reply<Result<(), String>> {
        let (tell, answer) = channel();
        self.hand(Box::new(move |link, _, process| {
            let _ = tell.send(told(link, process, strings_out(Out::new().u32(START_OVER), &nodes)));
        }));
        Reply { answer }
    }

    /// In a new process, and on a new thread if the one speaking to it died. The process running
    /// is ended at once: it may never answer.
    fn restart(&mut self) -> Reply<Restarted> {
        let count = self.call_off();
        if self.thread.as_ref().is_none_or(|t| t.is_finished()) {
            self.end();
            self.spawn();
        }
        let (tell, answer) = channel();
        self.hand(Box::new(move |link, from, process| {
            kill(process);
            // The memory it gave is its own: the process started now numbers its anew.
            from.given.clear();
            *link = connect(from, process, count);
            if let Some(structure) = &from.handed {
                // A connection lost here is what the next answer says.
                let asked = report::built_out(Out::new().u32(TAKE), structure).expect("handed before");
                let _ = told(link, process, asked);
            }
            let inputs = from.inputs.iter().filter_map(|i| {
                let (element, words) = i.words.as_ref()?;
                Some((i.name.clone(), element.clone(), words.one().to_vec()))
            });
            let inputs = inputs.collect::<Vec<_>>();
            let knobs = from.knobs.clone();
            // The outputs of a shot asking for no values say whether the knobs failed the program.
            let restarted = ask(link, process, from, &knobs, inputs, false).and_then(|shot| shot.outputs.map(|_| shot.refused));
            let wanted = from.wanted.clone();
            let restarted = restarted.and_then(|r| wanting(link, process, &wanted).map(|()| r));
            // Its program is made anew: the inputs filling its state are named by its status.
            let restarted = restarted.and_then(|refused| {
                let restarted = Self::status_of(link, process)?.state_inputs;
                let _ = told(link, process, Out::new().u32(BEGUN))?;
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
    /// The structure built, with the places of its calls.
    pub structure: BuiltStructure,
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
        self.hand(Box::new(move |link, _, process| {
            let _ = tell.send(Worker::structure_of(link, process));
        }));
        Reply { answer }
    }

    fn structure_of(link: &mut Link, process: &Mutex<Process>) -> Result<Result<Reported, String>, Failure> {
        let mut m = exchange(link, process, |stream| {
            Out::new().u32(STRUCTURE).send(stream)?;
            In::receive(stream)
        })?;
        let reported = |m: &mut In| Ok(Reported { structure: report::built_in(m)?, own: list(m, report::declared_in)? });
        results(&mut m, reported, |m| m.str()).map_err(|e| failure(format!("answered wrongly: {e}")))
    }

    /// Changes what is asked of its program's outputs, and asks it of the process.
    fn asked(&self, change: impl FnOnce(&mut Asked) + Send + 'static) -> Reply<()> {
        let (tell, answer) = channel();
        self.hand(Box::new(move |link, from, process| {
            change(&mut from.wanted);
            let _ = tell.send(wanting(link, process, &from.wanted));
        }));
        Reply { answer }
    }

    /// The status asked of the worker process, which answers with its program's (or, with none,
    /// why: see [`Isolated::status`]).
    fn status_of(link: &mut Link, process: &Mutex<Process>) -> Result<Status, Failure> {
        let mut m = exchange(link, process, |stream| {
            Out::new().u32(STATUS).send(stream)?;
            In::receive(stream)
        })?;
        Status::take(&mut m).map_err(|e| failure(format!("answered wrongly: {e}")))
    }
}

/// What the worker process answers `asked`, done or why it was refused.
fn told(link: &mut Link, process: &Mutex<Process>, asked: Out) -> Result<Result<(), String>, Failure> {
    let mut m = exchange(link, process, |stream| {
        asked.send(stream)?;
        In::receive(stream)
    })?;
    done(&mut m).map_err(|e| failure(format!("answered wrongly: {e}")))?
}

/// What is sent to have the nodes `nodes` of a served program start over; answered as [`done`]
/// reads.
pub(crate) fn starting_over(nodes: &[String]) -> Out {
    strings_out(Out::new().u32(START_OVER), nodes)
}

/// The answer to a change asked of a served program: done, why it is refused, or its failure.
pub(crate) fn done(m: &mut In) -> io::Result<Result<Result<(), String>, Failure>> {
    results(m, |m| results(m, |_| Ok(()), |m| m.str()), Failure::take)
}

/// The answer [`told`] reads.
fn telling(done: &Result<Result<(), String>, Failure>) -> Out {
    match done {
        Ok(Ok(())) => Out::new().u32(1).u32(1),
        Ok(Err(e)) => Out::new().u32(1).u32(0).str(e),
        Err(f) => f.put(Out::new().u32(0)),
    }
}

/// Asks `wanted` of the outputs of the worker process's program.
fn wanting(link: &mut Link, process: &Mutex<Process>, wanted: &Asked) -> Result<(), Failure> {
    let mut m = exchange(link, process, |stream| {
        wanted.put(Out::new().u32(WANT)).send(stream)?;
        In::receive(stream)
    })?;
    Wire::take(&mut m).map_err(|e| failure(format!("answered wrongly: {e}")))?
}

impl Drop for Worker {
    /// Ends the worker process at once, whatever it is doing: work not answered yet fails.
    fn drop(&mut self) {
        self.call_off();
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

/// A shot asked: the knobs and inputs to set, whether for values, and the shared memory given
/// before that the asker still holds, by number ([`Shared::id`]).
pub(crate) fn asking(knobs: &[Knob], inputs: &[InputValue], values: bool, held: &[u64]) -> Out {
    let mut m = knobs_out(Out::new().u32(SHOT), knobs).u64(inputs.len() as u64);
    for (name, element, words) in inputs {
        m = strings_out(m.str(name).str(&element.ty), &element.parts).words(words);
    }
    count(m.u32(values as u32), held, |m, id| m.u64(*id))
}

/// What [`asking`] puts, in its order.
type ShotAsked = (Vec<Knob>, Vec<InputValue>, bool, Vec<u64>);

fn asked(m: &mut In) -> io::Result<ShotAsked> {
    let knobs = knobs_in(m)?;
    let inputs = (0..m.u64()?).map(|_| Ok((m.str()?, InputElement { ty: m.str()?, parts: strings_in(m)? }, m.words()?))).collect::<io::Result<_>>()?;
    Ok((knobs, inputs, m.u32()? != 0, list(m, In::u64)?))
}

fn answering(shot: &Result<Shot, Failure>) -> Out {
    let shot = match shot {
        Err(f) => return f.put(Out::new().u32(0)),
        Ok(shot) => shot,
    };
    let mut m = Out::new().u32(1).u64(shot.refused.len() as u64);
    for r in &shot.refused {
        m = m.str(r);
    }
    m = count(m.u64(shot.waits as u64), &shot.restarted, |m, r| m.str(r)).u32(u32::from(shot.switched));
    m = option(m, &shot.took, |m, took| match took {
        Ok(()) => m.u32(1),
        Err(e) => m.u32(0).str(e),
    });
    match &shot.outputs {
        Err(f) => f.put(m.u32(0)),
        Ok(outputs) => {
            m = m.u32(1).u64(outputs.len() as u64);
            for o in outputs {
                m = strings_out(m.str(&o.name).str(&o.ty), &o.parts).words(&o.words);
                m = match o.extent {
                    Some([w, h]) => m.u32(1).u32(w).u32(h),
                    None => m.u32(0),
                };
                m = o.instead.put(o.shared.put(m));
            }
            m
        }
    }
}

pub(crate) fn answered(m: &mut In) -> io::Result<Result<Shot, Failure>> {
    if m.u32()? == 0 {
        return Ok(Err(Failure::take(m)?));
    }
    let refused = (0..m.u64()?).map(|_| m.str()).collect::<io::Result<_>>()?;
    let waits = m.u64()? as usize;
    let restarted = list(m, In::str)?;
    let switched = m.u32()? != 0;
    let took = optional(m, |m| results(m, |_| Ok(()), |m| m.str()))?;
    let outputs = match m.u32()? {
        0 => Err(Failure::take(m)?),
        _ => Ok((0..m.u64()?)
            .map(|_| {
                let (name, ty, parts, words) = (m.str()?, m.str()?, list(m, In::str)?, m.words()?);
                let extent = match m.u32()? {
                    0 => None,
                    _ => Some([m.u32()?, m.u32()?]),
                };
                Ok(Output { name, ty, parts, words: words.into(), extent, lives: None, shared: Wire::take(m)?, instead: Wire::take(m)? })
            })
            .collect::<io::Result<_>>()?),
    };
    Ok(Ok(Shot {
        outputs,
        refused,
        waits,
        restarted,
        switched,
        took,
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

fn strings_out(m: Out, v: &[String]) -> Out {
    count(m, v, |m, s| m.str(s))
}

fn strings_in(m: &mut In) -> io::Result<Vec<String>> {
    list(m, |m| m.str())
}

impl Wire for EdgeHow {
    fn put(&self, m: Out) -> Out {
        match self {
            EdgeHow::Fused => m.u32(0),
            EdgeHow::Stored(why) => why.put(m.u32(1)),
            EdgeHow::CompiledIn => m.u32(2),
            EdgeHow::Called(why) => why.put(m.u32(3)),
            EdgeHow::Iterated => m.u32(4),
            EdgeHow::Late => m.u32(5),
            EdgeHow::Asynchronous { waiting } => waiting.put(m.u32(6)),
        }
    }

    fn take(m: &mut In) -> io::Result<EdgeHow> {
        Ok(match m.u32()? {
            0 => EdgeHow::Fused,
            1 => EdgeHow::Stored(String::take(m)?),
            2 => EdgeHow::CompiledIn,
            3 => EdgeHow::Called(Wire::take(m)?),
            4 => EdgeHow::Iterated,
            5 => EdgeHow::Late,
            6 => EdgeHow::Asynchronous { waiting: Wire::take(m)? },
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "an edge's way")),
        })
    }
}

impl Wire for Given {
    fn put(&self, m: Out) -> Out {
        m.u32(*self as u32)
    }

    fn take(m: &mut In) -> io::Result<Given> {
        Ok(match m.u32()? {
            0 => Given::Own,
            1 => Given::Without,
            2 => Given::Adapter,
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "how a function is given")),
        })
    }
}

impl Wire for BuildWhen {
    fn put(&self, m: Out) -> Out {
        m.u32(*self as u32)
    }

    fn take(m: &mut In) -> io::Result<BuildWhen> {
        Ok(match m.u32()? {
            0 => BuildWhen::Compile,
            1 => BuildWhen::Background,
            2 => BuildWhen::Knob,
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "when a build was made")),
        })
    }
}

/// Whether this process was started as a worker ([`ADDRESS`] is set).
pub fn asked_to_serve() -> bool {
    std::env::var_os(ADDRESS).is_some()
}

/// Serves as a worker: connects to [`ADDRESS`], makes the program with `make` from the source
/// it is handed (in a [`Renderer`], so a crash there is the renderer's failure, answered) and
/// answers what is asked until the connection closes. An error only if it cannot connect. A
/// structure handed ([`Worker::start_built`], a restart after another took over:
/// [`Isolated::take_structure`]) is refused: it compiles by its source only.
pub fn serve<E: Into<Unmade>>(
    make: impl FnMut(&str) -> Result<Program, E> + Send + 'static,
) -> Result<(), String> {
    serve_given(make, |_, _| Err(Unmade::new("this worker compiles by its source only", vec![])))
}

/// [`serve`], a structure handed ([`Worker::start_built`]) compiled by `compile`, given the source
/// handed with it.
pub fn serve_given<E: Into<Unmade>, F: Into<Unmade>>(
    mut make: impl FnMut(&str) -> Result<Program, E> + Send + 'static,
    mut compile: impl FnMut(&str, &BuiltStructure) -> Result<Program, F> + Send + 'static,
) -> Result<(), String> {
    serving(Arc::default(), move |source, structure| match structure {
        Some(g) => compile(source, g).map_err(Into::into),
        None => make(source).map_err(Into::into),
    })
}

/// [`serve`], the program a structure `build` builds (a structure made
/// ready to compile, [`crate::Structure::assembled`]), compiled by `compile`; asked, it reports
/// that structure with its places and the components it defines ([`Worker::structure`]), or why
/// it was not built. A structure handed ([`Worker::start_built`]) is compiled by `compile` in
/// place of the structure's, with the library the building assembled (the components the
/// program defines among them); the structure reported is the one built.
pub fn serve_built<E: Into<Unmade>>(
    mut build: impl FnMut() -> Result<Assembled, String> + Send + 'static,
    mut compile: impl FnMut(&Assembled) -> Result<Program, E> + Send + 'static,
) -> Result<(), String> {
    let built: Built = Arc::default();
    let kept = built.clone();
    serving(built, move |_, structure| {
        // Said where the building ends the program's making, a panic say.
        *lock(&kept) = Some(Err("its building did not end: see the program's failure".into()));
        let assembled = build();
        let declared = |a: &Assembled| a.own.iter().filter_map(|n| Some(Declared::of(n, &a.library.component(n)?, &a.library))).collect();
        let reported = assembled.as_ref().map(|a| Reported { structure: a.structure.clone(), own: declared(a) });
        *lock(&kept) = Some(reported.map_err(Clone::clone));
        let assembled = assembled?;
        match structure {
            Some(g) => compile(&Assembled { structure: g.clone(), ..assembled }).map_err(Into::into),
            None => compile(&assembled).map_err(Into::into),
        }
    })
}

/// The structure a worker's program was last built by; `None`: by none.
pub(crate) type Built = Arc<Mutex<Option<Result<Reported, String>>>>;

fn serving(
    built: Built,
    mut make: impl FnMut(&str, Option<&BuiltStructure>) -> Result<Program, Unmade> + Send + 'static,
) -> Result<(), String> {
    let address = std::env::var(ADDRESS).map_err(|_| format!("{ADDRESS} is not set"))?;
    let cannot = |e: io::Error| format!("cannot connect to {address}: {e}");
    let mut stream = TcpStream::connect(&address).map_err(cannot)?;
    let _ = stream.set_nodelay(true);
    let mut m = In::receive(&mut stream).map_err(cannot)?;
    let source = m.str().map_err(cannot)?;
    let structure = optional(&mut m, report::built_in).map_err(cannot)?;
    answer(stream, Asker::OtherProcess, &built, source, move |source| make(source, structure.as_ref()), |_, _, _| None);
    Ok(())
}

/// Where whoever asks over a connection is: what reaches it of an output.
#[derive(Clone, Copy)]
pub(crate) enum Asker {
    /// In another process of this machine.
    OtherProcess,
    /// On another machine.
    OtherMachine,
}

impl Asker {
    /// Why no output reaches it as `format`, where none does.
    fn refused(self, format: Format) -> Option<&'static str> {
        match (self, format) {
            (_, Format::Words) | (Asker::OtherProcess, Format::Shared) => None,
            (Asker::OtherProcess, Format::Here) => Some("it lives in another process, whose buffers are not reached from here: memory shared between them is"),
            (Asker::OtherMachine, _) => Some("it is on another machine, whose memory is not reached from here"),
        }
    }
}

/// Answers what is asked over `stream`, the program made with `make` from `source`, until the
/// connection closes or a message is not understood: a worker's whole service, whoever opened
/// the connection (the parent, or a caller from another machine, [`crate::far`]), who is `asker`; a
/// request of another kind is answered by `more`, none where it is not understood.
pub(crate) fn answer(
    mut stream: TcpStream,
    asker: Asker,
    built: &Built,
    source: String,
    mut make: impl FnMut(&str) -> Result<Program, Unmade> + Send + 'static,
    mut more: impl FnMut(u32, &mut In, &Renderer) -> Option<Out>,
) {
    let renderer = Renderer::start("worker", move || make(&source));
    // The formats asked for that do not reach the asker, by output, and why; and the shared
    // memory given, held until the asker says it holds it no more.
    let mut refused: Vec<(String, &str)> = vec![];
    let mut shared: Vec<Shared> = vec![];
    // A message that is not understood ends it: the caller is not what it expects.
    while let Ok(mut m) = In::receive(&mut stream) {
        match m.u32() {
            Ok(STATUS) => match renderer.status().wait() {
                Ok(status) => {
                    if status.put(Out::new()).send(&mut stream).is_err() {
                        break;
                    }
                    continue;
                }
                Err(_) => break,
            },
            Ok(WANT) => {
                let Ok(mut wanted) = Asked::take(&mut m) else {
                    break;
                };
                refused = wanted.formats.iter().filter_map(|(n, f)| Some((n.clone(), asker.refused(*f)?))).collect();
                wanted.formats.retain(|(_, f)| asker.refused(*f).is_none());
                let wanted = renderer.asked(|a| *a = wanted).wait();
                if wanted.put(Out::new()).send(&mut stream).is_err() {
                    break;
                }
                continue;
            }
            Ok(kind @ (TAKE | START_OVER)) => {
                let done = if kind == TAKE {
                    let Ok(structure) = report::built_in(&mut m) else { break };
                    renderer.take_structure(&structure).wait()
                } else {
                    let Ok(nodes) = strings_in(&mut m) else { break };
                    renderer.start_over(nodes).wait()
                };
                if telling(&done).send(&mut stream).is_err() {
                    break;
                }
                continue;
            }
            Ok(BEGUN) => {
                let done = renderer.ask(|p| Ok(_ = p.begun())).wait();
                if telling(&done).send(&mut stream).is_err() {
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
                    Some(Ok(r)) => report::built_out(Out::new().u32(1), &r.structure).map(|m| count(m, &r.own, report::declared_out)),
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
            Ok(kind) => match more(kind, &mut m, &renderer) {
                Some(answer) if answer.send(&mut stream).is_ok() => continue,
                _ => break,
            },
            Err(_) => break,
        }
        let Ok((knobs, inputs, values, held)) = asked(&mut m) else {
            break;
        };
        shared.retain(|s| held.contains(&s.id));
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
            for o in shot.outputs.iter_mut().flatten() {
                if let Some((_, why)) = refused.iter().find(|r| r.0 == o.name) {
                    o.instead = Some(why.to_string());
                }
                shared.extend(o.shared.clone().filter(|s| shared.iter().all(|h| h.id != s.id)));
            }
            Ok(shot)
        });
        if answering(&shot).send(&mut stream).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Another process is given words and memory shared with it, another machine words alone; each
    /// other format is refused, saying why.
    #[test]
    fn what_reaches_who_asks_is_given_and_the_rest_refused() {
        let reaches = |a: Asker| [Format::Words, Format::Here, Format::Shared].map(|f| a.refused(f).is_none());
        assert_eq!(reaches(Asker::OtherProcess), [true, false, true]);
        assert_eq!(reaches(Asker::OtherMachine), [true, false, false]);
        assert!(Asker::OtherMachine.refused(Format::Shared).unwrap().contains("another machine"));
    }
}
