//! A renderer isolated by a process: its program made and run in a worker process of its own,
//! asked over a local connection, so any crash there (an abort, a segfault, a lost device
//! ending the process, the process killed) is shown as the renderer's failure while the caller
//! lives on. The cost: the world is made again in the worker and every frame crosses the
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
//! tells them before any frame is made, so a process dying in a frame takes none with it. What
//! the program is compiled from is the caller's too ([`Worker::start`]'s `source`), handed to
//! each process started, so a restart compiles from the same.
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
    Image, Screen,
    compile::{Failure, Program},
    renderer::{InputValue, Isolated, Knob, Renderer, Reply, Shot, keep, lock},
    wire::{In, Out},
};

/// The environment variable telling a worker process where to connect.
pub const ADDRESS: &str = "MR_WORKER";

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
/// set those asked (kept in `record`; nothing from a renderer that failed), then the shot.
fn ask(link: &mut Link, asked: Out, record: &mut Vec<Knob>) -> Result<Shot, Failure> {
    let set = exchange(link, |stream| {
        asked.send(stream)?;
        let mut m = In::receive(stream)?;
        match m.u32()? {
            0 => Ok(None),
            _ => knobs_in(&mut m).map(Some),
        }
    })?;
    if let Some(set) = set {
        keep(record, &set);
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
    /// `make` is handed `source` (what to compile the program from: a graph's text, say). If
    /// it cannot be started, or ends, every answer is that as the renderer's failure, until a
    /// restart starts the command again.
    pub fn start(name: &str, command: Command, source: &str) -> Worker {
        let mut worker = Worker {
            name: name.to_string(),
            from: Arc::new(Mutex::new(Origin {
                command,
                source: source.to_string(),
                knobs: vec![],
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

    fn shoot_with(&self, knobs: Vec<Knob>, inputs: Vec<InputValue>, screen: Option<Screen>) -> Reply<Shot> {
        let (tell, answer) = channel();
        let asked = asking(&knobs, &inputs, screen);
        self.hand(Box::new(move |link, from| {
            let _ = tell.send(ask(link, asked, &mut from.knobs));
        }));
        Reply { answer }
    }

    /// In a new process, and on a new thread if the one speaking to it died.
    fn restart(&mut self) -> Reply<Vec<String>> {
        if self.thread.as_ref().is_none_or(|t| t.is_finished()) {
            self.end();
            self.spawn();
        }
        let (tell, answer) = channel();
        self.hand(Box::new(move |link, from| {
            kill(link);
            *link = connect(&mut from.command, &from.source);
            let asked = asking(&from.knobs, &[], None);
            // The outputs of a shot with no frame say whether the knobs failed the program.
            let restarted = ask(link, asked, &mut from.knobs)
                .and_then(|shot| shot.outputs.map(|_| shot.refused));
            let _ = tell.send(restarted);
        }));
        Reply { answer }
    }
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

fn knobs_in(m: &mut In) -> io::Result<Vec<Knob>> {
    (0..m.u64()?)
        .map(|_| Ok((m.str()?, m.str()?, m.f64()?)))
        .collect()
}

fn asking(knobs: &[Knob], inputs: &[InputValue], screen: Option<Screen>) -> Out {
    let mut m = knobs_out(Out::new(), knobs).u64(inputs.len() as u64);
    for (name, words) in inputs {
        m = m.str(name).words(words);
    }
    match screen {
        Some(s) => m.u32(1).u32(s.w).u32(s.h),
        None => m.u32(0),
    }
}

fn asked(m: &mut In) -> io::Result<(Vec<Knob>, Vec<InputValue>, Option<Screen>)> {
    let knobs = knobs_in(m)?;
    let inputs = (0..m.u64()?).map(|_| Ok((m.str()?, m.words()?))).collect::<io::Result<_>>()?;
    let screen = match m.u32()? {
        0 => None,
        _ => Some(Screen { w: m.u32()?, h: m.u32()? }),
    };
    Ok((knobs, inputs, screen))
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
    m = m.u64(shot.waits as u64);
    match &shot.outputs {
        Err(f) => failed(m.u32(0), f),
        Ok(outputs) => {
            m = m.u32(1).u64(outputs.len() as u64);
            for (name, image) in outputs {
                m = m.str(name).u32(image.w).u32(image.h).bytes(image.rgb.as_flattened());
            }
            m
        }
    }
}

fn answered(m: &mut In) -> io::Result<Result<Shot, Failure>> {
    if m.u32()? == 0 {
        return Ok(Err(failure_in(m)?));
    }
    let refused = (0..m.u64()?).map(|_| m.str()).collect::<io::Result<_>>()?;
    let waits = m.u64()? as usize;
    let outputs = match m.u32()? {
        0 => Err(failure_in(m)?),
        _ => Ok((0..m.u64()?)
            .map(|_| {
                let (name, w, h) = (m.str()?, m.u32()?, m.u32()?);
                let bytes = m.bytes()?;
                let rgb: Vec<[u8; 3]> = bytes.as_chunks::<3>().0.to_vec();
                if bytes.len() % 3 != 0 || rgb.len() as u64 != w as u64 * h as u64 {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "an image of another size"));
                }
                Ok((name, Image { w, h, rgb }))
            })
            .collect::<io::Result<_>>()?),
    };
    Ok(Ok(Shot {
        outputs,
        refused,
        waits,
    }))
}

/// Whether this process was started as a worker ([`ADDRESS`] is set).
pub fn asked_to_serve() -> bool {
    std::env::var_os(ADDRESS).is_some()
}

/// Serves as a worker: connects to [`ADDRESS`], makes the program with `make` from the source
/// it is handed (in a [`Renderer`], so a crash there is the renderer's failure, answered) and
/// answers what is asked until the connection closes. An error only if it cannot connect.
pub fn serve(
    mut make: impl FnMut(&str) -> Result<Program, String> + Send + 'static,
) -> Result<(), String> {
    let address = std::env::var(ADDRESS).map_err(|_| format!("{ADDRESS} is not set"))?;
    let cannot = |e: io::Error| format!("cannot connect to {address}: {e}");
    let mut stream = TcpStream::connect(&address).map_err(cannot)?;
    let _ = stream.set_nodelay(true);
    let source = In::receive(&mut stream).and_then(|mut m| m.str()).map_err(cannot)?;
    let renderer = Renderer::start("worker", move || make(&source));
    // A message that is not understood ends it: the caller is not what it expects.
    while let Ok(mut m) = In::receive(&mut stream) {
        let Ok((knobs, inputs, screen)) = asked(&mut m) else {
            break;
        };
        // The knobs first, and told before the frame is made: the process may die in it.
        let knobbed = renderer.shoot_with(knobs, inputs, None).wait();
        let set = match &knobbed {
            Ok(_) => knobs_out(Out::new().u32(1), &renderer.knobs_set()),
            Err(_) => Out::new().u32(0),
        };
        if set.send(&mut stream).is_err() {
            break;
        }
        let shot = knobbed.and_then(|knobbed| {
            let mut shot = renderer.shoot(vec![], screen).wait()?;
            shot.refused = knobbed.refused;
            Ok(shot)
        });
        if answering(&shot).send(&mut stream).is_err() {
            break;
        }
    }
    Ok(())
}
