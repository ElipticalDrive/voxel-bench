//! The hit records' edge between two GPUs' executors: the transfer adapter the schedule names
//! for `visibility` -> `shading`.hits when its ends run on different GPU slots. Each executor
//! holds the edge's resource on its GPU ([`crate::exec::Edges`]); the transfer carries one to
//! the other through the host (read back from the first, written to the second: no peer copy
//! in wgpu). Neither executor's nodes know of it: the first's rays write their records as on
//! one GPU, the second's shading reads the records that arrived.
//!
//! Edge `now` delivers the records just sent (the GPUs take turns); edge `prev` (history) the
//! last frame's, so the second GPU shades frame N - 1 while the first casts N: frame N's
//! image shows the view of frame N - 1 (the first frame's, nothing arrived yet: sky), and the
//! last records cast are never shaded. Its costs are a GPU stage of the first GPU (`copy`:
//! the records into the readback buffer), a CPU stage (`transfer`: the upload) and the wait
//! for the first GPU's frame (the counter `transfer_wait_ms`).
//!
//! The first GPU's edge holds the records in a buffer (rays) or a render target of 8-byte
//! texels (the `gbuffer` drawer's): a target is copied out with its rows padded to 256 bytes
//! (wgpu's copy alignment) and written into the second GPU's records buffer unpadded. A ray
//! caster writing layers (transparency) holds `LAYERS` records per pixel: the second GPU's
//! edge takes the same count (its pass composites them) and all of them cross.
//!
//! Gates on the edge (`shading.hits` read through gate nodes) put the records read back
//! through them on the host, in their serialized form ([`Records`]): the frame's id, its size,
//! the records per pixel and the records' bytes. The second executor's edge holds the last records that arrived
//! (none yet: zeros, which read as sky), shaded with the camera of the frame they were cast
//! in (the second side knows the cameras it asked for, by frame id; a frame id the network
//! zeroed finds none, and the frame's own camera is used). The gates' time is a CPU stage
//! (`gate`); both executors may be one GPU's.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use mr_components::graph::{self, When};
use mr_core::*;
use mr_gpu::{Ticket, wgpu};

use crate::Core;
use crate::exec::Hits;

/// Frames' stats captured from the first GPU's ring (its frames are no frames of their own).
#[derive(Default)]
struct Captured(VecDeque<(u64, FrameStats)>);

impl FrameSink for Captured {
    fn complete(&mut self, frame: CompletedFrame<'_>) {
        self.0.push_back((frame.frame_id, frame.stats));
    }
}

impl Captured {
    /// Frame `id`'s stats (older ones are dropped: their frames were not shaded).
    fn take(&mut self, id: u64) -> Option<FrameStats> {
        while let Some((i, _)) = self.0.front() {
            if *i > id {
                return None;
            }
            let (i, stats) = self.0.pop_front().unwrap();
            if i == id {
                return Some(stats);
            }
        }
        None
    }
}

/// A frame's records on their way: copied into `staging[buffer]` on the first GPU by
/// submission `index`, mapped once `mapped`; cast with `camera`.
struct Sent {
    frame_id: u64,
    camera: Camera,
    buffer: usize,
    index: wgpu::SubmissionIndex,
    mapped: Arc<AtomicBool>,
}

/// The hits edge from the first GPU (`near`) to the second (`far`).
pub(crate) struct Transfer {
    /// On the first GPU: the records read back (two for edge `prev`: one being written while
    /// the other's are shaded).
    staging: Vec<wgpu::Buffer>,
    /// The records sent and not yet delivered, oldest first.
    sent: VecDeque<Sent>,
    /// Edge `prev`: the reader gets the last frame's records.
    late: bool,
    near: Captured,
    /// The edge's ends (the nodes of the transfer's stages); its last CPU times: waiting for
    /// the first GPU's frame (its passes and the records' copy) and the upload.
    nodes: Vec<String>,
    wait_ms: f32,
    upload_ms: f32,
    /// The gates the records cross, if any, and their state.
    gates: Option<Gated>,
    /// Records per pixel the read-back buffers hold.
    layers: u32,
}

/// The gates on the edge: the chain, the cameras of the frames sent and not yet arrived
/// (by frame id), the camera of the records the second GPU holds.
struct Gated {
    chain: mr_core::gate::GateChain,
    cameras: VecDeque<(u64, Camera)>,
    shown: Option<Camera>,
}

/// A frame's hit records on the wire: its id, width, height and records per pixel, then the
/// records' bytes (8 per record, a pixel's layers together, rows unpadded).
pub(crate) struct Records {
    frame_id: u64,
    width: u32,
    height: u32,
    layers: u32,
    bytes: Vec<u8>,
}

impl mr_core::gate::Wire for Records {
    fn encode(&self, out: &mut Vec<u8>) {
        out.reserve(20 + self.bytes.len());
        let mut p = mr_core::gate::Put(out);
        p.u64(self.frame_id);
        p.u32(self.width);
        p.u32(self.height);
        p.u32(self.layers);
        p.bytes(&self.bytes);
    }
    fn decode(bytes: &[u8]) -> Result<Self, mr_core::gate::WireError> {
        let mut g = mr_core::gate::Get(bytes);
        let (frame_id, width, height, layers) = (g.u64()?, g.u32()?, g.u32()?, g.u32()?);
        let n = (width as usize * height as usize * 8)
            .checked_mul(layers as usize)
            .ok_or_else(|| mr_core::gate::WireError(format!("{width}x{height} x {layers} records overflow")))?;
        let bytes = g.take(n)?.to_vec();
        g.end()?;
        Ok(Records { frame_id, width, height, layers, bytes })
    }
}

/// The bytes of a row of `width` records as the first GPU's edge is copied out: a render
/// target's padded to wgpu's copy alignment, `None` for a buffer (copied whole).
fn padded_row(near: &Core) -> Option<u32> {
    let edge = near.edges.hits()?;
    edge.texture().map(|_| (near.width * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT))
}

fn staging(near: &Core, late: bool) -> Vec<wgpu::Buffer> {
    let size = padded_row(near).map_or(Hits::size(near.width, near.height) * near.edges.layers() as u64, |row| row as u64 * near.height as u64);
    let one = || {
        near.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hit records readback"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    };
    (0..if late { 2 } else { 1 }).map(|_| one()).collect()
}

impl Transfer {
    /// The transfer of `g`'s hits edge between the executors' cores, which both hold it.
    pub fn of(g: &graph::Checked, near: &Core, far: &Core) -> anyhow::Result<Self> {
        let (Some(edge), Some(_)) = (near.edges.hits().filter(|h| h.holds_records()), far.edges.records()) else { anyhow::bail!("no hit records cross between the two GPUs (placement = deferred, or draw = gbuffer or visbuffer)") };
        let late = g.graph.nodes.get(&edge.to).is_some_and(|n| n.when("hits") == When::Prev);
        let gates = g.gates_on(&edge.to, "hits").map(|e| Gated { chain: mr_core::gate::GateChain::new(&e.edge(), &e.gates), cameras: VecDeque::new(), shown: None });
        tracing::info!("`{}` -> `{}`.hits: {} -> {} ({}{})", edge.from, edge.to, near.gpu.info.name, far.gpu.info.name, if late { "prev" } else { "now" }, if gates.is_some() { ", through gates" } else { "" });
        Ok(Self { staging: staging(near, late), sent: VecDeque::new(), late, near: Captured::default(), nodes: vec![edge.from.clone(), edge.to.clone()], wait_ms: 0.0, upload_ms: 0.0, gates, layers: near.edges.layers() })
    }

    /// The transfer of `g`'s hits edge from `near`'s GPU to the host, where the shading runs
    /// on the CPU (the same read-back; no gates on it yet).
    pub fn to_host(g: &graph::Checked, near: &Core) -> anyhow::Result<Self> {
        let Some(edge) = near.edges.hits().filter(|h| h.holds_records()) else { anyhow::bail!("the shading on the cpu shades hit records read back: placement = deferred (rays), draw = gbuffer or visbuffer (faces), or splats") };
        anyhow::ensure!(g.gates_on(&edge.to, "hits").is_none(), "gates on the hits of a shading on the cpu: not yet (the records cross to the host without them)");
        let late = g.graph.nodes.get(&edge.to).is_some_and(|n| n.when("hits") == When::Prev);
        tracing::info!("`{}` -> `{}`.hits: {} -> the host ({})", edge.from, edge.to, near.gpu.info.name, if late { "prev" } else { "now" });
        Ok(Self { staging: staging(near, late), sent: VecDeque::new(), late, near: Captured::default(), nodes: vec![edge.from.clone(), edge.to.clone()], wait_ms: 0.0, upload_ms: 0.0, gates: None, layers: near.edges.layers() })
    }

    /// [`Self::arrive`] on the host: the records the edge's timing names, waited for and
    /// copied out (one per pixel, rows unpadded), with the first GPU's stats of their frame and
    /// the camera they were cast with; `None` before any arrived (edge `prev`'s first frame).
    pub fn arrive_host(&mut self, near: &mut Core) -> anyhow::Result<Option<(FrameStats, Camera, Vec<mr_exec_cpu::Record>)>> {
        anyhow::ensure!(self.layers == 1, "layered hit records (transparency) are not shaded on the cpu yet");
        let Some(s) = (self.sent.len() > usize::from(self.late)).then(|| self.sent.pop_front()).flatten() else {
            (self.wait_ms, self.upload_ms) = (0.0, 0.0);
            return Ok(None);
        };
        let start = Instant::now();
        let mut stats = None;
        loop {
            near.ring.poll(&near.gpu, &mut self.near, false)?;
            stats = stats.or_else(|| self.near.take(s.frame_id));
            if s.mapped.load(Ordering::Acquire) && stats.is_some() {
                break;
            }
            near.gpu.device.poll(wgpu::PollType::Wait { submission_index: Some(s.index.clone()), timeout: None })?;
        }
        let arrived = Instant::now();
        let staging = &self.staging[s.buffer];
        let data = staging.slice(..).get_mapped_range()?;
        let (w, h) = (near.width as usize, near.height as usize);
        let row = padded_row(near).map_or(w * 8, |r| r as usize);
        let mut records = Vec::with_capacity(w * h);
        for y in 0..h {
            records.extend(data[y * row..y * row + w * 8].as_chunks::<8>().0.iter().map(|r| mr_exec_cpu::Record(u64::from_le_bytes(*r))));
        }
        drop(data);
        staging.unmap();
        self.wait_ms = (arrived - start).as_secs_f32() * 1e3;
        self.upload_ms = arrived.elapsed().as_secs_f32() * 1e3;
        Ok(Some((stats.unwrap_or_default(), s.camera, records)))
    }

    /// The first GPU's frame sink: its frames' stats, kept for the frame the second completes.
    pub fn sink(&mut self) -> &mut dyn FrameSink {
        &mut self.near
    }

    /// The first half: submits the first GPU's frame `enc` with its records copied out (with
    /// the frame's stats from the first GPU) and starts reading them back.
    pub fn send(&mut self, near: &mut Core, mut enc: wgpu::CommandEncoder, ticket: Ticket, req: &FrameRequest, stats: FrameStats) -> anyhow::Result<()> {
        // The caster began writing layers this frame: the records on their way (one record
        // per pixel) are dropped, the read-back buffers made for the new count.
        if near.edges.layers() != self.layers {
            self.drain(near)?;
            self.layers = near.edges.layers();
        }
        let edge = near.edges.hits().expect("checked at creation");
        // `prev`: the other buffer than the records sent last frame, which are delivered next.
        let buffer = self.sent.back().map_or(0, |s| (s.buffer + 1) % self.staging.len());
        near.ring.stage(&mut enc, ticket, "copy", &self.nodes);
        match (edge.texture(), padded_row(near)) {
            (Some(texture), Some(row)) => enc.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo { buffer: &self.staging[buffer], layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } },
                texture.size(),
            ),
            _ => {
                let records = edge.buffer();
                enc.copy_buffer_to_buffer(records, 0, &self.staging[buffer], 0, records.size());
            }
        }
        let index = near.ring.submit(&near.gpu, enc, ticket, &near.output, req.frame_id, false, stats);
        let mapped = Arc::new(AtomicBool::new(false));
        let done = mapped.clone();
        let failure = near.gpu.failure();
        self.staging[buffer].slice(..).map_async(wgpu::MapMode::Read, move |r| match r {
            Ok(()) => done.store(true, Ordering::Release),
            Err(e) => failure.set(format!("hit records read-back failed: {e}")),
        });
        self.sent.push_back(Sent { frame_id: req.frame_id, camera: req.camera, buffer, index, mapped });
        Ok(())
    }

    /// The second half: the records the edge's timing names (`now`: the frame just sent;
    /// `prev`: the one before) waited for and written to the second GPU. Returns the first
    /// GPU's stats of their frame and the camera they were cast with (the first frame of
    /// `prev`: nothing arrived yet, the second GPU's records are cleared, `req`'s camera).
    pub fn arrive(&mut self, near: &mut Core, far: &mut Core, req: &FrameRequest) -> anyhow::Result<(FrameStats, Camera)> {
        // The second GPU's edge holds as many records per pixel as cross (its pass is compiled
        // for them before it runs; a new edge reads as sky until records arrive).
        if far.edges.layers() != self.layers {
            far.edges.set_layers(&far.gpu, far.width, far.height, self.layers);
            if let Some(g) = &mut self.gates {
                g.shown = None;
            }
        }
        let Some(s) = (self.sent.len() > usize::from(self.late)).then(|| self.sent.pop_front()).flatten() else {
            (self.wait_ms, self.upload_ms) = (0.0, 0.0);
            return Ok((FrameStats::default(), req.camera));
        };
        let start = Instant::now();
        let mut stats = None;
        loop {
            near.ring.poll(&near.gpu, &mut self.near, false)?;
            stats = stats.or_else(|| self.near.take(s.frame_id));
            if s.mapped.load(Ordering::Acquire) && stats.is_some() {
                break;
            }
            near.gpu.device.poll(wgpu::PollType::Wait { submission_index: Some(s.index.clone()), timeout: None })?;
        }
        let arrived = Instant::now();
        let staging = &self.staging[s.buffer];
        let records = far.edges.records().expect("checked at creation").buffer();
        let data = staging.slice(..).get_mapped_range()?;
        if let Some(gated) = &mut self.gates {
            let (w, h) = (near.width, near.height);
            let width = w as usize * 8;
            let layers = self.layers;
            let bytes = match padded_row(near) {
                Some(row) => data.chunks(row as usize).take(h as usize).flat_map(|r| &r[..width]).copied().collect(),
                None => data[..width * h as usize * layers as usize].to_vec(),
            };
            drop(data);
            staging.unmap();
            self.wait_ms = (arrived - start).as_secs_f32() * 1e3;
            gated.cameras.push_back((s.frame_id, s.camera));
            let gate_start = Instant::now();
            let got = gated.chain.gates.pass(req.time, Some(Records { frame_id: s.frame_id, width: w, height: h, layers, bytes }));
            let gate_ms = gate_start.elapsed().as_secs_f32() * 1e3;
            // The last that fits this frame (one sent before a resize, or before the caster
            // began writing layers, does not).
            if let Some(r) = got.into_iter().rev().find(|r| (r.width, r.height, r.layers) == (w, h, layers)) {
                far.gpu.queue.write_buffer(records, 0, &r.bytes);
                while gated.cameras.front().is_some_and(|(id, _)| *id < r.frame_id) {
                    gated.cameras.pop_front();
                }
                gated.shown = Some(gated.cameras.front().filter(|(id, _)| *id == r.frame_id).map_or(req.camera, |(_, c)| *c));
            }
            // The transfer's stage: the records copied out of the read-back and written.
            self.upload_ms = arrived.elapsed().as_secs_f32() * 1e3 - gate_ms;
            let mut stats = stats.unwrap_or_default();
            let ids: Vec<String> = gated.chain.nodes.iter().map(|(id, _)| id.clone()).collect();
            stats.stages.push(StageTime::cpu("gate", &ids, gate_ms));
            stats.gates.extend(gated.chain.reports());
            return Ok((stats, gated.shown.unwrap_or(req.camera)));
        }
        match padded_row(near) {
            // A target's rows, unpadded into the records.
            Some(row) => {
                let width = near.width as usize * 8;
                let size = wgpu::BufferSize::new((width * near.height as usize) as u64).expect("a frame has pixels");
                let mut view = far.gpu.queue.write_buffer_with(records, 0, size).ok_or_else(|| anyhow::anyhow!("writing the hit records on {}", far.gpu.info.name))?;
                for (y, from) in data.chunks(row as usize).enumerate() {
                    view.slice(y * width..(y + 1) * width).copy_from_slice(&from[..width]);
                }
            }
            None => far.gpu.queue.write_buffer(records, 0, &data),
        }
        drop(data);
        staging.unmap();
        self.wait_ms = (arrived - start).as_secs_f32() * 1e3;
        self.upload_ms = arrived.elapsed().as_secs_f32() * 1e3;
        Ok((stats.unwrap_or_default(), s.camera))
    }

    /// The last delivery's CPU stage (the upload), its wait for the first GPU and the CPU
    /// time of both, in ms.
    pub fn times(&self) -> (StageTime, f32, f32) {
        (StageTime::cpu("transfer", &self.nodes, self.upload_ms), self.wait_ms, self.wait_ms + self.upload_ms)
    }

    /// After the first GPU's resize: the records sent and not delivered are waited for and
    /// dropped.
    pub fn resize(&mut self, near: &Core) -> anyhow::Result<()> {
        self.drain(near)?;
        // The second GPU's edge is new (sky) until records of the new size arrive.
        if let Some(g) = &mut self.gates {
            g.shown = None;
        }
        Ok(())
    }

    /// The records sent and not delivered waited for and dropped; the read-back buffers made
    /// anew for `near`'s size and records per pixel.
    fn drain(&mut self, near: &Core) -> anyhow::Result<()> {
        for s in std::mem::take(&mut self.sent) {
            while !s.mapped.load(Ordering::Acquire) {
                near.gpu.device.poll(wgpu::PollType::Wait { submission_index: Some(s.index.clone()), timeout: None })?;
            }
            self.staging[s.buffer].unmap();
        }
        self.staging = staging(near, self.late);
        Ok(())
    }

    pub fn memory_bytes(&self) -> u64 {
        self.staging.iter().map(|b| b.size()).sum()
    }
}
