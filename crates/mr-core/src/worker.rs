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
use std::{
    io,
    net::{Ipv4Addr, TcpListener, TcpStream},
    process::{Child, Command},
    sync::mpsc::{Sender, channel},
    thread::JoinHandle,
    time::Duration,
};

use crate::{
    Image, Screen,
    compile::{Failure, Program},
    renderer::{Isolated, Knob, Renderer, Reply, Shot},
    wire::{In, Out},
};

/// The environment variable telling a worker process where to connect.
pub const ADDRESS: &str = "MR_WORKER";

/// Where a failure of the worker process itself is said to be.
const PROCESS: &str = "the worker process";

/// A program in a worker process.
pub struct Worker {
    name: String,
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

/// The worker process and the connection to it, or why there is none.
type Link = Result<(Child, TcpStream), Failure>;

/// Work for the thread speaking to the worker.
type Job = Box<dyn FnOnce(&mut Link) + Send>;

fn failure(reason: String) -> Failure {
    Failure {
        at: PROCESS.into(),
        reason,
    }
}

/// Starts `command` with [`ADDRESS`] set and waits for it to connect; how it ended if it ends
/// first.
fn connect(mut command: Command) -> Link {
    let refused = |e: io::Error| failure(format!("cannot be started: {e}"));
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(refused)?;
    listener.set_nonblocking(true).map_err(refused)?;
    let address = listener.local_addr().map_err(refused)?;
    let mut child = command.env(ADDRESS, address.to_string()).spawn().map_err(refused)?;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                let ready = stream.set_nonblocking(false).and_then(|_| stream.set_nodelay(true));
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

/// Sends `ask` and receives the answer; a broken connection ends the worker and fails the link.
fn exchange(link: &mut Link, ask: Out) -> Result<In, Failure> {
    let (_, stream) = link.as_mut().map_err(|f| f.clone())?;
    let answer = ask.send(stream).and_then(|_| In::receive(stream));
    answer.map_err(|e| {
        let Ok((child, _)) = std::mem::replace(link, Err(failure(String::new()))) else {
            unreachable!("the link was checked")
        };
        let f = ended(child, format!("{e}"));
        *link = Err(f.clone());
        f
    })
}

impl Worker {
    /// Starts `command` as the worker named `name`; the command must run [`serve`]. If it
    /// cannot be started, or ends, every answer is that as the renderer's failure.
    pub fn start(name: &str, command: Command) -> Worker {
        let (jobs, inbox) = channel::<Job>();
        let thread = std::thread::Builder::new()
            .name(format!("{name} (worker)"))
            .spawn(move || {
                let mut link = connect(command);
                for job in inbox {
                    job(&mut link);
                }
                // Not wanted any more: whatever it was doing is dropped with it.
                if let Ok((mut child, _)) = link {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            })
            .ok();
        Worker {
            name: name.to_string(),
            jobs: thread.is_some().then_some(jobs),
            thread,
        }
    }
}

impl Isolated for Worker {
    fn name(&self) -> &str {
        &self.name
    }

    fn shoot(&self, knobs: Vec<Knob>, screen: Option<Screen>) -> Reply<Shot> {
        let (tell, answer) = channel();
        let ask = asking(&knobs, screen);
        let job: Job = Box::new(move |link| {
            let shot = exchange(link, ask).and_then(|mut m| {
                answered(&mut m).map_err(|e| failure(format!("answered wrongly: {e}")))?
            });
            let _ = tell.send(shot);
        });
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
        Reply { answer }
    }
}

impl Drop for Worker {
    /// Ends the worker once the work handed to it is answered.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn asking(knobs: &[Knob], screen: Option<Screen>) -> Out {
    let mut m = Out::new().u64(knobs.len() as u64);
    for (node, knob, v) in knobs {
        m = m.str(node).str(knob).f64(*v);
    }
    match screen {
        Some(s) => m.u32(1).u32(s.w).u32(s.h),
        None => m.u32(0),
    }
}

fn asked(m: &mut In) -> io::Result<(Vec<Knob>, Option<Screen>)> {
    let n = m.u64()?;
    let knobs = (0..n)
        .map(|_| Ok((m.str()?, m.str()?, m.f64()?)))
        .collect::<io::Result<_>>()?;
    let screen = match m.u32()? {
        0 => None,
        _ => Some(Screen { w: m.u32()?, h: m.u32()? }),
    };
    Ok((knobs, screen))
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

/// Serves as a worker: connects to [`ADDRESS`], makes the program with `make` (in a
/// [`Renderer`], so a crash there is the renderer's failure, answered) and answers what is
/// asked until the connection closes. An error only if it cannot connect.
pub fn serve(make: impl FnOnce() -> Result<Program, String> + Send + 'static) -> Result<(), String> {
    let address = std::env::var(ADDRESS).map_err(|_| format!("{ADDRESS} is not set"))?;
    let mut stream = TcpStream::connect(&address).map_err(|e| format!("cannot connect to {address}: {e}"))?;
    let _ = stream.set_nodelay(true);
    let renderer = Renderer::start("worker", make);
    // A message that is not understood ends it: the caller is not what it expects.
    while let Ok(mut m) = In::receive(&mut stream) {
        let Ok((knobs, screen)) = asked(&mut m) else {
            break;
        };
        let shot = renderer.shoot(knobs, screen).wait();
        if answering(&shot).send(&mut stream).is_err() {
            break;
        }
    }
    Ok(())
}
