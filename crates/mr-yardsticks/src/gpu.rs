//! The spine by hand in one WGSL shader: camera, walk and shading in one function per pixel.
use crate::{Rgb, Screen};

use crate::{Cam, Grid, Pose};

const SHADER: &str = "
struct Params { w: u32, h: u32, tmax: f32, pad: u32, min: vec3<i32>, pad2: u32, size: vec3<i32>, pad3: u32 }
@group(0) @binding(0) var<storage, read> params: Params;
@group(0) @binding(1) var<storage, read> cam: array<f32, 13>;
@group(0) @binding(2) var<storage, read> cells: array<u32>;
@group(0) @binding(3) var<storage, read_write> out: array<f32>;

fn material(cell: vec3<i32>) -> u32 {
    let l = cell - params.min;
    if (any(l < vec3<i32>(0)) || any(l >= params.size)) { return 0u; }
    return cells[(l.z * params.size.y + l.y) * params.size.x + l.x];
}

// The material hit (0: none) and the normal of the face entered.
fn walk(o: vec3<f32>, d: vec3<f32>, tmax: f32, normal_out: ptr<function, vec3<i32>>) -> u32 {
    let lo = params.min;
    let hi = params.min + params.size;
    if (any(hi <= lo)) { return 0u; }
    let lof = vec3<f32>(lo);
    let hif = vec3<f32>(hi);
    var t0 = 0.0;
    var t1 = tmax;
    var axis = -1;
    for (var a = 0; a < 3; a++) {
        if (d[a] == 0.0) {
            if (o[a] < lof[a] || o[a] >= hif[a]) { return 0u; }
            continue;
        }
        let ta = (lof[a] - o[a]) / d[a];
        let tb = (hif[a] - o[a]) / d[a];
        let near = select(tb, ta, ta < tb);
        let far = select(ta, tb, ta < tb);
        if (near > t0) { t0 = near; axis = a; }
        t1 = min(t1, far);
    }
    if (!(t0 <= t1)) { return 0u; }
    let step = select(vec3<i32>(-1), vec3<i32>(1), d > vec3<f32>(0.0));
    var cell: vec3<i32>;
    var normal = vec3<i32>(0);
    for (var a = 0; a < 3; a++) {
        if (axis == a) {
            cell[a] = select(hi[a] - 1, lo[a], step[a] > 0);
            normal[a] = -step[a];
        } else {
            cell[a] = clamp(i32(floor(o[a] + d[a] * t0)), lo[a], hi[a] - 1);
        }
    }
    let limit = (hi.x - lo.x) + (hi.y - lo.y) + (hi.z - lo.z) + 1;
    for (var i = 0; i < limit; i++) {
        let m = material(cell);
        if (m != 0u) { *normal_out = normal; return m; }
        var best = -1;
        var bt = 0.0;
        for (var a = 0; a < 3; a++) {
            if (d[a] != 0.0) {
                let n = (f32(cell[a] + select(0, 1, step[a] > 0)) - o[a]) / d[a];
                if (best < 0 || n < bt) { best = a; bt = n; }
            }
        }
        cell[best] += step[best];
        if (bt > t1 || cell[best] < lo[best] || cell[best] >= hi[best]) { return 0u; }
        normal = vec3<i32>(0);
        normal[best] = -step[best];
    }
    return 0u;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= params.w || id.y >= params.h) { return; }
    let eye = vec3<f32>(cam[0], cam[1], cam[2]);
    let forward = vec3<f32>(cam[3], cam[4], cam[5]);
    let right = vec3<f32>(cam[6], cam[7], cam[8]);
    let up = vec3<f32>(cam[9], cam[10], cam[11]);
    let half = cam[12];
    // From the frame's middle, divided last: a division may round here where the CPU's is exact,
    // and the middle (0) must stay it.
    let u = (f32(id.x) * 2.0 + 1.0 - f32(params.w)) / f32(params.h) * half;
    let v = (f32(params.h) - 1.0 - f32(id.y) * 2.0) / f32(params.h) * half;
    let dir = forward + (right * u + up * v);
    var n = vec3<i32>(0);
    let m = walk(eye, dir * (1.0 / sqrt(dot(dir, dir))), params.tmax, &n);
    var c = vec3<f32>(0.55, 0.7, 0.9);
    if (m != 0u) {
        var base = vec3<f32>(0.7, 0.7, 0.7);
        switch m {
            case 1u: { base = vec3<f32>(0.45, 0.6, 0.3); }
            case 2u: { base = vec3<f32>(0.35, 0.5, 0.25); }
            case 3u: { base = vec3<f32>(0.6, 0.55, 0.5); }
            case 4u: { base = vec3<f32>(0.8, 0.3, 0.25); }
            case 5u: { base = vec3<f32>(0.3, 0.4, 0.75); }
            default: {}
        }
        var light = 0.65;
        if (all(n == vec3<i32>(0, 0, 0)) || all(n == vec3<i32>(0, 1, 0))) {
            light = 1.0;
        } else if (all(n == vec3<i32>(0, -1, 0))) {
            light = 0.45;
        } else if (n.y == 0 && n.z == 0) {
            light = 0.8;
        }
        c = base * light;
    }
    let i = 3u * (id.y * params.w + id.x);
    out[i] = c.x;
    out[i + 1u] = c.y;
    out[i + 2u] = c.z;
}
";

/// The hand-written spine on a GPU, with its world uploaded once and its buffers made once.
pub struct GpuSpine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    group: wgpu::BindGroup,
    out: wgpu::Buffer,
    staging: wgpu::Buffer,
    screen: Screen,
}

fn storage(device: &wgpu::Device, bytes: usize, extra: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes.max(4) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | extra,
        mapped_at_creation: false,
    })
}

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

impl GpuSpine {
    /// Opens the GPU (the adapter whose name contains the first entry of the list `MR_GPU` if it
    /// says one, else a discrete one, else the best other; Vulkan unless `WGPU_BACKEND` says
    /// otherwise) and uploads the world.
    pub fn new(grid: &Grid, pose: Pose, screen: Screen, tmax: f32) -> Result<GpuSpine, String> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        if std::env::var_os("WGPU_BACKEND").is_none() {
            desc.backends = wgpu::Backends::VULKAN;
        }
        let one = mr_core::backend::opening();
        let instance = wgpu::Instance::new(desc);
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
        let first = |l: String| l.split(',').next().map(|f| f.trim().to_lowercase());
        let filter = std::env::var("MR_GPU").ok().and_then(first).filter(|f| !f.is_empty());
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
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("yardstick"),
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        drop(one);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let params: Vec<u32> = [screen.w, screen.h, tmax.to_bits(), 0]
            .into_iter()
            .chain(grid.min.map(|v| v as u32))
            .chain([0])
            .chain(grid.size.map(|v| v as u32))
            .chain([0])
            .collect();
        let none = wgpu::BufferUsages::empty();
        let params_buf = storage(&device, 4 * params.len(), none);
        queue.write_buffer(&params_buf, 0, &bytes(&params));
        let cam: Vec<u32> = Cam::of(pose).words().iter().map(|f| f.to_bits()).collect();
        let cam_buf = storage(&device, 4 * cam.len(), none);
        queue.write_buffer(&cam_buf, 0, &bytes(&cam));
        let cells = storage(&device, 4 * grid.cells.len(), none);
        queue.write_buffer(&cells, 0, &bytes(&grid.cells));
        let size = 12 * screen.pixels();
        let out = storage(&device, size, wgpu::BufferUsages::COPY_SRC);
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: size.max(4) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[&params_buf, &cam_buf, &cells, &out]
                .iter()
                .enumerate()
                .map(|(i, b)| wgpu::BindGroupEntry {
                    binding: i as u32,
                    resource: b.as_entire_binding(),
                })
                .collect::<Vec<_>>(),
        });
        Ok(GpuSpine {
            device,
            queue,
            pipeline,
            group,
            out,
            staging,
            screen,
        })
    }

    fn dispatch(&self, enc: &mut wgpu::CommandEncoder) {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.dispatch_workgroups(self.screen.w.div_ceil(8), self.screen.h.div_ceil(8), 1);
    }

    /// One frame, read back: the colour of every pixel, row by row.
    pub fn frame(&self, colours: &mut Vec<Rgb>) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        self.dispatch(&mut enc);
        enc.copy_buffer_to_buffer(&self.out, 0, &self.staging, 0, self.staging.size());
        self.queue.submit([enc.finish()]);
        self.staging
            .map_async(wgpu::MapMode::Read, .., |r| r.expect("mapping the frame"));
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("waiting for the GPU");
        {
            let view = self.staging.get_mapped_range(..).expect("mapped frame");
            let floats = view
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| f32::from_le_bytes(*c));
            colours.clear();
            colours.extend(
                floats
                    .collect::<Vec<_>>()
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .copied(),
            );
        }
        self.staging.unmap();
    }

    /// `frames` frames with nothing read back and one wait at the end: the shader's own time.
    pub fn compute_only(&self, frames: usize) {
        for _ in 0..frames {
            let mut enc = self.device.create_command_encoder(&Default::default());
            self.dispatch(&mut enc);
            self.queue.submit([enc.finish()]);
        }
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("waiting for the GPU");
    }
}
