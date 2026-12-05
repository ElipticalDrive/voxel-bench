//! Counts and summed times of named phases of a run, kept only when `MR_TALLY` names a file:
//! it is rewritten every two seconds with one line per phase (`name count seconds distinct`).
//! For finding where a long run's time goes; nothing reads it.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

#[derive(Default)]
struct Phase {
    count: u64,
    nanos: u128,
    seen: HashSet<u64>,
}

fn table() -> Option<&'static Mutex<HashMap<&'static str, Phase>>> {
    static TABLE: OnceLock<Option<Mutex<HashMap<&'static str, Phase>>>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            let path = std::env::var_os("MR_TALLY")?;
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(2));
                let Some(t) = table() else { return };
                let mut lines: Vec<String> = t
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|(n, p)| format!("{n}\t{}\t{:.2}\t{}", p.count, p.nanos as f64 / 1e9, p.seen.len()))
                    .collect();
                lines.sort();
                let _ = std::fs::write(&path, lines.join("\n") + "\n");
            });
            Some(Mutex::new(HashMap::new()))
        })
        .as_ref()
}

/// Runs `f`, counting it and its time under `name`; `key` (a hash of what it is done on, or
/// none) counts the distinct ones.
pub fn time<T>(name: &'static str, key: Option<u64>, f: impl FnOnce() -> T) -> T {
    let Some(t) = table() else { return f() };
    let start = Instant::now();
    let out = f();
    let nanos = start.elapsed().as_nanos();
    let mut t = t.lock().unwrap();
    let p = t.entry(name).or_default();
    p.count += 1;
    p.nanos += nanos;
    if let Some(k) = key {
        p.seen.insert(k);
    }
    out
}

/// The hash of `v`, for [`time`]'s key.
pub fn key<H: std::hash::Hash + ?Sized>(v: &H) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// Appends `text` as one line to the file `MR_TALLY` names with `.lines` added, when it names
/// one: a record of single events (each check asked, say) beside the summed phases. The line
/// leads with the clock's seconds (since 1970) when it is written, the event's end: a check's
/// start is that less its own seconds, so what ran last, and alone, is seen.
pub fn line(text: &str) {
    static FILE: OnceLock<Option<Mutex<std::fs::File>>> = OnceLock::new();
    let file = FILE.get_or_init(|| {
        let mut path = std::env::var_os("MR_TALLY")?;
        path.push(".lines");
        std::fs::File::create(path).ok().map(Mutex::new)
    });
    if let Some(f) = file {
        use std::io::Write;
        let now = std::time::SystemTime::now();
        let now = now.duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let _ = writeln!(f.lock().unwrap(), "{:.2}\t{text}", now.as_secs_f64());
    }
}

/// Whether `MR_TALLY` names a file.
pub fn on() -> bool {
    table().is_some()
}
