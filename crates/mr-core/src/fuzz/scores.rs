//! The distributions of the scores fuzzed: per key of the guard ([`crate::guard::key`]), output
//! and measure, the seeds counted and how often each score occurred, as plain text in
//! [`FUZZ_SCORES`], a file per component (`COMPONENT.txt`, its `next` line and its keys alone,
//! written only for the components a run asked). Two measures are taken now: `equal` (the share of elements equal, as the
//! guard records it) and, per kind of difference, `kind NAME` (the seeds at which it occurred).
//! A measure this code does not know is kept as it stands.
//!
//! The text: `next`, a component and the next seed to fuzz it at, tab-separated; a line of a
//! key (written with what fed it last, [`crate::guard::with_fed`]); under it, one tab in, `OUTPUT  MEASURE  SEEDS` (`4-9,12`); under that, two tabs in,
//! `EQUAL/TOTAL  HOW OFTEN` per score, worst first; `#` starting a comment.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::Set;

/// Where the distributions live, from the repository's root: a directory holding a file per
/// component.
pub const FUZZ_SCORES: &str = "records/fuzz-scores";

/// The measure of a score: the share of elements equal.
pub const EQUAL: &str = "equal";

/// The measure of a kind of difference: the seeds at which it occurred.
pub fn kind(name: &str) -> String {
    format!("kind {name}")
}

/// A share: `equal` of `total`, ordered by its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Share {
    /// The elements equal to the reference's.
    pub equal: usize,
    /// The elements compared.
    pub total: usize,
}

impl Share {
    /// The fraction of equal elements, `equal / total`; `total` must not be 0.
    pub fn value(&self) -> f64 {
        self.equal as f64 / self.total as f64
    }
}

impl Ord for Share {
    fn cmp(&self, o: &Share) -> std::cmp::Ordering {
        (self.equal as u128 * o.total as u128).cmp(&(o.equal as u128 * self.total as u128)).then(self.total.cmp(&o.total))
    }
}

impl PartialOrd for Share {
    fn partial_cmp(&self, o: &Share) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}

/// One measure's distribution: the seeds counted, and how often each score occurred.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Measure {
    /// The seeds counted.
    pub seeds: BTreeSet<u32>,
    /// How often each score occurred.
    pub scores: BTreeMap<Share, u64>,
}

impl Measure {
    /// Every score, worst first.
    pub fn values(&self) -> Vec<f64> {
        self.scores.iter().flat_map(|(s, n)| std::iter::repeat_n(s.value(), *n as usize)).collect()
    }
}

/// The measures of a key: per output, per measure.
pub type Measures = BTreeMap<(String, String), Measure>;

/// The quantile `q` of `sorted` values (between two of them, in proportion).
pub fn quantile(sorted: &[f64], q: f64) -> f64 {
    let at = q * (sorted.len() - 1) as f64;
    let (low, high) = (sorted[at.floor() as usize], sorted[at.ceil() as usize]);
    low + (high - low) * at.fract()
}

/// Sorted values said: how many, the median, the range from the 5th to the 95th percentile.
pub fn summary(sorted: &[f64]) -> String {
    if sorted.is_empty() {
        return "no scores".into();
    }
    let at = |q| 100.0 * quantile(sorted, q);
    format!("{} scores, median {:.3} %, 5th-95th percentile {:.3}-{:.3} %", sorted.len(), at(0.5), at(0.05), at(0.95))
}

/// Seeds as ranges (`4-9,12`).
pub fn ranges(seeds: &BTreeSet<u32>) -> String {
    let mut r: Vec<(u32, u32)> = vec![];
    for &s in seeds {
        match r.last_mut() {
            Some((_, b)) if *b + 1 == s => *b = s,
            _ => r.push((s, s)),
        }
    }
    r.iter().map(|(a, b)| if a == b { a.to_string() } else { format!("{a}-{b}") }).collect::<Vec<_>>().join(",")
}

/// Reads seeds from ranges.
pub fn seeds(text: &str) -> Result<BTreeSet<u32>, String> {
    let mut all = BTreeSet::new();
    for r in text.split(',').filter(|r| !r.is_empty()) {
        let (a, b) = r.split_once('-').unwrap_or((r, r));
        let number = |s: &str| s.parse::<u32>().map_err(|_| format!("`{r}` is no range of seeds"));
        all.extend(number(a)?..=number(b)?);
    }
    Ok(all)
}

/// How many rows a histogram has at most: a row per score when they are no more.
const ROWS: usize = 20;

/// How wide its longest bar is.
const BAR: u64 = 50;

/// The frequencies of `m` as a text histogram: a row per score, or, when there are many, per
/// equal part of their range.
pub fn histogram(m: &Measure) -> String {
    let mut rows: Vec<(String, u64)> = vec![];
    if m.scores.len() <= ROWS {
        rows.extend(m.scores.iter().map(|(s, n)| (format!("{:.3} % ({}/{})", 100.0 * s.value(), s.equal, s.total), *n)));
    } else {
        let values = m.values();
        let (low, high) = (values[0], values[values.len() - 1]);
        let part = (high - low) / ROWS as f64;
        let bound = |i: usize| 100.0 * (low + part * i as f64);
        rows.extend((0..ROWS).map(|i| (format!("{:.3}-{:.3} %", bound(i), bound(i + 1)), 0)));
        for v in values {
            rows[(((v - low) / part) as usize).min(ROWS - 1)].1 += 1;
        }
    }
    let wide = rows.iter().map(|r| r.0.len()).max().unwrap_or(0);
    let most = rows.iter().map(|r| r.1).max().unwrap_or(1).max(1);
    rows.iter().map(|(l, n)| format!("    {l:>wide$} {n:>6} {}\n", "#".repeat((n * BAR).div_ceil(most) as usize))).collect()
}

/// Counts output `o` at `seed` into `measures` (once per seed; nothing compared is no score).
fn count(measures: &mut Measures, seed: u32, o: &crate::guard::Output) {
    if o.total == 0 {
        return;
    }
    let equal = measures.entry((o.name.clone(), EQUAL.into())).or_default();
    if !equal.seeds.insert(seed) {
        return;
    }
    *equal.scores.entry(Share { equal: o.equal, total: o.total }).or_default() += 1;
    for k in &o.kinds {
        measures.entry((o.name.clone(), kind(&k.name))).or_default().seeds.insert(seed);
    }
}

/// The record: per component the next seed to fuzz it at, and per key its measures.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Distributions {
    /// Per component, the next seed to fuzz it at.
    pub next: BTreeMap<String, u32>,
    /// Per key, its measures (by output and measure's name).
    pub keys: BTreeMap<String, Measures>,
    /// Per key, what fed its check when last counted.
    pub fed: BTreeMap<String, String>,
}

impl Distributions {
    /// The measure `measure` of `output` of `key`.
    pub fn measure(&self, key: &str, output: &str, measure: &str) -> Option<&Measure> {
        self.keys.get(key)?.get(&(output.to_string(), measure.to_string()))
    }

    /// The outputs of `key` with their shares equal.
    pub fn outputs(&self, key: &str) -> Vec<(&str, &Measure)> {
        self.keys.get(key).into_iter().flatten().filter(|((_, m), _)| m == EQUAL).map(|((o, _), m)| (o.as_str(), m)).collect()
    }

    /// Counts the scores of `set`, each key's at each seed once (nothing compared is no score).
    pub fn take(&mut self, set: &Set) {
        for (key, fuzzed) in set {
            if let Some(f) = &fuzzed.fed {
                self.fed.insert(key.clone(), f.clone());
            }
            let measures = self.keys.entry(key.clone()).or_default();
            for (seed, outputs) in &fuzzed.scores {
                for o in outputs {
                    count(measures, *seed, o);
                }
            }
        }
        self.keys.retain(|_, m| !m.is_empty());
    }

    /// Replaces what is recorded of `output` of `key` (its every measure) by the scores of
    /// `fuzzed` at the seeds not in `skip`.
    pub fn replace(&mut self, key: &str, output: &str, fuzzed: &super::Fuzzed, skip: &BTreeSet<u32>) {
        let measures = self.keys.entry(key.to_string()).or_default();
        measures.retain(|(o, _), _| o != output);
        for (seed, outputs) in fuzzed.scores.iter().filter(|s| !skip.contains(&s.0)) {
            for o in outputs.iter().filter(|o| o.name == output) {
                count(measures, *seed, o);
            }
        }
        self.keys.retain(|_, m| !m.is_empty());
    }

    /// Reads the record from its text.
    pub fn parse(text: &str) -> Result<Distributions, String> {
        let mut d = Distributions::default();
        let (mut key, mut measure): (Option<String>, Option<(String, String)>) = (None, None);
        for (n, l) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#')) {
            let bad = |what: &str| format!("line {}: {what}: {l}", n + 1);
            match l.split('\t').collect::<Vec<_>>().as_slice() {
                ["next", component, seed] => {
                    d.next.insert(component.to_string(), seed.parse().map_err(|_| bad("not a seed"))?);
                }
                ["", "", share, count] => {
                    let (Some(k), Some(m)) = (&key, &measure) else { return Err(bad("a score of no measure")) };
                    let (equal, total) = share.split_once('/').ok_or_else(|| bad("no EQUAL/TOTAL"))?;
                    let number = |s: &str| s.parse::<usize>().map_err(|_| bad("not a number"));
                    let share = Share { equal: number(equal)?, total: number(total)? };
                    if share.total == 0 {
                        return Err(bad("a share of nothing"));
                    }
                    let count = count.parse().map_err(|_| bad("not a number"))?;
                    d.keys.get_mut(k).and_then(|x| x.get_mut(m)).expect("made by its line").scores.insert(share, count);
                }
                ["", output, name, counted] => {
                    let Some(k) = &key else { return Err(bad("a measure of no key")) };
                    let m = (output.to_string(), name.to_string());
                    let seeds = seeds(counted).map_err(|e| bad(&e))?;
                    d.keys.entry(k.clone()).or_default().insert(m.clone(), Measure { seeds, scores: BTreeMap::new() });
                    measure = Some(m);
                }
                [written] => {
                    let (k, fed) = crate::guard::split_fed(written);
                    if let Some(fed) = fed {
                        d.fed.insert(k.clone(), fed);
                    }
                    (key, measure) = (Some(k), None);
                }
                _ => return Err(bad("no line of this record")),
            }
        }
        for (k, measures) in &d.keys {
            for ((o, _), m) in measures.iter().filter(|((_, name), _)| name == EQUAL) {
                if m.scores.values().sum::<u64>() != m.seeds.len() as u64 {
                    return Err(format!("{k}: {o}: not as many scores as seeds"));
                }
            }
        }
        Ok(d)
    }

    /// Reads the record at `path`: a file, or a directory whose `.txt` files are merged (each
    /// holding one component's); none there is an empty record.
    pub fn load(path: &Path) -> Result<Distributions, String> {
        let at = |e: std::io::Error| format!("{}: {e}", path.display());
        if !path.is_dir() {
            return match std::fs::read_to_string(path) {
                Ok(text) => Distributions::parse(&text).map_err(|e| format!("{}: {e}", path.display())),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Distributions::default()),
                Err(e) => Err(at(e)),
            };
        }
        let mut d = Distributions::default();
        for file in crate::guard::files(path)? {
            let text = std::fs::read_to_string(&file).map_err(at)?;
            let own = Distributions::parse(&text).map_err(|e| format!("{}: {e}", file.display()))?;
            let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            let other = own.components().into_iter().find(|c| c != stem);
            if let Some(c) = other {
                return Err(format!("{}: a line of another component: {c}", file.display()));
            }
            d.next.extend(own.next);
            d.keys.extend(own.keys);
            d.fed.extend(own.fed);
        }
        Ok(d)
    }

    /// The components it holds anything of.
    pub fn components(&self) -> BTreeSet<String> {
        let keys = self.keys.keys().map(|k| crate::guard::component_of(k).to_string());
        self.next.keys().cloned().chain(keys).collect()
    }

    /// What it holds of `component` alone.
    pub fn of(&self, component: &str) -> Distributions {
        let mine = |k: &String| crate::guard::component_of(k) == component;
        Distributions {
            next: self.next.iter().filter(|(c, _)| *c == component).map(|(c, n)| (c.clone(), *n)).collect(),
            keys: self.keys.iter().filter(|(k, _)| mine(k)).map(|(k, m)| (k.clone(), m.clone())).collect(),
            fed: self.fed.iter().filter(|(k, _)| mine(k)).map(|(k, f)| (k.clone(), f.clone())).collect(),
        }
    }

    /// The record as text, everything sorted.
    pub fn text(&self) -> String {
        let mut s = String::from(
            "# Scores fuzzed, each key's distribution: `next`, COMPONENT, NEXT SEED; KEY; under it OUTPUT, MEASURE, SEEDS; under that EQUAL/TOTAL, HOW OFTEN; tab-separated.\n\
             # Written by `multirenderer fuzz`; a key's set with a finding is not counted. A key whose lines are removed is recorded anew.\n",
        );
        for (c, n) in &self.next {
            s += &format!("next\t{c}\t{n}\n");
        }
        for (key, measures) in &self.keys {
            s += &format!("{}\n", crate::guard::with_fed(key, self.fed.get(key).map(String::as_str)));
            for ((output, name), m) in measures {
                s += &format!("\t{output}\t{name}\t{}\n", ranges(&m.seeds));
                for (share, n) in &m.scores {
                    s += &format!("\t\t{}/{}\t{n}\n", share.equal, share.total);
                }
            }
        }
        s
    }

    /// Writes it into directory `dir`, a file per component, of the components in `only`
    /// (all when none; [`crate::guard::write_per_component`]).
    pub fn save(&self, dir: &Path, only: Option<&[&str]>) -> Result<(), String> {
        let texts = self.components().into_iter().map(|c| (c.clone(), self.of(&c).text())).collect();
        crate::guard::write_per_component(dir, &texts, only)
    }
}
