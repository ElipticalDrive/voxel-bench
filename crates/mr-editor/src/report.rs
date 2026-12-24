//! An open graph's status as groups of rows: everything its running program reports and its
//! session knows, each name of a node or edge with the item it is.
use std::time::Duration;

use mr_core::{Asking, BuildWhen, Graph, Status, requested::Judgement};

use crate::{
    boundary::{Checked, percent},
    describe::{self, Described, Place},
    doc::Item,
    editor::Open,
    kept::{Disk, Keeps, size},
    session::{SEEN, swapped},
};

/// How a cell is to be seen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tone {
    #[default]
    Plain,
    Weak,
    Good,
    Bad,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub text: String,
    /// The item it names.
    pub item: Option<Item>,
    pub tone: Tone,
    /// What else there is to say of it.
    pub tip: String,
}

impl Cell {
    pub fn new(text: impl Into<String>) -> Cell {
        Cell { text: text.into(), ..Cell::default() }
    }

    pub(crate) fn weak(text: impl Into<String>) -> Cell {
        Cell { tone: Tone::Weak, ..Cell::new(text) }
    }

    pub(crate) fn bad(text: impl Into<String>) -> Cell {
        Cell { tone: Tone::Bad, ..Cell::new(text) }
    }

    /// The place `at` of `graph`, as the compiler and a program write it.
    pub fn at(graph: &Graph, at: &str) -> Cell {
        let item = describe::places(graph, at).into_iter().find_map(|p| match p {
            Place::Item(i, _) => Some(i),
            Place::Unit(_) => None,
        });
        Cell { item, ..Cell::new(at) }
    }
}

/// A column: its title (the unit in it) and whether numbers stand in it.
pub type Column = (&'static str, bool);

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub key: &'static str,
    pub title: &'static str,
    /// What there is to say of all of it, also when folded.
    pub summary: String,
    pub columns: &'static [Column],
    pub rows: Vec<Vec<Cell>>,
    /// Whether it is open where nothing is remembered of it.
    pub open: bool,
}

impl Group {
    fn new(key: &'static str, title: &'static str, columns: &'static [Column], rows: Vec<Vec<Cell>>) -> Group {
        Group { key, title, summary: rows.len().to_string(), columns, rows, open: true }
    }

    fn said(self, summary: impl Into<String>) -> Group {
        Group { summary: summary.into(), ..self }
    }

    fn folded(self) -> Group {
        Group { open: false, ..self }
    }
}

fn ms(seconds: f64) -> Cell {
    // The sum of no numbers is -0.
    Cell::new(format!("{:.2}", 1e3 * seconds + 0.0))
}

/// Several times of one kind.
fn several(seconds: &[f64]) -> Cell {
    Cell::new(seconds.iter().map(|s| ms(*s).text).collect::<Vec<_>>().join(" / "))
}

fn names(list: &[&str]) -> Cell {
    if list.is_empty() { Cell::weak("none") } else { Cell::new(list.join(", ")) }
}

fn judged(j: &Judgement) -> Vec<Cell> {
    vec![
        Cell::new(j.circumstance.to_string()),
        Cell { tip: format!("{} of {} periods got a frame", j.served, j.periods), ..Cell::new(format!("{:.1}", 100.0 * j.speed())) },
        several(&[j.late_median, j.late_worst]),
        several(&[j.interval_median, j.interval_spread, j.interval_range]),
        Cell::new(j.runs.to_string()),
    ]
}

/// The groups of `open`, in the order they are shown.
pub fn groups(open: &Open, library: &Described, disk: Option<&Disk>) -> Vec<Group> {
    let (graph, session) = (open.doc.graph(), &open.session);
    let mut out = vec![];

    let reasons = session.reasons().iter().map(|r| (&r.at, &r.reason));
    let failure = session.failure().map(|f| (&f.at, &f.reason));
    let rows: Vec<_> = reasons.chain(failure).map(|(at, why)| vec![Cell::at(graph, at), Cell::bad(why)]).collect();
    if !rows.is_empty() {
        out.push(Group::new("reasons", "what is wrong", &[("where", false), ("why", false)], rows));
    }

    let over = |seconds: u64| {
        let s = session.over(Duration::from_secs(seconds))?;
        let row = vec![Cell::new(format!("{seconds} s")), Cell::new(format!("{:.1}", s.fps)), ms(s.mean), ms(s.p99), ms(s.worst), Cell::new(s.frames.to_string())];
        Some((s, row))
    };
    let (second, seen) = (over(1), over(SEEN.as_secs()));
    let summary = second.as_ref().map_or("no frame is given now".to_string(), |(s, _)| format!("{:.1} frames per second, {:.2} ms each", s.fps, 1e3 * s.mean));
    let rows = second.into_iter().chain(seen).map(|s| s.1).collect();
    const FRAMES: &[Column] = &[("last", false), ("per s", true), ("mean, ms", true), ("99th %, ms", true), ("worst, ms", true), ("frames", true)];
    out.push(Group::new("frames", "frames", FRAMES, rows).said(summary));

    let (want, all) = session.judged();
    let summary = match want {
        None => "no rate is wanted (`want fps` in the toolbar)".to_string(),
        Some(w) if all.is_empty() => format!("{w} per second wanted; not judged yet"),
        Some(w) => format!("{w} per second wanted"),
    };
    const JUDGED: &[Column] =
        &[("circumstance", false), ("speed, %", true), ("late, ms (median / worst)", true), ("interval, ms (median / spread / range)", true), ("frames", true)];
    out.push(Group::new("judged", "against the rate wanted", JUDGED, all.iter().rev().map(judged).collect()).said(summary));

    if let Some(status) = session.status() {
        told(status, graph, library, &mut out);
    }
    out.extend(disk.map(kept));
    out.push(check(session.checked(), graph));
    out
}

/// What the program tells.
fn told(status: &Status, graph: &Graph, library: &Described, out: &mut Vec<Group>) {
    // Every field is named: one added is listed here or said not to be.
    let Status {
        made: _,
        invalid: _,
        failure: _,
        edges,
        made_from,
        builds,
        building,
        build_failures,
        swap_checks,
        features,
        placement,
        // Said with the check they set the reference for.
        stated: _,
        device_names,
        replaced,
        arrived,
        waits,
        ran,
        batches,
        // Shown on the canvas's boxes (the heat map) and in the Cost pane, not in the report.
        times: _,
        parts: _,
        shot: _,
        knobs_set: _,
        inputs: _,
        // Asked at a restart, not shown.
        state_inputs: _,
        // Said by the program (`Program::switching`); not shown yet.
        switching: _,
        asking,
        outputs: _,
        handles: _,
        joins,
        observed: _,
        relayed,
        dropped,
        cores_over,
    } = status;

    let counts: [(&str, u64, &str); 5] = [
        ("device waits", *waits as u64, "in the last frame"),
        ("functions run", ran.len() as u64, "in the last frame"),
        ("batches run", *batches as u64, "in the last frame"),
        ("bytes passed on by gates", *relayed, "by all gates of its process"),
        ("pieces dropped by gates", *dropped, "by all gates of its process"),
    ];
    let rows = counts.iter().map(|(what, n, of)| vec![Cell::new(*what), Cell::new(n.to_string()), Cell::weak(*of)]).collect();
    out.push(Group::new("counts", "counts", &[("what", false), ("count", true), ("of", false)], rows).said(format!("{waits} device wait{} per frame", if *waits == 1 { "" } else { "s" })));

    // The outputs computed: each program compiled for the outputs asked for, and how long it took.
    let Asking { computes, asked, waiting, switches, compiles, refused: unmade } = asking;
    let set_of = |n: &Option<Vec<String>>| n.as_ref().map_or("all".to_string(), |n| n.join(", "));
    let mut rows = vec![
        vec![Cell::new("computed"), Cell::new(set_of(computes))],
        vec![Cell::new("asked for"), Cell::new(set_of(asked))],
    ];
    for (k, took) in compiles.iter().enumerate() {
        rows.push(vec![Cell::new(format!("compile {}", k + 1)), Cell::new(format!("{:.3} s", took.as_secs_f64()))]);
    }
    for (set, why) in unmade {
        rows.push(vec![Cell::new(format!("not made for {}", set_of(set))), Cell::bad(why)]);
    }
    let under_way = if *waiting { ", one under way" } else { "" };
    let said = format!("{switches} taken over, {} compiled{under_way}", compiles.len());
    out.push(Group::new("computed", "outputs computed", &[("what", false), ("", false)], rows).said(said));

    if !arrived.is_empty() || !replaced.is_empty() {
        let mut sources: Vec<&String> = arrived.iter().chain(replaced).map(|s| &s.0).collect();
        sources.sort();
        sources.dedup();
        let of = |list: &[(String, u64)], name: &String| list.iter().find(|s| s.0 == *name).map_or(Cell::weak("-"), |s| Cell::new(s.1.to_string()));
        let rows = sources.iter().map(|s| vec![Cell::at(graph, s), of(arrived, s), of(replaced, s)]).collect();
        out.push(Group::new("async", "asynchronous values", &[("from", false), ("arrived", true), ("replaced", true)], rows));
    }

    let rows = device_names.iter().map(|d| vec![Cell::new(d)]).collect();
    let devices = Group::new("devices", "devices", &[("name", false)], rows);
    out.push(if device_names.is_empty() { devices.said("none with a name of its own") } else { devices });

    let placed = |(id, engines): &(String, Vec<String>)| {
        let node = graph.nodes.iter().find(|n| n.id == *id);
        let unit = node.map(|n| n.unit.clone().unwrap_or_else(|| "default".into()));
        let given = graph.inputs.iter().any(|i| i.name == *id);
        let component = node.map_or(Cell::weak(if given { "input" } else { "-" }), |n| Cell { tip: library.component(&n.component).map_or("", |c| c.doc).into(), ..Cell::new(&n.component) });
        vec![Cell::at(graph, id), component, unit.map_or(Cell::weak("-"), Cell::new), Cell::new(engines.join(", "))]
    };
    const PLACED: &[Column] = &[("node", false), ("component", false), ("unit", false), ("runs in", false)];
    let placed = Group::new("placement", "placement", PLACED, placement.iter().map(placed).collect());
    out.push(match cores_over {
        Some((owned, there)) => placed.said(format!("its units own {owned} cores together, and the machine has {there}: they share them")),
        None => placed,
    });

    let mut rows: Vec<Vec<Cell>> = vec![];
    for b in builds {
        let when = match b.when {
            BuildWhen::Compile => "at compilation",
            BuildWhen::Background => "in the background",
            BuildWhen::Knob => "for a knob",
        };
        let how = match &b.how {
            Ok(how) => Cell::new(how),
            Err(why) => Cell { tip: why.clone(), ..Cell::bad(format!("failed: {}", why.lines().next().unwrap_or(""))) },
        };
        let bytes = b.bytes.map_or(Cell::weak("-"), |n| Cell::new(size(n)));
        rows.push(vec![Cell::at(graph, &b.function), Cell::new(b.api), Cell::new(when), Cell::new(format!("{:.3}", b.seconds)), bytes, how]);
    }
    let failed = builds.iter().filter(|b| b.how.is_err()).count();
    let other = build_failures.iter().filter(|f| !builds.iter().any(|b| b.function == f.at && b.how.is_err()));
    for f in other.clone() {
        rows.push(vec![Cell::at(graph, &f.at), Cell::weak("-"), Cell::weak("-"), Cell::weak("-"), Cell::weak("-"), Cell::bad(format!("failed: {}", f.reason))]);
    }
    let failed = failed + other.count();
    let mut said = vec![(builds.len() - builds.iter().filter(|b| b.how.is_err()).count()).to_string()];
    if failed > 0 {
        said.push(format!("{failed} failed"));
    }
    // Those under way stand after those made.
    for f in building {
        rows.push(vec![Cell::at(graph, f), Cell::weak("-"), Cell::weak("-"), Cell::weak("-"), Cell::weak("-"), Cell::weak("under way")]);
    }
    if !building.is_empty() {
        said.push(format!("{} under way", building.len()));
    }
    const BUILDS: &[Column] = &[("function", false), ("API", false), ("when", false), ("seconds", true), ("size", true), ("how", false)];
    out.push(Group::new("builds", "builds", BUILDS, rows).said(said.join(", ")));

    let rows = swap_checks.iter().map(|c| {
        let tone = match &c.equal {
            Ok(share) if *share >= 1.0 => Tone::Good,
            _ => Tone::Bad,
        };
        vec![Cell::at(graph, &c.function), Cell { tone, ..Cell::new(swapped(c)) }]
    });
    out.push(Group::new("swaps", "swap checks", &[("function", false), ("how it compared", false)], rows.collect()));

    let rows = features
        .iter()
        .map(|f| vec![Cell::at(graph, &f.output), names(&f.supported), names(&f.left_out), names(&f.does_not_apply), names(&f.unsupported)]);
    const FEATURES: &[Column] = &[("output", false), ("supported", false), ("left out", false), ("does not apply", false), ("unsupported", false)];
    out.push(Group::new("features", "features", FEATURES, rows.collect()));

    if !joins.is_empty() {
        let rows = joins.iter().map(|j| {
            let members: Vec<String> = j.members.iter().map(|(m, from)| format!("{m} from {from}")).collect();
            vec![Cell::new(&j.name), Cell::new(&j.ty), Cell::new(members.join(", ")), Cell::new(j.readers.join(", "))]
        });
        const JOINS: &[Column] = &[("part", false), ("type", false), ("joins", false), ("read by", false)];
        out.push(Group::new("joins", "joining parts", JOINS, rows.collect()));
    }

    let rows = edges.iter().zip(made_from).map(|(e, of)| {
        let said = e.to_string();
        let how = said.strip_prefix(&e.edge).map_or(said.as_str(), |s| s.trim_start_matches(": "));
        vec![Cell { text: e.edge.clone(), ..Cell::at(graph, of) }, Cell::new(how)]
    });
    out.push(Group::new("edges", "edges", &[("edge", false), ("how it came out", false)], rows.collect()).folded());
}

/// The builds kept on disk.
fn kept(disk: &Disk) -> Group {
    let row = |(api, keeps): &(&'static str, Keeps)| match keeps {
        Keeps::None(why) => vec![Cell::new(*api), Cell::weak("-"), Cell::weak("-"), Cell::weak(format!("keeps none: {why}"))],
        Keeps::Builds { builds, bytes, at } => vec![Cell::new(*api), Cell::new(builds.to_string()), Cell::new(size(*bytes)), Cell::new(at)],
        Keeps::Unknown(why) => vec![Cell::new(*api), Cell::weak("-"), Cell::weak("-"), Cell::bad(why)],
    };
    let limit = match &disk.limit {
        Ok(limit) => format!("{} of at most {}", size(disk.bytes()), size(*limit)),
        Err(why) => format!("{}; {why}", size(disk.bytes())),
    };
    let rows = disk.apis.iter().map(row).collect();
    Group::new("kept", "builds kept on disk", &[("API", false), ("builds", true), ("size", true), ("where", false)], rows).said(limit)
}

/// The last check against the reference.
fn check(checked: Option<&Checked>, graph: &Graph) -> Group {
    const CHECK: &[Column] = &[("output", false), ("equal", true), ("of", true), ("share", true), ("difference", false), ("elements", true), ("largest, steps", true)];
    let mut rows = vec![];
    let summary = match checked {
        None => "not made".to_string(),
        Some(Checked::Done { outputs, kinds, cases, .. }) => {
            for (o, equal, total) in outputs {
                let share = Cell { tone: if *total == 0 { Tone::Weak } else if equal == total { Tone::Good } else { Tone::Bad }, ..Cell::new(percent(*equal, *total)) };
                let head = vec![Cell::at(graph, o), Cell::new(equal.to_string()), Cell::new(total.to_string()), share];
                let mine = kinds.iter().find(|k| k.0 == *o).map_or(&[][..], |k| &k.1);
                let none = [Cell::weak("none"), Cell::weak("-"), Cell::weak("-")];
                if mine.is_empty() {
                    rows.push(head.iter().cloned().chain(none).collect());
                }
                for (i, k) in mine.iter().enumerate() {
                    let largest = k.largest.map_or(Cell::weak("-"), |n| Cell::new(n.to_string()));
                    let of = [Cell::new(k.name), Cell::new(k.count.to_string()), largest];
                    let head = if i == 0 { head.clone() } else { vec![Cell::default(); head.len()] };
                    rows.push(head.into_iter().chain(of).collect());
                }
            }
            let cases = cases.iter().map(|c| format!("; corner case {c}"));
            checked.into_iter().map(Checked::to_string).chain(cases).collect()
        }
        Some(c) => c.to_string(),
    };
    Group::new("check", "check against the reference", CHECK, rows).said(summary)
}
