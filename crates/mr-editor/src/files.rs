//! The editor's file work, done on threads of their own: each job reads or writes one file, and
//! what it found is made on the UI thread by the next frame (a closure on the editor). The jobs
//! of one file are done in the order they were given; those of different files at once.
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, TryRecvError, channel},
};

use crate::{editor::Editor, session::Leaving};

/// What a job found, made on the UI thread; refused: why, shown as a refused command is.
pub type Then = Box<dyn FnOnce(&mut Editor) -> Result<(), String> + Send>;

type Work = Box<dyn FnOnce() -> Then + Send>;

/// Whether a job reads its file or writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Read,
    Write,
    /// Reads a file for the editor itself (what the chooser shows of a program): no command
    /// waits for it, and the toolbar does not say it.
    Aside,
    /// Writes a file of the editor's own (what it keeps): as little waited for or said.
    Keep,
}

impl Way {
    fn writes(self) -> bool {
        matches!(self, Way::Write | Way::Keep)
    }
}

struct Job {
    path: PathBuf,
    way: Way,
    /// Not started yet: an earlier job of its file is under way.
    work: Option<Work>,
    answer: Option<Receiver<Then>>,
}

/// The jobs under way and waiting, oldest first.
#[derive(Default)]
pub struct Files {
    jobs: Vec<Job>,
    leaving: Leaving,
    /// Jobs ever given: the tests count them.
    pub given: u64,
}

impl Files {
    pub fn new(leaving: Leaving) -> Files {
        Files { jobs: vec![], leaving, given: 0 }
    }

    /// Gives a job of the file `path`; it starts once no earlier job of that file is under way.
    pub fn put(&mut self, path: &Path, way: Way, work: impl FnOnce() -> Then + Send + 'static) {
        self.given += 1;
        self.jobs.push(Job { path: path.to_path_buf(), way, work: Some(Box::new(work)), answer: None });
        self.start();
    }

    fn start(&mut self) {
        for i in 0..self.jobs.len() {
            let earlier = self.jobs[..i].iter().any(|j| j.path == self.jobs[i].path);
            if earlier {
                continue;
            }
            if let Some(work) = self.jobs[i].work.take() {
                let (tell, answer) = channel();
                self.leaving.spawn(move || drop(tell.send(work())));
                self.jobs[i].answer = Some(answer);
            }
        }
    }

    /// What the jobs ended since asked found, in the order they were given; never waits.
    pub fn ended(&mut self) -> Vec<Then> {
        let mut found = vec![];
        let mut i = 0;
        while i < self.jobs.len() {
            let got = match self.jobs[i].answer.as_ref().map(Receiver::try_recv) {
                None | Some(Err(TryRecvError::Empty)) => None,
                Some(Ok(then)) => Some(Some(then)),
                Some(Err(TryRecvError::Disconnected)) => Some(None),
            };
            match got {
                Some(then) => {
                    self.jobs.remove(i);
                    found.extend(then);
                }
                None => i += 1,
            }
        }
        self.start();
        found
    }

    /// Waits for the oldest job under way to end, and gives what every job ended found.
    pub fn wait(&mut self) -> Vec<Then> {
        let Some(at) = self.jobs.iter().position(|j| j.answer.is_some()) else { return self.ended() };
        let got = self.jobs[at].answer.as_ref().expect("under way").recv();
        self.jobs.remove(at);
        let mut found: Vec<Then> = got.into_iter().collect();
        found.extend(self.ended());
        found
    }

    /// Lets go of every job that only reads: none is waited for, and what it finds is not made.
    pub fn leave_reads(&mut self) {
        self.jobs.retain(|j| j.way.writes());
        self.start();
    }

    pub fn busy(&self) -> bool {
        !self.jobs.is_empty()
    }

    /// Whether a job that reads a file is under way or waiting.
    pub fn reading(&self) -> bool {
        self.jobs.iter().any(|j| j.way == Way::Read)
    }

    /// Whether a job that writes a file is under way or waiting.
    pub fn writing(&self) -> bool {
        self.jobs.iter().any(|j| j.way == Way::Write)
    }

    /// Whether a job of the file `path` is under way or waiting.
    pub fn has(&self, path: &Path) -> bool {
        self.jobs.iter().any(|j| j.path == path)
    }

    /// What is being done, in words: "reading a.rs", "writing b.png".
    pub fn words(&self) -> Vec<String> {
        let name = |p: &Path| p.file_name().map_or(p.display().to_string(), |n| n.to_string_lossy().into_owned());
        let way = |w: Way| if w == Way::Read { "reading" } else { "writing" };
        let said = self.jobs.iter().filter(|j| !matches!(j.way, Way::Aside | Way::Keep));
        said.map(|j| format!("{} {}", way(j.way), name(&j.path))).collect()
    }
}
