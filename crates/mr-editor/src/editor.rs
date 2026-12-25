//! The editor without its UI: the open programs, what drives them, and every command made.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use mr_core::{structure::{End, Settings}, requested::Grid};
use mr_parts::{flown::Pose, sink::Sink};

use crate::{
    boundary::{self, Around, Change, Outside},
    catalogue::Scores,
    choose::{self, Choice, Offer},
    command::{Ask, Asked, Camera, Command, Queue, Which},
    describe::Described,
    doc::{Document, Edit, EdgeId, Item, Layout},
    files::{Files, Then, Way},
    docks::Docks,
    gesture::{self, Drag},
    kept::{self, Disk, Names},
    prefs::{Scales, Was},
    said::{Kind, Said},
    session::{Drive, Launch, Leaving, Session, State},
    switched::Switched,
    ui::panes::Pane,
};

/// How many programs opened last are kept.
const RECENT: usize = 12;
/// The log's lines kept.
const LOG: usize = 2000;
/// What APIs keep on disk is looked at this often while it is shown.
const LOOKED: Duration = Duration::from_secs(3);

/// One program open.
pub struct Open {
    pub id: u64,
    pub doc: Document,
    pub session: Session,
    /// How it is fed and run, and where its outputs go.
    pub around: Around,
    /// What is selected of it.
    pub selected: Vec<Item>,
    /// What of it its canvas shows.
    pub camera: Camera,
    /// Shown as its text in the graph pane, not as its canvas.
    pub as_text: bool,
    /// The features switched off in what runs.
    switched: Switched,
    asks: Asks,
    /// The document's change the session follows.
    followed: u64,
}

/// What a document's views ask for as its worlds use it, kept until the document, its worlds or
/// their settings change.
struct Asks {
    /// The document's change, the world and the settings it was found of.
    of: (u64, Option<String>, Vec<(String, String, f64)>),
    asked: mr_parts::Asked,
    /// Counts what was found: another for each change.
    change: u64,
}

impl Asks {
    fn of(doc: &Document, lib: &mr_core::Library, around: &Around) -> Asks {
        Asks { of: (doc.version(), around.world.clone(), around.settings.clone()), asked: boundary::asked(doc.graph(), lib, around), change: 0 }
    }

    /// Finds it anew where what it was found of changed.
    fn look(&mut self, doc: &Document, lib: &mr_core::Library, around: &Around) {
        if (self.of.0, &self.of.1, &self.of.2) != (doc.version(), &around.world, &around.settings) {
            *self = Asks { change: self.change + 1, ..Asks::of(doc, lib, around) };
        }
    }
}

impl Open {
    /// Looks at the features the values `read` use, and those written every frame
    /// ([`Switched::look`]).
    fn look(&mut self, library: &Described, read: Option<&[String]>) -> bool {
        self.asks.look(&self.doc, self.session.library(), &self.around);
        let read = read.map(|r| r.iter().chain(&self.around.write).cloned().collect::<BTreeSet<_>>());
        let ends = read.as_ref().map(|names| names.iter().filter_map(|n| self.given_by(n).cloned()).collect::<Vec<End>>());
        let computes = self.session.status().and_then(|s| s.asking.computes.as_ref());
        let settled = read.is_some_and(|r| computes.is_some_and(|c| c.iter().eq(&r)));
        self.switched.look((self.asks.change, &self.asks.asked.structure), (library, self.session.library(), self.around.options), ends.as_deref(), settled)
    }

    /// Whether a value of that name is given: an output, or an edge observed.
    fn gives(&self, name: &str) -> bool {
        gesture::names_values(self.doc.graph(), name) || self.session.observed().iter().any(|o| o.0 == name)
    }

    /// Where the value shown as `name` comes from in its structure: an output's, or an edge's
    /// observed, under any name the program running gives it.
    fn given_by(&self, name: &str) -> Option<&End> {
        let g = self.doc.graph();
        let said = self.session.observed().iter().find(|o| o.0 == name).map(|o| &o.1);
        let is = |e: &&mr_core::structure::EdgeSpec| e.observe.as_deref() == Some(name) || said.is_some_and(|s| EdgeId::of(e).to_string() == *s);
        g.outputs.iter().find(|o| o.0 == name).map(|o| &o.1).or_else(|| g.edges.iter().find(is).map(|e| &e.from))
    }

    /// An edge moved stays selected.
    fn rewired(&mut self, edit: &Edit) {
        match edit {
            Edit::Rebind { edge, to } => {
                let (from, to) = (Item::Edge(edge.clone()), Item::Edge(to.clone()));
                self.selected.iter_mut().filter(|s| **s == from).for_each(|s| *s = to.clone());
            }
            Edit::Several(all) => all.iter().for_each(|e| self.rewired(e)),
            _ => {}
        }
    }

    /// Its name among the open programs (numbered where two share one).
    /// Of a program run by its host, whether what runs is the source's text shown.
    pub fn running(&self) -> Option<Running> {
        let code = self.doc.code().filter(|_| self.doc.hosted().is_some())?;
        Some(match self.session.state() {
            _ if self.session.runs() == Some(code.text.as_str()) => Running::AsShown,
            _ if code.live.as_ref() == Some(&code.text) && code.text != code.saved && self.session.runs() == Some(code.built.as_str()) => Running::Live,
            _ if code.text != code.saved => Running::Unsaved,
            State::Compiling { .. } => Running::Building,
            _ if !self.session.reasons().is_empty() && self.session.runs().is_none() => Running::Unbuilt(self.session.reasons().len()),
            _ if !self.session.reasons().is_empty() => Running::Broken(self.session.reasons().len()),
            _ => Running::Waiting,
        })
    }

    pub fn name(&self, all: &[Open]) -> String {
        let same = all.iter().take_while(|o| o.id != self.id).filter(|o| o.doc.name() == self.doc.name()).count();
        match same {
            0 => self.doc.name(),
            n => format!("{} ({})", self.doc.name(), n + 1),
        }
    }
}

/// Whether what a program run by its host runs is the source's text shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Running {
    /// It runs the text shown.
    AsShown,
    /// It runs the text shown, the knobs set on the canvas written into it live: what runs has
    /// them, the file not yet.
    Live,
    /// The text shown is not saved: what runs was built from the file, or before.
    Unsaved,
    /// Saved, being built: the program built before runs until the new one gave a frame.
    Building,
    /// Saved, it does not build (so many reasons): the program built before runs.
    Broken(usize),
    /// Saved, it does not build (so many reasons), and never did since it was opened: nothing
    /// runs, the canvas is empty.
    Unbuilt(usize),
    /// Saved, its build not begun yet.
    Waiting,
}

impl std::fmt::Display for Running {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Running::AsShown => write!(f, "runs as shown"),
            Running::Live => write!(f, "runs as shown, the knobs set live; not saved"),
            Running::Unsaved => write!(f, "not saved: what runs is the saved file's; saving builds it"),
            Running::Building => write!(f, "saved, being built: the program before runs until it gave a frame"),
            Running::Broken(1) => write!(f, "saved, does not build (1 reason): the program before runs"),
            Running::Broken(n) => write!(f, "saved, does not build ({n} reasons): the program before runs"),
            Running::Unbuilt(1) => write!(f, "saved, does not build (1 reason): nothing runs until it builds"),
            Running::Unbuilt(n) => write!(f, "saved, does not build ({n} reasons): nothing runs until it builds"),
            Running::Waiting => write!(f, "saved, to be built"),
        }
    }
}

/// A line of the log.
pub struct Line {
    /// Seconds since the editor started.
    pub at: f64,
    /// The program it is of, if one.
    pub graph: String,
    pub kind: Kind,
    /// Where in the program; empty: nowhere.
    pub place: String,
    pub text: String,
}

/// A question asked before unsaved edits are dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    Close(u64),
    Quit,
}

/// How the view shows its tiles.
#[derive(Default)]
pub struct View {
    /// The one shown large.
    pub large: Option<usize>,
    pub fullscreen: bool,
    /// The pane pressed in last, brought forward or shown last: the one fullscreen shows.
    pub active: Option<Pane>,
    pub exact: bool,
    pub overlays: bool,
    /// A tile and the pixel of its picture pointed at by command.
    pub pointed: Option<(usize, [u32; 2])>,
    /// The tile to be saved once it is drawn: program, output, file.
    pub to_save: Option<(u64, String, PathBuf)>,
    /// The values the last frame drew, in whatever pane, window or dock peeked: the program, and
    /// the output (`None`: every one among the tiles of the View, those no value came of yet
    /// too).
    /// `None`: no frame is drawn, whoever runs the editor reading what it likes.
    pub drawn: Option<Vec<(u64, Option<String>)>>,
}

/// What is shown that is asked of the APIs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wanted {
    pub disk: bool,
    pub names: bool,
}

pub struct Editor {
    /// What the library declares.
    pub library: Described,
    pub graphs: Vec<Open>,
    /// The one shown, by its number.
    shown: Option<u64>,
    opened: u64,
    /// The pose flown, one for every program; `None`: no program yet had an input to steer.
    pub pose: Option<Pose>,
    /// Lengths flown per second.
    pub speed: f64,
    pub paused: bool,
    pub held: bool,
    pub cap: Option<f64>,
    pub want: Option<f64>,
    /// The programs listed, not shown as a tree of their kinds.
    pub picker_list: bool,
    /// How the listed programs are ordered.
    pub picker_sort: crate::choose::Sort,
    /// What starts a worker process.
    pub launch: Launch,
    /// Where the user's own programs are written: a new one, and an own copy of a shipped one.
    pub programs: PathBuf,
    pub view: View,
    pub docks: Docks,
    /// The values that were taken out of the View since the editor started, each by its number
    /// ([`Pane::View`]): program, output.
    taken: Vec<(u64, String)>,
    /// A pane whose window is to come in front.
    pub to_focus: Option<Pane>,
    pub scales: Scales,
    /// Whether the preferences are shown.
    pub preferences: bool,
    /// The hint line along the canvas and the view shown.
    pub hints: bool,
    /// Programs opened shown as their text in the graph pane.
    pub open_as_text: bool,
    /// The chain of post effects run after the programs: the editor's own setting, no program's.
    pub chain: crate::chain::Setting,
    /// What the editor has to say, until it is read: at its start, and of an own copy made.
    pub notice: Option<String>,
    pub log: Vec<Line>,
    /// How many lines were ever said: what the log shows changed when this did.
    pub said: u64,
    /// The kinds of lines the log does not show.
    pub hidden: BTreeSet<Kind>,
    /// The groups of panes opened or folded, by their keys.
    pub sections: BTreeMap<String, bool>,
    /// What the library's entries shown are to have.
    pub filter: String,
    /// The scores recorded of components.
    pub scores: Scores,
    /// What APIs keep on disk and what their devices are called, and whether either is shown.
    pub disk: kept::Asked<Disk>,
    pub names: kept::Asked<Names>,
    pub wanted: Wanted,
    /// What a removal of kept builds says, to come.
    cleared: kept::Asked<Vec<String>>,
    /// The last thing said of a command that was refused.
    pub refused: Option<String>,
    /// Files opened last, newest first.
    pub recent: Vec<PathBuf>,
    pub queue: Queue,
    pub asking: Option<Asking>,
    /// The picker or menu open, counted.
    pub asked: Option<(u64, Ask)>,
    asks: u64,
    /// The wire dragged.
    pub drag: Option<Drag>,
    /// What was copied last, as source lines, and whether the window's clipboard is to have it.
    copied: String,
    pub to_clipboard: Option<String>,
    /// The editor is to close.
    pub leave: bool,
    started: Instant,
    /// The program whose frames are measured because the Cost pane is shown.
    cost_measures: Option<u64>,
    pub(crate) leaving: Leaving,
    /// The files being read and written.
    pub files: Files,
    /// The shipped program whose own copy is being made, and the commands to make of it.
    copying: Option<(u64, Vec<Command>)>,
    /// What was read of the programs the picker lists ([`Editor::read_heads`]), kept across
    /// openings; the picker opened the files were last looked at for, those looked at.
    pub heads: choose::Heads,
    /// The tour played, if one is.
    pub tour: Option<crate::tour::Playing>,
    heads_of: u64,
    looked: BTreeSet<PathBuf>,
    /// Each program's modification time and size when its head was last read: kept across
    /// openings of the picker, a file is read again only when they change.
    stamps: BTreeMap<PathBuf, choose::Stamp>,
    /// Another waits for the renderers' threads ([`Editor::hand_over`]).
    outlived: bool,
}

/// Where a test harness's own programs are written: a directory of the test's own (named by its
/// thread) beside the test binary, as checkouts test at once, emptied the first time this process
/// uses it, never in the crate.
fn test_programs() -> PathBuf {
    static USED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(vec![]);
    let name: String = std::thread::current().name().unwrap_or("test").chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    let beside = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf()));
    let dir = beside.unwrap_or_else(std::env::temp_dir).join("mr-editor-programs").join(name);
    let mut used = USED.lock().unwrap_or_else(|e| e.into_inner());
    if !used.contains(&dir) {
        let _ = std::fs::remove_dir_all(&dir);
        used.push(dir.clone());
    }
    let _ = std::fs::create_dir_all(&dir);
    dir
}

impl Default for Editor {
    fn default() -> Editor {
        let leaving = Leaving::default();
        Editor {
            library: Described::new(&mr_parts::library()),
            graphs: vec![],
            shown: None,
            opened: 0,
            pose: None,
            speed: 10.0,
            paused: false,
            held: false,
            cap: None,
            picker_list: false,
            picker_sort: Default::default(),
            want: None,
            launch: Launch::default(),
            programs: PathBuf::from("."),
            view: View { overlays: true, ..View::default() },
            docks: Docks::default(),
            taken: vec![],
            to_focus: None,
            scales: Scales::default(),
            preferences: false,
            hints: true,
            open_as_text: false,
            chain: crate::chain::Setting::default(),
            notice: None,
            log: vec![],
            said: 0,
            hidden: BTreeSet::new(),
            sections: BTreeMap::new(),
            filter: String::new(),
            scores: Scores::load(),
            disk: kept::Asked::default(),
            names: kept::Asked::default(),
            wanted: Wanted::default(),
            cleared: kept::Asked::default(),
            refused: None,
            recent: vec![],
            queue: Queue::default(),
            asking: None,
            asked: None,
            asks: 0,
            drag: None,
            copied: String::new(),
            to_clipboard: None,
            leave: false,
            started: Instant::now(),
            cost_measures: None,
            files: Files::new(leaving.clone()),
            copying: None,
            heads: Default::default(),
            tour: None,
            heads_of: 0,
            looked: Default::default(),
            stamps: Default::default(),
            leaving,
            outlived: false,
        }
    }
}

/// `path` as one file is told from another.
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    let full = |p: &Path| p.canonicalize().unwrap_or(p.to_path_buf());
    full(a) == full(b)
}

/// A rate, if it can be asked for.
fn rate(fps: Option<f64>) -> Result<Option<f64>, String> {
    fps.map(|f| Grid::new(f, 0.0).map(|_| f)).transpose()
}

impl Editor {
    /// One whose renderers are started by `launch` (by default, in worker processes).
    pub fn launched(launch: Launch) -> Editor {
        let mut editor = Editor::default();
        editor.launch = launch;
        if let Launch::TestThread = launch {
            editor.programs = test_programs();
        }
        editor
    }

    /// The pane shown fullscreen, if the view is: the active one, else the centre's.
    pub fn alone(&self) -> Option<Pane> {
        let active = self.view.active.filter(|p| self.docks.holds(*p));
        self.view.fullscreen.then_some(active.or(self.docks.centre)).flatten()
    }

    /// The value pane `p` shows, if it is one taken out of the View: its program, and its name.
    pub fn taken(&self, p: Pane) -> Option<(&Open, &str)> {
        let Pane::View(n) = p else { return None };
        let (id, output) = self.taken.get(n as usize)?;
        Some((self.graphs.iter().find(|o| o.id == *id)?, output))
    }

    /// What pane `p` is called: a value taken out by its name, and its program's among several.
    pub fn title(&self, p: Pane) -> String {
        match self.taken(p) {
            Some((o, output)) if self.graphs.len() > 1 => format!("{output} · {}", o.name(&self.graphs)),
            Some((_, output)) => output.into(),
            None => p.about().title.into(),
        }
    }

    /// [`Editor::title`] after the pane's icon, as on its tab.
    pub fn label(&self, p: Pane) -> String {
        format!("{} {}", p.about().icon, self.title(p))
    }

    /// The panes of the values taken out of the View, as the programs keep them
    /// ([`Around::panes`]) and as far as each is given and goes to the view, are in the docks, and
    /// no others are.
    fn take_out(&mut self) {
        let mut all = vec![];
        for o in &self.graphs {
            for (output, place) in o.around.panes.iter().filter(|p| o.gives(&p.0) && o.around.viewed(&p.0)) {
                let is = |t: &(u64, String)| t.0 == o.id && t.1 == *output;
                let n = self.taken.iter().position(is).unwrap_or_else(|| {
                    self.taken.push((o.id, output.clone()));
                    self.taken.len() - 1
                });
                all.push((Pane::View(n as u32), *place));
            }
        }
        self.docks.take_out(&all);
        self.keep_places();
    }

    /// Where the values taken out of the View are now is kept with their programs.
    fn keep_places(&mut self) {
        for p in self.docks.taken() {
            let Pane::View(n) = p else { continue };
            let (id, output) = &self.taken[n as usize];
            let place = self.docks.place(p);
            let open = self.graphs.iter_mut().find(|o| o.id == *id);
            let kept = open.and_then(|o| o.around.panes.iter_mut().find(|k| k.0 == *output));
            if let Some(kept) = kept {
                kept.1 = place;
            }
        }
    }

    /// The pane in which value `output` of program `id` is shown.
    fn pane_of(&self, id: u64, output: &str) -> Pane {
        let mut taken = self.docks.taken().into_iter();
        taken.find(|p| self.taken(*p).is_some_and(|(o, name)| (o.id, name) == (id, output))).unwrap_or(Pane::VIEW)
    }

    /// The threads to wait for once it is gone: it does not wait itself (a renderer may be long
    /// in a frame or a compilation).
    pub fn hand_over(&mut self) -> Leaving {
        self.outlived = true;
        self.leaving.clone()
    }

    pub fn push(&mut self, c: Command) {
        self.queue.push(c);
    }

    /// Adds a line to the log.
    pub fn say(&mut self, graph: &str, text: impl Into<String>) {
        self.note(graph, Said::new(Kind::Other, "", text));
    }

    /// Adds what was said of `graph` to the log.
    pub(crate) fn note(&mut self, graph: &str, said: Said) {
        if self.log.len() >= LOG {
            self.log.drain(..LOG / 4);
        }
        self.log.push(Line { at: self.started.elapsed().as_secs_f64(), graph: graph.into(), kind: said.kind, place: said.at, text: said.text });
        self.said += 1;
    }

    /// The log's lines of the kinds shown.
    pub fn lines(&self) -> impl Iterator<Item = &Line> {
        self.log.iter().filter(|l| !self.hidden.contains(&l.kind))
    }

    /// Whether the group `key` of a pane is open; `open`: where nothing is remembered of it.
    pub fn section(&self, key: &str, open: bool) -> bool {
        self.sections.get(key).copied().unwrap_or(open)
    }

    /// Asks the APIs for what is shown of them, and takes what they answered.
    fn look(&mut self) {
        let Wanted { disk, names } = std::mem::take(&mut self.wanted);
        if disk {
            self.disk.ask(Some(LOOKED), &self.leaving, || Disk::of(&mr_parts::library()));
        }
        if names {
            self.names.ask(None, &self.leaving, || kept::names(&mr_parts::library()));
        }
        self.disk.take();
        self.names.take();
        if let Some(lines) = self.cleared.once() {
            self.disk.stale();
            lines.into_iter().for_each(|l| self.note("", Said::new(Kind::Build, "", l)));
        }
    }

    /// The outputs of program `i` shown or used ([`Session::show`]): those going to the view that are
    /// drawn ([`View::drawn`]), the one to be saved; all while the tour looks for a picture in
    /// the program shown.
    fn outputs_read(&self, i: usize) -> Option<Vec<String>> {
        let open = &self.graphs[i];
        let tour = self.tour.as_ref().is_some_and(|t| t.reads_outputs());
        if tour && self.shown == Some(open.id) {
            return None;
        }
        let is = |t: &(u64, Option<String>), name: &str| t.0 == open.id && t.1.as_deref().map_or(open.around.apart(name).is_none(), |n| n == name);
        let drawn = |name: &str| self.view.drawn.as_ref().is_none_or(|d| d.iter().any(|t| is(t, name)));
        let viewed = |name: &&String| open.around.viewed(name) && drawn(name);
        // An observed edge is given under the names it says, beside the program's outputs.
        let observed = open.session.observed().iter().map(|o| &o.0);
        let beside = open.session.beside();
        let mut names: Vec<String> = open.doc.graph().outputs.iter().map(|o| &o.0).chain(&beside).chain(observed).filter(viewed).cloned().collect();
        names.extend(self.view.to_save.iter().filter(|s| s.0 == open.id).map(|s| s.1.clone()));
        Some(names)
    }

    pub fn shown(&self) -> Option<&Open> {
        self.graphs.iter().find(|o| Some(o.id) == self.shown)
    }

    fn find(&self, which: &Which) -> Result<usize, String> {
        let at = self.graphs.iter().position(|o| match which {
            Which::Shown => Some(o.id) == self.shown,
            Which::Id(id) => o.id == *id,
            Which::Named(n) => o.name(&self.graphs) == *n,
        });
        at.ok_or_else(|| match which {
            Which::Named(n) => format!("no open program `{n}`"),
            _ => "no program is open".into(),
        })
    }

    fn get(&mut self, which: &Which) -> Result<&mut Open, String> {
        let at = self.find(which)?;
        Ok(&mut self.graphs[at])
    }

    /// Whether any open program has unsaved edits.
    fn unsaved(&self) -> bool {
        self.graphs.iter().any(|o| o.doc.dirty())
    }

    /// No file is being read or written, and every open program's newest build gave a frame of
    /// every output asked for, failed, or does not compile.
    pub fn compiled(&self) -> bool {
        !self.files.busy() && !self.graphs.iter().any(|o| matches!(o.session.state(), State::Compiling { .. }))
    }

    /// Makes every command waiting, then lets every session go on. The commands refused, why.
    pub fn frame(&mut self) -> Vec<String> {
        let mut refused = vec![];
        for then in self.files.ended() {
            if let Err(e) = then(self) {
                self.refuse(&mut refused, e);
            }
        }
        let mut commands = self.queue.drain().into_iter();
        while let Some(c) = commands.next() {
            // What follows a program being read waits for it, as does what asks whether a program
            // is saved while one is being written.
            if self.files.reading() || (self.files.writing() && c.asks_saved()) {
                self.queue.hold(std::iter::once(c).chain(commands));
                break;
            }
            self.refused = None;
            if let Err(e) = self.make(c) {
                self.refuse(&mut refused, e);
            }
        }
        // A picker opened reads the files it lists at once (drawn, it reads those listed as typed).
        if let Some((count, ask)) = &self.asked
            && *count != self.heads_of
        {
            let typed = ask.filter.clone();
            self.read_heads(&typed);
        }
        self.measure_for_cost();
        let drive = Drive { pose: self.pose.as_ref(), paused: self.paused, held: self.held, cap: self.cap, want: self.want, launch: self.launch, chain: &self.chain };
        let mut said = vec![];
        for i in 0..self.graphs.len() {
            let name = self.graphs[i].name(&self.graphs);
            let read = self.outputs_read(i);
            let open = &mut self.graphs[i];
            open.doc.beyond(&open.around);
            open.selected.retain(|s| s.is_in(open.doc.graph()));
            if open.doc.look() {
                said.push((name.clone(), Said::new(Kind::File, "", "its source changed on disk under unsaved text: take the file's or keep yours")));
            }
            // Paused, what runs stays as it was; running again, it follows what is shown now.
            if !self.paused {
                // What the chain of post effects reads is no value shown: with one, all are in use.
                let used = read.as_deref().filter(|_| self.chain.effects.is_empty());
                let switched = open.look(&self.library, used);
                if switched || open.followed != open.doc.version() {
                    open.followed = open.doc.version();
                    open.session.lay(&open.switched.laid);
                    open.session.follow(open.doc.graph(), &drive);
                }
                open.session.surround(&open.around, &drive);
            }
            open.session.show(read);
            let mut lines = vec![];
            open.session.tick(&drive, &mut lines);
            // Its source built anew is shown: the document is its structure from now on.
            if let Some(rebuilt) = open.session.rebuilt() {
                if let Some(other) = open.doc.rebuilt(rebuilt.graph, &rebuilt.text) {
                    said.push((name.clone(), Said::new(Kind::File, "", other)));
                }
                open.followed = open.doc.version();
                self.library.own(&rebuilt.lib, &rebuilt.reported.own);
            }
            said.extend(lines.into_iter().map(|l| (name.clone(), l)));
        }
        for (name, line) in said {
            self.note(&name, line);
        }
        self.take_out();
        self.look();
        self.follow_tour();
        refused
    }

    /// The Cost pane shown has the frames of the shown program measured (the option
    /// `time_functions`); hidden again, or another program shown, what it turned on is turned off
    /// again: measuring the 🔥 heat map turned on itself stays.
    fn measure_for_cost(&mut self) {
        let wanted = Pane::named("cost").is_some_and(|p| self.docks.visible(p));
        let shown = self.shown().map(|o| (o.id, o.around.options.time_functions));
        let timed = |id: u64, on: bool| {
            let value = on.then_some(1.0);
            Command::Around(Which::Id(id), Change::Option { name: "time_functions".into(), value })
        };
        match (wanted, shown, self.cost_measures) {
            (true, Some((id, false)), None) => {
                self.cost_measures = Some(id);
                self.push(timed(id, true));
            }
            (_, _, Some(id)) if !wanted || shown.is_none_or(|s| s.0 != id) => {
                self.cost_measures = None;
                if self.graphs.iter().any(|o| o.id == id && o.around.options.time_functions) {
                    self.push(timed(id, false));
                }
            }
            _ => {}
        }
    }

    /// Says that something was refused, as the log and the toolbar show it.
    fn refuse(&mut self, refused: &mut Vec<String>, e: String) {
        let graph = self.shown().map_or(String::new(), |o| o.name(&self.graphs));
        self.note(&graph, Said::new(Kind::Command, "", e.clone()));
        refused.push(e.clone());
        self.refused = Some(e);
    }

    /// Makes frames, waiting for the file work between them, until no file is being read or
    /// written and no command waits for one; what was refused.
    pub fn settle(&mut self) -> Vec<String> {
        let mut refused = self.frame();
        while self.files.busy() {
            for then in self.files.wait() {
                if let Err(e) = then(self) {
                    self.refuse(&mut refused, e);
                }
            }
            refused.extend(self.frame());
        }
        refused
    }

    /// Reads on threads, once per picker opened, the programs the picker open lists with
    /// `typed` in its filter that are not read yet or changed (modification time or size) since
    /// they were; each shows what was read once it is. What was read is kept across openings.
    pub(crate) fn read_heads(&mut self, typed: &str) {
        let Some((count, Ask { asked: Asked::Pick(choice), .. })) = &self.asked else { return };
        let (count, choice) = (*count, choice.clone());
        if self.heads_of != count {
            (self.heads_of, self.looked) = (count, Default::default());
        }
        for path in choose::listed(&self.offer(typed), &choice) {
            if !self.looked.insert(path.clone()) {
                continue;
            }
            let stamp = choose::stamp(&path);
            if stamp.is_some() && self.stamps.get(&path) == stamp.as_ref() {
                continue;
            }
            match stamp {
                Some(s) => self.stamps.insert(path.clone(), s),
                None => self.stamps.remove(&path),
            };
            self.files.put(&path.clone(), Way::Aside, move || {
                let head = choose::head(&path);
                Box::new(move |e: &mut Editor| {
                    e.heads.insert(path, head);
                    Ok(())
                }) as Then
            });
        }
    }

    /// Waits for every file's work to end, making what each found; what was refused.
    pub(crate) fn finish_files(&mut self) -> Vec<String> {
        let mut refused = vec![];
        while self.files.busy() {
            for then in self.files.wait() {
                if let Err(e) = then(self) {
                    self.refuse(&mut refused, e);
                }
            }
        }
        refused
    }

    /// Writes a new program's source to `file` (`None`: the first free `new.rs` where the user's
    /// own programs are), refused where a file is there, and opens it, not built.
    fn new_program(&mut self, file: Option<PathBuf>) -> Result<(), String> {
        let free = |n: usize| self.programs.join(if n == 1 { "new.rs".into() } else { format!("new{n}.rs") });
        let path = file.unwrap_or_else(|| (1..).map(free).find(|p| !p.exists()).expect("a free name"));
        let said = |e: std::io::Error| format!("{}: {e}", path.display());
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(said)?;
        std::io::Write::write_all(&mut f, crate::doc::NEW.as_bytes()).map_err(said)?;
        self.add(Document::unbuilt(&path)?, Around::default());
        self.remember(&path);
        Ok(())
    }

    /// Reads the program at `path` on a thread; it is opened once read (`copy`: as a copy).
    fn read(&mut self, path: PathBuf, copy: bool) {
        self.read_with(path, copy, Settings::default())
    }

    /// [`Editor::read`], a program's structure given `settings`.
    fn read_with(&mut self, path: PathBuf, copy: bool, settings: Settings) {
        let work = path.clone();
        self.files.put(&path, Way::Read, move || {
            let read = if copy { Document::copy_of(&work) } else { Document::open_with(&work, &settings) };
            Box::new(move |e: &mut Editor| {
                e.add(read?, Around::default());
                Ok(())
            }) as Then
        });
    }

    /// Writes the program shown to `to` (`None`: its file) on a thread, as it is now: it is saved
    /// as of this text once written, whatever was edited meanwhile.
    fn write(&mut self, to: Option<PathBuf>) -> Result<(), String> {
        let open = self.get(&Which::Shown)?;
        let (path, text, opens) = open.doc.to_write(to.as_deref())?;
        let (id, work) = (open.id, path.clone());
        self.files.put(&path, Way::Write, move || {
            let done = std::fs::write(&work, &text).map_err(|e| format!("{}: {e}", work.display()));
            Box::new(move |e: &mut Editor| {
                done?;
                // A program's source written to another file is that file's program, opened.
                if opens {
                    e.push(Command::Open { path: work.display().to_string(), beside: false });
                    e.say("", format!("saved {}, opened", work.display()));
                    return Ok(());
                }
                let as_new = to.is_some();
                if as_new {
                    e.remember(&work);
                }
                if let Some(at) = e.graphs.iter().position(|o| o.id == id) {
                    e.graphs[at].doc.written(work.clone(), text, as_new);
                    let name = e.graphs[at].name(&e.graphs);
                    e.note(&name, Said::new(Kind::File, "", format!("saved {}", work.display())));
                }
                Ok(())
            }) as Then
        });
        Ok(())
    }

    /// Picks an entry of the open picker.
    fn choose(&mut self, key: &str) -> Result<(), String> {
        let Some((_, Ask { asked: Asked::Pick(choice), filter, .. })) = self.asked.clone() else {
            return Err("no picker is open".into());
        };
        let picked = choose::pick(&self.offer(&filter), &choice, key)?;
        if !choice.several() {
            self.asked = None;
        }
        for c in picked.commands {
            self.make(c)?;
        }
        Ok(())
    }

    /// What a picker chooses among, `typed` in its filter.
    pub fn offer<'a>(&'a self, typed: &'a str) -> Offer<'a> {
        static EMPTY: std::sync::LazyLock<(mr_core::BuiltStructure, Around)> = std::sync::LazyLock::new(Default::default);
        let (graph, around) = self.shown().map_or((&EMPTY.0, &EMPTY.1), |o| (o.doc.graph(), &o.around));
        let asked = self.shown().map(|o| &o.asks.asked);
        Offer { library: &self.library, graph, recent: &self.recent, around, asked, typed, heads: &self.heads, open: &self.graphs }
    }

    /// What a picker lists, `typed` in its filter: [`choose::groups`], the palette's commands
    /// that cannot be made now saying why.
    pub fn groups(&self, typed: &str, choice: &Choice) -> Vec<choose::Group> {
        let mut all = choose::groups(&self.offer(typed), choice);
        if matches!(choice, Choice::Palette { line, .. } if line.is_empty()) {
            all.iter_mut().flat_map(|g| &mut g.entries).for_each(|e| e.no = self.unable(&e.key));
        }
        all
    }

    /// Why the command of a word cannot be made now (one with arguments: none known).
    fn unable(&self, word: &str) -> Option<String> {
        let shown = self.shown();
        let why = match crate::script::Step::parse(word) {
            Ok(crate::script::Step::Command(c)) => match c {
                Command::Undo if !shown.is_some_and(|o| o.doc.can_undo()) => "nothing to undo",
                Command::Redo if !shown.is_some_and(|o| o.doc.can_redo()) => "nothing to redo",
                Command::Delete | Command::Copy | Command::Duplicate if shown.is_none_or(|o| o.selected.is_empty()) => "nothing is selected",
                Command::Paste { .. } if self.copied.is_empty() => "nothing was copied",
                Command::Save | Command::Close(_) | Command::Discard(_) | Command::Restart(_) | Command::Look(_) | Command::Tidy
                    if shown.is_none() =>
                {
                    "no program is shown"
                }
                _ => return None,
            },
            Ok(_) => "a step of a script, not a command of the window",
            Err(_) => return None,
        };
        Some(why.into())
    }

    /// What the boundary of `open` is drawn from.
    /// What the canvas of `open` is of, drawn in `form`: its program, the reasons it does not
    /// compile, what its running program reports.
    pub(crate) fn shown_of<'a>(&'a self, open: &'a Open, form: crate::scene::Form) -> crate::scene::Shown<'a> {
        let session = &open.session;
        crate::scene::Shown {
            graph: open.doc.graph(),
            layout: &open.doc.layout,
            library: &self.library,
            reasons: session.reasons(),
            failure: session.failure(),
            // Of a program that does not compile none came out: what runs is another.
            status: session.status().filter(|_| session.reasons().is_empty()),
            building: session.building(),
            form,
            outside: self.outside(open),
        }
    }

    pub fn outside<'a>(&'a self, open: &'a Open) -> Outside<'a> {
        let s = &open.session;
        let of = Outside { pose: self.pose.as_ref(), size: s.size(), held: self.held, written: s.written(), asked: Some(&open.asks.asked), laid: Some(s.laid()), ..Outside::of(&open.around) };
        of.with(s.status())
    }

    /// Makes `change` of the program at `at`.
    fn around(&mut self, at: usize, change: &Change) -> Result<(), String> {
        let open = &self.graphs[at];
        change.refused(open.doc.graph(), &self.library, open.session.observed())?;
        let mut change = change.clone();
        // A field locked has the value it had, the editor's from then on.
        if let Change::Lock { input, field, value } = &mut change {
            let spec = open.doc.graph().inputs.iter().find(|i| i.name == *input).expect("not refused");
            *value = value.or_else(|| self.outside(open).now(&self.library, spec, field));
        }
        let open = &mut self.graphs[at];
        open.around.take(&change);
        open.doc.beyond(&open.around);
        Ok(())
    }

    /// Puts the program `more` beside what the shown one has (another of what is selected).
    fn paste(&mut self, more: &mr_core::BuiltStructure) -> Result<(), String> {
        let open = self.get(&Which::Shown)?;
        let (edit, items) = gesture::paste(open.doc.graph(), more);
        open.doc.edit(&edit)?;
        open.selected = items;
        self.steer();
        Ok(())
    }


    /// What is selected, its edges among them with it.
    fn selection(&mut self) -> Result<mr_core::BuiltStructure, String> {
        let open = self.get(&Which::Shown)?;
        let part = gesture::fragment(open.doc.graph(), &open.selected);
        match part.nodes.is_empty() && part.inputs.is_empty() {
            true => Err("no node is selected".into()),
            false => Ok(part),
        }
    }

    fn add(&mut self, doc: Document, around: Around) {
        self.opened += 1;
        let open = self.start(self.opened, doc, around);
        self.graphs.push(open);
        self.shown = Some(self.opened);
        self.say_reasons(self.graphs.len() - 1);
    }

    /// Says why the program at `at`, just opened, does not build, if it does not: a source that
    /// does not build is open all the same.
    fn say_reasons(&mut self, at: usize) {
        let name = self.graphs[at].name(&self.graphs);
        let reasons: Vec<Said> = self.graphs[at].session.reasons().iter().map(|r| Said::new(Kind::Reason, r.at.clone(), format!("does not build: {r}"))).collect();
        for said in reasons {
            self.note(&name, said);
        }
    }

    /// The program `doc` of the number `id`, its session started.
    fn start(&mut self, id: u64, mut doc: Document, around: Around) -> Open {
        let source = doc.take_source();
        let lib = source.as_ref().map_or_else(mr_parts::library, |s| mr_parts::host::library(&s.reported));
        if let Some(s) = &source {
            self.library.own(&lib, &s.reported.own);
        }
        if self.pose.is_none() {
            self.pose = boundary::pose(doc.graph(), &lib);
        }
        let drive = Drive { pose: self.pose.as_ref(), paused: self.paused, held: self.held, cap: self.cap, want: self.want, launch: self.launch, chain: &self.chain };
        // A source's worker runs its own structure: what is laid over it is followed.
        let mut switched = Switched::default();
        let asks = Asks::of(&doc, &lib, &around);
        if source.is_none() {
            switched.look((asks.change, &asks.asked.structure), (&self.library, &lib, around.options), None, false);
        }
        let session = match source {
            Some(source) => Session::hosted(&doc.name(), source, &around, &drive, self.leaving.clone()),
            None => Session::laid_over(&doc.name(), doc.shipped(), doc.graph(), &switched.laid, &around, &drive, self.leaving.clone()),
        };
        Open { id, followed: doc.version(), doc, session, around, switched, asks, selected: vec![], camera: Camera::Fit, as_text: self.open_as_text }
    }

    /// Whether the user's own copy of the shipped program `id` is being made.
    pub(crate) fn copying(&self, id: u64) -> bool {
        self.copying.as_ref().is_some_and(|c| c.0 == id)
    }

    /// Makes the user's own copy of the shipped program `id`, for `first`, the first edit of it:
    /// its source in a new file where their programs are (the first free name; no file there is
    /// written over), built and opened on a thread; then in the shipped one's place, fed and shown
    /// as it was, `first` made of it.
    fn own_copy(&mut self, id: u64, first: Command) -> Result<(), String> {
        let doc = &self.graphs[self.find(&Which::Id(id))?].doc;
        let shipped = doc.shipped().ok_or("it is no shipped program")?;
        let (text, settings) = (doc.text(), doc.settings().clone());
        let mut names = (1..).map(|n| self.programs.join(if n == 1 { format!("{shipped}.rs") } else { format!("{shipped}{n}.rs") }));
        let (path, mut file) = loop {
            let path = names.next().expect("unbounded");
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => break (path, file),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("{}: your own copy of {shipped} cannot be written: {e}", path.display())),
            }
        };
        std::io::Write::write_all(&mut file, text.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
        self.copying = Some((id, vec![first]));
        let work = path.clone();
        self.files.put(&path, Way::Read, move || {
            let read = Document::open_with(&work, &settings);
            Box::new(move |e: &mut Editor| e.copied_own(id, shipped, &work, read)) as Then
        });
        Ok(())
    }

    /// The own copy of the shipped program `shipped`, open as `id`, was read from `path`: it takes
    /// its place, and the edits waiting for it are made. One that does not build is opened beside,
    /// the shipped program going on.
    fn copied_own(&mut self, id: u64, shipped: &str, path: &Path, read: Result<Document, String>) -> Result<(), String> {
        let waiting = self.copying.take().map_or(vec![], |c| c.1);
        let mut doc = read?;
        self.remember(path);
        let at = self.find(&Which::Id(id))?;
        let around = self.graphs[at].around.clone();
        doc.layout = self.graphs[at].doc.layout.clone();
        if doc.did_not_build() {
            self.add(doc, around);
            return Err(format!("{}: your own copy of {shipped} does not build here: the edit is not made", path.display()));
        }
        let open = self.start(id, doc, around);
        let was = std::mem::replace(&mut self.graphs[at], open);
        let open = &mut self.graphs[at];
        (open.selected, open.camera, open.as_text) = (was.selected.clone(), was.camera.clone(), was.as_text);
        self.shown = Some(id);
        let said = format!("{shipped} is a shipped program: it is edited as your own copy, {}, open in its place", path.display());
        let name = self.graphs[at].name(&self.graphs);
        self.note(&name, Said::new(Kind::File, "", said.clone()));
        self.notice.get_or_insert(said);
        waiting.into_iter().try_for_each(|c| self.make(c))
    }

    /// Opens a program as it was; its number.
    pub(crate) fn reopen(&mut self, was: &Was) -> Result<u64, String> {
        let mut doc = match (&was.text, &was.path) {
            (Some(text), Some(path)) => Document::draft(path, &was.settings, text)?,
            (None, Some(path)) => Document::open_with(path, &was.settings)?,
            (_, None) => return Err("it had no file".into()),
        };
        if was.copy {
            doc = doc.into_copy();
        }
        doc.layout = was.layout.clone();
        self.add(doc, was.around.clone());
        Ok(self.opened)
    }

    /// The program open at `at`, closed.
    fn close(&mut self, at: usize) {
        let open = self.graphs.remove(at);
        if Some(open.id) == self.shown {
            self.shown = self.graphs.get(at).or(self.graphs.last()).map(|o| o.id);
        }
        self.asking = None;
    }

    pub(crate) fn remember(&mut self, path: &Path) {
        self.recent.retain(|p| !same_file(p, path));
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(RECENT);
    }

    /// Makes one command, or says why it cannot be. An edit of a shipped program is made in the
    /// user's own copy of it ([`Editor::own_copy`]); what follows waits with it.
    fn make(&mut self, c: Command) -> Result<(), String> {
        if let Some((_, waiting)) = &mut self.copying {
            waiting.push(c);
            return Ok(());
        }
        let again = c.clone();
        let made = self.make_here(c);
        match self.graphs.iter_mut().find_map(|o| o.doc.asks_own().then_some(o.id)) {
            Some(id) => self.own_copy(id, again),
            None => made,
        }
    }

    /// [`Editor::make`], of the programs as they are open.
    fn make_here(&mut self, c: Command) -> Result<(), String> {
        match c {
            Command::Edit(which, edit) => {
                let (edit, not_kept) = match edit {
                    Edit::SetComponent { id, component } => {
                        gesture::change_component(&self.library, self.graphs[self.find(&which)?].doc.graph(), &id, &component)
                    }
                    edit => (edit, vec![]),
                };
                let open = self.get(&which)?;
                open.doc.edit(&edit)?;
                if let Some((from, to)) = edit.renames() {
                    open.around.renamed(&from, &to);
                    open.selected.iter_mut().filter(|s| **s == from).for_each(|s| *s = to.clone());
                    if let (Item::Output(a), Item::Output(b)) = (&from, &to) {
                        let id = open.id;
                        self.taken.iter_mut().filter(|t| t.0 == id && t.1 == *a).for_each(|t| t.1.clone_from(b));
                    }
                }
                let open = self.get(&which)?;
                open.rewired(&edit);
                let name = self.graphs[self.find(&which)?].name(&self.graphs);
                not_kept.into_iter().for_each(|s| self.say(&name, s));
                self.steer();
            }
            Command::Undo => {
                if !self.get(&Which::Shown)?.doc.undo() {
                    return Err("nothing to undo".into());
                }
            }
            Command::Redo => {
                if !self.get(&Which::Shown)?.doc.redo() {
                    return Err("nothing to redo".into());
                }
            }
            Command::Open { path, beside } => {
                // A program opened given settings is another document of it, as one beside.
                let (path, settings) = crate::doc::opened(&path)?;
                let open = self.graphs.iter().find(|o| o.doc.path.as_ref().is_some_and(|p| same_file(p, &path)));
                if let Some(id) = open.filter(|_| !beside && settings.is_empty()).map(|o| o.id) {
                    self.shown = Some(id);
                } else {
                    self.read_with(path.clone(), false, settings);
                }
                self.remember(&path);
            }
            Command::OpenCopy(path) => self.read(PathBuf::from(path), true),
            Command::New(file) => self.new_program(file.map(PathBuf::from))?,
            Command::Save => self.write(None)?,
            Command::SaveAs(path) => self.write(Some(PathBuf::from(path)))?,
            Command::Close(which) => {
                let at = self.find(&which)?;
                match self.graphs[at].doc.dirty() {
                    true => self.asking = Some(Asking::Close(self.graphs[at].id)),
                    false => self.close(at),
                }
            }
            Command::Discard(which) => {
                let at = self.find(&which)?;
                self.close(at);
            }
            Command::Select(which) => {
                let at = self.find(&which)?;
                self.shown = Some(self.graphs[at].id);
                (self.asked, self.drag) = (None, None);
            }
            Command::Restart(which) => {
                let drive = Drive { pose: self.pose.as_ref(), paused: self.paused, held: self.held, cap: self.cap, want: self.want, launch: self.launch, chain: &self.chain };
                let at = self.find(&which)?;
                self.graphs[at].session.restart(&drive);
                let name = self.graphs[at].name(&self.graphs);
                self.note(&name, Said::new(Kind::Restart, "", "restarting"));
            }
            Command::Around(which, change) => {
                let at = self.find(&which)?;
                self.around(at, &change)?;
                // Taken out, it is seen where it is taken to.
                if let Change::Pane { output, place: Some(_) } = &change {
                    self.take_out();
                    let p = self.pane_of(self.graphs[at].id, output);
                    self.docks.show(p);
                    self.view.active = Some(p);
                }
            }
            Command::WriteOne(which, output) => {
                // Written on a thread; said once written, refused as a command is if it is not.
                let open = &self.graphs[self.find(&which)?];
                let (id, one) = (open.id, open.session.write_one(&open.around, &output)?);
                // One job for all of them, of the first file's name.
                let path = one.to.iter().find_map(|s| if let Sink::File(p) = s { Some(p.clone()) } else { None }).unwrap_or_default();
                self.files.put(&path, Way::Write, move || {
                    let done = one.write();
                    Box::new(move |e: &mut Editor| {
                        let said = done?;
                        let Ok(at) = e.find(&Which::Id(id)) else { return Ok(()) };
                        let name = e.graphs[at].name(&e.graphs);
                        let said = e.graphs[at].session.wrote_one(&output, said);
                        e.note(&name, said);
                        Ok(())
                    }) as Then
                });
            }
            Command::Pause(p) => self.paused = p,
            Command::Hold(h) => self.held = h,
            Command::Show(p) => {
                self.docks.show(p);
                self.to_focus = Some(p);
                self.view.active = Some(p);
            }
            Command::Front(p) => {
                self.docks.front(p);
                self.view.active = Some(p);
            }
            Command::Dock(p, place) => {
                self.docks.put(p, place);
                self.keep_places();
            }
            Command::Tab(p, g, at) => {
                self.docks.put_at(p, g, at);
                self.keep_places();
            }
            Command::Collapse(side, on) => self.docks.collapse(side, on),
            Command::DockSize(side, share) => self.docks.resize(side, share),
            Command::Split(share) => self.docks.set_split(share),
            Command::Swap => {
                self.docks.swap();
                self.keep_places();
            }
            Command::Scale(s) => self.scales.interface = Scales::one(s)?,
            Command::PickerList(list) => self.picker_list = list,
            Command::PickerSort(sort) => self.picker_sort = sort,
            Command::Hints(on) => self.hints = on,
            Command::OpenAsText(on) => self.open_as_text = on,
            Command::Chain(change) => crate::chain::apply(&mut self.chain, &change, &mr_parts::library())?,
            Command::Code(which, typing) => self.get(&which)?.doc.type_code(&typing)?,
            Command::AsText(which, on) => {
                let at = self.find(&which)?;
                self.graphs[at].as_text = on;
            }
            Command::TextScale(s) => self.scales.text = Scales::one(s)?,
            Command::Preferences(on) => self.preferences = on,
            Command::Heard => self.notice = None,
            Command::Tour(t) => self.touring(t)?,
            Command::Pick { items, add } => {
                let open = self.get(&Which::Shown)?;
                if let Some(no) = items.iter().find(|i| !i.is_in(open.doc.graph())) {
                    return Err(format!("the program has no {no:?}"));
                }
                match add {
                    true => items.into_iter().for_each(|i| match open.selected.iter().position(|s| *s == i) {
                        Some(at) => drop(open.selected.remove(at)),
                        None => open.selected.push(i),
                    }),
                    false => open.selected = items,
                }
            }
            Command::Delete => {
                let open = self.get(&Which::Shown)?;
                // The edges first: a node's go with it.
                let (edges, others): (Vec<_>, Vec<_>) = open.selected.iter().cloned().partition(|s| matches!(s, Item::Edge(_)));
                if edges.is_empty() && others.is_empty() {
                    return Err("nothing is selected".into());
                }
                open.doc.edit(&Edit::Several(edges.iter().chain(&others).map(Item::removed).collect()))?;
                open.selected.clear();
            }
            Command::Move { item, to } => {
                let open = self.get(&Which::Shown)?;
                if !item.is_in(open.doc.graph()) || matches!(item, Item::Edge(_)) {
                    return Err(format!("the canvas has no box {item:?}"));
                }
                open.doc.layout.place(item, to);
            }
            Command::Fold { item, on } => self.get(&Which::Shown)?.doc.layout.fold(item, on),
            Command::Tidy => {
                let layout = &mut self.get(&Which::Shown)?.doc.layout;
                *layout = Layout { folds: std::mem::take(&mut layout.folds), ..Layout::default() };
            }
            Command::Look(camera) => self.get(&Which::Shown)?.camera = camera,
            Command::Ask(ask) => {
                self.asks += 1;
                self.asked = Some((self.asks, ask));
            }
            Command::Dismiss => self.asked = None,
            Command::Choose(key) => self.choose(&key)?,
            Command::Connect(id) => {
                let open = self.get(&Which::Shown)?;
                let edit = gesture::connect(open.doc.graph(), id);
                open.doc.edit(&edit)?;
                self.steer();
            }
            Command::Rewire { edge, to } => {
                let open = self.get(&Which::Shown)?;
                let edit = gesture::rewire(open.doc.graph(), &edge, to);
                open.doc.edit(&edit)?;
                open.rewired(&edit);
            }
            Command::Drag(drag) => self.drag = drag,
            Command::Copy => {
                let open = self.get(&Which::Shown)?;
                // The lines of its source that made what is selected.
                self.copied = match open.doc.source_lines(&open.selected) {
                    Some(lines) if lines.is_empty() => return Err("no line of the source made what is selected".into()),
                    Some(lines) => lines,
                    None => return Err("what is copied is its source's lines; this has no source".into()),
                };
                self.to_clipboard = Some(self.copied.clone());
            }
            Command::Paste { text } => {
                let text = text.unwrap_or_else(|| self.copied.clone());
                if text.trim().is_empty() {
                    return Err("nothing was copied".into());
                }
                self.get(&Which::Shown)?.doc.edit(&Edit::Paste(text))?;
            }
            Command::Duplicate => {
                let part = self.selection()?;
                self.paste(&part)?;
            }
            Command::PickIn(which, item) => {
                let at = self.find(&which)?;
                let open = &mut self.graphs[at];
                if !item.is_in(open.doc.graph()) {
                    return Err(format!("the program has no {item:?}"));
                }
                open.selected = vec![item];
                let id = open.id;
                self.make(Command::Select(Which::Id(id)))?;
            }
            Command::Section(key, open) => drop(self.sections.insert(key, open)),
            Command::Filter(words) => self.filter = words,
            Command::LogKind(kind, on) => {
                match on {
                    true => self.hidden.remove(&kind),
                    false => self.hidden.insert(kind),
                };
            }
            Command::CopyLog => {
                let line = |l: &Line| [format!("{:.2}", l.at), l.graph.clone(), l.kind.name().into(), l.text.clone()].join("\t");
                self.to_clipboard = Some(self.lines().map(line).collect::<Vec<_>>().join("\n"));
            }
            Command::ClearBuilds => {
                self.cleared.stale();
                self.cleared.ask(None, &self.leaving, || kept::clear(&mr_parts::library()));
            }
            Command::AddAt { component, at } => {
                self.get(&Which::Shown)?;
                let picked = choose::pick(&self.offer(""), &Choice::Node { at, wire: None }, &component)?;
                for c in picked.commands {
                    self.make(c)?;
                }
            }
            Command::Cap(fps) => self.cap = rate(fps)?,
            Command::Want(fps) => self.want = rate(fps)?,
            Command::Fly { go, turn: [yaw, pitch] } => {
                let pose = self.pose.as_mut().ok_or("no open program has an input to fly")?;
                pose.go(go);
                pose.turn(yaw, pitch);
            }
            Command::Place(eye, [yaw, pitch]) => {
                let pose = self.pose.as_mut().ok_or("no open program has an input to fly")?;
                *pose = Pose { eye, yaw, pitch };
                for open in &mut self.graphs {
                    open.session.jump();
                }
            }
            Command::Speed(s) => {
                if !(s.is_finite() && s > 0.0) {
                    return Err(format!("no speed to fly at: {s}"));
                }
                self.speed = s;
            }
            Command::Large(n) => self.view.large = n,
            Command::Fullscreen(f) => self.view.fullscreen = f,
            Command::Exact(e) => self.view.exact = e,
            Command::Overlays(o) => self.view.overlays = o,
            Command::SeeEdge(id) => {
                let graph = self.get(&Which::Shown)?.doc.graph();
                let seen = gesture::observe(graph, &id).ok_or(format!("the program has no edge {id}"))?;
                self.see(&id.from, seen)?;
            }
            Command::SeePort(from) => {
                let seen = gesture::show(self.get(&Which::Shown)?.doc.graph(), &from);
                self.see(&from, seen)?;
            }
            Command::SavePicture(which, output, path) => {
                let open = self.get(&which)?;
                if !open.session.outputs().iter().any(|o| o.name == output) {
                    return Err(format!("no frame gave `{output}` yet"));
                }
                let path = PathBuf::from(path);
                if path.extension().is_none_or(|e| e != "png") {
                    return Err(format!("{}: a picture is saved as a .png", path.display()));
                }
                self.view.to_save = Some((open.id, output, path));
            }
            Command::Point(at) => self.view.pointed = at,
            Command::Quit => match self.unsaved() {
                true => self.asking = Some(Asking::Quit),
                false => self.leave = true,
            },
            Command::Leave => self.leave = true,
            Command::Stay => self.asking = None,
        }
        Ok(())
    }

    /// Shows what `from` hands on, named and made so by `seen`, in the view.
    fn see(&mut self, from: &End, (name, made): (String, Option<Command>)) -> Result<(), String> {
        let open = &self.graphs[self.find(&Which::Shown)?];
        gesture::handed_out(&self.library, open.doc.graph(), from).map_err(|no| format!("{from} cannot be shown: it {no}"))?;
        if let Some(c) = made {
            self.make(c)?;
        }
        let open = self.get(&Which::Shown)?;
        // An edge observed is seen under every name its program gives it.
        let edge = open.doc.graph().edges.iter().find(|e| e.observe.as_deref() == Some(&name)).map(|e| EdgeId::of(e).to_string());
        let names = open.session.observed().iter().filter(|o| Some(&o.1) == edge.as_ref()).map(|o| o.0.clone());
        let names: Vec<String> = std::iter::once(name).chain(names).collect();
        for name in &names {
            if !open.around.viewed(name) {
                open.around.take(&Change::Also { output: name.clone(), to: Sink::Window, on: true });
            }
        }
        let id = open.id;
        self.take_out();
        let seen = names.iter().map(|n| self.pane_of(id, n)).find(|p| *p != Pane::VIEW);
        self.docks.show(seen.unwrap_or(Pane::VIEW));
        Ok(())
    }

    /// Takes the pose of the first open program that states one, if none is flown yet.
    fn steer(&mut self) {
        if self.pose.is_none() {
            let lib = mr_parts::library();
            self.pose = self.graphs.iter().find_map(|o| boundary::pose(o.doc.graph(), &lib));
        }
    }

    /// Whether frames come on their own: the window is to be drawn again at once.
    pub fn live(&self) -> bool {
        self.graphs.iter().any(|o| {
            let state = o.session.state();
            o.session.busy() || !self.paused && matches!(state, State::Runs { .. } | State::Building | State::NotAsShown(_))
        })
    }
}

impl Drop for Editor {
    /// Waits for every renderer's thread, unless another does.
    fn drop(&mut self) {
        self.graphs.clear();
        if !self.outlived {
            self.leaving.wait();
        }
    }
}
