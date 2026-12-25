//! Memory of a GPU shared between processes ([`mr_core::Backend::share`]): a value's words, copied
//! on the GPU into a buffer made for others to open, and opened by the text that names it, on
//! the same GPU, by another process of this machine or another device object of this one. No word
//! passes through the host.
//!
//! It is Vulkan's external memory, the one way wgpu's devices offer: a device not driven through
//! Vulkan, or without the extension, refuses, saying so. The text says which GPU and driver the
//! memory is of (another refuses it before touching it), how it was allocated, and how the system
//! names it ([`system`]): on Linux a descriptor of the process that made it, taken from that
//! process while it lives (so nothing but the text is sent), on Windows a name.
//!
//! The maker hands the memory over as its copy ends and waits for that, so what is opened is
//! there; the opener takes it over before its first use (Vulkan's transfer of ownership to and
//! from `QUEUE_FAMILY_EXTERNAL`). Opened, the memory lives on though its maker ends.
//!
//! All unsafe code of sharing stands here.
use std::ops::Deref;
use std::sync::Arc;

use ash::vk;
use mr_core::Buf;
use wgpu::hal::{api::Vulkan, vulkan::Device};

use super::gpu::Gpu;

/// What a shared buffer is used for, on both sides alike: both make the same Vulkan buffer.
const USAGE: wgpu::BufferUsages = wgpu::BufferUsages::STORAGE.union(wgpu::BufferUsages::COPY_SRC).union(wgpu::BufferUsages::COPY_DST);

/// [`USAGE`] as Vulkan says it.
const VK_USAGE: vk::BufferUsageFlags = vk::BufferUsageFlags::from_raw(
    vk::BufferUsageFlags::STORAGE_BUFFER.as_raw()
        | vk::BufferUsageFlags::TRANSFER_SRC.as_raw()
        | vk::BufferUsageFlags::TRANSFER_DST.as_raw(),
);

/// A buffer made for others to open, which they can while it is kept.
struct Sent {
    buffer: wgpu::Buffer,
    /// How many words fit in it.
    room: usize,
    /// What opens it ([`Place`]).
    place: String,
    /// What the system knows the memory by, let go with it.
    _handle: system::Handle,
    _gpu: Arc<Gpu>,
}

/// What a text naming shared memory says.
#[derive(Debug, PartialEq)]
struct Place {
    /// The GPU and its driver, as Vulkan tells them apart.
    ids: [u128; 2],
    /// The size of the buffer, in bytes.
    bytes: u64,
    /// The size of the memory it is bound to and its type's index, which an import states again.
    allocated: u64,
    memory_type: u32,
    /// How the system names the memory ([`system`]).
    handle: String,
}

impl Place {
    fn text(&self) -> String {
        let [gpu, driver] = self.ids;
        format!("{gpu:032x} {driver:032x} {} {} {} {}", self.bytes, self.allocated, self.memory_type, self.handle)
    }

    fn of(text: &str) -> Option<Place> {
        let mut parts = text.splitn(6, ' ');
        let mut id = || u128::from_str_radix(parts.next()?, 16).ok();
        let ids = [id()?, id()?];
        let mut size = || parts.next()?.parse::<u64>().ok();
        let (bytes, allocated, memory_type) = (size()?, size()?, size()?.try_into().ok()?);
        Some(Place { ids, bytes, allocated, memory_type, handle: parts.next()?.into() })
    }
}

/// Copies the first `words` words of `from`, after the work writing them, into a buffer others can
/// open (`into`, one made here before that nobody reads, where they fit in it), and waits for
/// them ([`Gpu::wait`]): the buffer and the text that opens it, or why
/// this GPU shares none.
pub(crate) fn share(gpu: &Arc<Gpu>, from: &wgpu::Buffer, words: usize, into: Option<Buf>) -> Result<(Buf, String), String> {
    let kept = into.and_then(|b| b.downcast::<Sent>().ok()).filter(|s| s.room >= words);
    let to = kept.map_or_else(|| sent(gpu, words).map(Arc::new), Ok)?;
    let mut copy = gpu.device.create_command_encoder(&Default::default());
    copy.copy_buffer_to_buffer(from, 0, &to.buffer, 0, 4 * words.max(1) as u64);
    let give = passed(gpu, &to.buffer, true)?;
    gpu.wait(gpu.submitted([copy.finish(), give]));
    let place = to.place.clone();
    Ok((to, place))
}

/// The buffer `text` names ([`share`]), of which `words` words are read, opened on `gpu`; or why it
/// cannot be.
pub(crate) fn open(gpu: &Gpu, text: &str, words: usize) -> Result<wgpu::Buffer, String> {
    let place = Place::of(text).ok_or("what names the shared memory does not read")?;
    if 4 * words as u64 > place.bytes {
        return Err(format!("the shared memory holds {} bytes, and {words} words are said to be in it", place.bytes));
    }
    let buffer = {
        let device = sharing(gpu)?;
        if ids(&device) != place.ids {
            return Err(format!("the shared memory is of another GPU, or another driver, than {}", gpu.name));
        }
        let (raw, need) = bare(&device, place.bytes)?;
        let fits = need.size <= place.allocated && need.memory_type_bits.checked_shr(place.memory_type).is_some_and(|b| b & 1 == 1);
        let memory = match fits {
            true => system::import(&device, allocation(raw, place.allocated, place.memory_type).info(), &place.handle),
            false => Err("the shared memory is allocated as this driver allocates no buffer".into()),
        };
        bound(&device, raw, memory.map(|m| (m, ())), place.allocated)?.0
    };
    let buffer = wrapped(gpu, buffer, place.bytes);
    let take = passed(gpu, &buffer, false)?;
    gpu.queue.submit([take]);
    Ok(buffer)
}

/// A buffer of `words` words on `gpu` others can open.
fn sent(gpu: &Arc<Gpu>, words: usize) -> Result<Sent, String> {
    let bytes = 4 * words.max(1) as u64;
    let (buffer, handle, place) = {
        let device = sharing(gpu)?;
        let (raw, need) = bare(&device, bytes)?;
        let allocated = memory_type(&device, need.memory_type_bits)
            .and_then(|t| system::export(&device, allocation(raw, need.size, t).info()).map(|(m, h)| (m, (h, t))));
        let (buffer, (handle, memory_type)) = bound(&device, raw, allocated, need.size)?;
        let place = Place { ids: ids(&device), bytes, allocated: need.size, memory_type, handle: handle.text()? };
        (buffer, handle, place.text())
    };
    Ok(Sent { buffer: wrapped(gpu, buffer, bytes), room: words.max(1), place, _handle: handle, _gpu: gpu.clone() })
}

/// Whether `gpu` shares buffers with other processes, and so opens theirs.
pub(crate) fn opens(gpu: &Gpu) -> bool {
    sharing(gpu).is_ok()
}

/// `gpu`'s Vulkan device, where it shares buffers with other processes; else why it does not.
fn sharing(gpu: &Gpu) -> Result<impl Deref<Target = Device> + '_, String> {
    let name = &gpu.name;
    // SAFETY: the device is only used to make objects of its own; nothing of it is destroyed.
    let device = unsafe { gpu.device.as_hal::<Vulkan>() };
    let device = device.ok_or_else(|| format!("{name} is not driven through Vulkan, which alone shares memory between processes here"))?;
    if !device.enabled_device_extensions().contains(&system::EXTENSION) {
        return Err(format!("{name}'s driver lacks {}", system::EXTENSION.to_string_lossy()));
    }
    let instance = device.shared_instance();
    if instance.instance_api_version() < vk::API_VERSION_1_1 {
        return Err("the system's Vulkan is older than 1.1, which tells GPUs apart".into());
    }
    let info = vk::PhysicalDeviceExternalBufferInfo::default().usage(VK_USAGE).handle_type(system::TYPE);
    let mut offers = vk::ExternalBufferProperties::default();
    // SAFETY: the physical device is of this instance, whose version has the function.
    unsafe {
        instance.raw_instance().get_physical_device_external_buffer_properties(device.raw_physical_device(), &info, &mut offers);
    }
    let both = vk::ExternalMemoryFeatureFlags::EXPORTABLE | vk::ExternalMemoryFeatureFlags::IMPORTABLE;
    match offers.external_memory_properties.external_memory_features.contains(both) {
        true => Ok(device),
        false => Err(format!("{name}'s driver shares no buffers between processes")),
    }
}

/// What tells `device`'s GPU and its driver from any other of this machine.
fn ids(device: &Device) -> [u128; 2] {
    let mut ids = vk::PhysicalDeviceIDProperties::default();
    let mut all = vk::PhysicalDeviceProperties2::default().push_next(&mut ids);
    // SAFETY: the physical device is of this instance, of a version having the function
    // ([`sharing`]).
    unsafe { device.shared_instance().raw_instance().get_physical_device_properties2(device.raw_physical_device(), &mut all) };
    [ids.device_uuid, ids.driver_uuid].map(u128::from_be_bytes)
}

/// The first type of memory among `bits` on the device itself; else the first among them.
fn memory_type(device: &Device, bits: u32) -> Result<u32, String> {
    // SAFETY: the physical device is of this instance.
    let types = unsafe { device.shared_instance().raw_instance().get_physical_device_memory_properties(device.raw_physical_device()) };
    let types = types.memory_types_as_slice().iter().zip(0..).filter(|(_, i)| bits >> i & 1 == 1);
    let best = types.min_by_key(|(t, _)| !t.property_flags.contains(vk::MemoryPropertyFlags::DEVICE_LOCAL));
    best.map(|(_, i)| i).ok_or_else(|| "its driver offers no memory for a shared buffer".into())
}

/// A Vulkan buffer of `bytes` bytes whose memory is to be shared, none bound yet, and what
/// memory it needs.
fn bare(device: &Device, bytes: u64) -> Result<(vk::Buffer, vk::MemoryRequirements), String> {
    let mut shared = vk::ExternalMemoryBufferCreateInfo::default().handle_types(system::TYPE);
    let info = vk::BufferCreateInfo::default().size(bytes).usage(VK_USAGE).sharing_mode(vk::SharingMode::EXCLUSIVE).push_next(&mut shared);
    // SAFETY: a buffer of at least a byte, of a usage and handle type the driver offers
    // ([`sharing`]).
    let raw = unsafe { device.raw_device().create_buffer(&info, None) }.map_err(|e| format!("no buffer to share: {e}"))?;
    // SAFETY: the buffer was made just now by this device.
    Ok((raw, unsafe { device.raw_device().get_buffer_memory_requirements(raw) }))
}

/// Memory for one buffer alone, as both sides ask for it: some drivers share no other.
struct Allocation {
    alone: vk::MemoryDedicatedAllocateInfo<'static>,
    bytes: u64,
    memory_type: u32,
}

fn allocation(raw: vk::Buffer, bytes: u64, memory_type: u32) -> Allocation {
    Allocation { alone: vk::MemoryDedicatedAllocateInfo::default().buffer(raw), bytes, memory_type }
}

impl Allocation {
    fn info(&mut self) -> vk::MemoryAllocateInfo<'_> {
        vk::MemoryAllocateInfo::default().allocation_size(self.bytes).memory_type_index(self.memory_type).push_next(&mut self.alone)
    }
}

/// Buffer `raw` bound to the memory `made` gives, of `bytes` bytes, as wgpu takes it: from then on
/// wgpu frees both; where either failed, both are freed here. And what came with the memory.
fn bound<T>(device: &Device, raw: vk::Buffer, made: Result<(vk::DeviceMemory, T), String>, bytes: u64) -> Result<(wgpu::hal::vulkan::Buffer, T), String> {
    let on = device.raw_device();
    let bound = made.and_then(|(memory, with)| {
        // SAFETY: memory of this device, allocated for this buffer alone, neither bound before.
        let bound = unsafe { on.bind_buffer_memory(raw, memory, 0) };
        bound.map(|()| (memory, with)).map_err(|e| {
            // SAFETY: allocated by this device, bound to nothing, used by nothing.
            unsafe { on.free_memory(memory, None) };
            format!("the shared memory is not bound: {e}")
        })
    });
    match bound {
        // SAFETY: the buffer and all of its memory are given to wgpu, and used here no more.
        Ok((memory, with)) => Ok((unsafe { wgpu::hal::vulkan::Buffer::from_raw_managed(raw, memory, 0, bytes) }, with)),
        Err(e) => {
            // SAFETY: made by this device, used by nothing.
            unsafe { on.destroy_buffer(raw, None) };
            Err(e)
        }
    }
}

/// `buffer` of `bytes` bytes ([`bound`], of `gpu`'s device) as a buffer of wgpu's.
fn wrapped(gpu: &Gpu, buffer: wgpu::hal::vulkan::Buffer, bytes: u64) -> wgpu::Buffer {
    let desc = wgpu::BufferDescriptor { label: None, size: bytes, usage: USAGE, mapped_at_creation: false };
    // SAFETY: made by this device with this size and usage, not empty; what it holds is read
    // only as far as a copy wrote it ([`share`]).
    unsafe { gpu.device.create_buffer_from_hal::<Vulkan>(buffer, &desc) }
}

/// The commands handing `buffer`'s memory over to other processes (`given`), after the work before
/// them, or taking it over from them, before the work after.
fn passed(gpu: &Gpu, buffer: &wgpu::Buffer, given: bool) -> Result<wgpu::CommandBuffer, String> {
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    {
        let device = sharing(gpu)?;
        let (own, others) = (device.queue_family_index(), vk::QUEUE_FAMILY_EXTERNAL);
        // SAFETY: the handle is only named in a barrier; the buffer outlives the commands, as wgpu
        // drops no buffer before the work submitted ends.
        let raw = unsafe { buffer.as_hal::<Vulkan>().ok_or("the buffer is not Vulkan's")?.raw_handle() };
        let all = vk::BufferMemoryBarrier::default().buffer(raw).offset(0).size(vk::WHOLE_SIZE);
        let barrier = match given {
            true => all.src_access_mask(vk::AccessFlags::TRANSFER_WRITE).src_queue_family_index(own).dst_queue_family_index(others),
            false => all
                .dst_access_mask(vk::AccessFlags::MEMORY_READ | vk::AccessFlags::MEMORY_WRITE)
                .src_queue_family_index(others)
                .dst_queue_family_index(own),
        };
        let stages = vk::PipelineStageFlags::ALL_COMMANDS;
        // SAFETY: a barrier recorded outside any pass into commands wgpu began and will end,
        // which hold nothing else.
        unsafe {
            encoder.as_hal_mut::<Vulkan, _, _>(|e| {
                let commands = e.ok_or("the commands are not Vulkan's")?.raw_handle();
                device.raw_device().cmd_pipeline_barrier(commands, stages, stages, vk::DependencyFlags::empty(), &[], &[barrier], &[]);
                Ok::<_, String>(())
            })?;
        }
    }
    Ok(encoder.finish())
}

/// Linux: the memory is a descriptor of the process that made it, named by that process and the
/// descriptor's number; the opener takes a duplicate of it from that process.
#[cfg(target_os = "linux")]
mod system {
    use super::{Device, vk};
    use rustix::process::{Pid, PidfdFlags, PidfdGetfdFlags, pidfd_getfd, pidfd_open};
    use std::ffi::CStr;
    use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};

    pub const EXTENSION: &CStr = ash::khr::external_memory_fd::NAME;
    pub const TYPE: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;

    pub struct Handle(OwnedFd);

    impl Handle {
        pub fn text(&self) -> Result<String, String> {
            let pid = std::process::id();
            Ok(format!("{pid} {} {}", self.0.as_raw_fd(), told_apart(pid)?))
        }
    }

    /// What tells process `pid` from another of that number, in another container or later: the
    /// numbering it is of, and when it started.
    fn told_apart(pid: u32) -> Result<String, String> {
        let failed = |e: std::io::Error| format!("process {pid}, which made the shared memory, is not to be seen: {e}");
        let numbering = std::fs::read_link(format!("/proc/{pid}/ns/pid")).map_err(failed)?;
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).map_err(failed)?;
        // Its 22nd field; the second, a name in parentheses, may hold spaces.
        let started = stat.rsplit(')').next().and_then(|s| s.split_whitespace().nth(19)).unwrap_or_default();
        Ok(format!("{} {started}", numbering.display()))
    }

    /// Memory allocated as `info` says, for others to open, and what names it.
    pub fn export(device: &Device, info: vk::MemoryAllocateInfo) -> Result<(vk::DeviceMemory, Handle), String> {
        let on = device.raw_device();
        let mut shared = vk::ExportMemoryAllocateInfo::default().handle_types(TYPE);
        // SAFETY: a size and type the buffer it is for asked, of a handle type the driver offers.
        let memory = unsafe { on.allocate_memory(&info.push_next(&mut shared), None) }.map_err(|e| format!("no memory to share: {e}"))?;
        let get = vk::MemoryGetFdInfoKHR::default().memory(memory).handle_type(TYPE);
        let functions = ash::khr::external_memory_fd::Device::new(device.shared_instance().raw_instance(), on);
        // SAFETY: the extension is on (`sharing`), the memory made to be exported so; the
        // descriptor given is this process's own, held by nothing else.
        match unsafe { functions.get_memory_fd(&get).map(|fd| OwnedFd::from_raw_fd(fd)) } {
            Ok(fd) => Ok((memory, Handle(fd))),
            Err(e) => {
                // SAFETY: allocated just now, used by nothing.
                unsafe { on.free_memory(memory, None) };
                Err(format!("the memory is not shared: {e}"))
            }
        }
    }

    /// The memory `handle` names ([`Handle::text`]), imported as `info` says.
    pub fn import(device: &Device, info: vk::MemoryAllocateInfo, handle: &str) -> Result<vk::DeviceMemory, String> {
        let mut parts = handle.splitn(3, ' ');
        let mut number = || parts.next()?.parse::<i32>().ok();
        let named = (number(), number(), parts.next());
        let (Some(number), Some(descriptor), Some(who)) = named else { return Err("what names the shared memory does not read".into()) };
        let pid = Pid::from_raw(number).filter(|_| number > 0).ok_or("what names the shared memory names no process")?;
        let process = pidfd_open(pid, PidfdFlags::empty()).map_err(|e| format!("process {number}, which made the shared memory, is not reached: {e}"))?;
        // Asked once the process is held: of that number since then there is no other.
        if told_apart(number as u32)? != who {
            return Err(format!("process {number} is not the one that made the shared memory (it ended, or runs in another container)"));
        }
        let fd = pidfd_getfd(&process, descriptor, PidfdGetfdFlags::empty())
            .map_err(|e| format!("the system does not let this process take the shared memory of process {number}: {e}"))?;
        let mut shared = vk::ImportMemoryFdInfoKHR::default().handle_type(TYPE).fd(fd.as_raw_fd());
        // SAFETY: a descriptor of memory exported so by the same driver for the same GPU
        // (`open` compared them), its size and type as it was allocated.
        let memory = unsafe { device.raw_device().allocate_memory(&info.push_next(&mut shared), None) }.map_err(|e| format!("the shared memory is not opened: {e}"))?;
        // Taken by the import: closed by the driver from now on.
        let _ = fd.into_raw_fd();
        Ok(memory)
    }
}

/// Windows: the memory has a name in this session of the system, there while its maker keeps it or
/// anything has it open.
#[cfg(windows)]
mod system {
    use super::{Device, vk};
    use std::ffi::CStr;
    use std::hash::{BuildHasher, RandomState};
    use std::os::windows::io::{FromRawHandle, OwnedHandle};

    pub const EXTENSION: &CStr = ash::khr::external_memory_win32::NAME;
    pub const TYPE: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32;
    /// Reading and writing it (`DXGI_SHARED_RESOURCE_READ | DXGI_SHARED_RESOURCE_WRITE`).
    const ACCESS: vk::DWORD = 0x8000_0001;

    pub struct Handle {
        name: String,
        _open: OwnedHandle,
    }

    impl Handle {
        pub fn text(&self) -> Result<String, String> {
            Ok(self.name.clone())
        }
    }

    fn wide(name: &str) -> Vec<u16> {
        name.encode_utf16().chain([0]).collect()
    }

    /// Memory allocated as `info` says, for others to open, and what names it.
    pub fn export(device: &Device, info: vk::MemoryAllocateInfo) -> Result<(vk::DeviceMemory, Handle), String> {
        let on = device.raw_device();
        // Two numbers of the system's randomness: no other names its memory so.
        let [a, b] = [0, 1].map(|k| RandomState::new().hash_one(k));
        let name = format!("Local\\multirenderer-{a:016x}{b:016x}");
        let text = wide(&name);
        let mut named = vk::ExportMemoryWin32HandleInfoKHR::default().dw_access(ACCESS).name(text.as_ptr());
        let mut shared = vk::ExportMemoryAllocateInfo::default().handle_types(TYPE);
        // SAFETY: a size and type the buffer it is for asked, of a handle type the driver offers;
        // the name ends in a zero and outlives the call.
        let memory = unsafe { on.allocate_memory(&info.push_next(&mut shared).push_next(&mut named), None) }.map_err(|e| format!("no memory to share: {e}"))?;
        let get = vk::MemoryGetWin32HandleInfoKHR::default().memory(memory).handle_type(TYPE);
        let functions = ash::khr::external_memory_win32::Device::new(device.shared_instance().raw_instance(), on);
        // SAFETY: the extension is on (`sharing`), the memory made to be exported so; the handle
        // given is this process's own, held by nothing else.
        match unsafe { functions.get_memory_win32_handle(&get).map(|h| OwnedHandle::from_raw_handle(h as _)) } {
            Ok(open) => Ok((memory, Handle { name, _open: open })),
            Err(e) => {
                // SAFETY: allocated just now, used by nothing.
                unsafe { on.free_memory(memory, None) };
                Err(format!("the memory is not shared: {e}"))
            }
        }
    }

    /// The memory named `handle`, imported as `info` says.
    pub fn import(device: &Device, info: vk::MemoryAllocateInfo, handle: &str) -> Result<vk::DeviceMemory, String> {
        let text = wide(handle);
        let mut shared = vk::ImportMemoryWin32HandleInfoKHR::default().handle_type(TYPE).name(text.as_ptr());
        // SAFETY: a name of memory exported so by the same driver for the same GPU (`open`
        // compared them), its size and type as it was allocated; it ends in a zero and outlives
        // the call.
        unsafe { device.raw_device().allocate_memory(&info.push_next(&mut shared), None) }.map_err(|e| format!("the shared memory is not opened (its maker may have ended): {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::gpu::Held;

    fn words(gpu: &Arc<Gpu>, buffer: wgpu::Buffer, n: usize) -> Vec<u32> {
        let mut out = [vec![]];
        gpu.read(&[(&Held::new(gpu, buffer, n), n)], &mut out);
        let [out] = out;
        out
    }

    /// Words shared by one device are opened by another of the same card as they are, and stay so
    /// once their maker let them go; opened on another GPU, or by a text naming another, they are
    /// refused, as is a text saying more words than there are or none at all. Skipped where the
    /// card shares none, saying why.
    #[test]
    fn shared_memory_is_opened_on_its_own_gpu_alone() {
        let (first, again, other) = match (Gpu::open(&[""]), Gpu::open(&[""]), Gpu::open(&["", ""])) {
            (Ok(a), Ok(b), Ok(c)) => (Arc::new(a), Arc::new(b), Arc::new(c)),
            (Err(e), ..) | (_, Err(e), _) | (.., Err(e)) => return eprintln!("SKIPPED: {e}"),
        };
        let given: Vec<u32> = (0..1000).map(|k| k * k + 1).collect();
        let (kept, text) = match share(&first, &first.upload(&given), given.len(), None) {
            Ok(shared) => shared,
            Err(e) => return eprintln!("SKIPPED: {e}"),
        };
        let opened = open(&again, &text, given.len()).unwrap();
        // Another GPU, by the text and by a device where there is a second.
        let place = Place::of(&text).unwrap();
        assert_eq!(place.text(), text);
        let elsewhere = Place { ids: [place.ids[0] ^ 1, place.ids[1]], ..Place::of(&text).unwrap() };
        assert!(open(&again, &elsewhere.text(), 1).unwrap_err().contains("another GPU"));
        match other.name == first.name {
            true => eprintln!("SKIPPED: a second GPU, there is none"),
            false => println!("on {}: {}", other.name, open(&other, &text, 1).unwrap_err()),
        }
        assert!(open(&again, &text, given.len() + 1).unwrap_err().contains("words are said"));
        assert!(open(&again, "no place", 1).is_err());
        // Shared again into the same memory: the text is the same.
        let fewer = share(&first, &first.upload(&[5, 6]), 2, Some(kept)).unwrap();
        assert_eq!(fewer.1, text);
        let seen = open(&again, &text, 2).unwrap();
        drop(fewer);
        assert_eq!(words(&again, seen, 2), [5, 6]);
        assert_eq!(words(&again, opened, 1000)[2..], given[2..], "what was opened before stays");
    }
}
