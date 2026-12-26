//! Back ends: an API on a device. The core names no API and no device: an API is a part of
//! the library (`apis/<name>/`) that states its facts, the device slots of this host it can
//! run on, and opens a back end on one of them; the system drives every back end through the
//! one interface here.
//!
//! Every rule the system applies is stated over an API's facts ([`ApiFacts`]), never over a
//! kind of device: where values live (Rust values in the process, or words in buffers of the
//! device), and whether its code can allocate while it runs (if not, emitted items go into room
//! the system gives and state grows by readback).
use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::{
    Component, DynNode, Group, Io, Knobs, Port,
    compile::Shared,
    model::{Combine, Out},
};

/// Held by who looks for a device and opens it, until it is open: one at a time in a process, as a
/// driver may crash where two threads list its devices at once (NVIDIA's did). It stands here and
/// not in the API, as a process may hold the library of parts twice but this one once.
pub fn opening() -> MutexGuard<'static, ()> {
    static OPENING: Mutex<()> = Mutex::new(());
    OPENING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A buffer of words on a back end's device; only that back end looks inside.
pub type Buf = Arc<dyn Any + Send + Sync>;

/// A function as a back end built it; only that back end looks inside.
pub type Built = Box<dyn Any + Send + Sync>;

/// What the system needs to know of an API to drive it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ApiFacts {
    /// Its code is the component's own Rust object ([`DynNode`]), reading and writing Rust
    /// values in the process; open functions are values of trait objects called at run time.
    /// Otherwise its code is text the component gives ([`Component::code`]), values are words
    /// in buffers of the device (through their type's stored form), and open functions are
    /// compiled into their callers by the back end.
    pub native: bool,
    /// Its text code is a shader (WGSL), which a test can check for well-formedness without a
    /// device; only an API of text states it.
    pub shader: bool,
    /// Its code can allocate while it runs (an emitting call writes all it emits; state grows
    /// itself). Otherwise emitted items go into room the system gives, and a node's state grows
    /// by readback ([`DynNode::grow`]).
    pub allocates: bool,
    /// Its code can compute a value a function reads at its own index in place, by calling
    /// the writer's code compiled into the reader, so the value is never stored ([`Plan::inline`]).
    /// A native API that fuses builds each function with fused reads ([`Backend::build`]) and
    /// runs it through [`Backend::call_built`]; its other functions are called as the node's
    /// object.
    /// A build narrows each value to the parts its reader takes, through the `narrow` its type
    /// states in its code for the API (every type with parts does: the declaration check).
    pub fuses: bool,
    /// How each combine it implements decides a tie ([`Tie`]); a component scattering through
    /// one of them keeps that mode of that case.
    pub ties: &'static [Tie],
    /// The combines of scatters for which it runs a function several times per call (each run
    /// landing the same values); such a function writes nothing but scatters, which the
    /// declaration check holds every component to.
    pub repeats: &'static [Combine],
    /// The most calls it runs as one band ([`crate::FnDecl::band`]): a function stating more
    /// for it is refused, naming both.
    pub band: u32,
}

/// How an API's code of a scatter's combine decides values tied at one index: the mode `mode`
/// of the corner case `case` (matched by name with a reference's case, [`crate::Case`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tie {
    /// The combine whose scatters this decides ties for.
    pub combine: Combine,
    /// The corner case (by name) whose tied values it decides.
    pub case: &'static str,
    /// The mode of that case its code gives.
    pub mode: &'static str,
}

/// A device slot an API can run on, on this host.
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    /// The device slot's name (`cpu`, `gpu`, ...).
    pub device: &'static str,
    /// The device the system itself runs on: the one the default unit lives on, unless the
    /// program states another, and the only one with cores a unit owns ([`crate::topology`]).
    pub host: bool,
}

/// Names, each with a text: a function and its source, or a unit and what is said of it.
pub type Named = Vec<(String, String)>;

/// Opens a back end on the device slot named.
pub type OpenApi = Arc<dyn Fn(&str) -> Result<Box<dyn Backend>, String> + Send + Sync>;

/// `f` held as an [`OpenApi`].
pub fn opener(f: impl Fn(&str) -> Result<Box<dyn Backend>, String> + Send + Sync + 'static) -> OpenApi {
    Arc::new(f)
}

/// An API as its part declares it. Its name is its directory's, given by the library.
#[derive(Clone)]
pub struct ApiDecl {
    /// What the API can do.
    pub facts: ApiFacts,
    /// The device slots of this host it can run on (without opening anything).
    pub reaches: fn() -> Vec<Reach>,
    /// Opens a back end on the device slot named.
    pub open: OpenApi,
    /// The builds of its own it keeps on disk (without opening anything).
    pub cache: Cache,
    /// Its extension's code of the forms of types ([`crate::Element::FORM`]), by the name it
    /// knows each type by: a node writing a type that states a form is refused in an API whose
    /// extension lacks it.
    pub forms: &'static [(&'static str, crate::FormCode)],
    /// Its extension's code of the combines types state ([`crate::Element::COMBINE`]), by the
    /// combine's name: a node scattering as its element's type states is refused in an API
    /// whose extension lacks that type's combine.
    pub combines: &'static [(&'static str, crate::CombineCode)],
}

/// Whether an API keeps builds on disk, to load them again. One that does keeps them under
/// the user's size limit ([`kept_limit`]), one for all APIs' builds together: adding a
/// build, it removes the least recently used of all ([`trim_kept`] of [`Plan::caches`]).
#[derive(Clone, Copy, Debug)]
pub enum Cache {
    /// It keeps none of its own; why (its driver caches compiled code, or it builds nothing).
    None(&'static str),
    /// It keeps builds on disk.
    Kept {
        /// What it keeps now.
        list: fn() -> Result<Kept, String>,
        /// Removes the build of this key ([`KeptBuild::key`]) and nothing else. Refused,
        /// with the reason, if it keeps no such build, if this process has loaded it, or
        /// if it cannot be removed.
        remove: fn(key: &str) -> Result<(), String>,
        /// Removes everything it keeps; returns what was removed.
        clear: fn() -> Result<Kept, String>,
    },
}

/// What an API keeps on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    /// The directory holding its builds.
    pub at: std::path::PathBuf,
    /// The builds, each once.
    pub builds: Vec<KeptBuild>,
}

impl Kept {
    /// The size of all its builds.
    pub fn bytes(&self) -> u64 {
        self.builds.iter().map(|b| b.bytes).sum()
    }
}

/// One build kept on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptBuild {
    /// What names it among its API's builds.
    pub key: String,
    /// What it is a build of, for the user.
    pub of: String,
    /// The size on disk, in bytes.
    pub bytes: u64,
    /// When it was last asked for.
    pub used: std::time::SystemTime,
}

/// Removes the least recently used of the builds `caches` keep, over all of them together,
/// until the rest take at most `limit` bytes. A build its API refuses to remove stays, as do
/// those of a cache that cannot be listed (not counted).
pub fn trim_kept(caches: &[Cache], limit: u64) {
    let mut all = vec![];
    for cache in caches {
        if let Cache::Kept { list, remove, .. } = *cache
            && let Ok(kept) = list()
        {
            all.extend(kept.builds.into_iter().map(|b| (remove, b)));
        }
    }
    let mut total: u64 = all.iter().map(|(_, b)| b.bytes).sum();
    all.sort_by_key(|(_, b)| b.used);
    for (remove, build) in all {
        if total <= limit {
            break;
        }
        if remove(&build.key).is_ok() {
            total -= build.bytes;
        }
    }
}

/// What became of one build the user asked to remove: the key as asked, its size, and why it
/// was refused, if it was.
pub type Removal = (String, u64, Result<(), String>);

/// Removes the kept builds `keys` name, each `API/KEY` ([`KeptBuild::key`] of an API of
/// `apis`), and nothing else. If any names no kept build, all such are said and nothing is
/// removed; one its API refuses to remove is reported with the reason, the others removed.
pub fn remove_kept(apis: &[(&str, ApiDecl)], keys: &[&str]) -> Result<Vec<Removal>, String> {
    let mut found = vec![];
    for (api, decl) in apis {
        if let Cache::Kept { list, remove, .. } = decl.cache
            && keys.iter().any(|k| k.split_once('/').is_some_and(|(a, _)| a == *api))
        {
            let kept = list().map_err(|e| format!("{api}: {e}"))?;
            found.extend(kept.builds.into_iter().map(|b| (format!("{api}/{}", b.key), b.bytes, remove, b.key)));
        }
    }
    let unknown: Vec<&str> = keys.iter().copied().filter(|k| found.iter().all(|f| f.0 != *k)).collect();
    if !unknown.is_empty() {
        return Err(format!("no kept build has the key {}: nothing removed", unknown.join(", ")));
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

/// The environment variable by which the user sets [`kept_limit`].
pub const KEPT_LIMIT: &str = "MR_BUILDS_LIMIT";

/// The size limit, in bytes, of the builds kept on disk, all APIs' together: what the user
/// set in
/// [`KEPT_LIMIT`] (a number of bytes, or of `kB`, `MB` or `GB`), by default 4 GB.
pub fn kept_limit() -> Result<u64, String> {
    let Some(set) = std::env::var_os(KEPT_LIMIT) else {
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
        .ok_or(format!("{KEPT_LIMIT} is `{text}`: not a number of bytes, kB, MB or GB"))
}

/// What one run of a function covers, for a back end that runs it.
#[derive(Clone, Copy)]
pub enum Calls<'a> {
    /// The indices of a grid `extent` wide and high; the output holds one value per index run.
    Grid {
        /// The grid's width and height, in indices.
        extent: [u32; 2],
        /// Of a node split ([`PlanNode::split`]), those its share holds; of any other none: all.
        cells: Option<&'a crate::Cells>,
    },
    /// `.0` items, one value per index.
    Items(usize),
    /// As many items as the first word of buffer `.0` says, at most `.1`: a count the device
    /// wrote and reads itself, with no wait for the host.
    Counted(&'a Buf, usize),
    /// One value, once.
    Once,
}

/// What one binding of a built function is bound to; the system binds each, except
/// [`Bind::System`], which the back end fills itself (the grid's extent or the number of items).
/// For a native API's built code, [`Bind::State`] binds the node's Rust object (its second
/// number unused), [`Bind::Input`] a slot's Rust value and [`Bind::Output`] a slot to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bind {
    /// Filled by the back end itself (the grid's extent or the number of items).
    System,
    /// Node `.0`'s binding `.1` of its state's words ([`DynNode::words`]).
    State(usize, usize),
    /// The value in a slot, read.
    Input(usize),
    /// One element per call, written into a slot.
    Output(usize),
    /// The items an emitting function writes into a slot (room the system gives), and their
    /// counter (one word).
    Emit(usize),
    /// The counter, one word, of the items an emitting function writes ([`Bind::Emit`]).
    Count(usize),
    /// The number of elements in a slot's value (one word, read; for items counted on the
    /// device, their counter, which may exceed the room until the unit grows it).
    Length(usize),
    /// The keys of a nearest-wins scatter into a slot: one word per index of its grid,
    /// [`nearest_key`] of the distance that won there, 0 where nothing landed. Bound (filled
    /// by the code, from zero) only where the system asks for them (the scatter's grids are
    /// joined: read after rounds, or written in shares); otherwise unbound (`None`) and the back
    /// end keeps its own.
    Keys(usize),
    /// Whether a slot of [`Plan::empty`] holds its type's empty value this run (one word,
    /// read: 1 if it does, else 0).
    Empty(usize),
}

/// The key of a nearest-wins scatter's distance (at least 0): larger is nearer, never 0, so
/// keys compare as the distances do, reversed ([`Bind::Keys`], [`crate::Io::put_keys`]).
pub fn nearest_key(distance: f32) -> u32 {
    u32::MAX - distance.max(0.0).to_bits()
}

/// A round's value joined into the value of the rounds before it ([`Backend::join`]), as an
/// output read after the rounds joins by its write's combine.
pub enum Join<'a> {
    /// Emitted items: the first `count` elements of `from` written after the first `at`
    /// elements of `into`.
    Append {
        /// The round's items.
        from: &'a Buf,
        /// The items of the rounds before.
        into: &'a Buf,
        /// How many items `into` holds.
        at: usize,
        /// How many items the round emitted.
        count: usize,
    },
    /// A unique scatter: each of the first `count` elements of `into` all of whose words are
    /// zero (written by no round before) takes `from`'s.
    Unique {
        /// The round's grid.
        from: &'a Buf,
        /// The grid joined so far.
        into: &'a Buf,
        /// The grid's number of indices.
        count: usize,
    },
    /// A nearest-wins scatter: each of the first `count` elements of `into` whose key in `best`
    /// is below its key in `keys` takes `from`'s element and key.
    Nearest {
        /// The round's grid.
        from: &'a Buf,
        /// The round's keys, one word per index, higher nearer ([`nearest_key`]).
        keys: &'a Buf,
        /// The grid joined so far.
        into: &'a Buf,
        /// The keys of the grid joined so far.
        best: &'a Buf,
        /// The grid's number of indices.
        count: usize,
    },
    /// A scatter combined as its element's type states ([`crate::Combine::Stated`]): each of the
    /// first `count` elements of `into` (the earlier) combined with `from`'s by the back end's
    /// code of the combine named ([`crate::ApiDecl::combines`]).
    Stated {
        /// The round's grid.
        from: &'a Buf,
        /// The grid joined so far.
        into: &'a Buf,
        /// The grid's number of indices.
        count: usize,
        /// The combine's name ([`crate::Combining::name`]).
        combine: &'static str,
    },
}

/// Why a back end that shares no memory between processes refuses to.
const NOT_SHARED: &str = "its API shares no memory between processes";

/// A back end: one API opened on one device. Methods on words are used only for an API that
/// is not native, [`Backend::call`] only for one that is.
pub trait Backend: Send + Sync {
    /// Which device it was opened on, where the slot's name does not say (a GPU's adapter):
    /// results on the device may differ from another's in rounding. Empty by default.
    fn device_name(&self) -> String {
        String::new()
    }
    /// Whether it runs function `f` of node `n` as placed: a refusal is a feature its unit
    /// does not offer (or not yet), said in the reason; always a way that does not fit
    /// ([`crate::Invalid::unfit`]), never a fault, since another placement may fit.
    fn offers(&self, plan: &Plan, n: usize, f: usize) -> Result<(), String> {
        let _ = (plan, n, f);
        Ok(())
    }
    /// Whether it can compute the value function `reader.1` of node `reader.0` reads in place,
    /// by building function `writer.1` of node `writer.0` into it, for an API that fuses and
    /// a pair the general rule allows; a refusal says why (the edge shows it).
    fn can_fuse(
        &self,
        plan: &Plan,
        reader: (usize, usize),
        writer: (usize, usize),
    ) -> Result<(), String> {
        let _ = (plan, reader, writer);
        Ok(())
    }
    /// Builds function `f` of node `n` (not an open function), with the open functions it
    /// calls compiled in (for an API that is not native) and the reads [`Plan::inline`] names
    /// computed in place; returns it with what its bindings are bound to. A native API is asked
    /// only for functions with fused reads.
    fn build(&self, plan: &Plan, n: usize, f: usize) -> Result<(Built, Vec<Bind>), crate::Invalid> {
        let _ = (plan, n, f);
        unreachable!("only a back end of an API that is not native builds")
    }
    /// The source a build of function `f` of node `n` compiles, for an API that writes one
    /// (to see which code was chosen); `None` by default.
    fn source(&self, plan: &Plan, n: usize, f: usize) -> Option<String> {
        let _ = (plan, n, f);
        None
    }
    /// For an API that builds native code from sources: the source of the build of every
    /// function of node `node` that is built (as [`Backend::source`] gives it, each named), and
    /// each function with none, with why. Nothing by default.
    fn sources_of(&self, plan: &Plan, node: &str) -> (Named, Named) {
        let _ = (plan, node);
        (vec![], vec![])
    }
    /// Type checks the sources `units` (each a name and the text of [`Backend::sources_of`])
    /// without making code, as one; the name and the messages of each that does not check.
    fn type_checked(&self, units: &[(String, String)]) -> Named {
        let _ = units;
        vec![]
    }
    /// What making `built` took, in a few words for the build's cost as shown (compiled,
    /// found in a cache and which).
    fn build_note(&self, built: &Built) -> String {
        let _ = built;
        "built".into()
    }
    /// The size of what `built` is, in bytes as the API counts them (a library on disk, a
    /// shader's source), where it says; `None` by default.
    fn build_size(&self, built: &Built) -> Option<u64> {
        let _ = built;
        None
    }
    /// Whether code it builds holds node `n`'s knob values (so a knob change rebuilds it).
    fn bakes_knobs(&self, plan: &Plan, n: usize) -> bool {
        let _ = (plan, n);
        true
    }
    /// Calls function `f` of `node`, for a native API.
    fn call(&self, node: &mut dyn DynNode, f: usize, io: &mut Io) {
        let _ = (node, f, io);
        unreachable!("only a back end of a native API calls the node")
    }
    /// Runs a function a native API built, its bindings bound as [`Group`] gives them.
    fn call_built(&self, built: &Built, group: &mut Group) {
        let _ = (built, group);
        unreachable!("only a back end of a native API that fuses builds code it calls")
    }
    /// Runs a built function with its bindings in order (`None` for [`Bind::System`]);
    /// `extent` is the width and height of the grid the call knows ([`crate::Io::extent`]),
    /// `limit` how long the call may take, if not without end. The device runs the calls it is
    /// given one after another, whichever program gave them, so those not finished may take the
    /// sum of their limits, and have none if one has none. A device that did not finish then is
    /// said by [`crate::unfinished`], by a wait for it ([`Backend::read`], [`Backend::share`])
    /// and, for a program that waits for nothing, by a later call; the API opened anew opens
    /// another. A back end computing on the processor may leave the limit out.
    fn run(&self, built: &Built, binds: &[Option<&Buf>], calls: Calls<'_>, extent: [u32; 2], limit: Option<Duration>) {
        let _ = (built, binds, calls, extent, limit);
        unreachable!("only a back end of an API that is not native runs built code")
    }
    /// A buffer holding `words` (zero words allowed).
    fn upload(&self, words: &[u32]) -> Buf {
        let _ = words;
        unreachable!("only a back end of an API that is not native holds words")
    }
    /// Writes `words` into `buf` from word `at` on (inside its length), before the work
    /// submitted after it and after the work before; `false` where it cannot write in place
    /// (nothing written: the caller uploads a new buffer), as by default. Owed by every back
    /// end holding words whose API can write into a buffer: values crossing from the host are
    /// written only where they changed through it, and by default every changed value is
    /// uploaded whole (correct, nothing saved). The library's tests write through every API
    /// that is not native and fail on one answering `false`.
    fn write(&self, buf: &Buf, at: usize, words: &[u32]) -> bool {
        let _ = (buf, at, words);
        false
    }
    /// A buffer of `words` words for a function to write.
    fn alloc(&self, words: usize) -> Buf {
        let _ = words;
        unreachable!("only a back end of an API that is not native holds words")
    }
    /// A buffer holding the first `words` words of `buf`, after the work writing it: `into`
    /// when given (a buffer of this back end of at least `words` words that nothing else
    /// uses), else a new one.
    fn copy(&self, buf: &Buf, words: usize, into: Option<Buf>) -> Buf {
        let _ = (buf, words, into);
        unreachable!("only a back end of an API that is not native holds words")
    }
    /// Replaces each `into[i]` by the first `bufs[i].1` words of `bufs[i].0`, after the work
    /// writing them, in one wait for the device; `into`'s memory is kept, so reading into the
    /// same vectors again allocates nothing. It waits no longer than the calls the device was
    /// given may take ([`Backend::run`]): a device that has not finished then, or is lost, is
    /// said by [`crate::unfinished`], and the API opened anew opens another.
    fn read(&self, bufs: &[(&Buf, usize)], into: &mut [Vec<u32>]) {
        let _ = (bufs, into);
        unreachable!("only a back end of an API that is not native holds words")
    }
    /// The first `words` words of `buf`, after the work writing them, copied on its device into
    /// memory that other processes of the machine open, there when this returns, waited for as
    /// [`Backend::read`] waits: its buffer, which keeps the memory, and the text naming it to
    /// [`Backend::open_shared`]. `into`, when given, is such a buffer this gave before, read by
    /// nobody any more: taken again where the words fit, the text then the same. Or why it cannot,
    /// as by default: the value is then read back as words, the reason said.
    fn share(&self, buf: &Buf, words: usize, into: Option<Buf>) -> Result<(Buf, String), String> {
        let _ = (buf, words, into);
        Err(NOT_SHARED.into())
    }
    /// A buffer holding what `shared` names, given by [`Backend::share`] of this API in any
    /// process of the machine on the same device; it holds `shared` as long as it is there. Read,
    /// never written. Or why it cannot be opened (made on another device, its maker ended, the
    /// system denies it), as by default.
    fn open_shared(&self, shared: &Shared) -> Result<Buf, String> {
        let _ = shared;
        Err(NOT_SHARED.into())
    }
    /// Whether it joins a value's rounds on its device ([`Backend::join`]); otherwise they are
    /// joined through the host, as by default.
    fn joins(&self) -> bool {
        false
    }
    /// Joins a round's value into the value of the rounds before it, on the device, after the
    /// work writing either, before the work after; each element `words` words.
    fn join(&self, join: Join<'_>, words: usize) {
        let _ = (join, words);
        unreachable!("only a back end that joins rounds joins them")
    }
    /// The first `words` words of `buf`, as [`Backend::read`] gives them, in new memory.
    fn download(&self, buf: &Buf, words: usize) -> Vec<u32> {
        let mut out = [vec![]];
        self.read(&[(buf, words)], &mut out);
        let [out] = out;
        out
    }
}

/// A node as the compiler has placed it, for back ends building its code.
#[derive(Clone)]
pub struct PlanNode {
    /// The node's name in the structure.
    pub id: String,
    /// The component it is an instance of, by its name in the library (of a node made again, its
    /// original's); empty for a node of the system's own.
    pub component: String,
    /// The component it is an instance of.
    pub decl: Component,
    /// The knob values it was compiled with.
    pub knobs: Knobs,
    /// Per input, the slot of the output bound to it, if any.
    pub bound: Vec<Option<usize>>,
    /// Per output, its slot.
    pub slots: Vec<usize>,
    /// Whether it runs in shares, on a work group or across devices: each call of a function of
    /// it over a grid covers the cells it is given ([`Calls::Grid`]).
    pub split: bool,
}

/// The structure as compiled: nodes, the writer of every slot and every slot's port.
#[derive(Clone)]
pub struct Plan {
    /// The nodes, in the order of the compiled structure.
    pub nodes: Vec<PlanNode>,
    /// Per slot, the (node, function) writing it. A late slot's is its source's, which wrote
    /// it in the run before.
    pub writer: HashMap<usize, (usize, usize)>,
    /// The slots bound by edges marked `late`, each with the slot it carries from the previous
    /// run (its source): an output's, or another late slot's (a value two runs old).
    pub late: HashMap<usize, usize>,
    /// Slots given, before the first round of the rounds feeding them, the value another slot
    /// (their source) holds then: what an input fed by an iterated edge starts as, where its
    /// node reads the same slot on another input, so rebinding it between rounds rebinds only
    /// that input (built code binds each slot once).
    pub copies: HashMap<usize, usize>,
    /// Per slot, its port (for its stored form).
    pub ports: Vec<Port>,
    /// Nodes the system made as others' state as it stood at the end of the run before (what
    /// a late edge carrying open functions calls), each with that other node: the same
    /// component and code, its open functions only, its state given by the system.
    pub shadow: HashMap<usize, usize>,
    /// Slots carrying open functions that hold their type's empty value in some runs, each
    /// with the system's node of that value ([`crate::Empty`]): code calling through the slot
    /// calls that node's functions in a run in which [`Bind::Empty`] of the slot is 1.
    pub empty: HashMap<usize, usize>,
    /// The reads fused: (node, function, input) whose value the reader computes in place by
    /// calling the writer's function at the reader's own index, compiled in, instead of
    /// reading it stored. Decided by the system's general rule (see [`crate::Options`]).
    pub inline: HashSet<(usize, usize, usize)>,
    /// Whether builds are made for the machine they run on, with its own instruction set,
    /// where an API chooses one ([`crate::Options::for_machine`]).
    pub for_machine: bool,
    /// Whether a back end folds the code it makes ([`crate::Options::fold`]).
    pub fold: bool,
    /// What every API of the library keeps of its builds, for one that adds a build to keep
    /// them all under the one limit ([`trim_kept`]).
    pub caches: Vec<Cache>,
}

impl Plan {
    /// How function `f` of node `n` writes its output `port`.
    pub fn out_kind(&self, n: usize, f: usize, port: usize) -> Out {
        self.nodes[n].decl.functions[f]
            .how_written(port)
            .expect("the writer writes it")
    }
    /// The optional functions input `input` of node `n` requires ([`crate::Use::Requires`]) and
    /// what is bound to it does not offer: its type's adapter gives them
    /// ([`crate::TypeFn::adapter`]). None of an input nothing is bound to. `empty`: in the runs
    /// it holds its type's empty value, where it does in some ([`Plan::empty`]), those that
    /// value lacks too.
    pub fn adapted(&self, n: usize, input: usize, empty: bool) -> Vec<&crate::TypeFn> {
        let node = &self.nodes[n];
        let port = &node.decl.inputs[input];
        let Some(slot) = node.bound[input] else { return vec![] };
        let held = self.empty.get(&slot).filter(|_| empty).map(|&z| &self.nodes[z].decl.outputs[0].offers);
        let lacks = |name: &&str| !node.knobs.offered.contains(&(input, *name)) || held.is_some_and(|h| !h.contains(name));
        let required = port.uses.iter().filter(|(name, how)| *how == crate::Use::Requires && lacks(name));
        required.filter_map(|(name, _)| port.type_fn_named(name)).collect()
    }
    /// The output's slot a late slot carries, through late slots carrying late ones and copies
    /// ([`Plan::copies`]); any other slot itself.
    pub(crate) fn late_source(&self, mut slot: usize) -> usize {
        while let Some(&s) = self.late.get(&slot).or(self.copies.get(&slot)) {
            slot = s;
        }
        slot
    }
    /// The slot the value late slot `late` holds was written to first: its source, through the
    /// nodes handing on alone (`hands_on`), as long as none of them reads one late itself.
    pub(crate) fn handed_from(&self, late: usize, hands_on: &HashSet<usize>) -> usize {
        let mut source = self.late_source(late);
        while let Some(&(p, _)) = self.writer.get(&source)
            && hands_on.contains(&p)
            && let Some(&Some(from)) = self.nodes[p].bound.first()
            && !self.late.contains_key(&from)
        {
            source = self.late_source(from);
        }
        source
    }
    /// The slot whose value of this run input `i` of node `n`, bound late, holds where no value
    /// came before ([`Port::starts_as`](fn@Port::starts_as)); none where it states none, or
    /// what it names is not bound, holds another type or is bound to the same slot (that of an
    /// input an iterated edge feeds, starting as one bound late).
    pub(crate) fn start_of(&self, n: usize, i: usize) -> Option<usize> {
        let node = &self.nodes[n];
        let name = node.decl.inputs[i].starts_as?;
        let late = node.bound[i].filter(|l| self.late.contains_key(l))?;
        let from = node.bound[node.decl.inputs.iter().position(|p| p.name == name)?]?;
        let (a, b) = (&self.ports[from], &self.ports[late]);
        (from != late && (a.ty, a.held) == (b.ty, b.held)).then_some(from)
    }
    /// What function `f` of node `n` reads the value of: each input it reads that is bound, with
    /// its slot, and with one that starts as another's value ([`Plan::start_of`]) that other's slot
    /// too. The one place that says so: what orders the run and finds what is read asks it.
    pub(crate) fn slots_read(&self, n: usize, f: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        let node = &self.nodes[n];
        let read = (0..node.bound.len()).filter(move |&i| node.decl.functions[f].reads_input(i));
        read.flat_map(move |i| [node.bound[i], self.start_of(n, i)].into_iter().flatten().map(move |s| (i, s)))
    }
    /// Which output of its node `slot` is (a late slot: its source).
    pub fn writer_port(&self, slot: usize) -> usize {
        let slot = self.late_source(slot);
        let (n, _) = self.writer[&slot];
        self.nodes[n]
            .slots
            .iter()
            .position(|&s| s == slot)
            .expect("its writer has it")
    }
    /// `node.function`, for messages.
    pub fn name(&self, n: usize, f: usize) -> String {
        format!(
            "{}.{}",
            self.nodes[n].id, self.nodes[n].decl.functions[f].name
        )
    }
}
