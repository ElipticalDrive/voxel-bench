//! Splats of the face set (visibility `splat` reading the `quadtree`), drawn instead of the
//! face drawer: after discovery a pass turns this frame's list into points on the device
//! (`quadtree::POINTS_WGSL`: a point per block with a face in the set, its mask those faces
//! or, `through = "exposed"`, every exposed face of the block; the block's other entries
//! holes), a one-thread pass writes the splats' indirect dispatch and point count, then the
//! splat passes and their resolve (`splat::gpu_wgsl_counted`), as the splat region's. Nothing
//! is read back. Drawing only (the shading on another GPU), the resolve is the decode of the
//! ids into the hits edge's records.

use mr_components::visibility::{quadtree, splat};
use mr_core::*;
use mr_gpu::Pipelines as _;
use mr_gpu::wgpu;

use super::GpuSampler;
use crate::{Core, REGION_BINDING};

/// The splats' count and indirect dispatch (group 0 of the splat program).
const ARGS_BINDING: u32 = REGION_BINDING + 4;
/// The points' and the dispatch's bindings in the points pass (after discovery's).
const POINTS_AT: u32 = 28;

pub(super) struct Splats {
    /// The splat node (its stage), the shading's.
    node: Vec<String>,
    shade_nodes: Vec<String>,
    /// clear, the depth splats, the id splats, the resolve (or decode).
    pipes: [wgpu::ComputePipeline; 6],
    layout0: wgpu::BindGroupLayout,
    bind0: Option<wgpu::BindGroup>,
    /// The points pass and the dispatch's, over discovery's group 0 and the points.
    pipe_points: wgpu::ComputePipeline,
    pipe_args: wgpu::ComputePipeline,
    layout_points: wgpu::BindGroupLayout,
    bind_points: Option<[wgpu::BindGroup; 2]>,
    points: wgpu::Buffer,
    args: wgpu::Buffer,
    zbuf: wgpu::Buffer,
    big: wgpu::Buffer,
    /// Drawing only: the ids (the edge holds the records).
    ids: Option<wgpu::Buffer>,
    pub(super) max_splat: u32,
}

fn pixel_buffer(core: &Core) -> wgpu::Buffer {
    let (w, h) = (core.width, core.height);
    core.gpu.storage("splat fb", w as u64 * h as u64 * 4, wgpu::BufferUsages::STORAGE, || format!("the resolution ({w}x{h})"))
}

impl Splats {
    /// The splats of node `node` (knobs `max_splat`, `through`) over a list of `list_cap`
    /// entries: `program` / `deps` the drawing's walks (with the shading unless drawing only),
    /// `disc` the discovery's program with the set's module and its root's imports, `entries`
    /// discovery's group 0 layout.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(core: &Core, g: &mr_components::graph::Checked, node: &str, draw_only: bool, program: &mr_gpu::program::Program, deps: &[String], disc: &mr_gpu::program::Program, disc_deps: &[&str], entries: &[wgpu::BindGroupLayoutEntry], list_cap: u32) -> anyhow::Result<Self> {
        let n = g.node(node);
        let max_splat = n.knobs.get("max_splat").and_then(|v| v.as_integer()).unwrap_or(16).clamp(1, 64) as u32;
        let exposed = n.knobs.get("through").and_then(|v| v.as_str()) == Some("exposed");
        let (gpu, dev) = (&core.gpu, &core.gpu.device);
        let c = wgpu::ShaderStages::COMPUTE;
        let buf = |binding, read_only| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: c,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only }, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        // The points pass: discovery's group 0 and the points.
        let mut disc = disc.clone();
        if exposed {
            disc.define("EXPOSED");
        }
        let module = mr_gpu::program::compile(dev, "set points", &disc, quadtree::POINTS_WGSL, disc_deps);
        let mut e = entries.to_vec();
        e.extend([buf(POINTS_AT, false), buf(POINTS_AT + 1, false)]);
        let layout_points = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("set points"), entries: &e });
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("set points"), bind_group_layouts: &core.storages.layouts(&[Some(&layout_points), Some(core.world.layout())]), immediate_size: 0 });
        let compute = |pl: &wgpu::PipelineLayout, m: &wgpu::ShaderModule, entry: &str| dev.compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(entry), layout: Some(pl), module: m, entry_point: Some(entry), compilation_options: Default::default(), cache: gpu.cache() });
        let (pipe_points, pipe_args) = (compute(&pl, &module, "set_points"), compute(&pl, &module, "set_points_args"));
        // The splat passes and the resolve (drawing only: the decode into the records).
        let root = if draw_only {
            format!("{}\nfn view_origin() -> vec3<f32> {{ return cam.origin; }}\n{}\n{}", splat::gpu_wgsl_counted(ARGS_BINDING), crate::exec::Hits::store_wgsl(0, crate::RECORDS_BINDING), mr_components::draw::DECODE_WGSL)
        } else {
            format!("{}\n{}", splat::gpu_wgsl_counted(ARGS_BINDING), mr_components::shading::DEFERRED_WGSL)
        };
        let module = mr_gpu::program::compile(dev, "splat", program, &root, &deps.iter().map(String::as_str).collect::<Vec<_>>());
        let mut e = core.layout_entries();
        e.extend([buf(REGION_BINDING, true), buf(REGION_BINDING + 1, false), buf(REGION_BINDING + 2, false), buf(REGION_BINDING + 3, false), buf(ARGS_BINDING, true)]);
        let layout0 = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("splat"), entries: &e });
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("splat"), bind_group_layouts: &core.storages.layouts(&[Some(&layout0), Some(core.world.layout())]), immediate_size: 0 });
        let pipes = splat::ENTRIES.map(|e| compute(&pl, &module, if draw_only && e == "shade" { "decode" } else { e }));
        let points = core.gpu.storage("set points", list_cap as u64 * 16, wgpu::BufferUsages::STORAGE, || "`max_faces` (the face lists' capacity)".into());
        let args = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("splat args"), size: 16, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT, mapped_at_creation: false });
        let big = core.gpu.storage("big points", 4 + list_cap as u64 * 4, wgpu::BufferUsages::STORAGE, || "`max_faces` (the face lists' capacity)".into());
        Ok(Self {
            node: vec![node.to_string()],
            shade_nodes: g.ids(&[mr_components::graph::Role::Shading]),
            pipes,
            layout0,
            bind0: None,
            pipe_points,
            pipe_args,
            layout_points,
            bind_points: None,
            points,
            args,
            zbuf: pixel_buffer(core),
            big,
            ids: draw_only.then(|| pixel_buffer(core)),
            max_splat,
        })
    }

    /// The resolution changed: the per-pixel buffers anew (and discovery's, so the points
    /// pass's group too).
    pub(super) fn resize(&mut self, core: &Core) {
        self.zbuf = pixel_buffer(core);
        if self.ids.is_some() {
            self.ids = Some(pixel_buffer(core));
        }
        self.bind0 = None;
        self.bind_points = None;
    }

    /// Group 0 anew at the next frame (the core's bindings changed: acceleration structures).
    pub(super) fn rebind(&mut self) {
        self.bind0 = None;
    }

    pub(super) fn memory(&self) -> u64 {
        self.points.size() + self.big.size() + self.zbuf.size() + self.ids.as_ref().map_or(0, |b| b.size())
    }

    fn bind0(&mut self, core: &Core) -> &wgpu::BindGroup {
        self.bind0.get_or_insert_with(|| {
            let view = core.output.create_view(&Default::default());
            let mut e = core.bind_entries(&view);
            e.extend([
                wgpu::BindGroupEntry { binding: REGION_BINDING, resource: self.points.as_entire_binding() },
                wgpu::BindGroupEntry { binding: REGION_BINDING + 1, resource: self.zbuf.as_entire_binding() },
                match &self.ids {
                    Some(ids) => wgpu::BindGroupEntry { binding: REGION_BINDING + 2, resource: ids.as_entire_binding() },
                    None => core.edges.hits().expect("the splats' ids cross to the resolve").bind_entry(REGION_BINDING + 2),
                },
                wgpu::BindGroupEntry { binding: REGION_BINDING + 3, resource: self.big.as_entire_binding() },
                wgpu::BindGroupEntry { binding: ARGS_BINDING, resource: self.args.as_entire_binding() },
            ]);
            core.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("splat"), layout: &self.layout0, entries: &e })
        })
    }
}

impl GpuSampler {
    /// The points pass's bind groups (discovery's, per parity, and the points), when missing.
    fn bind_points(&mut self, core: &Core) {
        let Some(s) = &self.splats else { return };
        if s.bind_points.is_some() {
            return;
        }
        let extra = [(POINTS_AT, &s.points), (POINTS_AT + 1, &s.args)];
        let groups = self.make_bind_disc_with(core, &s.layout_points, &extra);
        self.splats.as_mut().expect("checked").bind_points = Some(groups);
    }

    /// The splat node: the points of this frame's list (after discovery), then the splat
    /// passes over them.
    pub(super) fn splat(&mut self, core: &mut Core, enc: &mut wgpu::CommandEncoder, ticket: mr_gpu::Ticket, req: &FrameRequest) {
        self.discover(core, enc, ticket, req);
        if std::mem::replace(&mut self.now.drawn, true) {
            return;
        }
        // Ray queries over the set (traced before the shading casts them).
        self.trace_set(core, enc, ticket, req);
        self.bind_points(core);
        let parity = self.now.parity;
        let (world_bg, storage_bg) = (self.now.world.clone().expect("set up"), mr_components::storage::gpu_data::Bound(self.now.bound.as_ref().expect("stored").0.clone()));
        let list_args = 4 * (64 + parity as u64 * 4);
        let s = self.splats.as_mut().expect("splats");
        core.ring.stage(enc, ticket, "splat", &s.node);
        if !self.now.redraw {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("set points"), timestamp_writes: None });
            pass.set_bind_group(0, &s.bind_points.as_ref().expect("bound")[parity], &[0]);
            pass.set_bind_group(1, &world_bg, &[]);
            storage_bg.compute(&mut pass);
            pass.set_pipeline(&s.pipe_points);
            pass.dispatch_workgroups_indirect(&self.args, list_args);
            pass.set_pipeline(&s.pipe_args);
            pass.dispatch_workgroups(1, 1, 1);
        }
        let (w, h) = (core.width, core.height);
        let bind0 = s.bind0(core).clone();
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("splat"), timestamp_writes: None });
        pass.set_bind_group(0, &bind0, &[]);
        pass.set_bind_group(1, &world_bg, &[]);
        storage_bg.compute(&mut pass);
        pass.set_pipeline(&s.pipes[0]);
        pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
        for (per_point, big) in [(1, 2), (3, 4)] {
            pass.set_pipeline(&s.pipes[per_point]);
            pass.dispatch_workgroups_indirect(&s.args, 0);
            pass.set_pipeline(&s.pipes[big]);
            pass.dispatch_workgroups(splat::BIG_GROUPS, 1, 1);
        }
        drop(pass);
        // Drawing only: the ids decoded into the records that cross (the frame's end here).
        if s.ids.is_some() {
            Self::resolve(core, enc, ticket, s, &bind0, &world_bg, &storage_bg, "decode");
        }
    }

    /// The shading node over the splats: the resolve.
    pub(super) fn shade_splats(&mut self, core: &mut Core, enc: &mut wgpu::CommandEncoder, ticket: mr_gpu::Ticket, req: &FrameRequest) {
        self.splat(core, enc, ticket, req);
        let (world_bg, storage_bg) = (self.now.world.clone().expect("set up"), mr_components::storage::gpu_data::Bound(self.now.bound.as_ref().expect("stored").0.clone()));
        let s = self.splats.as_mut().expect("splats");
        let bind0 = s.bind0(core).clone();
        Self::resolve(core, enc, ticket, s, &bind0, &world_bg, &storage_bg, "shade");
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve(core: &Core, enc: &mut wgpu::CommandEncoder, ticket: mr_gpu::Ticket, s: &Splats, bind0: &wgpu::BindGroup, world: &wgpu::BindGroup, storages: &mr_components::storage::gpu_data::Bound, label: &'static str) {
        core.ring.stage(enc, ticket, label, &s.shade_nodes);
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some(label), timestamp_writes: core.ring.compute_timestamps(ticket, false, true) });
        pass.set_bind_group(0, bind0, &[]);
        pass.set_bind_group(1, world, &[]);
        storages.compute(&mut pass);
        pass.set_pipeline(&s.pipes[5]);
        pass.dispatch_workgroups(core.width.div_ceil(8), core.height.div_ceil(8), 1);
    }
}
