//! The GPU's machinery: a device the host opens once per process, compute pipelines built
//! from WGSL the compiler assembles, dispatches over the screen, and transfers.
//!
//! A component's WGSL ([`crate::Component::wgsl`]) is written with these names, which the
//! compiler rewrites per node:
//!
//! - `$self.NAME`: every top-level name it defines (functions, bindings), so two nodes of one
//!   component never collide;
//! - `$PORT.NAME`: the open function `NAME` of whatever is bound to its input `PORT`, compiled
//!   in (an open function is always compiled into its caller);
//! - `$bind.K`: the binding number of its `K`-th binding, declared
//!   `@group(0) @binding($bind.K) var<storage, read_write> $self.NAME: TYPE;`, whose words the
//!   node gives ([`crate::DynNode::gpu_words`]) from its state, wherever that lives (always
//!   `read_write`: every shader compiling in some of the node's code gets all of it, its
//!   state-writing functions too);
//! - `$knob.NAME`: the knob's value, as a float literal;
//! - `$bound.PORT`: `true` if its input `PORT` is connected, else `false` (calling an
//!   unconnected input's functions is an error, so only optional or alternative inputs need it).
//! - `$emit.PORT(item)`: emits one item into its output `PORT` (a set of items with a stored
//!   form), from a function that declares it emits there; items land in any order, and
//!   emitting more than the room given runs the call again with more room, from the node's
//!   state as it was before the call.
//!
//! A screen function `NAME` is `fn $self.NAME(px: vec2<u32>, screen: vec2<u32>, ...) -> E`:
//! after the pixel and the frame size, one argument per input it reads at its own index (in
//! the order of its reads), each the element of that input's stored form (its zero value when
//! the input is not connected); `E` is its output's
//! element. An items function `NAME` is `fn $self.NAME(i: u32, count: u32, ...)`: the item's
//! index and the number of items, then one argument per input it reads at its own index (the
//! item's element); it writes the node's state and emits items. A once function `NAME` is
//! `fn $self.NAME()`, run by one invocation; it reads no stored input, writes state and emits. An open function has the name and
//! signature its edge type states. Every shader
//! starts with [`PRELUDE`] and the declarations of the types its nodes' ports carry.
use std::sync::{Arc, OnceLock};

/// What every shader may use: the core's shared values.
pub const PRELUDE: &str = "struct Ray { origin: vec3<f32>, dir: vec3<f32> }\n";

/// An opened GPU: one per process, shared by every program placed on it.
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// The adapter's name, for messages.
    pub name: String,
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
        Ok(Gpu {
            device,
            queue,
            name,
        })
    }

    /// A storage buffer holding `words` (at least one word: empty bindings are not allowed).
    pub(crate) fn upload(&self, words: &[u32]) -> wgpu::Buffer {
        let buf = self.output(words.len());
        if !words.is_empty() {
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            self.queue.write_buffer(&buf, 0, &bytes);
        }
        buf
    }

    /// A storage buffer of `words` words for a function to write.
    pub(crate) fn output(&self, words: usize) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 4 * words.max(1) as u64,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// A new buffer holding the first `words` words of `buf` (after the work writing it).
    pub(crate) fn copy(&self, buf: &wgpu::Buffer, words: usize) -> wgpu::Buffer {
        let to = self.output(words);
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(buf, 0, &to, 0, 4 * words.max(1) as u64);
        self.queue.submit([enc.finish()]);
        to
    }

    /// The first `words` words of `buf`, waiting for the work writing it.
    pub(crate) fn download(&self, buf: &wgpu::Buffer, words: usize) -> Vec<u32> {
        let size = 4 * words.max(1) as u64;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(buf, 0, &staging, 0, size);
        self.queue.submit([enc.finish()]);
        staging.map_async(wgpu::MapMode::Read, .., |r| r.expect("mapping a download"));
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("waiting for the GPU");
        let view = staging.get_mapped_range(..).expect("mapped download");
        view.as_chunks::<4>()
            .0
            .iter()
            .take(words)
            .map(|c| u32::from_le_bytes(*c))
            .collect()
    }

    /// A compute pipeline from `src`, entry `main`, with bindings `0..writable.len()` (storage
    /// buffers, read-write where `writable`). Validation errors are returned, not raised.
    pub(crate) fn pipeline(&self, src: &str, writable: &[bool]) -> Result<Pipeline, String> {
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
                visibility: wgpu::ShaderStages::COMPUTE,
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
        let pipeline = self
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: None,
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            });
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(e.to_string());
        }
        Ok(Pipeline { pipeline, layout })
    }

    /// Runs `p` over `groups` workgroups with `buffers` bound in order.
    pub(crate) fn dispatch(&self, p: &Pipeline, buffers: &[&wgpu::Buffer], groups: [u32; 2]) {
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
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&p.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(groups[0], groups[1], 1);
        }
        self.queue.submit([enc.finish()]);
    }
}

pub(crate) struct Pipeline {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

/// Rewrites every `$HEAD.NAME` in `src` to `resolve(HEAD, NAME)`.
pub(crate) fn rewrite(
    src: &str,
    mut resolve: impl FnMut(&str, &str) -> Result<String, String>,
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
        out.push_str(&resolve(head, &after[..n])?);
        rest = &after[n..];
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::rewrite;

    #[test]
    fn names_are_rewritten() {
        let r = rewrite("fn $self.f() { $a.g($bind.0); }", |h, n| {
            Ok(format!("<{h}:{n}>"))
        });
        assert_eq!(r.unwrap(), "fn <self:f>() { <a:g>(<bind:0>); }");
        assert!(rewrite("$self f", |_, _| Ok(String::new())).is_err());
    }
}
