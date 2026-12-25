//! What is kept between sessions, in the user's configuration directory (`multirenderer/`, or
//! the one [`CONFIG`] names): the scales, the panes' places and groups folded, the files opened last, the open
//! programs with how they are arranged and flown, and a draft of every program with unsaved edits;
//! by eframe, the window's place and how far panes are scrolled.
//!
//! Each is a file of lines. One that does not read is ignored, saying so in the log. A file is
//! written when what it says has changed, at most once a second; a draft after each edit.
//!
//! Drafts are in a directory of their editor's own (`drafts/`), with a file it holds locked:
//! one whose lock is free is of an editor that ended without closing, and its drafts are
//! opened by the next that starts.
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::OsString,
    fs::{self, File},
    io::ErrorKind,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use mr_parts::flown::Pose;

use mr_core::structure::Settings;

use crate::{
    boundary::{Around, Change},
    command,
    doc::{Item, Layout, is_program, kept_as},
    docks::Docks,
    editor::{Editor, Open, same_file},
    files::{Then, Way},
    said::{Kind, Said},
};

/// The variable naming the directory all of it is in.
pub const CONFIG: &str = "MR_EDITOR_CONFIG";

const SCALES: &str = "scales";
const DOCKS: &str = "docks";
const RECENT: &str = "recent";
const SECTIONS: &str = "sections";
const SESSION: &str = "session";
const DRAFTS: &str = "drafts";
const LOCK: &str = "lock";
/// The extension of a draft's file.
const DRAFT: &str = "draft";
/// How often what changed is written.
const EVERY: Duration = Duration::from_secs(1);

/// The directory, as the environment `var` says; `None`: no configuration directory is known.
pub fn dir_of(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let dir = |v: &str| var(v).filter(|d| !d.is_empty()).map(PathBuf::from);
    if let Some(d) = dir(CONFIG) {
        return Some(d);
    }
    let config = match cfg!(windows) {
        true => dir("APPDATA"),
        false => dir("XDG_CONFIG_HOME").or_else(|| Some(dir("HOME")?.join(".config"))),
    };
    Some(config?.join("multirenderer"))
}

/// The file eframe keeps its part in.
pub(crate) fn eframe_file(dir: &Path) -> PathBuf {
    dir.join("editor.ron")
}

/// How large the interface is, and its text beside that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scales {
    pub interface: f32,
    pub text: f32,
}

impl Default for Scales {
    fn default() -> Scales {
        Scales { interface: 1.0, text: 1.0 }
    }
}

impl Scales {
    pub(crate) const RANGE: std::ops::RangeInclusive<f32> = 0.5..=3.0;

    /// `s`, if it is a scale.
    pub fn one(s: f32) -> Result<f32, String> {
        Scales::RANGE.contains(&s).then_some(s).ok_or(format!("no scale from {} to {}: {s}", Scales::RANGE.start(), Scales::RANGE.end()))
    }

    pub fn text(&self) -> String {
        format!("interface {}\ntext {}\n", self.interface, self.text)
    }

    pub fn parse(text: &str) -> Result<Scales, String> {
        let mut s = Scales::default();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let scale = |v: &str| v.parse().map_err(|_| format!("`{v}` is not a number")).and_then(Scales::one);
            match line.split_whitespace().collect::<Vec<_>>().as_slice() {
                ["interface", v] => s.interface = scale(v)?,
                ["text", v] => s.text = scale(v)?,
                _ => return Err(format!("`{line}` says no scale")),
            }
        }
        Ok(s)
    }
}

/// The panes' groups opened (`on KEY`) and folded (`off KEY`), a line each.
pub fn sections(all: &BTreeMap<String, bool>) -> String {
    all.iter().map(|(key, open)| format!("{} {key}\n", if *open { "on" } else { "off" })).collect()
}

pub fn read_sections(text: &str) -> Result<BTreeMap<String, bool>, String> {
    let line = |l: &str| {
        let (on, key) = l.split_once(' ').ok_or(format!("`{l}` names no group"))?;
        Ok((key.to_string(), command::on_off(on)?))
    };
    text.lines().filter(|l| !l.trim().is_empty()).map(line).collect()
}

/// A program that was open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Was {
    /// Its file, if it has one; of a copy, what it was read from.
    pub path: Option<PathBuf>,
    /// It is a copy of what is at `path`, of no file of its own.
    pub copy: bool,
    /// The settings its program was opened with.
    pub settings: Settings,
    /// It was the one shown.
    pub shown: bool,
    pub layout: Layout,
    /// How it was fed and run, and where its outputs went.
    pub around: Around,
    /// Its text where that is not its file's.
    pub text: Option<String>,
}

impl Was {
    fn of(o: &Open, shown: bool) -> Was {
        // A copy of a Rust program is opened from it again, as a copy.
        let from = o.doc.from.as_ref().filter(|f| is_program(f));
        let path = o.doc.path.as_ref().or(from).map(|p| kept_as(p));
        let settings = o.doc.settings().clone();
        let copy = o.doc.path.is_none() && from.is_some();
        Was { path, copy, settings, shown, layout: o.doc.layout.clone(), around: Around { write: vec![], ..o.around.clone() }, text: o.doc.dirty().then(|| o.doc.draft_text()) }
    }

    /// Its lines, without its text.
    fn lines(&self) -> String {
        let mut out = match &self.path {
            Some(p) => format!("graph {}\n", p.display()),
            None => "graph\n".into(),
        };
        if self.copy {
            out += "copy\n";
        }
        if !self.settings.is_empty() {
            out += &format!("given {}\n", self.settings.words().join(" "));
        }
        if self.shown {
            out += "shown\n";
        }
        let item = |i: &Item| match i {
            Item::Node(n) => format!("node {n}"),
            Item::Input(n) => format!("input {n}"),
            Item::Output(n) => format!("output {n}"),
            Item::Edge(e) => format!("edge {} {}", e.from, e.to),
        };
        for (i, [x, y]) in &self.layout.moved {
            out += &format!("at {} {x} {y}\n", item(i));
        }
        for (i, on) in &self.layout.folds {
            out += &format!("{} {}\n", if *on { "folded" } else { "opened" }, item(i));
        }
        self.around.lines().iter().for_each(|l| out += &format!("{l}\n"));
        out
    }

    /// Takes a line said of it.
    fn line(&mut self, line: &str) -> Result<(), String> {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["given", set @ ..] => self.settings = Settings::parse(set.iter().copied())?,
            ["shown"] => self.shown = true,
            ["copy"] => self.copy = true,
            ["at", i @ .., x, y] => self.layout.place(command::item(i)?, command::place(x, y)?),
            [on @ ("folded" | "opened"), i @ ..] => self.layout.fold(command::item(i)?, *on == "folded"),
            _ => {
                let rest = line.split_once(char::is_whitespace).map_or("", |(_, r)| r.trim());
                let change = Change::parse(&words, rest)?.ok_or(format!("`{line}` says nothing of a program"))?;
                self.around.take(&change);
            }
        }
        Ok(())
    }

    /// The file a line names, if the line starts a program.
    fn start(line: &str) -> Option<Was> {
        let path = line.strip_prefix("graph")?;
        match path.strip_prefix(' ') {
            Some(p) => Some(Was { path: Some(p.into()), ..Was::default() }),
            None => path.is_empty().then(Was::default),
        }
    }

    /// A draft's file.
    pub fn draft(&self) -> String {
        format!("{}text\n{}", self.lines(), self.text.as_deref().unwrap_or(""))
    }

    pub fn parse_draft(text: &str) -> Result<Was, String> {
        let (head, body) = text.split_once("\ntext\n").ok_or("it holds no text of a program")?;
        let mut lines = head.lines();
        let mut was = lines.next().and_then(Was::start).ok_or("it names no program")?;
        lines.try_for_each(|l| was.line(l))?;
        was.text = Some(body.into());
        Ok(was)
    }
}

/// The open programs and how they are flown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    pub graphs: Vec<Was>,
    pub pose: Option<Pose>,
    pub speed: Option<f64>,
    pub cap: Option<f64>,
    pub want: Option<f64>,
    /// The programs listed, not shown as a tree.
    pub list: bool,
    /// How the listed programs are ordered.
    pub sort: crate::choose::Sort,
    /// The hint line hidden.
    pub hints_off: bool,
    /// Programs opened shown as their text.
    pub as_text: bool,
    /// The chain of post effects ([`crate::chain`]).
    pub chain: crate::chain::Setting,
}

impl Kept {
    fn of(editor: &Editor) -> Kept {
        let shown = editor.shown().map(|o| o.id);
        let graphs = editor.graphs.iter().map(|o| Was { text: None, ..Was::of(o, Some(o.id) == shown) });
        Kept {
            graphs: graphs.filter(|w| w.path.is_some()).collect(),
            pose: editor.pose,
            speed: Some(editor.speed),
            cap: editor.cap,
            want: editor.want,
            list: editor.picker_list,
            sort: editor.picker_sort,
            hints_off: !editor.hints,
            as_text: editor.open_as_text,
            chain: editor.chain.clone(),
        }
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        if let Some(Pose { eye: [x, y, z], yaw, pitch }) = self.pose {
            out += &format!("pose {x} {y} {z} {yaw} {pitch}\n");
        }
        for (name, v) in [("speed", self.speed), ("cap", self.cap), ("want", self.want)] {
            if let Some(v) = v {
                out += &format!("{name} {v}\n");
            }
        }
        if self.list {
            out += "picker list\n";
        }
        if !self.sort.is_default() {
            out += &format!("picker-sort {} {}\n", self.sort.by.word(), if self.sort.down { "down" } else { "up" });
        }
        if self.hints_off {
            out += "hints off\n";
        }
        if self.as_text {
            out += "open-as-text on\n";
        }
        out += &crate::chain::lines(&self.chain);
        out + &self.graphs.iter().map(Was::lines).collect::<String>()
    }

    pub fn parse(text: &str) -> Result<Kept, String> {
        let mut k = Kept::default();
        let number = |w: &str| w.parse().ok().filter(|v: &f64| v.is_finite()).ok_or(format!("`{w}` is not a number"));
        let rate = |w: &str| number(w).and_then(|v| if v > 0.0 { Ok(Some(v)) } else { Err(format!("`{w}` is not above 0")) });
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            if let Some(was) = Was::start(line) {
                k.graphs.push(was);
                continue;
            }
            if let Some(was) = k.graphs.last_mut() {
                was.line(line)?;
                continue;
            }
            let words: Vec<&str> = line.split_whitespace().collect();
            if crate::chain::line(&mut k.chain, &words)? {
                continue;
            }
            match words.as_slice() {
                ["pose", x, y, z, yaw, pitch] => {
                    k.pose = Some(Pose { eye: [number(x)?, number(y)?, number(z)?], yaw: number(yaw)?, pitch: number(pitch)? });
                }
                ["speed", v] => k.speed = rate(v)?,
                ["cap", v] => k.cap = rate(v)?,
                ["want", v] => k.want = rate(v)?,
                ["picker", "list"] => k.list = true,
                ["picker-sort", by, dir @ ("up" | "down")] => {
                    let by = crate::choose::By::ALL.into_iter().find(|b| b.word() == *by).ok_or(format!("`{by}` is no order"))?;
                    k.sort = crate::choose::Sort { by, down: *dir == "down" };
                }
                ["hints", "off"] => k.hints_off = true,
                ["open-as-text", "on"] => k.as_text = true,
                _ => return Err(format!("`{line}` says nothing of a session")),
            }
        }
        Ok(k)
    }
}

/// Writes `text` whole or not at all.
fn write(path: &Path, text: &str) -> Result<(), String> {
    let said = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(said)?;
    }
    let new = path.with_extension("new");
    fs::write(&new, text).map_err(said)?;
    fs::rename(&new, path).map_err(said)
}

/// What editors that ended without closing left: drafts, each with its file; their directories,
/// each with its lock.
#[derive(Default)]
struct Left {
    drafts: Vec<(PathBuf, Was)>,
    dirs: Vec<(PathBuf, File)>,
}

/// The directory kept in, by one editor.
pub(crate) struct Store {
    dir: PathBuf,
    /// What each file holds.
    written: HashMap<&'static str, String>,
    looked: Option<Instant>,
    /// Its drafts' directory and the lock it holds, once it has one.
    drafts: Option<(PathBuf, File)>,
    /// The drafts written, each as of a change of its program.
    drafted: HashMap<u64, (u64, Was)>,
    /// What could not be written, said once.
    said: HashSet<String>,
    ended: bool,
}

impl Store {
    pub fn at(dir: PathBuf) -> Store {
        Store { dir, written: HashMap::new(), looked: None, drafts: None, drafted: HashMap::new(), said: HashSet::new(), ended: false }
    }

    /// What `file` holds, as `parse` reads it; one that does not read, said.
    fn read<T>(&self, editor: &mut Editor, file: &str, parse: impl Fn(&str) -> Result<T, String>) -> Option<T> {
        let path = self.dir.join(file);
        let text = match fs::read_to_string(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return None,
            text => text.map_err(|e| e.to_string()),
        };
        text.and_then(|t| parse(&t)).inspect_err(|e| editor.note("", Said::new(Kind::File, "", format!("{}: {e}; ignored", path.display())))).ok()
    }

    /// What editors that ended without closing left.
    fn left(&self, editor: &mut Editor) -> Left {
        let Left { mut drafts, mut dirs } = Left::default();
        for dir in fs::read_dir(self.dir.join(DRAFTS)).into_iter().flatten().flatten() {
            let Ok(lock) = File::open(dir.path().join(LOCK)) else { continue };
            if lock.try_lock().is_err() {
                continue;
            }
            let files = fs::read_dir(dir.path()).into_iter().flatten().flatten().map(|f| f.path());
            let mut files: Vec<PathBuf> = files.filter(|f| f.extension().is_some_and(|x| x == DRAFT)).collect();
            files.sort();
            for f in files {
                let read = fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| Was::parse_draft(&t));
                match read {
                    Ok(was) => drafts.push((f, was)),
                    Err(e) => editor.note("", Said::new(Kind::File, "", format!("{}: {e}; ignored", f.display()))),
                }
            }
            dirs.push((dir.path(), lock));
        }
        Left { drafts, dirs }
    }

    /// Gives `editor` what is kept: the programs at `paths` open, or those that were where none
    /// are named, and every program a draft was left of.
    pub(crate) fn restore(&mut self, editor: &mut Editor, paths: &[String]) {
        if let Some(s) = self.read(editor, SCALES, Scales::parse) {
            editor.scales = s;
        }
        if let Some(d) = self.read(editor, DOCKS, Docks::parse) {
            editor.docks = d;
        }
        if let Some(r) = self.read(editor, RECENT, |t| Ok(t.lines().map(PathBuf::from).collect())) {
            editor.recent = r;
        }
        if let Some(s) = self.read(editor, SECTIONS, read_sections) {
            editor.sections = s;
        }
        let kept = self.read(editor, SESSION, Kept::parse).unwrap_or_default();
        editor.speed = kept.speed.unwrap_or(editor.speed);
        (editor.cap, editor.want, editor.picker_list) = (kept.cap, kept.want, kept.list);
        editor.picker_sort = kept.sort;
        editor.hints = !kept.hints_off;
        editor.open_as_text = kept.as_text;
        editor.chain.clone_from(&kept.chain);
        let mut graphs = kept.graphs;
        if paths.is_empty() {
            editor.pose = kept.pose;
        } else {
            let was = |p: &String| {
                let known = graphs.iter().find(|w| w.path.as_ref().is_some_and(|q| same_file(q, Path::new(p))));
                Was { path: Some(p.into()), copy: false, shown: false, text: None, ..known.cloned().unwrap_or_default() }
            };
            graphs = paths.iter().map(was).collect();
        }
        let mut files: Vec<Option<PathBuf>> = vec![None; graphs.len()];
        let Left { drafts, dirs } = self.left(editor);
        for (file, draft) in drafts {
            let of = |w: &Was| w.text.is_none() && w.copy == draft.copy && matches!((&w.path, &draft.path), (Some(a), Some(b)) if same_file(a, b));
            match graphs.iter().position(of) {
                Some(i) => {
                    graphs[i] = Was { shown: graphs[i].shown, ..draft };
                    files[i] = Some(file);
                }
                None => {
                    graphs.push(draft);
                    files.push(Some(file));
                }
            }
        }
        let mut recovered = vec![];
        let mut shown = None;
        for (was, file) in graphs.iter().zip(&files) {
            match editor.reopen(was) {
                Ok(id) => {
                    if was.shown && shown.is_none() {
                        shown = Some(id);
                    }
                    if !paths.is_empty()
                        && let Some(p) = &was.path
                        && was.text.is_none()
                    {
                        editor.remember(p);
                    }
                    if let Some(file) = file {
                        recovered.push((id, file));
                    }
                }
                Err(e) => editor.say("", e),
            }
        }
        if let Some(id) = shown {
            editor.push(command::Command::Select(command::Which::Id(id)));
        }
        if !recovered.is_empty() {
            let name = |id: u64| editor.graphs.iter().find(|o| o.id == id).map(|o| o.name(&editor.graphs));
            let names: Vec<String> = recovered.iter().filter_map(|r| name(r.0)).collect();
            let said = format!("the editor did not end properly: unsaved edits of {} are open again", names.join(", "));
            editor.say("", said.clone());
            editor.notice = Some(said);
        }
        // Their drafts are this editor's now.
        let failed = self.draft(editor, true);
        if failed.is_empty() {
            recovered.iter().for_each(|r| drop(fs::remove_file(r.1)));
            for (dir, lock) in dirs {
                drop(lock);
                // One with drafts that did not open stays.
                let left = fs::read_dir(&dir).into_iter().flatten().flatten().any(|f| f.path().extension().is_some_and(|x| x == DRAFT));
                if !left {
                    let _ = fs::remove_dir_all(&dir);
                }
            }
        }
        failed.into_iter().for_each(|e| editor.say("", e));
    }

    /// The file of the draft of program `id`, in a directory of this editor's.
    fn draft_file(&mut self, id: u64) -> Result<PathBuf, String> {
        if self.drafts.is_none() {
            let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
            let dir = self.dir.join(DRAFTS).join(format!("{}-{now}", std::process::id()));
            let said = |e: std::io::Error| format!("{}: {e}", dir.display());
            fs::create_dir_all(&dir).map_err(said)?;
            let lock = File::create(dir.join(LOCK)).map_err(said)?;
            lock.lock().map_err(said)?;
            self.drafts = Some((dir, lock));
        }
        let dir = &self.drafts.as_ref().expect("made").0;
        Ok(dir.join(format!("{id}.{DRAFT}")))
    }

    /// Writes the drafts of the programs edited, and if `arranged` of those arranged anew; takes
    /// out those of programs with no unsaved edits. What could not be written.
    fn draft(&mut self, editor: &Editor, arranged: bool) -> Vec<String> {
        let mut failed = vec![];
        let shown = editor.shown().map(|o| o.id);
        for o in &editor.graphs {
            if !o.doc.dirty() {
                continue;
            }
            let now = Was::of(o, Some(o.id) == shown);
            let arrangement = |was: &Was| was.layout == now.layout && was.around == now.around && was.shown == (Some(o.id) == shown);
            let same = self.drafted.get(&o.id).is_some_and(|(version, was)| *version == o.doc.version() && (!arranged || arrangement(was)));
            if same {
                continue;
            }
            let was = now;
            let done = self.draft_file(o.id).and_then(|f| write(&f, &was.draft()));
            match done {
                Ok(()) => drop(self.drafted.insert(o.id, (o.doc.version(), was))),
                Err(e) => failed.push(e),
            }
        }
        let gone = |id: &u64| !editor.graphs.iter().any(|o| o.id == *id && o.doc.dirty());
        for id in self.drafted.keys().copied().filter(gone).collect::<Vec<_>>() {
            self.drafted.remove(&id);
            if let Ok(f) = self.draft_file(id) {
                let _ = fs::remove_file(f);
            }
        }
        failed
    }

    /// Keeps what changed; `now`: without waiting for the second to pass.
    pub fn keep(&mut self, editor: &mut Editor, now: bool) {
        if self.ended {
            return;
        }
        let now = now || self.looked.is_none_or(|t| t.elapsed() >= EVERY);
        let failed = self.draft(editor, now);
        if now {
            self.looked = Some(Instant::now());
            let recent = editor.recent.iter().map(|p| format!("{}\n", kept_as(p).display()));
            let all = [(SCALES, editor.scales.text()), (DOCKS, editor.docks.text()), (RECENT, recent.collect()), (SECTIONS, sections(&editor.sections)), (SESSION, Kept::of(editor).text())];
            for (file, text) in all {
                if self.written.get(file) == Some(&text) {
                    continue;
                }
                // Written on a thread; what is asked is taken as written: a write that fails is
                // refused once it failed, and asked again once what the file is to hold changes.
                let path = self.dir.join(file);
                self.written.insert(file, text.clone());
                editor.files.put(&path.clone(), Way::Aside, move || {
                    let done = write(&path, &text);
                    Box::new(move |_: &mut Editor| done) as Then
                });
            }
        }
        for e in failed {
            if self.said.insert(e.clone()) {
                editor.say("", e);
            }
        }
    }

    /// The editor closes: what is kept is written before it returns, and no draft stays.
    pub fn end(&mut self, editor: &mut Editor) {
        self.keep(editor, true);
        editor.finish_files();
        self.ended = true;
        if let Some((dir, lock)) = self.drafts.take() {
            drop(lock);
            let _ = fs::remove_dir_all(dir);
        }
    }
}
