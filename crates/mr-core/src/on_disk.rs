//! What is kept on disk to be used again: the builds APIs make and the data nodes make.
//!
//! Both are files under a key, a build's or a label ([`Files`]): listed, marked as used, removed
//! one by one, cleared, and written beside their place and renamed into it, so that no process
//! sees a half. Each has a size limit of its own the user sets ([`kept_limit`]), the least
//! recently used going first, and one is cleared without the other.
//!
//! Builds are an API's, which says where they lie and what keys them ([`Cache`]). Data is the
//! system's ([`Data`]): what a node made, under a label, the digest of all it was made from and
//! by. It lies in the user's cache directory ([`data_dir`]). A file's header says the label, the
//! component that made it, the extent and the length, and a digest of all that and the data,
//! checked on reading. A label not found is only nothing kept. A damaged file is a failure naming
//! the file and its maker: nothing is made anew silently in its place, and clearing the data mends
//! it. What cannot be written is a warning, never the failure of a program.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

/// Whether something keeps files on disk, to load them again. An API that does keeps its builds
/// under the user's size limit ([`BUILDS_LIMIT`]), one for all APIs' builds together: adding a
/// build, it removes the least recently used of all ([`trim_kept`] of [`crate::Plan::caches`]).
/// The data nodes keep is one more, under a limit of its own ([`DATA`]).
#[derive(Clone, Copy, Debug)]
pub enum Cache {
    /// It keeps none of its own; why (its driver caches compiled code, or it builds nothing).
    None(&'static str),
    /// It keeps files on disk.
    Kept {
        /// What it keeps now.
        list: fn() -> Result<Kept, String>,
        /// Removes the file of this key ([`KeptFile::key`]) and nothing else. Refused,
        /// with the reason, if it keeps no such file, if this process has loaded it, or
        /// if it cannot be removed.
        remove: fn(key: &str) -> Result<(), String>,
        /// Removes everything it keeps; returns what was removed.
        clear: fn() -> Result<Kept, String>,
    },
}

/// What an API keeps on disk of its builds, or the system of nodes' data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    /// The directory holding the files.
    pub at: PathBuf,
    /// The files, each once.
    pub files: Vec<KeptFile>,
}

impl Kept {
    /// The size of all its files.
    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|b| b.bytes).sum()
    }
}

/// One build, or one node's data, kept on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptFile {
    /// What names it among those kept with it.
    pub key: String,
    /// What it is a build of, or who made it, for the user.
    pub of: String,
    /// The size on disk, in bytes.
    pub bytes: u64,
    /// When it was last asked for.
    pub used: SystemTime,
}

/// Removes the least recently used of the files `caches` keep, over all of them together,
/// until the rest take at most `limit` bytes. One that is refused to be removed stays, as do
/// those of a cache that cannot be listed (not counted).
pub fn trim_kept(caches: &[Cache], limit: u64) {
    let mut all = vec![];
    for cache in caches {
        if let Cache::Kept { list, remove, .. } = *cache
            && let Ok(kept) = list()
        {
            all.extend(kept.files.into_iter().map(|f| (remove, f)));
        }
    }
    trim(all, limit);
}

/// Removes the least recently used of the files `all`, each by the function beside it, until the
/// rest take at most `limit` bytes.
fn trim<R: Fn(&str) -> Result<(), String>>(mut all: Vec<(R, KeptFile)>, limit: u64) {
    let mut total: u64 = all.iter().map(|(_, f)| f.bytes).sum();
    all.sort_by_key(|(_, f)| f.used);
    for (remove, file) in all {
        if total <= limit {
            break;
        }
        if remove(&file.key).is_ok() {
            total -= file.bytes;
        }
    }
}

/// What became of one file the user asked to remove: the key as asked, its size, and why it
/// was refused, if it was.
pub type Removal = (String, u64, Result<(), String>);

/// Removes the kept files `keys` name, each `NAME/KEY` (a cache of `caches` by its name,
/// [`KeptFile::key`]), and nothing else. If any names nothing kept, all such are said and nothing
/// is removed; one refused is reported with the reason, the others removed.
pub fn remove_kept(caches: &[(&str, Cache)], keys: &[&str]) -> Result<Vec<Removal>, String> {
    let mut found = vec![];
    for (name, cache) in caches {
        if let Cache::Kept { list, remove, .. } = cache
            && keys.iter().any(|k| k.split_once('/').is_some_and(|(a, _)| a == *name))
        {
            let kept = list().map_err(|e| format!("{name}: {e}"))?;
            found.extend(kept.files.into_iter().map(|f| (format!("{name}/{}", f.key), f.bytes, remove, f.key)));
        }
    }
    let unknown: Vec<&str> = keys.iter().copied().filter(|k| found.iter().all(|f| f.0 != *k)).collect();
    if !unknown.is_empty() {
        return Err(format!("nothing is kept under the key {}: nothing removed", unknown.join(", ")));
    }
    let mut done: Vec<Removal> = vec![];
    for &key in keys {
        if done.iter().any(|d| d.0 == key) {
            continue;
        }
        let (_, bytes, remove, own) = found.iter().find(|f| f.0 == key).expect("every key was found");
        done.push((key.to_string(), *bytes, remove(own)));
    }
    Ok(done)
}

/// The environment variable by which the user sets the size limit of the builds kept on disk.
pub const BUILDS_LIMIT: &str = "MR_BUILDS_LIMIT";

/// The environment variable by which the user sets the size limit of the data kept on disk.
pub const DATA_LIMIT: &str = "MR_DATA_LIMIT";

/// The size limit, in bytes, of what `setting` ([`BUILDS_LIMIT`], all APIs' together, or
/// [`DATA_LIMIT`]) is the limit of: what the user set in that environment variable (a number of
/// bytes, or of `kB`, `MB` or `GB`), by default 4 GB.
pub fn kept_limit(setting: &str) -> Result<u64, String> {
    let Some(set) = std::env::var_os(setting) else {
        return Ok(4_000_000_000);
    };
    let text = set.to_string_lossy();
    let (number, unit) = [("kB", 1_000), ("MB", 1_000_000), ("GB", 1_000_000_000)]
        .iter()
        .find_map(|&(suffix, unit)| Some((text.strip_suffix(suffix)?, unit)))
        .unwrap_or((&text, 1));
    number
        .trim()
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(unit))
        .ok_or(format!("{setting} is `{text}`: not a number of bytes, kB, MB or GB"))
}

/// Files kept under a directory, or in directories of it, each named by its key.
pub struct Files {
    /// The directory, which holds nothing else.
    pub at: PathBuf,
    /// The start of a file's name; its key follows.
    pub prefix: &'static str,
    /// The ending of a finished file's name.
    pub ending: &'static str,
    /// What the file at a path is of, for the listing.
    pub of: fn(&Path) -> String,
}

impl Files {
    /// The name of the file of `key`.
    pub fn name(&self, key: &str) -> String {
        format!("{}{key}.{}", self.prefix, self.ending)
    }

    /// The key by which the file at `path` is listed and removed.
    fn key(&self, path: &Path) -> String {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        stem.strip_prefix(self.prefix).unwrap_or(&stem).to_string()
    }

    /// The finished files, each with its size and when it was last asked for.
    fn finished(&self) -> Vec<(PathBuf, u64, SystemTime)> {
        within(&self.at)
            .into_iter()
            .flat_map(|d| if d.is_dir() { within(&d) } else { vec![d] })
            .filter(|p| p.extension().is_some_and(|x| x == self.ending))
            .filter_map(|p| {
                let m = fs::metadata(&p).ok()?;
                Some((p, m.len(), m.modified().ok()?))
            })
            .collect()
    }

    /// What is kept.
    pub fn list(&self) -> Kept {
        let file = |(path, bytes, used): (PathBuf, u64, SystemTime)| KeptFile {
            key: self.key(&path),
            of: (self.of)(&path),
            bytes,
            used,
        };
        Kept { at: self.at.clone(), files: self.finished().into_iter().map(file).collect() }
    }

    /// Removes the file of `key` (of several, the least recently used), unless this process has
    /// it `loaded`.
    pub fn remove(&self, key: &str, loaded: impl Fn(&Path) -> bool) -> Result<(), String> {
        let (path, ..) = self
            .finished()
            .into_iter()
            .filter(|f| self.key(&f.0) == key)
            .min_by_key(|f| f.2)
            .ok_or(format!("nothing of key {key} is kept in {}", self.at.display()))?;
        if loaded(&path) {
            return Err(format!("{} stays: this process has loaded it", path.display()));
        }
        fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let _ = fs::remove_file(of_file(&path));
        Ok(())
    }

    /// Removes the directory with all it holds; returns what was kept. A file being made in it at
    /// the same time cannot take its place, which its maker says.
    pub fn clear(&self) -> Result<Kept, String> {
        let kept = self.list();
        match fs::remove_dir_all(&self.at) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(format!("{}: {e}", self.at.display())),
            _ => Ok(kept),
        }
    }
}

/// What lies in the directory `dir`; nothing where it cannot be read.
fn within(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect()
}

/// The file beside the kept one at `path` that may say what it is of.
pub fn of_file(path: &Path) -> PathBuf {
    path.with_extension("of")
}

/// Marks the kept file at `path` as used now (its modification time, which orders removal). One
/// that cannot be marked keeps its place.
pub fn touch(path: &Path) {
    let _ = File::options().append(true).open(path).and_then(|f| f.set_modified(SystemTime::now()));
}

/// The ending of a file being written beside its place.
const PART: &str = "part";

/// A name beside `path` for what is to take its place when finished ([`place`]): of this process
/// and this call alone, so what is made at once is never mixed. It is so before its first dot: a
/// compiler told to write there names its files on the way by that much of it.
pub fn beside(path: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{stem}-{}-{n}.{PART}", std::process::id()))
}

/// Puts the finished file `made` in its place, `path`: whole, or not at all.
pub fn place(made: &Path, path: &Path) -> Result<(), String> {
    fs::rename(made, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The environment variable naming the directory data is kept under, in place of the user's cache
/// directory.
pub const DATA_DIR: &str = "MR_DATA_DIR";

/// The directory data is kept under, as the environment `var` says: the one [`DATA_DIR`] names,
/// else `multirenderer` in the user's cache directory by the platform's convention. `None`: no
/// such directory is known.
pub fn data_dir(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let dir = |v: &str| var(v).filter(|d| !d.is_empty()).map(PathBuf::from);
    if let Some(d) = dir(DATA_DIR) {
        return Some(d);
    }
    let cache = if cfg!(windows) {
        dir("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        dir("HOME").map(|h| h.join("Library/Caches"))
    } else {
        // One that is not absolute is to be ignored, by the convention.
        let stated = dir("XDG_CACHE_HOME").filter(|d| d.is_absolute());
        stated.or_else(|| Some(dir("HOME")?.join(".cache")))
    };
    Some(cache?.join("multirenderer"))
}

/// What a node made, as kept on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    /// The component that made it.
    pub maker: String,
    /// Its extent, a number per dimension.
    pub extent: Vec<u32>,
    /// Its stored form.
    pub bytes: Vec<u8>,
}

/// The data nodes keep on disk, a file per label, under a size limit.
pub struct Data {
    files: Files,
    limit: u64,
}

/// The user's data ([`Data::of_user`]) as what is listed, removed and cleared.
pub const DATA: Cache = Cache::Kept {
    list: || Ok(Data::of_user()?.list()),
    remove: |label| Data::of_user()?.remove(label),
    clear: || Data::of_user()?.clear(),
};

/// The first word of a file's first line, its form's; the digest follows.
const FORM: &str = "mr-data-1";

/// The most bytes a file's header is looked for in when only its maker is asked.
const HEADER: u64 = 4096;

impl Data {
    /// The data kept under the directory `dir`, in a directory there of its own, taking at most
    /// `limit` bytes.
    pub fn at(dir: &Path, limit: u64) -> Data {
        let files = Files { at: dir.join("mr-data"), prefix: "", ending: "data", of: described };
        Data { files, limit }
    }

    /// The user's: in the directory and under the limit the environment says.
    pub fn of_user() -> Result<Data, String> {
        let dir = data_dir(|v| std::env::var_os(v));
        let dir = dir.ok_or(format!("no cache directory of the user is known ({DATA_DIR} names one)"))?;
        Ok(Data::at(&dir, kept_limit(DATA_LIMIT)?))
    }

    /// What is kept.
    pub fn list(&self) -> Kept {
        self.files.list()
    }

    /// Removes what is kept under `label`.
    pub fn remove(&self, label: &str) -> Result<(), String> {
        self.files.remove(label, |_| false)
    }

    /// Removes all data; returns what was removed.
    pub fn clear(&self) -> Result<Kept, String> {
        self.files.clear()
    }

    /// The file of `label`: a digest in hexadecimal digits, so a label is a file's name on every
    /// system.
    fn file(&self, label: &str) -> Result<PathBuf, String> {
        let digit = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        match !label.is_empty() && label.bytes().all(digit) {
            true => Ok(self.files.at.join(self.files.name(label))),
            false => Err(format!("`{label}` is no label: not a digest in hexadecimal digits")),
        }
    }

    /// What is kept under `label`, marked as used now; `None`: nothing is. A file that is damaged
    /// or cannot be read is a failure, naming it.
    pub fn read(&self, label: &str) -> Result<Option<Value>, String> {
        let path = self.file(label)?;
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let maker = maker_in(&bytes).map_or("a component its header no longer names".into(), |m| format!("`{m}`"));
        let value = whole(bytes, label).map_err(|why| {
            format!("{}, data kept by {maker}, is damaged: {why}; clearing the data kept on disk mends it", path.display())
        })?;
        touch(&path);
        Ok(Some(value))
    }

    /// Keeps under `label` what the component `maker` made, of `extent` with the stored form
    /// `bytes`, in the place of what was there, and removes the least recently used data over the
    /// limit. An error is a warning to be said, never the failure of a program: what was made is
    /// good and only not kept.
    pub fn write(&self, label: &str, maker: &str, extent: &[u32], bytes: &[u8]) -> Result<(), String> {
        self.put(label, maker, extent, bytes)
            .map_err(|e| format!("warning: what `{maker}` made is not kept on disk: {e}"))?;
        let remove = |label: &str| self.remove(label);
        trim(self.list().files.into_iter().map(|f| (&remove, f)).collect(), self.limit);
        Ok(())
    }

    fn put(&self, label: &str, maker: &str, extent: &[u32], bytes: &[u8]) -> Result<(), String> {
        let path = self.file(label)?;
        if maker.contains('\n') {
            return Err("its maker's name is of several lines".into());
        }
        let sides: String = extent.iter().map(|n| format!(" {n}")).collect();
        let said = format!("maker {maker}\nlabel {label}\nextent{sides}\nbytes {}\n\n", bytes.len());
        let head = format!("{FORM} {:016x}\n{said}", digest(&[said.as_bytes(), bytes]));
        let size = (head.len() + bytes.len()) as u64;
        if size > self.limit {
            return Err(format!("its {size} bytes are more than all data may take, {} ({DATA_LIMIT})", self.limit));
        }
        let dir = &self.files.at;
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        remove_left(dir);
        let (part, mut file) = locked_beside(&path)?;
        let done = (|| {
            file.write_all(head.as_bytes())?;
            file.write_all(bytes)?;
            file.set_modified(SystemTime::now())?;
            // On the disk before it takes its place: a machine going down leaves no half there.
            file.sync_all()?;
            // There a lock keeps readers out, who may open it as soon as it is in its place.
            if cfg!(windows) { file.unlock() } else { Ok(()) }
        })();
        let done = done.map_err(|e: std::io::Error| format!("{}: {e}", part.display()));
        done.and_then(|()| place(&part, &path)).inspect_err(|_| {
            let _ = fs::remove_file(&part);
        })
    }
}

/// A new file beside `path`, locked, by which others know that it is being written.
fn locked_beside(path: &Path) -> Result<(PathBuf, File), String> {
    loop {
        let part = beside(path);
        let said = |e: std::io::Error| format!("{}: {e}", part.display());
        let file = match File::options().write(true).create_new(true).open(&part) {
            // Left by a process of the same number.
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            made => made.map_err(said)?,
        };
        file.lock().map_err(|e| {
            let _ = fs::remove_file(&part);
            said(e)
        })?;
        // Another may have locked it first, as one left, and removed it; once locked here with
        // its name still there, none can.
        if part.exists() {
            return Ok((part, file));
        }
    }
}

/// Removes from `dir` the files whose writers ended before finishing them: those no one holds
/// locked.
fn remove_left(dir: &Path) {
    for path in within(dir).into_iter().filter(|p| p.extension().is_some_and(|x| x == PART)) {
        if let Ok(file) = File::options().write(true).open(&path)
            && file.try_lock().is_ok()
        {
            let _ = fs::remove_file(&path);
        }
    }
}

/// A digest of `parts` one after the other, each taken eight bytes at a time, its last filled up
/// with zeros: a step per eight bytes that undoes neither what came before nor the bytes, so two
/// texts differing in one place never have the same.
fn digest(parts: &[&[u8]]) -> u64 {
    let step = |h: u64, w: &[u8]| {
        let mut eight = [0; 8];
        eight[..w.len()].copy_from_slice(w);
        (h ^ u64::from_le_bytes(eight)).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29)
    };
    parts.iter().flat_map(|p| p.chunks(8)).fold(0xcbf2_9ce4_8422_2325, step)
}

/// The maker the header of the file `bytes` names, if that much of it is there.
fn maker_in(bytes: &[u8]) -> Option<String> {
    let mut lines = bytes.split_inclusive(|&b| b == b'\n').skip(1);
    let line = std::str::from_utf8(lines.next()?).ok()?;
    Some(line.strip_prefix("maker ")?.strip_suffix('\n')?.to_string())
}

/// What the listing says the data at `path` is of.
fn described(path: &Path) -> String {
    let mut head = vec![];
    let read = File::open(path).and_then(|f| f.take(HEADER).read_to_end(&mut head));
    let maker = read.ok().and_then(|_| maker_in(&head));
    maker.map_or("not recorded".into(), |m| format!("made by `{m}`"))
}

/// The value the file `bytes` of `label` holds, or what is wrong with the file.
fn whole(mut bytes: Vec<u8>, label: &str) -> Result<Value, String> {
    let first = bytes.iter().position(|&b| b == b'\n').ok_or("its first line is cut short")? + 1;
    let end = bytes.windows(2).position(|w| w == b"\n\n").ok_or("its header is cut short")? + 2;
    let text = |b: &[u8]| String::from_utf8(b.to_vec()).map_err(|_| "its header is no text");
    let (stated, said) = (text(&bytes[..first])?, text(bytes.get(first..end).unwrap_or_default())?);
    let line = |name: &str| said.lines().find_map(|l| l.strip_prefix(name)).ok_or(format!("its header has no {name}"));
    let length = line("bytes")?.trim().parse::<usize>().map_err(|_| "its header states no length")?;
    if bytes.len() - end != length {
        return Err(format!("it holds {} bytes of data and states {length}", bytes.len() - end));
    }
    let payload = bytes.split_off(end);
    if stated != format!("{FORM} {:016x}\n", digest(&[said.as_bytes(), &payload])) {
        return Err("what it holds is not what its digest was made of".into());
    }
    let own = line("label ")?;
    if own != label {
        return Err(format!("it is of the label {own}"));
    }
    let extent = line("extent")?.split_whitespace().map(|n| n.parse().map_err(|_| "its extent is no numbers"));
    Ok(Value { maker: line("maker ")?.to_string(), extent: extent.collect::<Result<_, _>>()?, bytes: payload })
}
