//! Ray queries over GPU discovery's face set (a `rayquery` whose `geometry` is the `quadtree`
//! node): the frame's list is read back after discovery (the frame's commands so far
//! submitted and waited for: a stall within the frame, the price of tracing the set the
//! frame discovered) and its faces traced as unit quads, one BLAS per chunk rebuilt where
//! the set changed (`Accel::set_faces`, as CPU discovery's set). A static frame (no
//! discovery) keeps the set. Read a frame late (`geometry` `prev`), the set read back the
//! frame before is traced.

use glam::IVec3;
use mr_core::*;
use mr_gpu::wgpu;

use super::GpuSampler;
use crate::Core;

/// The face set as the ray queries trace it.
pub(super) struct Traced {
    /// Every exposed face of the set's blocks rather than the set's faces (knob `through`).
    exposed: bool,
    /// Read a frame late: the set read back the frame before.
    late: bool,
    held: Option<Vec<(IVec3, u32, u16)>>,
    read: ReadBack,
    /// The last read-back's time (submission, wait and decoding) and faces.
    pub ms: f32,
    pub faces: usize,
}

/// The face list's read-back: its buffer and how much of the list it copies first.
pub(crate) struct ReadBack {
    /// The read-back buffer (the list's count, then its entries).
    staging: Option<wgpu::Buffer>,
    /// Entries copied on the first try (the list's last length and some).
    guess: u64,
}

impl Default for ReadBack {
    fn default() -> Self {
        Self { staging: None, guess: 1 << 16 }
    }
}

/// The read-back's header: the list's count (padded to the entries' alignment).
const HEAD: u64 = 16;

impl Traced {
    pub(super) fn of(g: &mr_components::graph::Checked, discovery: &str) -> Self {
        let reader = g.graph.nodes.values().find(|n| n.inputs.get("geometry").map(String::as_str) == Some(discovery));
        Self {
            exposed: reader.and_then(|n| n.knobs.get("through")).and_then(|v| v.as_str()) == Some("exposed"),
            late: reader.is_some_and(|n| n.when("geometry") == mr_components::graph::When::Prev),
            held: None,
            read: ReadBack::default(),
            ms: 0.0,
            faces: 0,
        }
    }

    pub(super) fn counters(&self) -> [(String, f64); 2] {
        [("set_readback_ms".into(), self.ms as f64), ("set_traced".into(), self.faces as f64)]
    }
}

impl GpuSampler {
    /// The set the ray queries trace this frame (after discovery, before the drawer, whose
    /// forward shading may cast them), then the acceleration structures.
    pub(super) fn trace_set(&mut self, core: &mut Core, enc: &mut wgpu::CommandEncoder, ticket: mr_gpu::Ticket, req: &FrameRequest) {
        if self.traced.is_none() {
            return;
        }
        if !self.now.redraw {
            let start = std::time::Instant::now();
            let mut read = std::mem::take(&mut self.traced.as_mut().expect("checked").read);
            let faces = self.read_list(core, enc, &mut read);
            let t = self.traced.as_mut().expect("checked");
            t.read = read;
            t.faces = faces.len();
            let faces = if t.late { t.held.replace(faces).unwrap_or_default() } else { faces };
            if let Some(a) = &mut core.accel {
                a.set_faces_through(faces, t.exposed, &core.world);
            }
            t.ms = start.elapsed().as_secs_f32() * 1e3;
        }
        if core.build_accel_within(enc, ticket, req) {
            self.bind_faces(core);
        }
    }

    /// This frame's list read back (the commands so far submitted, waited for): its faces as
    /// (absolute cell, face, block).
    pub(crate) fn read_list(&self, core: &Core, enc: &mut wgpu::CommandEncoder, t: &mut ReadBack) -> Vec<(IVec3, u32, u16)> {
        let gpu = &core.gpu;
        let parity = self.now.parity;
        let cap = self.list_cap as u64;
        let mut copied = t.guess.min(cap);
        let mut first = true;
        let (count, words) = loop {
            let size = HEAD + copied * 16;
            if t.staging.as_ref().is_none_or(|s| s.size() < size) {
                t.staging = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("face set read-back"), size: size.next_power_of_two(), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }));
            }
            let staging = t.staging.as_ref().expect("made");
            enc.copy_buffer_to_buffer(&self.lcount, parity as u64 * 4, staging, 0, 4);
            enc.copy_buffer_to_buffer(&self.lists[parity], 0, staging, HEAD, copied * 16);
            let done = std::mem::replace(enc, gpu.device.create_command_encoder(&Default::default()));
            let index = gpu.queue.submit([done.finish()]);
            let slice = staging.slice(..size);
            slice.map_async(wgpu::MapMode::Read, |_| {});
            if let Err(e) = gpu.device.poll(wgpu::PollType::Wait { submission_index: Some(index), timeout: None }) {
                tracing::warn!("face set read-back: {e}");
                return Vec::new();
            }
            let Ok(data) = slice.get_mapped_range() else {
                staging.unmap();
                return Vec::new();
            };
            let count = (u32::from_le_bytes(data[..4].try_into().expect("4 bytes")) as u64).min(cap);
            if count <= copied || !first {
                let n = count.min(copied) as usize;
                let words: Vec<[u32; 4]> = bytemuck::cast_slice(&data[HEAD as usize..HEAD as usize + n * 16]).to_vec();
                drop(data);
                staging.unmap();
                break (count, words);
            }
            // Longer than guessed: once more, the whole list (the stall twice).
            drop(data);
            staging.unmap();
            (copied, first) = (count, false);
        };
        t.guess = (count + count / 2).max(1 << 16);
        let pos: std::collections::HashMap<u16, IVec3> = self.slots.iter().map(|(p, s)| (*s, *p)).collect();
        words
            .into_iter()
            .filter_map(|e| {
                let (key, block) = (e[0], e[2] as u16);
                let l = (key >> 3) & 32767;
                let chunk = pos.get(&((key >> 18) as u16))?;
                let cell = *chunk * 32 + IVec3::new((l & 31) as i32, ((l >> 5) & 31) as i32, ((l >> 10) & 31) as i32);
                Some((cell, key & 7, block))
            })
            .collect()
    }
}
