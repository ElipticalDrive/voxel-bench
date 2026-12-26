//! What nodes keep on disk (`mr_core::on_disk`): data is given back as it was kept, under its
//! label alone; a file cut short, or with one word changed wherever it is, is a failure naming the
//! file and its maker, and clearing the data mends it; two processes writing one label at once
//! leave one whole file, and every read meanwhile is whole; what a writer that ended early left is
//! removed, what one is writing is not; over the limit the least recently used goes, reading being
//! a use; what cannot be written is a warning; clearing data leaves the builds, and clearing builds
//! the data. Each test keeps its files in a directory of its own.
use std::ffi::OsString;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

use mr_core::on_disk::{Data, Files, Value, beside, data_dir};

/// A new directory of this test's own.
fn own_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mr-on-disk-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

const LABEL: &str = "0123456789abcdef";
const MAKER: &str = "planted_maker";
const ROOM: u64 = 1 << 30;

/// Every file under `dir`, by its path.
fn files(dir: &Path) -> Vec<PathBuf> {
    let at = |e: fs::DirEntry| if e.path().is_dir() { files(&e.path()) } else { vec![e.path()] };
    let mut all: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().flat_map(at).collect();
    all.sort();
    all
}

/// The one file under `dir`.
fn only(dir: &Path) -> PathBuf {
    let all = files(dir);
    let [one] = &all[..] else { panic!("one file, found {all:?}") };
    one.clone()
}

/// Data holding `words`, three of extent.
fn planted(words: &[u32]) -> Value {
    let bytes = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    Value { maker: MAKER.into(), extent: vec![words.len() as u32, 1, 7], bytes }
}

fn write(data: &Data, label: &str, v: &Value) {
    data.write(label, &v.maker, &v.extent, &v.bytes).unwrap();
}

#[test]
fn data_is_given_back_under_its_label_alone() {
    let dir = own_dir("back");
    let data = Data::at(&dir, ROOM);
    assert_eq!(data.read(LABEL), Ok(None), "nothing is kept yet");
    // Of every length to a word's end and past it, with line ends as a header has them.
    for v in [planted(&[]), planted(&[1, 2, 3]), Value { bytes: b"\n\nmaker x\n\n1".to_vec(), extent: vec![], ..planted(&[]) }] {
        write(&data, LABEL, &v);
        assert_eq!(data.read(LABEL), Ok(Some(v)));
    }
    assert_eq!(data.read("0123456789abcdee"), Ok(None), "another label");
    let kept = data.list();
    let [file] = &kept.files[..] else { panic!("{kept:?}") };
    assert!(file.key == LABEL && file.of.contains(MAKER), "{file:?}");
    assert_eq!(file.bytes, fs::metadata(only(&dir)).unwrap().len());
    // What is no digest names no file, in or out of the directory.
    for label in ["", "../up", "ABC", "a b"] {
        assert!(data.read(label).is_err() && data.write(label, MAKER, &[], &[]).is_err(), "{label}");
    }
    data.remove(LABEL).unwrap();
    assert_eq!(data.read(LABEL), Ok(None));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_damaged_file_is_a_failure_naming_it_and_its_maker_until_cleared() {
    let dir = own_dir("damaged");
    let data = Data::at(&dir, ROOM);
    let v = planted(&(0..64).collect::<Vec<_>>());
    write(&data, LABEL, &v);
    let path = only(&dir);
    let good = fs::read(&path).unwrap();
    let refused = |bytes: &[u8], what: &str| {
        fs::write(&path, bytes).unwrap();
        let said = data.read(LABEL).expect_err(what);
        assert!(said.contains(path.to_str().unwrap()), "{what}: {said}");
        said
    };
    // Its maker is told wherever the header still names it: past its second line.
    let maker = good.windows(MAKER.len()).position(|w| w == MAKER.as_bytes()).unwrap() + MAKER.len();
    for n in 0..good.len() {
        let said = refused(&good[..n], &format!("cut to {n} of {} bytes", good.len()));
        assert!(n <= maker || said.contains(MAKER), "cut to {n}: {said}");
    }
    let longer = [&good[..], &[0; 4]].concat();
    assert!(refused(&longer, "a word longer").contains(MAKER));
    for at in (0..good.len()).step_by(4) {
        let mut bytes = good.clone();
        let end = good.len().min(at + 4);
        bytes[at..end].iter_mut().for_each(|b| *b ^= 1);
        let said = refused(&bytes, &format!("the word at {at} changed"));
        assert!(at < maker || said.contains(MAKER), "changed at {at}: {said}");
    }
    // Whole, but another label's.
    fs::write(&path, &good).unwrap();
    assert_eq!(data.read(LABEL), Ok(Some(v.clone())));
    fs::rename(&path, path.with_file_name("ab.data")).unwrap();
    let said = data.read("ab").unwrap_err();
    assert!(said.contains("ab.data") && said.contains(LABEL), "{said}");
    data.clear().unwrap();
    assert_eq!(data.read("ab"), Ok(None));
    write(&data, "ab", &v);
    assert_eq!(data.read("ab"), Ok(Some(v)));
    fs::remove_dir_all(dir).unwrap();
}

/// Set in a child process: the directory it writes in, and the word it writes.
const CHILD: &str = "MR_ON_DISK_CHILD";
/// How many words each of the two writes, and how often.
const WORDS: usize = 1 << 18;
const TIMES: usize = 40;

#[test]
fn two_processes_writing_one_label_leave_one_whole_file() {
    if let Some(child) = std::env::var_os(CHILD) {
        let child = child.into_string().unwrap();
        let (word, dir) = child.split_once(' ').unwrap();
        let (data, v) = (Data::at(Path::new(dir), ROOM), planted(&vec![word.parse().unwrap(); WORDS]));
        (0..TIMES).for_each(|_| write(&data, LABEL, &v));
        return;
    }
    let dir = own_dir("two");
    let data = Data::at(&dir, ROOM);
    let writer = |word: u32| {
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "on_disk::two_processes_writing_one_label_leave_one_whole_file"])
            .env(CHILD, format!("{word} {}", dir.display()))
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap()
    };
    let mut writers = [writer(1), writer(2)];
    let whole = |v: &Value| [1, 2].iter().any(|&w| *v == planted(&vec![w; WORDS]));
    let mut reads = 0;
    while writers.iter_mut().any(|w| w.try_wait().unwrap().is_none()) {
        if let Some(v) = data.read(LABEL).unwrap() {
            assert!(whole(&v), "a mix of both");
            reads += 1;
        }
    }
    assert!(writers.iter_mut().all(|w| w.wait().unwrap().success()));
    assert!(reads > 0, "nothing read while they wrote");
    only(&dir);
    assert!(whole(&data.read(LABEL).unwrap().unwrap()));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_an_ended_writer_left_is_removed_and_what_one_writes_is_not() {
    let dir = own_dir("left");
    let data = Data::at(&dir, ROOM);
    write(&data, LABEL, &planted(&[1]));
    let path = only(&dir);
    let (left, written) = (beside(&path), beside(&path));
    // Apart before the first dot: a compiler names what it makes on the way by that much of it.
    let start = |p: &Path| p.file_name().unwrap().to_str().unwrap().split('.').next().unwrap().to_string();
    assert_ne!(start(&left), start(&written));
    assert!(start(&left).contains(&std::process::id().to_string()), "{left:?}");
    fs::write(&left, "half").unwrap();
    let writing = File::create(&written).unwrap();
    writing.lock().unwrap();
    assert_eq!(data.list().files.len(), 1, "a half is listed");
    write(&data, "ab", &planted(&[2]));
    assert!(!left.exists() && written.exists(), "{:?}", files(&dir));
    drop(writing);
    // A process another test starts holds what is open here, its lock too, until it runs its own
    // program: then the next write removes it.
    let began = Instant::now();
    while written.exists() {
        assert!(began.elapsed() < Duration::from_secs(10), "what no one writes stays");
        write(&data, "ab", &planted(&[2]));
    }
    assert_eq!(files(&dir).len(), 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn over_the_limit_the_least_recently_used_goes() {
    let dir = own_dir("limit");
    let v = planted(&[5; 100]);
    write(&Data::at(&dir, ROOM), "a0", &v);
    let one = fs::metadata(only(&dir)).unwrap().len();
    // Room for three.
    let data = Data::at(&dir, 3 * one + one / 2);
    write(&data, "a1", &v);
    write(&data, "a2", &v);
    for (label, hours) in [("a0", 3), ("a1", 2), ("a2", 1)] {
        let file = files(&dir).into_iter().find(|f| f.file_stem().unwrap() == label).unwrap();
        let then = SystemTime::now() - Duration::from_secs(3600 * hours);
        File::options().append(true).open(file).unwrap().set_modified(then).unwrap();
    }
    // Read, the oldest is the newest.
    assert!(data.read("a0").unwrap().is_some());
    write(&data, "a3", &v);
    let labels = || {
        let mut all: Vec<String> = data.list().files.into_iter().map(|f| f.key).collect();
        all.sort();
        all
    };
    assert_eq!(labels(), ["a0", "a2", "a3"]);
    // What alone is over the limit removes nothing, and says why it is not kept.
    let said = data.write("a4", MAKER, &[], &vec![0; 4 * one as usize]).unwrap_err();
    assert!(said.starts_with("warning") && said.contains(MAKER) && said.contains("MR_DATA_LIMIT"), "{said}");
    assert_eq!(labels(), ["a0", "a2", "a3"]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_cannot_be_written_is_a_warning_and_leaves_nothing() {
    let dir = own_dir("unwritten");
    // A file stands where the directory is to be made.
    fs::write(dir.join("taken"), "").unwrap();
    let said = Data::at(&dir.join("taken"), ROOM).write(LABEL, MAKER, &[], &[1]).unwrap_err();
    assert!(said.starts_with("warning") && said.contains(MAKER), "{said}");
    // A directory stands where the file is to be: its half goes too.
    let data = Data::at(&dir.join("free"), ROOM);
    write(&data, LABEL, &planted(&[1]));
    let path = only(&dir.join("free"));
    fs::remove_file(&path).unwrap();
    fs::create_dir_all(path.join("in")).unwrap();
    assert!(data.write(LABEL, MAKER, &[], &[1]).unwrap_err().starts_with("warning"));
    assert_eq!(files(&dir.join("free")), [] as [PathBuf; 0]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn clearing_data_leaves_the_builds_and_clearing_builds_the_data() {
    let dir = own_dir("apart");
    let data = Data::at(&dir, ROOM);
    let builds = Files { at: dir.join("builds"), prefix: "b_", ending: "so", of: |_| "a build".into() };
    let build = builds.at.join("tools").join(builds.name("77"));
    let keep = || {
        fs::create_dir_all(build.parent().unwrap()).unwrap();
        fs::write(&build, "built").unwrap();
        write(&data, LABEL, &planted(&[1]));
        assert_eq!((builds.list().files[0].key.as_str(), data.list().files.len()), ("77", 1));
    };
    keep();
    assert_eq!(data.clear().unwrap().files.len(), 1, "what was removed");
    assert!(build.is_file() && data.list().files.is_empty());
    keep();
    assert_eq!(builds.clear().unwrap().bytes(), 5);
    assert!(!build.exists() && data.read(LABEL).unwrap().is_some());
    // Nothing kept is nothing to clear.
    assert!(builds.clear().unwrap().files.is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn data_lies_in_the_users_cache_directory() {
    let of = |set: &'static [(&str, &str)]| data_dir(move |v| set.iter().find(|s| s.0 == v).map(|s| OsString::from(s.1)));
    assert_eq!(of(&[("MR_DATA_DIR", "/there"), ("HOME", "/me"), ("LOCALAPPDATA", "/me")]), Some("/there".into()));
    assert_eq!(of(&[]), None);
    let home = of(&[("HOME", "/me"), ("LOCALAPPDATA", "/me/local"), ("XDG_CACHE_HOME", "beside")]);
    let wanted = match std::env::consts::OS {
        "windows" => "/me/local/multirenderer",
        "macos" => "/me/Library/Caches/multirenderer",
        _ => "/me/.cache/multirenderer",
    };
    assert_eq!(home, Some(wanted.into()));
    if cfg!(target_os = "linux") {
        assert_eq!(of(&[("HOME", "/me"), ("XDG_CACHE_HOME", "/cache")]), Some("/cache/multirenderer".into()));
    }
}
