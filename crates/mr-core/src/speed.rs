//! The record of speed and the judgement "slower than recorded beyond noise".
//!
//! One entry is one measure taken: what was measured (the graph by its program's identity, the
//! knobs given, the inputs' sizes, the devices, the placement, the circumstance and, for a
//! build, which build it was and how it was made), under what (the machine, the commit, the
//! build options), the measure's name, the method's name, and its samples (or their summary:
//! median and quartiles, with how many there were). Entries are plain text, one line each,
//! tab-separated `NAME=VALUE` fields in any order; a field this build does not know is kept
//! as it was. An entry of a measure or method this build does not know, or one it cannot
//! read, is kept and passed over when judging: never dropped, never refused. The record is
//! machine-specific and not committed ([`dir`]).
//!
//! A measure is judged only against entries alike in everything measured, the machine and
//! the build options (never the commit): the latest entry recorded as new or faster, with the
//! entries judged the same after it, pooled; each entry is one run. The noise is the pool's
//! own spread, between runs as well as within them: the wider of the interquartile range of
//! the pooled samples and the range (largest less smallest) of the runs' medians; none for an
//! exact measure, as a build's size is. A median further above the pool's than the noise is
//! slower, further below is faster, else the same. An inexact measure with fewer runs pooled
//! than [`least_runs`] has no spread to judge by: unsettled, reported, and recorded into the
//! same pool. Slower is reported and never recorded over the old; new,
//! faster and the same are recorded when asked.
//!
//! Times come from the caller's clock ([`Clock`]), the wall's or a planted one; nothing here
//! reads the wall.
use std::fmt;
use std::path::{Path, PathBuf};

use crate::compile::{BuildCost, BuildWhen};
use crate::requested::{Clock, Pacer, paced};

/// A measure this build knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Measure {
    /// The measure's name, as entries record it.
    pub name: &'static str,
    /// The samples' unit.
    pub unit: &'static str,
    /// Whether every sample of the same thing is the same (no noise): any increase is slower.
    pub exact: bool,
}

/// The time a frame takes, seconds.
pub(crate) const FRAME_TIME: Measure = Measure { name: "frame time", unit: "s", exact: false };
/// The time a build takes, seconds.
pub(crate) const BUILD_TIME: Measure = Measure { name: "build time", unit: "s", exact: false };
/// The size of what a build made, bytes (the API says what: a library on disk, a shader's
/// source).
pub(crate) const BUILD_SIZE: Measure = Measure { name: "build size", unit: "bytes", exact: true };

/// Every measure this build knows; more is worse for each.
pub(crate) const MEASURES: &[Measure] = &[FRAME_TIME, BUILD_TIME, BUILD_SIZE];

/// Each frame timed on the caller's clock from its request to its end, after unmeasured
/// warm-up frames, paced.
pub(crate) const PER_FRAME: &str = "clock per frame, paced, after warm-up";
/// One build timed on the wall from its start to its end.
pub(crate) const PER_BUILD: &str = "wall clock per build";
/// The bytes a build made, as its API counts them.
pub(crate) const BUILT_BYTES: &str = "bytes as built";

/// Every method this build knows.
pub(crate) const METHODS: &[&str] = &[PER_FRAME, PER_BUILD, BUILT_BYTES];

/// The environment setting naming the record's directory.
pub(crate) const DIR_SETTING: &str = "MR_PERF_RECORDS";
/// The record's directory unless [`DIR_SETTING`] names another, from the repository's root.
pub(crate) const DIR: &str = "records/perf";
/// The record's file in its directory.
pub(crate) const FILE: &str = "speed.txt";
/// The environment setting giving the fewest runs a pool of an inexact measure needs to be
/// judged by.
pub(crate) const LEAST_SETTING: &str = "MR_SPEED_LEAST_RUNS";
/// The fewest runs a pool needs unless [`LEAST_SETTING`] says otherwise.
pub(crate) const LEAST_DEFAULT: usize = 3;

/// The record's directory: [`DIR_SETTING`], else [`DIR`].
pub fn dir() -> PathBuf {
    std::env::var_os(DIR_SETTING).map_or(PathBuf::from(DIR), PathBuf::from)
}

/// The record's file.
pub fn path() -> PathBuf {
    dir().join(FILE)
}

/// The fewest runs a pool of an inexact measure needs to be judged by: [`LEAST_SETTING`],
/// else [`LEAST_DEFAULT`].
pub fn least_runs() -> Result<usize, String> {
    match std::env::var(LEAST_SETTING) {
        Ok(v) => v.parse::<usize>().ok().filter(|n| *n >= 1).ok_or(format!("{LEAST_SETTING}={v}: not a count of at least 1")),
        Err(_) => Ok(LEAST_DEFAULT),
    }
}

/// A text's identity: FNV-1a over its bytes, 16 hex digits (the same on every machine and
/// toolchain).
pub fn identity(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// The machine's name as an entry says it: its host name and processor model, where the
/// system says them.
pub fn machine() -> String {
    let host = std::fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .map_or("unknown host".into(), |h| h.trim().to_string());
    let cpu = std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|c| c.lines().find_map(|l| l.strip_prefix("model name").and_then(|r| r.split_once(':')).map(|(_, m)| m.trim().to_string())))
        .or_else(|| std::env::var("PROCESSOR_IDENTIFIER").ok());
    match cpu {
        Some(cpu) => format!("{host}, {cpu}"),
        None => host,
    }
}

/// What was measured. Alike in all of these (and the machine and build options) is like
/// with like.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct What {
    /// The identity ([`identity`]) of the program building the graph.
    pub graph: String,
    /// The graph's name as given (shown; not compared: the identity is).
    pub name: String,
    /// The knobs, fields and settings given, as said.
    pub knobs: String,
    /// The frame sizes measured at, as said.
    pub sizes: String,
    /// The devices of the run, as said.
    pub devices: String,
    /// Where the nodes ran, as said.
    pub placement: String,
    /// What the caller measured in (a view or a path through views).
    pub circumstance: String,
    /// For a build: which (`node.function (API, when)`) and how it was made; empty for a frame.
    pub build: String,
}

/// Under what it was measured.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Under {
    /// The machine's name.
    pub machine: String,
    /// Shown; never compared.
    pub commit: String,
    /// The build options: compared.
    pub options: String,
}

/// Samples, or their summary.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// The samples themselves, one per run's measurement.
    Samples(Vec<f64>),
    /// Only their summary.
    Summary(Summary),
}

/// A median with its quartiles and how many samples were summed up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    /// The median.
    pub median: f64,
    /// The lower quartile.
    pub low: f64,
    /// The upper quartile.
    pub high: f64,
    /// How many samples.
    pub n: usize,
}

impl Summary {
    /// Of `samples` (none: `None`), quartiles by linear interpolation between ranks.
    pub fn of(samples: &[f64]) -> Option<Summary> {
        if samples.is_empty() {
            return None;
        }
        let mut s = samples.to_vec();
        s.sort_by(f64::total_cmp);
        let at = |q: f64| {
            let r = q * (s.len() - 1) as f64;
            let (i, f) = (r.floor() as usize, r.fract());
            s[i] + (s[(i + 1).min(s.len() - 1)] - s[i]) * f
        };
        Some(Summary { median: at(0.5), low: at(0.25), high: at(0.75), n: s.len() })
    }

    /// The spread: the interquartile range.
    pub fn spread(&self) -> f64 {
        self.high - self.low
    }
}

impl Value {
    /// The summary of the samples, or the summary held; `None` where there are no samples.
    pub fn summary(&self) -> Option<Summary> {
        match self {
            Value::Samples(s) => Summary::of(s),
            Value::Summary(s) => Some(*s),
        }
    }
}

/// How an entry was judged when it was recorded: the pool a later one is judged against
/// begins at the last entry recorded as new or faster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recorded {
    /// Nothing alike was recorded: new.
    New,
    /// Faster than the pool it was judged against.
    Faster,
    /// The same as that pool, within noise.
    Same,
}

/// One measure taken.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// What was measured.
    pub what: What,
    /// Under what it was measured.
    pub under: Under,
    /// The measure's name ([`Measure::name`]).
    pub measure: String,
    /// The method, one of [`METHODS`]: how the samples were taken.
    pub method: String,
    /// The samples or their summary.
    pub value: Value,
    /// How it was judged when recorded (`None`: not said; taken as new).
    pub recorded: Option<Recorded>,
    /// Fields this build does not know, kept as they were.
    pub other: Vec<(String, String)>,
}

/// A field's value with tabs, line ends and backslashes escaped.
fn escape(v: &str) -> String {
    v.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}

fn unescape(v: &str) -> String {
    let mut out = String::new();
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

fn numbers(s: &str) -> Result<Vec<f64>, String> {
    s.split(',').map(|n| n.trim().parse::<f64>().map_err(|_| format!("`{n}` is not a number"))).collect()
}

impl Entry {
    /// The entry's measure, if this build knows it.
    fn known_measure(&self) -> Option<Measure> {
        MEASURES.iter().copied().find(|m| m.name == self.measure)
    }

    /// Whether this build knows the entry's measure and method.
    pub fn known(&self) -> bool {
        self.known_measure().is_some() && METHODS.contains(&self.method.as_str())
    }

    /// Whether `self` and `other` measure the same thing alike: everything measured, the
    /// machine, the build options, the measure and the method (not the commit, not the name).
    pub(crate) fn alike(&self, other: &Entry) -> bool {
        let (a, b) = (&self.what, &other.what);
        (&a.graph, &a.knobs, &a.sizes, &a.devices, &a.placement, &a.circumstance, &a.build)
            == (&b.graph, &b.knobs, &b.sizes, &b.devices, &b.placement, &b.circumstance, &b.build)
            && self.under.machine == other.under.machine
            && self.under.options == other.under.options
            && self.measure == other.measure
            && self.method == other.method
    }

    /// The entry as a line (no line end).
    pub fn line(&self) -> String {
        let w = &self.what;
        let u = &self.under;
        let value = match &self.value {
            Value::Samples(s) => ("samples", s.iter().map(|x| format!("{x:e}")).collect::<Vec<_>>().join(",")),
            Value::Summary(s) => ("summary", format!("{:e},{:e},{:e},{}", s.median, s.low, s.high, s.n)),
        };
        let mut fields: Vec<(&str, String)> = vec![
            ("measure", self.measure.clone()),
            ("method", self.method.clone()),
            ("graph", w.graph.clone()),
            ("name", w.name.clone()),
            ("knobs", w.knobs.clone()),
            ("sizes", w.sizes.clone()),
            ("devices", w.devices.clone()),
            ("placement", w.placement.clone()),
            ("circumstance", w.circumstance.clone()),
            ("build", w.build.clone()),
            ("machine", u.machine.clone()),
            ("commit", u.commit.clone()),
            ("options", u.options.clone()),
        ];
        if let Some(r) = self.recorded {
            fields.push(("recorded", match r {
                Recorded::New => "new",
                Recorded::Faster => "faster",
                Recorded::Same => "same",
            }
            .into()));
        }
        fields.push((value.0, value.1));
        let mut parts: Vec<String> = fields.into_iter().map(|(k, v)| format!("{k}={}", escape(&v))).collect();
        parts.extend(self.other.iter().map(|(k, v)| format!("{}={}", escape(k), escape(v))));
        parts.join("\t")
    }

    /// Reads an entry from its line; refused (and then kept as text by [`Record`]) when a
    /// field it needs is missing or unreadable.
    pub fn parse(line: &str) -> Result<Entry, String> {
        let mut e = Entry {
            what: What::default(),
            under: Under::default(),
            measure: String::new(),
            method: String::new(),
            value: Value::Samples(vec![]),
            recorded: None,
            other: vec![],
        };
        let (mut measure, mut method, mut value) = (false, false, false);
        for f in line.split('\t') {
            let (k, v) = f.split_once('=').ok_or(format!("a field without `=`: {f}"))?;
            let v = unescape(v);
            let w = &mut e.what;
            match k {
                "measure" => (e.measure, measure) = (v, true),
                "method" => (e.method, method) = (v, true),
                "graph" => w.graph = v,
                "name" => w.name = v,
                "knobs" => w.knobs = v,
                "sizes" => w.sizes = v,
                "devices" => w.devices = v,
                "placement" => w.placement = v,
                "circumstance" => w.circumstance = v,
                "build" => w.build = v,
                "machine" => e.under.machine = v,
                "commit" => e.under.commit = v,
                "options" => e.under.options = v,
                "recorded" => {
                    e.recorded = Some(match v.as_str() {
                        "new" => Recorded::New,
                        "faster" => Recorded::Faster,
                        "same" => Recorded::Same,
                        _ => return Err(format!("recorded={v}: not new, faster or same")),
                    })
                }
                "samples" => (e.value, value) = (Value::Samples(numbers(&v)?), true),
                "summary" => {
                    let n = numbers(&v)?;
                    let [median, low, high, count] = n[..] else { return Err(format!("summary={v}: not MEDIAN,LOW,HIGH,N")) };
                    (e.value, value) = (Value::Summary(Summary { median, low, high, n: count as usize }), true);
                }
                _ => e.other.push((unescape(k), v)),
            }
        }
        match (measure, method, value) {
            (true, true, true) => Ok(e),
            _ => Err("no measure, method and samples or summary".into()),
        }
    }
}

/// The record: every line read, in order, each kept as it was; those read as entries also
/// parsed.
#[derive(Clone, Debug, Default)]
pub struct Record {
    lines: Vec<(String, Option<Entry>)>,
}

impl Record {
    /// The record in `text`, line by line; a line that is no entry is kept as it is.
    pub fn parse(text: &str) -> Record {
        let lines = text
            .lines()
            .map(|l| {
                let entry = (!l.trim().is_empty() && !l.starts_with('#')).then(|| Entry::parse(l).ok()).flatten();
                (l.to_string(), entry)
            })
            .collect();
        Record { lines }
    }

    /// The record at `path`; none there is an empty record.
    pub fn load(path: &Path) -> Result<Record, String> {
        match std::fs::read_to_string(path) {
            Ok(t) => Ok(Record::parse(&t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Record::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Every line, as read or appended.
    pub fn text(&self) -> String {
        self.lines.iter().map(|(l, _)| format!("{l}\n")).collect()
    }

    /// Writes the record to `path`, making its directory.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        std::fs::write(path, self.text()).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Every entry read or appended (lines not read as entries left out).
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.lines.iter().filter_map(|(_, e)| e.as_ref())
    }

    /// How many lines it holds, entries or not.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Whether it holds no lines.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Appends `entry`.
    pub fn push(&mut self, entry: Entry) {
        self.lines.push((entry.line(), Some(entry)));
    }

    /// The pool `now` is judged against: the alike entries of a known measure and method from
    /// the last recorded as new or faster on.
    fn pool(&self, now: &Entry) -> Vec<&Entry> {
        let alike: Vec<&Entry> = self.entries().filter(|e| e.known() && e.alike(now)).collect();
        let start = alike.iter().rposition(|e| e.recorded != Some(Recorded::Same)).unwrap_or(0);
        alike[start..].to_vec()
    }

    /// Judges `now` against the record (see the module); `least` the fewest runs a pool of an
    /// inexact measure needs.
    pub fn judge(&self, now: Entry, least: usize) -> Judged {
        let summary = now.value.summary();
        let Some(measure) = now.known_measure().filter(|_| now.known()) else {
            return Judged { verdict: Verdict::NoRecord("a measure or method this build does not know".into()), was: None, noise: 0.0, now, summary };
        };
        let Some(s) = summary else {
            return Judged { verdict: Verdict::NoRecord("no samples taken".into()), was: None, noise: 0.0, now, summary };
        };
        let pool = self.pool(&now);
        if pool.is_empty() {
            return Judged { verdict: Verdict::New, was: None, noise: 0.0, now, summary };
        }
        let samples: Option<Vec<f64>> = pool
            .iter()
            .map(|e| match &e.value {
                Value::Samples(s) => Some(s.clone()),
                Value::Summary(_) => None,
            })
            .collect::<Option<Vec<_>>>()
            .map(|v| v.concat());
        let was = match samples {
            Some(all) => Summary::of(&all),
            // Summaries cannot be pooled: the latest stands for the pool.
            None => pool.last().and_then(|e| e.value.summary()),
        };
        let Some(was) = was else {
            return Judged { verdict: Verdict::NoRecord("the record holds no samples".into()), was: None, noise: 0.0, now, summary };
        };
        if !measure.exact && pool.len() < least {
            let why = format!("{} runs recorded, {least} needed for a spread", pool.len());
            return Judged { verdict: Verdict::Unsettled(why), was: Some(was), noise: 0.0, now, summary };
        }
        let medians: Vec<f64> = pool.iter().filter_map(|e| e.value.summary()).map(|s| s.median).collect();
        let between = medians.iter().copied().fold(f64::NEG_INFINITY, f64::max) - medians.iter().copied().fold(f64::INFINITY, f64::min);
        let noise = if measure.exact { 0.0 } else { was.spread().max(between) };
        let d = s.median - was.median;
        let verdict = if d > noise {
            Verdict::Slower
        } else if -d > noise {
            Verdict::Faster
        } else {
            Verdict::Same
        };
        Judged { verdict, was: Some(was), noise, now, summary }
    }

    /// Records each judged entry that is not slower nor of an unknown measure or method; gives
    /// how many were recorded.
    pub fn take(&mut self, judged: &[Judged]) -> usize {
        let mut n = 0;
        for j in judged {
            let recorded = match &j.verdict {
                Verdict::New => Recorded::New,
                Verdict::Faster => Recorded::Faster,
                Verdict::Same | Verdict::Unsettled(_) => Recorded::Same,
                Verdict::Slower | Verdict::NoRecord(_) => continue,
            };
            self.push(Entry { recorded: Some(recorded), ..j.now.clone() });
            n += 1;
        }
        n
    }
}

/// A measure judged against the record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Nothing alike recorded.
    New,
    /// Not judged: why.
    NoRecord(String),
    /// Too few runs recorded for a spread: why.
    Unsettled(String),
    /// The median is above the pool's by more than the noise.
    Slower,
    /// Within the noise of the pool's median.
    Same,
    /// Below the pool's median by more than the noise.
    Faster,
}

/// A measure judged: the entry taken now, its summary, the record's pool summed up and the
/// noise.
#[derive(Clone, Debug, PartialEq)]
pub struct Judged {
    /// The entry taken now.
    pub now: Entry,
    /// The summary of its value.
    pub summary: Option<Summary>,
    /// The summary of the pool it was judged against.
    pub was: Option<Summary>,
    /// The spread the judgement allowed, in the measure's unit; 0 for an exact measure.
    pub noise: f64,
    /// What it was found to be.
    pub verdict: Verdict,
}

/// A value in its unit, said.
fn said(v: f64, unit: &str) -> String {
    match unit {
        "s" => format!("{:.3} ms", v * 1e3),
        "bytes" => format!("{v:.0} bytes"),
        u => format!("{v} {u}"),
    }
}

impl fmt::Display for Judged {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let unit = self.now.known_measure().map_or("", |m| m.unit);
        let e = &self.now;
        let mut what = format!("{} ({}): {} ({})", e.what.name, e.what.circumstance, e.measure, e.method);
        if !e.what.build.is_empty() {
            what = format!("{} ({}): {} of {} ({})", e.what.name, e.what.circumstance, e.measure, e.what.build, e.method);
        }
        let now = self.summary.map_or("-".into(), |s| format!("median {} of {}", said(s.median, unit), s.n));
        let was = self.was.map_or("-".into(), |s| format!("median {} of {}", said(s.median, unit), s.n));
        let noise = said(self.noise, unit);
        match &self.verdict {
            Verdict::New => write!(f, "{what}: no record; now {now}"),
            Verdict::NoRecord(why) => write!(f, "{what}: no record ({why}); now {now}"),
            Verdict::Unsettled(why) => write!(f, "{what}: no record to judge by ({why}); recorded {was}; now {now}"),
            Verdict::Slower => write!(f, "{what}: slower: now {now}, recorded {was}, noise {noise}"),
            Verdict::Same => write!(f, "{what}: same: now {now}, recorded {was}, noise {noise}"),
            Verdict::Faster => write!(f, "{what}: faster: now {now}, recorded {was}, noise {noise}"),
        }
    }
}

/// Times `frames` frames paced by `pacer` on `clock`, after `warm` unmeasured ones: each
/// frame's time from its request to its end on the clock, seconds.
pub fn timed<C: Clock>(
    pacer: &mut Pacer,
    clock: &mut C,
    warm: usize,
    frames: usize,
    mut frame: impl FnMut() -> Result<(), String>,
) -> Result<Vec<f64>, String> {
    for _ in 0..warm {
        frame()?;
    }
    let mut times = vec![];
    paced(pacer, clock, frames, |c: &mut C| {
        let t = c.now();
        frame()?;
        times.push(c.now() - t);
        Ok(())
    })?;
    Ok(times)
}

/// An entry of `measure` by `method` of `samples` measured as `what` under `under`.
pub(crate) fn entry(what: &What, under: &Under, measure: Measure, method: &str, samples: Vec<f64>) -> Entry {
    Entry {
        what: what.clone(),
        under: under.clone(),
        measure: measure.name.into(),
        method: method.into(),
        value: Value::Samples(samples),
        recorded: None,
        other: vec![],
    }
}

/// The entries of a run measured as `what` (its `build` field unused) under `under`: its frame
/// times, and each build's time and, where its API says, size. A build's entries name it
/// (`node.function (API, when): how`, how without the file named) as part of what was
/// measured; failed builds are left out.
pub fn entries(what: &What, under: &Under, times: &[f64], builds: &[BuildCost]) -> Vec<Entry> {
    let mut out = vec![entry(what, under, FRAME_TIME, PER_FRAME, times.to_vec())];
    for b in builds {
        let Ok(how) = &b.how else { continue };
        let how = how.split(" (").next().unwrap_or(how);
        let when = match b.when {
            BuildWhen::Compile => "at compilation",
            BuildWhen::Background => "in the background",
            BuildWhen::Knob => "for a knob change",
        };
        let what = What { build: format!("{} ({}, {when}): {how}", b.function, b.api), ..what.clone() };
        out.push(entry(&what, under, BUILD_TIME, PER_BUILD, vec![b.seconds]));
        if let Some(bytes) = b.bytes {
            out.push(entry(&what, under, BUILD_SIZE, BUILT_BYTES, vec![bytes as f64]));
        }
    }
    out
}
