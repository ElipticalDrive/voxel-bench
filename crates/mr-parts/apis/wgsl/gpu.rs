//! The GPU's machinery: a device the host opens once per process, compute and render
//! pipelines built from WGSL, dispatches, draws, and transfers.
use std::sync::{Arc, Mutex, OnceLock};

/// An opened GPU: one per process, shared by every program placed on it.
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// Turns a count on the device into the system words and workgroups of an items run.
    counts: OnceLock<Pipeline>,
    /// The colour target of draws, which write none of it: the frame size it has.
    target: Mutex<Option<([u32; 2], wgpu::TextureView)>>,
}

/// The run of an items function over a count the device holds (first word of binding 0, at
/// most binding 3's first word): its system words (binding 1: the number of items, calls per
/// row of workgroups, and the frame size, binding 3's other words) and workgroups (binding 2,
/// for an indirect dispatch), as the host computes them for a count it knows.
const COUNTS: &str = "
@group(0) @binding(0) var<storage, read> count: array<u32>;
@group(0) @binding(1) var<storage, read_write> sys: array<u32, 4>;
@group(0) @binding(2) var<storage, read_write> groups: array<u32, 3>;
@group(0) @binding(3) var<storage, read> room: array<u32>;
@compute @workgroup_size(1)
fn main() {
    let n = min(count[0], room[0]);
    let gx = min((n + 63u) / 64u, 65535u);
    var gy = 0u;
    if (gx > 0u) { gy = (n + 64u * gx - 1u) / (64u * gx); }
    sys[0] = n; sys[1] = gx * 64u; sys[2] = room[1]; sys[3] = room[2];
    groups[0] = gx; groups[1] = gy; groups[2] = 1u;
}
";

/// How many workgroups a dispatch runs.
pub enum Groups<'a> {
    Fixed([u32; 2]),
    /// As three words of this buffer say, written by work before.
    Indirect(&'a wgpu::Buffer),
}

impl Gpu {
    /// The process's GPU, opened on first use: the adapter whose name contains `MR_GPU`
    /// (case-insensitive) if set, else a discrete one, else the best other. Vulkan unless
    /// `WGPU_BACKEND` says otherwise.
    pub fn get() -> Result<Arc<Gpu>, String> {
        static GPU: OnceLock<Result<Arc<Gpu>, String>> = OnceLock::new();
        GPU.get_or_init(|| Gpu::open().map(Arc::new)).clone()
    }

    fn open() -> Result<Gpu, String> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        if std::env::var_os("WGPU_BACKEND").is_none() {
            desc.backends = wgpu::Backends::VULKAN;
        }
        let instance = wgpu::Instance::new(desc);
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
        let filter = std::env::var("MR_GPU").ok().map(|f| f.to_lowercase());
        let rank = |a: &wgpu::Adapter| {
            let info = a.get_info();
            if let Some(f) = &filter {
                return if info.name.to_lowercase().contains(f) {
                    0
                } else {
                    9
                };
            }
            match info.device_type {
                wgpu::DeviceType::DiscreteGpu => 1,
                wgpu::DeviceType::IntegratedGpu => 2,
                wgpu::DeviceType::VirtualGpu => 3,
                wgpu::DeviceType::Cpu => 4,
                wgpu::DeviceType::Other => 5,
            }
        };
        let adapter = adapters
            .into_iter()
            .filter(|a| rank(a) < 9)
            .min_by_key(rank)
            .ok_or("no GPU adapter found")?;
        let name = adapter.get_info().name;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("multirenderer"),
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|e| format!("{name}: {e}"))?;
        Ok(Gpu { device, queue, counts: OnceLock::new(), target: Mutex::new(None) })
    }

    /// A storage buffer holding `words` (at least one word: empty bindings are not allowed).
    pub fn upload(&self, words: &[u32]) -> wgpu::Buffer {
        let buf = self.output(words.len());
        if !words.is_empty() {
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            self.queue.write_buffer(&buf, 0, &bytes);
        }
        buf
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
    pub fn copy_word(&self, from: &wgpu::Buffer, from_word: u64, to: &wgpu::Buffer, to_word: u64) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(from, 4 * from_word, to, 4 * to_word, 4);
        self.queue.submit([enc.finish()]);
    }

    /// Replaces each `into[i]` by the first words of `bufs[i]` (keeping its memory), waiting
    /// for the work writing them, in one wait.
    pub fn read(&self, bufs: &[(&Held, usize)], into: &mut [Vec<u32>]) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        let mut staging: Vec<std::sync::MutexGuard<Option<wgpu::Buffer>>> = vec![];
        for &(held, words) in bufs {
            let mut s = held.staging.lock().expect("staging lock");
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
        self.queue.submit([enc.finish()]);
        for (s, &(_, words)) in staging.iter().zip(bufs) {
            let range = 0..4 * words.max(1) as u64;
            s.as_ref().unwrap().map_async(wgpu::MapMode::Read, range, |r| r.expect("mapping a download"));
        }
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("waiting for the GPU");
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

    /// A compute pipeline from `src`, entry `main`, with bindings `0..writable.len()` (storage
    /// buffers, read-write where `writable`). Validation errors are returned, not raised.
    pub fn pipeline(&self, src: &str, writable: &[bool]) -> Result<Pipeline, String> {
        self.build(src, writable, false)
    }

    /// A raster pipeline from `src`: compute entry `main` (run by [`Gpu::dispatch`]) and
    /// render entries `vs` and `fs` (run by [`Gpu::draw`]: triangle lists into a target it
    /// writes nothing to, its fragments writing storage), with bindings as [`Gpu::pipeline`]'s;
    /// read-write ones are not seen by the vertex stage.
    pub fn render_pipeline(&self, src: &str, writable: &[bool]) -> Result<Pipeline, String> {
        self.build(src, writable, true)
    }

    fn build(&self, src: &str, writable: &[bool], render: bool) -> Result<Pipeline, String> {
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(src.into()),
            });
        let entries: Vec<_> = writable
            .iter()
            .enumerate()
            .map(|(i, &w)| wgpu::BindGroupLayoutEntry {
                binding: i as u32,
                visibility: match (render, w) {
                    (false, _) => wgpu::ShaderStages::COMPUTE,
                    (true, true) => wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::FRAGMENT,
                    (true, false) => wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::VERTEX_FRAGMENT,
                },
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: !w },
                    has_dynamic_offset: false,
                    min_binding_size: None,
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
        Ok(Pipeline { pipeline, layout })
    }

    /// The system words and workgroups (buffers of 4 and 3 words) of an items run over as many
    /// items as the first word of `count` says, at most `room`, in a frame of `screen` pixels,
    /// written on the device.
    pub fn counted(&self, count: &wgpu::Buffer, room: usize, screen: [u32; 2]) -> (wgpu::Buffer, wgpu::Buffer) {
        let p = self
            .counts
            .get_or_init(|| self.pipeline(COUNTS, &[false, true, true, false]).expect("COUNTS builds"));
        let (sys, groups) = (self.output(4), self.output(3));
        let room = self.upload(&[room.min(u32::MAX as usize) as u32, screen[0], screen[1]]);
        self.dispatch(p, &[count, &sys, &groups, &room], Groups::Fixed([1, 1]));
        (sys, groups)
    }

    /// Runs `p` over `groups` workgroups with `buffers` bound in order.
    pub fn dispatch(&self, p: &Pipeline, buffers: &[&wgpu::Buffer], groups: Groups) {
        let entries: Vec<_> = buffers
            .iter()
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: b.as_entire_binding(),
            })
            .collect();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &p.layout,
            entries: &entries,
        });
        let (Kind::Compute(pipeline) | Kind::Raster(pipeline, _)) = &p.pipeline;
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            match groups {
                Groups::Fixed([x, y]) => pass.dispatch_workgroups(x, y, 1),
                Groups::Indirect(b) => pass.dispatch_workgroups_indirect(b, 0),
            }
        }
        self.queue.submit([enc.finish()]);
    }

    /// Draws `instances` instances of six vertices with render pipeline `p` over a frame of
    /// `screen` pixels, `buffers` bound in order.
    pub fn draw(&self, p: &Pipeline, buffers: &[&wgpu::Buffer], instances: Instances, screen: [u32; 2]) {
        let Kind::Raster(_, pipeline) = &p.pipeline else { unreachable!("a raster pipeline") };
        let entries: Vec<_> = buffers
            .iter()
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() })
            .collect();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &p.layout,
            entries: &entries,
        });
        let mut target = self.target.lock().expect("target lock");
        if target.as_ref().is_none_or(|(size, _)| *size != screen) {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: screen[0].max(1), height: screen[1].max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: TARGET,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            *target = Some((screen, texture.create_view(&Default::default())));
        }
        let view = &target.as_ref().expect("made above").1;
        let mut enc = self.device.create_command_encoder(&Default::default());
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
        self.queue.submit([enc.finish()]);
    }
}

/// The format of the colour target draws write nothing to.
const TARGET: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

/// How many instances a draw runs.
pub enum Instances<'a> {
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
}

impl Held {
    pub fn new(buf: wgpu::Buffer) -> Held {
        Held { buf, staging: Mutex::new(None) }
    }
}

pub struct Pipeline {
    pipeline: Kind,
    layout: wgpu::BindGroupLayout,
}

enum Kind {
    Compute(wgpu::ComputePipeline),
    Raster(wgpu::ComputePipeline, wgpu::RenderPipeline),
}

/// Rewrites every `$HEAD.NAME` in `src` to what `resolve(HEAD, NAME, SUB)` gives, where `SUB`
/// is the word after a following `.`, if any; `resolve` says whether it took `.SUB` too.
pub fn rewrite(
    src: &str,
    mut resolve: impl FnMut(&str, &str, Option<&str>) -> Result<(String, bool), String>,
) -> Result<String, String> {
    let word = |s: &str| {
        s.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(s.len())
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
        let sub = after.strip_prefix('.').map(|s| &s[..word(s)]).filter(|s| !s.is_empty());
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
    use super::rewrite;

    #[test]
    fn names_are_rewritten() {
        let r = rewrite("fn $self.f() { $a.g($bind.0); $self.o.h(); $self.v.x; }", |h, n, s| {
            Ok(match (n, s) {
                ("o", Some(s)) => (format!("<{h}:{n}:{s}>"), true),
                _ => (format!("<{h}:{n}>"), false),
            })
        });
        assert_eq!(r.unwrap(), "fn <self:f>() { <a:g>(<bind:0>); <self:o:h>(); <self:v>.x; }");
        assert!(rewrite("$self f", |_, _, _| Ok((String::new(), false))).is_err());
    }
}
