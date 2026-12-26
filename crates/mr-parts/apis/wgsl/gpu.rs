//! The GPUs' machinery: the slots the run gives, a device the process opens once per slot for all
//! who use it, compute and render pipelines built from WGSL, dispatches, draws, and transfers.
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

use super::owed::Owed;
use crate::paint::{Turn, Turns};

/// An opened GPU: one at a time per slot and process, shared by every program placed on it. What is made
/// on it (buffers, built functions) holds it, so it closes with the last of them: the driver
/// compiles on threads of its own, and one still compiling when the process runs its exit
/// handlers crashes it; closing the device ends them.
pub(crate) struct Gpu {
    pub device: wgpu::Device,
    pub queue: Queue,
    /// Turns a count on the device into the system words and workgroups of an items run.
    counts: OnceLock<Pipeline>,
    /// The joins of rounds by a shader ([`JOINS`]): unique, nearest wins.
    joins: OnceLock<[Pipeline; 2]>,
    /// The colour target of draws, which write none of it: the frame size it has.
    target: Mutex<Option<([u32; 2], wgpu::TextureView)>>,
    /// Whether the device answers ray queries in hardware (acceleration structures).
    pub ray_query: bool,
    /// The adapter's name.
    pub name: String,
    /// Whether the adapter computes on the processor: slow without being stuck, so its calls
    /// have no limit.
    software: bool,
    /// The calls given to the device that may not be finished, of every program on it.
    owed: Mutex<Owed<Given>>,
    /// Why nothing more is submitted to the device or read from it, once it did not finish in
    /// time or was lost.
    gone: Arc<OnceLock<String>>,
    /// Every pipeline built on the device, by what it is built from (shader text, bindings,
    /// raster or not): one asked for again is the same, its handles shared. Each has its own
    /// lock, held while it is built: a second thread asking for it waits for the first's.
    built: Mutex<HashMap<Made, Arc<Mutex<Option<Pipeline>>>>>,
    /// The instance it is of ([`instance`]), open while any GPU is; `None`: another's, of a device
    /// opened elsewhere ([`Gpu::over`]).
    _instance: Option<Arc<wgpu::Instance>>,
}

/// A device's queue, reached by nothing here but this.
pub(crate) struct Queue {
    queue: wgpu::Queue,
    /// Of a device lent, another's who goes on using it while work is waited for here
    /// ([`Gpu::over`]): the turns it is submitted to in.
    lent: Option<Turns>,
}

impl Queue {
    /// Submits `commands`, on a device lent in a turn.
    pub fn submit(&self, commands: impl IntoIterator<Item = wgpu::CommandBuffer>) -> wgpu::SubmissionIndex {
        let _turn = self.turn();
        self.queue.submit(commands)
    }

    /// The turn of a device lent, for several submissions in one; nobody else is waited for on
    /// another.
    pub fn turn(&self) -> Option<Turn<'_>> {
        self.lent.as_ref().map(Turns::take)
    }

    /// Writes `bytes` into `buf` from byte `at` on, before the next submission's work.
    fn write(&self, buf: &wgpu::Buffer, at: u64, bytes: &[u8]) {
        self.queue.write_buffer(buf, at, bytes);
    }
}

/// How often a device lent is asked whether it finished: a small part of a frame.
const ASKED: Duration = Duration::from_micros(250);

/// Work the system itself submitted ([`Gpu::submitted`]).
pub(crate) struct Submitted {
    /// The calls submitted whole before it ([`Owed::ahead`]).
    calls: u64,
    last: wgpu::SubmissionIndex,
}

/// What tells whether a call is finished.
struct Given {
    last: wgpu::SubmissionIndex,
    /// Set by a poll of any thread that finds it so, or finds so the last submitted by then, which
    /// may be another program's, given between it and the word asked for.
    finished: Arc<AtomicBool>,
}

/// Held by the word wgpu gives of finished work, and let go with it: set also where a poll that
/// took the word crashed before giving it ([`Gpu::finished`]). No lock: it runs inside a poll.
struct Told(Arc<AtomicBool>);

impl Drop for Told {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// What a pipeline is built from: shader text, bindings, raster or not, folded or not
/// ([`crate::folding`]).
type Made = (String, Vec<Binding>, bool, bool);

/// How a binding of a pipeline is bound.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Binding {
    Read,
    Write,
    /// An acceleration structure over the primitives in the buffer given for it, built before
    /// every run.
    Structure(Geometry),
}

/// What the primitives of an acceleration structure are, each given as so many floats.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Geometry {
    /// Six floats each, lowest and highest corner; the code says where a ray meets one.
    Boxes,
    /// Nine floats each, its three corners; the device says where a ray meets one.
    Triangles,
}

impl Geometry {
    /// The bytes of one primitive.
    fn bytes(self) -> u64 {
        match self {
            Geometry::Boxes => wgpu::AABB_GEOMETRY_MIN_STRIDE,
            Geometry::Triangles => 3 * wgpu::VertexFormat::Float32x3.size(),
        }
    }
}

/// The joins of rounds ([`Gpu::join`]): binding 0 the round's grid, 1 the grid joined so far,
/// 2 the number of elements, the words of each and the calls per row of workgroups.
const JOINS: &str = "
@group(0) @binding(0) var<storage, read> fresh: array<u32>;
@group(0) @binding(1) var<storage, read_write> joined: array<u32>;
@group(0) @binding(2) var<storage, read> sys: array<u32>;
fn take(i: u32) {
    for (var k = 0u; k < sys[1]; k++) { joined[i * sys[1] + k] = fresh[i * sys[1] + k]; }
}
";

/// Each element no round before wrote (all zeros) takes the round's.
const UNIQUE: &str = "
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) g: vec3<u32>) {
    let i = g.x + g.y * sys[2];
    if i >= sys[0] { return; }
    for (var k = 0u; k < sys[1]; k++) { if joined[i * sys[1] + k] != 0u { return; } }
    take(i);
}
";

/// Each element whose key (binding 4) is below the round's (binding 3) takes the round's
/// element and key.
const NEAREST: &str = "
@group(0) @binding(3) var<storage, read> keys: array<u32>;
@group(0) @binding(4) var<storage, read_write> best: array<u32>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) g: vec3<u32>) {
    let i = g.x + g.y * sys[2];
    if i >= sys[0] || keys[i] <= best[i] { return; }
    best[i] = keys[i];
    take(i);
}
";

/// Each element of the round's grid (binding 0) landed word by word on the grid joined so far
/// (binding 1, the earlier) by a combine's code (`$land`: its text landing `w` on `at`), as
/// [`JOINS`]' bindings 0 to 2.
const STATED: &str = "
@group(0) @binding(0) var<storage, read> fresh: array<u32>;
@group(0) @binding(1) var<storage, read_write> joined: array<atomic<u32>>;
@group(0) @binding(2) var<storage, read> sys: array<u32>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) g: vec3<u32>) {
    let i = g.x + g.y * sys[2];
    if i >= sys[0] { return; }
    for (var k = 0u; k < sys[1]; k++) {
        let w = fresh[i * sys[1] + k];
$land
    }
}
";

/// The run of an items function over a count the device holds (first word of binding 0, at
/// most binding 3's first word): its system words (binding 1: the number of items, calls per
/// row of workgroups, and the frame size, binding 3's second and third words) and workgroups
/// (binding 2, for an indirect dispatch) of binding 3's fourth word of calls each, as the host
/// computes them for a count it knows.
const COUNTS: &str = "
@group(0) @binding(0) var<storage, read> count: array<u32>;
@group(0) @binding(1) var<storage, read_write> sys: array<u32, 4>;
@group(0) @binding(2) var<storage, read_write> groups: array<u32, 3>;
@group(0) @binding(3) var<storage, read> room: array<u32>;
@compute @workgroup_size(1)
fn main() {
    let n = min(count[0], room[0]);
    let per = room[3];
    let gx = min((n + per - 1u) / per, 65535u);
    var gy = 0u;
    if (gx > 0u) { gy = (n + per * gx - 1u) / (per * gx); }
    sys[0] = n; sys[1] = gx * per; sys[2] = room[1]; sys[3] = room[2];
    groups[0] = gx; groups[1] = gy; groups[2] = 1u;
}
";

/// How many workgroups a dispatch runs.
pub(crate) enum Groups<'a> {
    Fixed([u32; 2]),
    /// As three words of this buffer say, written by work before.
    Indirect(&'a wgpu::Buffer),
}

/// The first slot, which every run has.
pub(crate) const FIRST: &str = "gpu";

/// A device slot of GPUs.
pub(crate) struct Slot {
    pub name: &'static str,
    /// What the run asks its adapter's name to contain (empty: any).
    wanted: String,
    /// Its GPU while anything holds it.
    open: Mutex<Weak<Gpu>>,
}

impl Slot {
    /// What the run asks its adapter's name to contain.
    #[cfg(test)]
    pub fn wanted(&self) -> &str {
        &self.wanted
    }
}

/// The slots the run gives: `gpu`, then `gpu2`, `gpu3`, .., one per entry of the list `MR_GPU`
/// (separated by commas; not set: one empty entry). Read once per process; opens nothing.
pub(crate) fn slots() -> &'static [Slot] {
    static SLOTS: OnceLock<Vec<Slot>> = OnceLock::new();
    SLOTS.get_or_init(|| {
        let list = std::env::var("MR_GPU").unwrap_or_default();
        let slot = |(k, wanted): (usize, &str)| Slot {
            name: if k == 0 { FIRST } else { format!("{FIRST}{}", k + 1).leak() },
            wanted: wanted.trim().to_string(),
            open: Mutex::default(),
        };
        list.split(',').enumerate().map(slot).collect()
    })
}

/// Which of `adapters` (their names and kinds) serves the last of `wanted`, what the slots up to it
/// ask for in order: of those whose name contains it (whatever the case), one the fewest slots
/// before took, of these the best kind (a discrete GPU, an integrated one, a virtual one, the
/// processor). So two alike give a slot each, and one asked for twice serves both.
fn pick(adapters: &[(String, wgpu::DeviceType)], wanted: &[&str]) -> Result<usize, String> {
    let kind = |i: usize| match adapters[i].1 {
        wgpu::DeviceType::DiscreteGpu => 1,
        wgpu::DeviceType::IntegratedGpu => 2,
        wgpu::DeviceType::VirtualGpu => 3,
        wgpu::DeviceType::Cpu => 4,
        wgpu::DeviceType::Other => 5,
    };
    let mut taken = vec![0; adapters.len()];
    let mut last = None;
    for w in wanted {
        let w = w.to_lowercase();
        let matching = (0..adapters.len()).filter(|&i| adapters[i].0.to_lowercase().contains(&w));
        last = matching.min_by_key(|&i| (taken[i], kind(i)));
        if let Some(i) = last {
            taken[i] += 1;
        }
    }
    let names = || adapters.iter().map(|a| a.0.as_str()).collect::<Vec<_>>().join(", ");
    last.ok_or_else(|| match adapters.is_empty() {
        true => "no GPU adapter found".into(),
        false => format!("no GPU adapter's name contains `{}`, as `MR_GPU` asks (there are: {})", wanted.last().unwrap_or(&""), names()),
    })
}

/// Of `adapters`, those a window `can` be drawn by, the one the first slot opens where it is among
/// them ([`pick`]); Vulkan's before another API's of the same card, as memory is shared through it,
/// and a processor's last.
pub(super) fn for_a_window(adapters: &[wgpu::Adapter], can: &crate::paint::Draws) -> Option<usize> {
    let all: Vec<_> = adapters.iter().map(wgpu::Adapter::get_info).enumerate().filter(|(i, _)| can(&adapters[*i])).collect();
    let real = |i: &wgpu::AdapterInfo| i.device_type != wgpu::DeviceType::Cpu;
    let among = |wanted: &str, fits: &dyn Fn(&wgpu::AdapterInfo) -> bool| {
        let (at, named): (Vec<_>, Vec<_>) = all.iter().filter(|a| fits(&a.1)).map(|(k, i)| (*k, (i.name.clone(), i.device_type))).unzip();
        pick(&named, &[wanted]).ok().map(|k| at[k])
    };
    [slots()[0].wanted.as_str(), ""].into_iter().find_map(|wanted| {
        among(wanted, &|i| real(i) && i.backend == wgpu::Backend::Vulkan).or_else(|| among(wanted, &real)).or_else(|| among(wanted, &|_| true))
    })
}

/// What a device of `adapter` needs on to share memory with other processes ([`super::shared`]), of
/// what the adapter offers.
pub(super) fn shares_memory(adapter: &wgpu::Adapter) -> wgpu::Features {
    adapter.features() & (wgpu::Features::VULKAN_EXTERNAL_MEMORY_FD | wgpu::Features::VULKAN_EXTERNAL_MEMORY_WIN32)
}

/// The one instance all GPUs open here are of, so wgpu tells their buffers apart: one used on
/// another GPU than its own is refused (of two instances, both number theirs from the first, and
/// one would be taken for the other's of its number). Opened where no GPU is open.
pub(super) fn instance() -> Arc<wgpu::Instance> {
    static OPEN: Mutex<Weak<wgpu::Instance>> = Mutex::new(Weak::new());
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(instance) = open.upgrade() {
        return instance;
    }
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    if std::env::var_os("WGPU_BACKEND").is_none() {
        desc.backends = wgpu::Backends::VULKAN;
    }
    // No names on the device's objects unless asked for (`WGPU_DEBUG=1`): to name one the
    // Vulkan loader walks every instance's devices unlocked, and a process holding a second
    // instance (a test binary with this library linked twice) crashes when one opens or
    // closes meanwhile.
    if std::env::var_os("WGPU_DEBUG").is_none() {
        desc.flags.remove(wgpu::InstanceFlags::DEBUG);
    }
    let instance = Arc::new(wgpu::Instance::new(desc));
    *open = Arc::downgrade(&instance);
    instance
}

impl Gpu {
    /// The GPU of slot `name`, opened where it is not open or is gone: the adapter [`pick`]
    /// gives it, among Vulkan's unless `WGPU_BACKEND` says otherwise.
    pub fn get(name: &str) -> Result<Arc<Gpu>, String> {
        let slot = slots().iter().position(|s| s.name == name).ok_or_else(|| format!("the run gives no GPU `{name}`"))?;
        let wanted: Vec<&str> = slots()[..=slot].iter().map(|s| s.wanted.as_str()).collect();
        Gpu::shared(&slots()[slot].open, &wanted)
    }

    /// The GPU `gpu` holds, unless it is gone; else the one [`pick`] gives the last of `wanted`,
    /// opened and held there.
    fn shared(gpu: &Mutex<Weak<Gpu>>, wanted: &[&str]) -> Result<Arc<Gpu>, String> {
        let mut gpu = gpu.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(open) = gpu.upgrade().filter(|g| g.gone.get().is_none()) {
            return Ok(open);
        }
        let open = Arc::new(mr_core::tally::time("gpu.open", None, || Gpu::open(wanted))?);
        *gpu = Arc::downgrade(&open);
        Ok(open)
    }

    pub(crate) fn open(wanted: &[&str]) -> Result<Gpu, String> {
        let _one = mr_core::backend::opening();
        let instance = instance();
        let mut adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
        let named: Vec<_> = adapters.iter().map(|a| a.get_info()).map(|i| (i.name, i.device_type)).collect();
        let adapter = adapters.swap_remove(pick(&named, wanted)?);
        let wgpu::AdapterInfo { name, device_type, .. } = adapter.get_info();
        // Those it has of what is used here: hardware ray queries, and memory shared with other
        // processes.
        let features = adapter.features() & wgpu::Features::EXPERIMENTAL_RAY_QUERY | shares_memory(&adapter);
        let ray_query = features.contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("multirenderer"),
            required_features: features,
            required_limits: adapter.limits(),
            // Ray queries are experimental in wgpu: taken as they are.
            experimental_features: if ray_query {
                // SAFETY: wgpu's experimental features may misbehave; failures show as errors.
                unsafe { wgpu::ExperimentalFeatures::enabled() }
            } else {
                wgpu::ExperimentalFeatures::disabled()
            },
            ..Default::default()
        }))
        .map_err(|e| format!("{name}: {e}"))?;
        let gone = Arc::new(OnceLock::new());
        let lost = gone.clone();
        device.set_device_lost_callback(move |_, why| {
            let _ = lost.set(format!("the device was lost ({why})"));
        });
        Ok(Gpu { ray_query, gone, _instance: Some(instance), ..Gpu::made(device, queue, name, device_type) })
    }

    /// A device opened elsewhere, of the adapter `info` tells of, for what is done on it from here:
    /// nothing of the device itself is changed, and it is submitted to in `turns`.
    pub(super) fn over(device: &wgpu::Device, queue: &wgpu::Queue, info: &wgpu::AdapterInfo, turns: &Turns) -> Gpu {
        let gpu = Gpu::made(device.clone(), queue.clone(), info.name.clone(), info.device_type);
        Gpu { queue: Queue { queue: queue.clone(), lent: Some(turns.clone()) }, ..gpu }
    }

    fn made(device: wgpu::Device, queue: wgpu::Queue, name: String, kind: wgpu::DeviceType) -> Gpu {
        Gpu {
            device,
            queue: Queue { queue, lent: None },
            counts: OnceLock::new(),
            joins: OnceLock::new(),
            target: Mutex::new(None),
            ray_query: false,
            name,
            software: kind == wgpu::DeviceType::Cpu,
            owed: Mutex::default(),
            gone: Arc::default(),
            built: Mutex::default(),
            _instance: None,
        }
    }

    /// A storage buffer holding `words` (at least one word: empty bindings are not allowed).
    pub(crate) fn upload(&self, words: &[u32]) -> wgpu::Buffer {
        let buf = self.output(words.len());
        if !words.is_empty() {
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            self.queue.write(&buf, 0, &bytes);
        }
        buf
    }

    /// Writes `words` into `buf` from word `at` on (queued: before the next submission's work).
    pub fn write(&self, buf: &wgpu::Buffer, at: usize, words: &[u32]) {
        if !words.is_empty() {
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            self.queue.write(buf, 4 * at as u64, &bytes);
        }
    }

    /// A storage buffer of `words` words for a function to write.
    pub fn output(&self, words: usize) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 4 * words.max(1) as u64,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::INDIRECT
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Sets every word of `buf` to zero (before the work after it).
    pub fn clear(&self, buf: &wgpu::Buffer) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.clear_buffer(buf, 0, None);
        self.queue.submit([enc.finish()]);
    }

    /// Copies the first `words` words of `from` into `to` (after the work writing `from`).
    pub fn copy(&self, from: &wgpu::Buffer, to: &wgpu::Buffer, words: usize) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(from, 0, to, 0, 4 * words.max(1) as u64);
        self.queue.submit([enc.finish()]);
    }

    /// Copies word `from_word` of `from` to word `to_word` of `to` (after the work writing it).
    pub(crate) fn copy_word(&self, from: &wgpu::Buffer, from_word: u64, to: &wgpu::Buffer, to_word: u64) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(from, 4 * from_word, to, 4 * to_word, 4);
        self.queue.submit([enc.finish()]);
    }

    /// Copies `words` words of `from` into `to` from word `at` on (after the work writing it).
    pub(crate) fn copy_at(&self, from: &wgpu::Buffer, to: &wgpu::Buffer, at: usize, words: usize) {
        if words > 0 {
            let mut enc = self.device.create_command_encoder(&Default::default());
            enc.copy_buffer_to_buffer(from, 0, to, 4 * at as u64, 4 * words as u64);
            self.queue.submit([enc.finish()]);
        }
    }

    /// Joins a round's grid `from` into `into` (`count` elements of `words` words): where
    /// `keys` is `None`, each element of `into` that is all zeros takes `from`'s; else (the
    /// keys of `from` and those `into` holds) each whose key is below `from`'s takes `from`'s
    /// element and key.
    pub fn join(&self, from: &wgpu::Buffer, into: &wgpu::Buffer, keys: Option<[&wgpu::Buffer; 2]>, count: usize, words: usize) {
        use Binding::{Read, Write};
        let [unique, nearest] = self.joins.get_or_init(|| {
            [
                self.pipeline(&format!("{JOINS}{UNIQUE}"), &[Read, Write, Read]).expect("the unique join builds"),
                self.pipeline(&format!("{JOINS}{NEAREST}"), &[Read, Write, Read, Read, Write]).expect("the nearest join builds"),
            ]
        });
        let Some(([gx, gy], sys)) = self.join_groups(count, words) else { return };
        match keys {
            None => self.dispatch(unique, &[from, into, &sys], &[], Groups::Fixed([gx, gy])),
            Some([keys, best]) => self.dispatch(nearest, &[from, into, &sys, keys, best], &[], Groups::Fixed([gx, gy])),
        };
    }

    /// Joins the round's grid `from` into the grid joined so far `into` (each `count` elements of
    /// `words` words) by the combine `combine` a type states, through this API's code of it
    /// ([`super::extension::landed`]); its pipeline, one per combine, kept as any other.
    pub fn join_stated(&self, from: &wgpu::Buffer, into: &wgpu::Buffer, count: usize, words: usize, combine: &str) {
        use Binding::{Read, Write};
        let land = super::extension::landed(combine, "&joined[i * sys[1] + k]", "w");
        let land = land.unwrap_or_else(|| panic!("refused when the node was made: the extension holds no code of `{combine}`"));
        let pipeline = self.pipeline(&STATED.replace("$land", &land), &[Read, Write, Read]).expect("a stated join builds");
        let Some(([gx, gy], sys)) = self.join_groups(count, words) else { return };
        self.dispatch(&pipeline, &[from, into, &sys], &[], Groups::Fixed([gx, gy]));
    }

    /// The workgroups of a join over `count` elements of `words` words and its system words
    /// (none for no element).
    fn join_groups(&self, count: usize, words: usize) -> Option<([u32; 2], wgpu::Buffer)> {
        let gx = count.div_ceil(64).clamp(1, 65535) as u32;
        let gy = count.div_ceil(64 * gx as usize) as u32;
        (gy > 0).then(|| ([gx, gy], self.upload(&[count as u32, words as u32, gx * 64])))
    }

    /// Replaces each `into[i]` by the first words of `bufs[i]` (keeping its memory), waiting
    /// for the work writing them, in one wait ([`Gpu::wait`]).
    pub fn read(&self, bufs: &[(&Held, usize)], into: &mut [Vec<u32>]) {
        self.there();
        let mut enc = self.device.create_command_encoder(&Default::default());
        let mut staging: Vec<std::sync::MutexGuard<Option<wgpu::Buffer>>> = vec![];
        for &(held, words) in bufs {
            let mut s = held.staging.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let size = held.buf.size();
            let s_buf = s.get_or_insert_with(|| {
                self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: None,
                    size,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            });
            enc.copy_buffer_to_buffer(&held.buf, 0, s_buf, 0, 4 * words.max(1) as u64);
            staging.push(s);
        }
        let submitted = self.submitted([enc.finish()]);
        for (s, &(_, words)) in staging.iter().zip(bufs) {
            let range = 0..4 * words.max(1) as u64;
            s.as_ref().unwrap().map_async(wgpu::MapMode::Read, range, |_| {});
        }
        self.wait(submitted);
        for ((s, &(_, words)), out) in staging.iter().zip(bufs).zip(into) {
            let s = s.as_ref().unwrap();
            {
                let view = s.get_mapped_range(0..4 * words.max(1) as u64).expect("mapped download");
                out.clear();
                out.extend(view.as_chunks::<4>().0.iter().take(words).map(|c| u32::from_le_bytes(*c)));
            }
            s.unmap();
        }
    }

    /// Submits `commands`, no call: the work asked of the device by the system itself, to be
    /// waited for ([`Gpu::wait`]).
    pub(crate) fn submitted(&self, commands: impl IntoIterator<Item = wgpu::CommandBuffer>) -> Submitted {
        let calls = self.owed().ahead();
        Submitted { calls, last: self.queue.submit(commands) }
    }

    /// Makes one call by `submit`, which gives the last it submitted, with the time limit `limit`,
    /// none on a software device; fails the run where the device did not finish a call before it
    /// within that one's, which no wait may ever have asked: a program whose values stay here
    /// waits for nothing.
    pub(crate) fn call(&self, limit: Option<Duration>, submit: impl FnOnce() -> wgpu::SubmissionIndex) {
        /// What a call submitted is known by, once it is; a crash while it submits takes it back.
        struct Giving<'a>(&'a Gpu, u64, Option<Given>);
        impl Drop for Giving<'_> {
            fn drop(&mut self) {
                self.0.owed().given(self.1, self.2.take());
            }
        }
        self.there();
        self.poll(wgpu::PollType::Poll);
        let late = {
            let mut owed = self.owed();
            owed.settle(Instant::now(), |given| given.finished.load(Ordering::Acquire));
            // Late by the word given, which may have come to wait for later work: the device is
            // asked of the call itself.
            if owed.late(Instant::now()).is_some() {
                owed.settle(Instant::now(), |given| self.finished(&given.last, Some(Duration::ZERO)));
            }
            owed.late(Instant::now())
        };
        if let Some(limit) = late {
            self.stuck(format!("the device did not finish a call within its limit of {} ms", limit.as_millis()));
        }
        // Before its time runs: waiting for the turn is none of it.
        let _turn = self.queue.turn();
        let number = self.owed().give(limit.filter(|_| !self.software), Instant::now());
        let mut giving = Giving(self, number, None);
        let last = submit();
        let finished = Arc::new(AtomicBool::new(false));
        let told = Told(finished.clone());
        self.queue.queue.on_submitted_work_done(move || drop(told));
        giving.2 = Some(Given { last, finished });
    }

    /// The calls it was given and may not have finished.
    fn owed(&self) -> std::sync::MutexGuard<'_, Owed<Given>> {
        self.owed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until the device finished `submitted` and all submitted before it, no longer than
    /// the limits together of the calls it may not have finished, of every program on it, since
    /// it runs them one after another; without end where one has none, or there are none. A
    /// device that did not finish then, or was lost, is gone.
    pub(crate) fn wait(&self, submitted: Submitted) {
        let limit = self.owed().together();
        if !self.finished(&submitted.last, limit) {
            let limit = limit.expect("only a wait with a limit ends unfinished").as_millis();
            self.stuck(format!("the device did not finish within {limit} ms, the limits together of the calls it was given"));
        }
        self.owed().finished(submitted.calls, Instant::now());
    }

    /// Whether the device finished `last` and all before it, waiting for it no longer than
    /// `timeout`, if one is given; fails the run where the device was lost.
    ///
    /// At its end a wait with a timeout may meet a race of wgpu's: it reads how far the device is,
    /// another thread's poll takes the work finished since off the queue, and the wait, finding
    /// the queue empty and what it read too old, panics. All is finished then, and that poll took
    /// it whole, so asked once more the device says so, having no older answer to give; where it
    /// does not, the panic was another and goes on. What the wait took before it crashed is at
    /// most a [`Told`], which is let go. So this is for ends hardly ever met: whether a call is
    /// finished is learnt by polling without a wait ([`Given::finished`]).
    ///
    /// wgpu holds the device for as long as it waits: another thread presenting a frame of it, or
    /// destroying what is on it, stands still until the wait ends. So a device lent is asked
    /// again and again ([`ASKED`]) and left free between.
    fn finished(&self, last: &wgpu::SubmissionIndex, timeout: Option<Duration>) -> bool {
        let wait = |timeout| self.poll(wgpu::PollType::Wait { submission_index: Some(last.clone()), timeout });
        match timeout {
            _ if self.queue.lent.is_some() && timeout != Some(Duration::ZERO) => {
                let began = Instant::now();
                loop {
                    if self.finished(last, Some(Duration::ZERO)) {
                        return true;
                    }
                    if timeout.is_some_and(|t| began.elapsed() >= t) {
                        return false;
                    }
                    std::thread::sleep(ASKED);
                }
            }
            None => wait(None),
            Some(_) => catch_unwind(AssertUnwindSafe(|| wait(timeout))).unwrap_or_else(|panic| {
                self.there();
                if wait(Some(Duration::ZERO)) { true } else { resume_unwind(panic) }
            }),
        }
    }

    /// Polls the device: whether what `how` waits for is finished; fails the run where the device
    /// was lost.
    fn poll(&self, how: wgpu::PollType) -> bool {
        // wgpu panics where the device is lost while it waits, having said why (`gone`).
        match catch_unwind(AssertUnwindSafe(|| self.device.poll(how))) {
            Ok(Err(wgpu::PollError::Timeout)) => false,
            Ok(done) => done.map(|_| true).expect("waiting for the GPU"),
            Err(panic) if self.gone.get().is_none() => resume_unwind(panic),
            Err(_) => {
                self.there();
                false
            }
        }
    }

    /// The device did not finish in time, as `why` says: it is gone, and the run fails.
    fn stuck(&self, why: String) {
        if self.gone.set(why).is_ok() {
            // Never closed: wgpu waits without end for a queue's work as it drops it.
            std::mem::forget((self.device.clone(), self.queue.queue.clone()));
        }
        self.there();
    }

    /// Fails the run where the device is gone, saying why.
    fn there(&self) {
        if let Some(why) = self.gone.get() {
            mr_core::unfinished(why);
        }
    }

    /// A compute pipeline from `src`, entry `main`, with bindings `0..writable.len()` (storage
    /// buffers, read-write where `writable`). Validation errors are returned, not raised.
    pub fn pipeline(&self, src: &str, bindings: &[Binding]) -> Result<Pipeline, String> {
        self.build(src, bindings, false, true)
    }

    /// [`Gpu::pipeline`] folded or not (a plan's `fold`).
    pub(crate) fn pipeline_folded(&self, src: &str, bindings: &[Binding], fold: bool) -> Result<Pipeline, String> {
        self.build(src, bindings, false, fold)
    }

    /// A raster pipeline from `src`: compute entry `main` (run by [`Gpu::dispatch`]) and
    /// render entries `vs` and `fs` (run by [`Gpu::draw`]: triangle lists into a target it
    /// writes nothing to, its fragments writing storage), with bindings as [`Gpu::pipeline`]'s;
    /// read-write ones are not seen by the vertex stage.
    pub(crate) fn render_pipeline(&self, src: &str, bindings: &[Binding], fold: bool) -> Result<Pipeline, String> {
        self.build(src, bindings, true, fold)
    }

    /// A pipeline built before from the same text, bindings and kind is given again (a
    /// failed one is built again: its error is told each time).
    fn build(&self, src: &str, bindings: &[Binding], render: bool, fold: bool) -> Result<Pipeline, String> {
        let key = (src.to_owned(), bindings.to_vec(), render, fold);
        let slot = self.built.lock().unwrap_or_else(PoisonError::into_inner).entry(key).or_default().clone();
        let mut slot = slot.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(p) = &*slot {
            return Ok(p.clone());
        }
        let made = mr_core::tally::time("gpu.pipeline", Some(mr_core::tally::key(src)), || {
            self.build_anew(src, bindings, render, fold)
        })?;
        *slot = Some(made.clone());
        Ok(made)
    }

    /// It goes to the device as naga's module ([`super::places::module`]), folded where `fold` says
    /// so; a text that does not parse or validate goes as text, for the device's build to tell why.
    fn build_anew(&self, src: &str, bindings: &[Binding], render: bool, fold: bool) -> Result<Pipeline, String> {
        if !self.ray_query && bindings.iter().any(|b| matches!(b, Binding::Structure(_))) {
            return Err("this device offers no hardware ray queries".into());
        }
        let source = match super::places::module(src, fold) {
            Ok((module, removed)) => {
                crate::folding::add(removed);
                wgpu::ShaderSource::Naga(std::borrow::Cow::Owned(module))
            }
            Err(e) if e.starts_with("folded") => return Err(format!("folding broke the shader: {e}")),
            _ => wgpu::ShaderSource::Wgsl(src.into()),
        };
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = self.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source });
        let entries: Vec<_> = bindings
            .iter()
            .enumerate()
            .map(|(i, &b)| wgpu::BindGroupLayoutEntry {
                binding: i as u32,
                visibility: match (render, b) {
                    (false, _) => wgpu::ShaderStages::COMPUTE,
                    (true, Binding::Write) => wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::FRAGMENT,
                    (true, _) => wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::VERTEX_FRAGMENT,
                },
                ty: match b {
                    Binding::Structure(_) => wgpu::BindingType::AccelerationStructure { vertex_return: false },
                    _ => wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: b == Binding::Read },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                },
                count: None,
            })
            .collect();
        let layout = self
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries: &entries,
            });
        let pipeline_layout = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
        let compute = self.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let pipeline = if render {
            Kind::Raster(compute, self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: TARGET,
                        blend: None,
                        write_mask: wgpu::ColorWrites::empty(),
                    })],
                }),
                multiview_mask: None,
                cache: None,
            }))
        } else {
            Kind::Compute(compute)
        };
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(e.to_string());
        }
        Ok(Pipeline { pipeline, layout, bindings: bindings.to_vec(), least: least_sizes(src, bindings.len()) })
    }

    /// The system words and workgroups (buffers of 4 and 3 words) of an items run over as many
    /// items as the first word of `count` says, at most `room`, scattering into a grid `area` wide and high,
    /// in workgroups of `group` calls, written on the device.
    pub fn counted(&self, count: &wgpu::Buffer, room: usize, area: [u32; 2], group: u32) -> (wgpu::Buffer, wgpu::Buffer) {
        let p = self
            .counts
            .get_or_init(|| {
                use Binding::{Read, Write};
                self.pipeline(COUNTS, &[Read, Write, Write, Read]).expect("COUNTS builds")
            });
        let (sys, groups) = (self.output(4), self.output(3));
        let room = self.upload(&[room.min(u32::MAX as usize) as u32, area[0], area[1], group]);
        self.dispatch(p, &[count, &sys, &groups, &room], &[], Groups::Fixed([1, 1]));
        (sys, groups)
    }

    /// Runs `p` over `groups` workgroups with `buffers` bound in order, each holding as many
    /// words as `words` says (where it says nothing, its whole size); what it submitted.
    pub(crate) fn dispatch(&self, p: &Pipeline, buffers: &[&wgpu::Buffer], words: &[Option<usize>], groups: Groups) -> wgpu::SubmissionIndex {
        let mut enc = self.device.create_command_encoder(&Default::default());
        let structures = self.structures(&mut enc, p, buffers, words);
        let stand_ins = self.stand_ins(&mut enc, p, buffers);
        let group = self.group(p, buffers, &stand_ins, &structures);
        let (Kind::Compute(pipeline) | Kind::Raster(pipeline, _)) = &p.pipeline;
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            match groups {
                Groups::Fixed([x, y]) => pass.dispatch_workgroups(x, y, 1),
                Groups::Indirect(b) => pass.dispatch_workgroups_indirect(b, 0),
            }
        }
        self.restore(&mut enc, p, buffers, &stand_ins);
        self.queue.submit([enc.finish()])
    }

    /// Draws `instances` instances of six vertices with render pipeline `p` over a target
    /// `area` wide and high, `buffers` bound in order, holding `words` as [`Gpu::dispatch`]'s.
    pub fn draw(&self, p: &Pipeline, buffers: &[&wgpu::Buffer], words: &[Option<usize>], instances: Instances, area: [u32; 2]) -> wgpu::SubmissionIndex {
        let Kind::Raster(_, pipeline) = &p.pipeline else { unreachable!("a raster pipeline") };
        let mut enc = self.device.create_command_encoder(&Default::default());
        let structures = self.structures(&mut enc, p, buffers, words);
        let stand_ins = self.stand_ins(&mut enc, p, buffers);
        let group = self.group(p, buffers, &stand_ins, &structures);
        let mut target = self.target.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if target.as_ref().is_none_or(|(size, _)| *size != area) {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: area[0].max(1), height: area[1].max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: TARGET,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            *target = Some((area, texture.create_view(&Default::default())));
        }
        let view = &target.as_ref().expect("made above").1;
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Discard },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            match instances {
                Instances::Fixed(n) => pass.draw(0..6, 0..n),
                Instances::Indirect(b) => pass.draw_indirect(b, 0),
            }
        }
        self.restore(&mut enc, p, buffers, &stand_ins);
        self.queue.submit([enc.finish()])
    }
}

impl Gpu {
    /// The bind group of `p` with `buffers` bound in order, a structure in place of each
    /// buffer of primitives.
    fn group(&self, p: &Pipeline, buffers: &[&wgpu::Buffer], stand_ins: &[Option<wgpu::Buffer>], structures: &[Option<wgpu::Tlas>]) -> wgpu::BindGroup {
        let entries: Vec<_> = buffers
            .iter()
            .zip(structures)
            .enumerate()
            .map(|(i, (b, s))| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: match (s, &stand_ins[i]) {
                    (Some(s), _) => s.as_binding(),
                    (None, Some(stand_in)) => stand_in.as_entire_binding(),
                    (None, None) => b.as_entire_binding(),
                },
            })
            .collect();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &p.layout, entries: &entries })
    }

    /// Per binding of `p`, where its buffer is smaller than the shader declares (an empty
    /// value is still one word), a stand-in of the size declared, its start a copy of the
    /// buffer (by `enc`) and the rest zero. Only bound: every count code reads comes from the
    /// words the system knows a buffer holds, never a buffer's size.
    fn stand_ins(&self, enc: &mut wgpu::CommandEncoder, p: &Pipeline, buffers: &[&wgpu::Buffer]) -> Vec<Option<wgpu::Buffer>> {
        buffers
            .iter()
            .zip(&p.bindings)
            .zip(&p.least)
            .map(|((b, &kind), &least)| {
                (!matches!(kind, Binding::Structure(_)) && b.size() < least).then(|| {
                    let stand_in = self.output(least.div_ceil(4) as usize);
                    enc.copy_buffer_to_buffer(b, 0, &stand_in, 0, b.size());
                    stand_in
                })
            })
            .collect()
    }

    /// Copies what the work wrote into each writable binding's stand-in back into its buffer,
    /// as far as the buffer goes.
    fn restore(&self, enc: &mut wgpu::CommandEncoder, p: &Pipeline, buffers: &[&wgpu::Buffer], stand_ins: &[Option<wgpu::Buffer>]) {
        for ((b, &kind), stand_in) in buffers.iter().zip(&p.bindings).zip(stand_ins) {
            if let Some(s) = stand_in
                && kind == Binding::Write
            {
                enc.copy_buffer_to_buffer(s, 0, b, 0, b.size());
            }
        }
    }

    /// For each structure `p` binds, the acceleration structure over the primitives in its
    /// buffer (as many as the words it holds make), built by `enc` (one bottom level of them,
    /// one instance of it on top; of none, no instance).
    fn structures(&self, enc: &mut wgpu::CommandEncoder, p: &Pipeline, buffers: &[&wgpu::Buffer], words: &[Option<usize>]) -> Vec<Option<wgpu::Tlas>> {
        let mut out = vec![];
        for (i, (b, &kind)) in buffers.iter().zip(&p.bindings).enumerate() {
            let Binding::Structure(geometry) = kind else {
                out.push(None);
                continue;
            };
            let bytes = words.get(i).copied().flatten().map_or(b.size(), |w| 4 * w as u64);
            let count = (bytes / geometry.bytes()) as u32;
            let flags = wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE;
            let update_mode = wgpu::AccelerationStructureUpdateMode::Build;
            let mut tlas = self.device.create_tlas(&wgpu::CreateTlasDescriptor {
                label: None,
                max_instances: 1,
                flags,
                update_mode,
            });
            if count > 0 {
                let boxes = wgpu::BlasAABBGeometrySizeDescriptor {
                    primitive_count: count,
                    flags: wgpu::AccelerationStructureGeometryFlags::empty(),
                };
                // Opaque: a triangle met is a hit, no code asked.
                let triangles = wgpu::BlasTriangleGeometrySizeDescriptor {
                    vertex_format: wgpu::VertexFormat::Float32x3,
                    vertex_count: 3 * count,
                    index_format: None,
                    index_count: None,
                    flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
                };
                let sizes = match geometry {
                    Geometry::Boxes => wgpu::BlasGeometrySizeDescriptors::AABBs { descriptors: vec![boxes.clone()] },
                    Geometry::Triangles => wgpu::BlasGeometrySizeDescriptors::Triangles { descriptors: vec![triangles.clone()] },
                };
                let blas = self.device.create_blas(&wgpu::CreateBlasDescriptor { label: None, flags, update_mode }, sizes);
                // The primitives copied where a structure's build may read them.
                let input = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: None,
                    size: count as u64 * geometry.bytes(),
                    usage: wgpu::BufferUsages::BLAS_INPUT | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                enc.copy_buffer_to_buffer(b, 0, &input, 0, input.size());
                *tlas.get_mut_single(0).expect("one instance") = Some(wgpu::TlasInstance::new(
                    &blas,
                    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                    0,
                    0xff,
                ));
                let entry = wgpu::BlasBuildEntry {
                    blas: &blas,
                    geometry: match geometry {
                        Geometry::Boxes => wgpu::BlasGeometries::AabbGeometries(vec![wgpu::BlasAabbGeometry {
                            size: &boxes,
                            stride: geometry.bytes(),
                            aabb_buffer: &input,
                            primitive_offset: 0,
                        }]),
                        Geometry::Triangles => wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                            size: &triangles,
                            vertex_buffer: &input,
                            first_vertex: 0,
                            vertex_stride: geometry.bytes() / 3,
                            index_buffer: None,
                            first_index: None,
                            transform_buffer: None,
                            transform_buffer_offset: None,
                        }]),
                    },
                };
                enc.build_acceleration_structures(std::iter::once(&entry), std::iter::once(&tlas));
            } else {
                enc.build_acceleration_structures(std::iter::empty(), std::iter::once(&tlas));
            }
            out.push(Some(tlas));
        }
        out
    }
}

/// The format of the colour target draws write nothing to.
const TARGET: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

/// How many instances a draw runs.
pub(crate) enum Instances<'a> {
    Fixed(u32),
    /// As the four words of this buffer say (vertices, instances, first vertex, first
    /// instance), written by work before.
    Indirect(&'a wgpu::Buffer),
}

/// A storage buffer and, once it has been read back, the buffer it is read through (kept, so
/// reading it again allocates nothing).
pub struct Held {
    pub buf: wgpu::Buffer,
    staging: Mutex<Option<wgpu::Buffer>>,
    /// The words it holds, as the system made or copied them (its buffer may be larger: an
    /// empty value is still one word, a kept buffer is reused for fewer).
    words: std::sync::atomic::AtomicUsize,
    _gpu: Arc<Gpu>,
    /// What it was opened from, if it was: held, its maker writes nothing else into it.
    _from: Option<mr_core::compile::Shared>,
}

impl Held {
    /// `buf`, made on `gpu`, which stays open while it is held.
    pub fn new(gpu: &Arc<Gpu>, buf: wgpu::Buffer, words: usize) -> Held {
        Held { buf, staging: Mutex::new(None), words: words.into(), _gpu: gpu.clone(), _from: None }
    }
    /// `from`'s memory, opened on `gpu` ([`super::shared::open`]).
    pub fn opened(gpu: &Arc<Gpu>, from: &mr_core::compile::Shared) -> Result<Held, String> {
        let buf = super::shared::open(gpu, &from.token, from.words)?;
        Ok(Held { _from: Some(from.clone()), ..Held::new(gpu, buf, from.words) })
    }
    pub fn words(&self) -> usize {
        self.words.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub(crate) fn set_words(&self, words: usize) {
        self.words.store(words, std::sync::atomic::Ordering::Relaxed);
    }
}

#[derive(Clone)]
pub(crate) struct Pipeline {
    pipeline: Kind,
    layout: wgpu::BindGroupLayout,
    bindings: Vec<Binding>,
    /// Per binding, the fewest bytes the shader declares it holds (one element of a runtime
    /// array, after what comes before it): a smaller buffer is bound through a stand-in.
    least: Vec<u64>,
}

/// Per binding of group 0 of the shader `src` (`n` of them), the fewest bytes a buffer bound
/// there must hold, as its declared type says: a runtime-sized array one element, a structure
/// ending in one its members before and one element, any other type its size. 0 where the
/// shader cannot be read (it then fails to build anyway).
fn least_sizes(src: &str, n: usize) -> Vec<u64> {
    use naga::{ArraySize, TypeInner};
    let mut out = vec![0; n];
    let mut options = naga::front::wgsl::Options::new();
    options.capabilities = naga::valid::Capabilities::all();
    let Ok(module) = naga::front::wgsl::Frontend::new_with_options(options).parse(src) else { return out };
    let mut layouter = naga::proc::Layouter::default();
    if layouter.update(module.to_ctx()).is_err() {
        return out;
    }
    let least = |ty: naga::Handle<naga::Type>| -> u64 {
        let runtime = |ty: naga::Handle<naga::Type>| match module.types[ty].inner {
            TypeInner::Array { size: ArraySize::Dynamic, stride, .. } => Some(stride as u64),
            _ => None,
        };
        match &module.types[ty].inner {
            TypeInner::Array { size: ArraySize::Dynamic, stride, .. } => *stride as u64,
            TypeInner::Struct { members, span } => match members.last().and_then(|m| runtime(m.ty).map(|s| m.offset as u64 + s)) {
                Some(bytes) => bytes,
                None => *span as u64,
            },
            _ => layouter[ty].size as u64,
        }
    };
    for (_, var) in module.global_variables.iter() {
        if let Some(b) = &var.binding
            && b.group == 0
            && (b.binding as usize) < n
        {
            out[b.binding as usize] = least(var.ty);
        }
    }
    out
}

#[derive(Clone)]
enum Kind {
    Compute(wgpu::ComputePipeline),
    Raster(wgpu::ComputePipeline, wgpu::RenderPipeline),
}

/// Rewrites every `$HEAD.NAME` in `src` to what `resolve(HEAD, NAME, SUB)` gives, where `SUB`
/// is the word after a following `.`, if any; `resolve` says whether it took `.SUB` too. A
/// name of `dotted` (a member's port, `PORT.PART`) stands as one word where HEAD or NAME is.
pub(crate) fn rewrite(
    src: &str,
    dotted: &[&str],
    mut resolve: impl FnMut(&str, &str, Option<&str>) -> Result<(String, bool), String>,
) -> Result<String, String> {
    let one = |s: &str| {
        s.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(s.len())
    };
    // The longest of the dotted names `s` starts with as a whole word, else its first word.
    let word = |s: &str| {
        let whole = |d: &&&str| s.starts_with(**d) && one(&s[d.len()..]) == 0;
        dotted.iter().filter(whole).map(|d| d.len()).max().unwrap_or_else(|| one(s))
    };
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(i) = rest.find('$') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let h = word(after);
        let (head, after) = after.split_at(h);
        let Some(after) = after.strip_prefix('.') else {
            return Err(format!("`${head}` is not `$HEAD.NAME`"));
        };
        let n = word(after);
        if h == 0 || n == 0 {
            return Err(format!("`${head}.` is not `$HEAD.NAME`"));
        }
        let (name, after) = after.split_at(n);
        let sub = after.strip_prefix('.').map(|s| &s[..one(s)]).filter(|s| !s.is_empty());
        let (text, took) = resolve(head, name, sub)?;
        out.push_str(&text);
        rest = match (took, sub) {
            (true, Some(sub)) => &after[1 + sub.len()..],
            _ => after,
        };
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_rewritten() {
        let r = rewrite("fn $self.f() { $a.g($bind.0); $self.o.h(); $self.v.x; }", &[], |h, n, s| {
            Ok(match (n, s) {
                ("o", Some(s)) => (format!("<{h}:{n}:{s}>"), true),
                _ => (format!("<{h}:{n}>"), false),
            })
        });
        assert_eq!(r.unwrap(), "fn <self:f>() { <a:g>(<bind:0>); <self:o:h>(); <self:v>.x; }");
        assert!(rewrite("$self f", &[], |_, _, _| Ok((String::new(), false))).is_err());
        let r = rewrite("$self.o.a.h(); $o.a.h(); $o.ab; $o.a_b.h", &["o.a", "o.a.b"], |h, n, s| Ok((format!("<{h}:{n}:{s:?}>"), s.is_some())));
        assert_eq!(r.unwrap(), "<self:o.a:Some(\"h\")>(); <o.a:h:None>(); <o:ab:None>; <o:a_b:Some(\"h\")>", "a dotted name is one word, as a whole word only");
    }

    /// Which adapter serves each slot: by kind where nothing is asked, by name where it is, one no
    /// slot before took while there is one; none matching is refused, naming what there is.
    #[test]
    fn each_slot_is_given_the_adapter_it_asks_for() {
        use wgpu::DeviceType::{Cpu, DiscreteGpu, IntegratedGpu};
        let list = |of: &[(&str, wgpu::DeviceType)]| of.iter().map(|a| (a.0.to_string(), a.1)).collect::<Vec<_>>();
        let each = |adapters: &[_], wanted: &[&str]| (1..=wanted.len()).map(|k| pick(adapters, &wanted[..k])).collect::<Vec<_>>();
        let one = list(&[("Card A", DiscreteGpu)]);
        assert_eq!(each(&one, &["", ""]), [Ok(0), Ok(0)]);
        assert_eq!(each(&one, &["card", "a"]), [Ok(0), Ok(0)]);
        let alike = list(&[("Card A", DiscreteGpu), ("Card A", DiscreteGpu)]);
        assert_eq!(each(&alike, &["card a", "card a", "card a"]), [Ok(0), Ok(1), Ok(0)]);
        let mixed = list(&[("Soft", Cpu), ("Chip", IntegratedGpu), ("Card", DiscreteGpu)]);
        assert_eq!(each(&mixed, &["", "", ""]), [Ok(2), Ok(1), Ok(0)]);
        assert_eq!(each(&mixed, &["", "soft"]), [Ok(2), Ok(0)]);
        assert_eq!(each(&mixed, &["CARD", ""]), [Ok(2), Ok(1)]);
        let none = Err("no GPU adapter's name contains `other`, as `MR_GPU` asks (there are: Soft, Chip, Card)".to_string());
        assert_eq!(each(&mixed, &["other", "", "other"]), [none.clone(), Ok(2), none]);
        assert_eq!(each(&[], &[""]), [Err("no GPU adapter found".to_string())]);
    }

    /// A device that is gone (said so here: no work that does not end is made) gives no words,
    /// though it would have; asked for again, another is opened, which does.
    #[test]
    fn a_device_that_is_gone_is_read_no_more_and_another_is_opened() {
        let slot = Mutex::new(Weak::new());
        let first = match Gpu::shared(&slot, &[""]) {
            Ok(g) => g,
            Err(e) => return eprintln!("SKIPPED: {e}"),
        };
        let read = |gpu: &Arc<Gpu>| {
            let held = Held::new(gpu, gpu.upload(&[7]), 1);
            let mut words = [vec![]];
            catch_unwind(AssertUnwindSafe(|| gpu.read(&[(&held, 1)], &mut words))).map(|()| words[0].clone())
        };
        assert!(Arc::ptr_eq(&first, &Gpu::shared(&slot, &[""]).unwrap()));
        assert_eq!(read(&first).unwrap(), [7]);
        first.gone.set("gone".into()).unwrap();
        assert!(read(&first).is_err());
        let second = Gpu::shared(&slot, &[""]).unwrap();
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!(read(&second).unwrap(), [7]);
    }

    /// GPUs opened on many threads at once, each its own, are opened one after the other: the
    /// driver is never asked for its devices by two at once, where it may crash the process.
    #[test]
    fn gpus_are_opened_on_many_threads_at_once() {
        // Each round begins with none open, as the driver is least ready then.
        for _ in 0..6 {
            let opened = std::thread::scope(|s| {
                let all: Vec<_> = (0..4).map(|_| s.spawn(|| Gpu::open(&[""]))).collect();
                all.into_iter().map(|t| t.join().unwrap()).collect::<Result<Vec<_>, _>>()
            });
            if let Err(e) = opened {
                return eprintln!("SKIPPED: {e}");
            }
        }
    }

    /// A call the device finished long before anything asked is no late one, however short its limit
    /// was; one that crashed while it was submitted is not waited for.
    #[test]
    fn a_call_finished_unasked_is_not_late() {
        let gpu = match Gpu::open(&[""]) {
            Ok(g) => g,
            Err(e) => return eprintln!("SKIPPED: {e}"),
        };
        let copied = || {
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            enc.clear_buffer(&gpu.output(1), 0, None);
            gpu.queue.submit([enc.finish()])
        };
        let short = Some(Duration::from_millis(1));
        gpu.call(short, copied);
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        gpu.call(short, copied);
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        assert!(catch_unwind(AssertUnwindSafe(|| gpu.call(None, || resume_unwind(Box::new("crashed"))))).is_err());
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        gpu.call(None, copied);
        assert_eq!(gpu.gone.get(), None);
    }

    /// Many threads giving one device small calls at once, some waiting for theirs: every one is
    /// made, none late.
    #[test]
    fn calls_of_many_threads_at_once_are_all_made() {
        let gpu = match Gpu::open(&[""]) {
            Ok(g) => g,
            Err(e) => return eprintln!("SKIPPED: {e}"),
        };
        let clearing = |buf: &wgpu::Buffer| {
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            enc.clear_buffer(buf, 0, None);
            enc.finish()
        };
        std::thread::scope(|s| {
            for thread in 0..8 {
                let (gpu, clearing) = (&gpu, &clearing);
                s.spawn(move || {
                    let buf = gpu.output(1);
                    for k in 0..2000 {
                        gpu.call(Some(Duration::from_secs(20)), || gpu.queue.submit([clearing(&buf)]));
                        if thread % 2 == 0 && k % 8 == 0 {
                            gpu.wait(gpu.submitted([clearing(&buf)]));
                        }
                    }
                });
            }
        });
        assert_eq!(gpu.gone.get(), None);
    }

    /// A call finished in time is not late where work given right behind it, before the word of its
    /// end was asked for, takes longer than its limit.
    #[test]
    fn a_call_is_not_late_for_the_work_behind_it() {
        let gpu = match Gpu::open(&[""]) {
            Ok(g) => g,
            Err(e) => return eprintln!("SKIPPED: {e}"),
        };
        let words = 16 << 20;
        let (from, to, small) = (gpu.output(words), gpu.output(words), gpu.output(1));
        let mut call = None;
        gpu.call(Some(Duration::from_millis(1)), || {
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            enc.clear_buffer(&small, 0, None);
            let last = gpu.queue.submit([enc.finish()]);
            let mut long = gpu.device.create_command_encoder(&Default::default());
            for _ in 0..400 {
                long.copy_buffer_to_buffer(&from, 0, &to, 0, 4 * words as u64);
            }
            gpu.queue.submit([long.finish()]);
            call = Some(last.clone());
            last
        });
        assert!(gpu.finished(&call.unwrap(), None));
        std::thread::sleep(Duration::from_millis(5));
        gpu.call(None, || gpu.queue.submit([]));
        assert_eq!(gpu.gone.get(), None);
    }

    /// While a thread waits for long work on a device lent to it, whom it is of goes on using it, as a
    /// window presents a frame: what takes the device's lock whole returns before the work ends.
    #[test]
    fn a_wait_on_a_device_lent_keeps_it_from_nobody() {
        let own = match Gpu::open(&[""]) {
            Ok(g) => g,
            Err(e) => return eprintln!("SKIPPED: {e}"),
        };
        let lent = Gpu::over(&own.device, &own.queue.queue, &own.device.adapter_info(), &Turns::default());
        let words = 16 << 20;
        let (from, to, other) = (lent.output(words), lent.output(words), lent.output(1));
        let mut long = own.device.create_command_encoder(&Default::default());
        for _ in 0..1000 {
            long.copy_buffer_to_buffer(&from, 0, &to, 0, 4 * words as u64);
        }
        let work = lent.submitted([long.finish()]);
        let last = work.last.clone();
        std::thread::scope(|s| {
            let waits = s.spawn(|| lent.wait(work));
            std::thread::sleep(Duration::from_millis(20));
            assert!(!waits.is_finished(), "the work is too short to show it");
            other.destroy();
            assert!(!own.finished(&last, Some(Duration::ZERO)), "the device was held until the work ended");
            waits.join().unwrap();
        });
        assert!(own.finished(&last, Some(Duration::ZERO)));
    }

    /// While threads submit to a device lent, whoever has the turn finds nothing on it once all
    /// submitted is finished: what wgpu asks as it configures a window's surface anew, panicking
    /// where more came meanwhile.
    #[test]
    fn a_device_lent_is_idle_for_whom_has_the_turn() {
        let own = match Gpu::open(&[""]) {
            Ok(g) => g,
            Err(e) => return eprintln!("SKIPPED: {e}"),
        };
        let turns = Turns::default();
        let lent = Gpu::over(&own.device, &own.queue.queue, &own.device.adapter_info(), &turns);
        let words = 1 << 20;
        let (from, to, ended) = (lent.output(words), lent.output(words), AtomicBool::new(false));
        std::thread::scope(|s| {
            for _ in 0..2 {
                s.spawn(|| {
                    while !ended.load(Ordering::Relaxed) {
                        lent.call(None, || {
                            let mut enc = lent.device.create_command_encoder(&Default::default());
                            enc.copy_buffer_to_buffer(&from, 0, &to, 0, 4 * words as u64);
                            lent.queue.submit([enc.finish()])
                        });
                    }
                });
            }
            let found: Vec<_> = (0..200).map(|_| {
                std::thread::sleep(Duration::from_micros(200));
                let _turn = turns.take();
                own.device.poll(wgpu::PollType::wait_indefinitely())
            }).collect();
            ended.store(true, Ordering::Relaxed);
            let busy = found.iter().filter(|f| !matches!(f, Ok(wgpu::PollStatus::QueueEmpty))).count();
            assert_eq!(busy, 0, "of {} times", found.len());
        });
    }

    /// A buffer of one device used on another is refused, saying so, though both hold one made as
    /// the other was: of two adapters where there are two, of one card else.
    #[test]
    fn a_buffer_of_one_device_is_refused_by_another() {
        let (first, second) = match (Gpu::open(&[""]), Gpu::open(&["", ""])) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(e), _) | (_, Err(e)) => return eprintln!("SKIPPED: {e}"),
        };
        let (of_first, of_second, into) = (first.upload(&[7]), second.upload(&[9]), second.output(1));
        second.copy(&of_second, &into, 1);
        let scope = second.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let copied = catch_unwind(AssertUnwindSafe(|| second.copy(&of_first, &into, 1)));
        let refused = pollster::block_on(scope.pop());
        assert!(copied.is_ok() && refused.is_some(), "a buffer of {} was taken by {}", first.name, second.name);
        let said = refused.unwrap().to_string();
        assert!(said.contains("Device"), "{said}");
    }
}
