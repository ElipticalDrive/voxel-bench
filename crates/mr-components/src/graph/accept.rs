//! Acceptance by the executors (validity, timings, declarations, device and API blockers).

use crate::Api;

use super::*;

impl Graph {
    /// The ray-casting sites (and exposure tests' storages) bound in this graph: caster
    /// node, port, the node bound to it.
    fn sites(&self) -> Vec<(String, &'static str, String)> {
        let mut v = Vec::new();
        for (id, n) in &self.nodes {
            for p in inputs(n.role, &n.component)
                .iter()
                .filter(|p| p.casts || p.name == "exposure")
            {
                if let Some(src) = n.inputs.get(p.name) {
                    v.push((id.clone(), p.name, src.clone()));
                }
            }
        }
        v
    }

    /// The lead site: the strategy's own rays (primary or discovery rays), else the shading's
    /// shadow rays (rasterisers, whose storage and kernel stages are the shadow rays').
    pub(super) fn lead(&self) -> Option<(String, &'static str)> {
        let sites = self.sites();
        let of = |role: Role| {
            sites
                .iter()
                .find(|(c, p, _)| self.nodes[c].role == role && *p != "exposure")
                .map(|(c, p, _)| (c.clone(), *p))
        };
        of(Role::Visibility).or_else(|| of(Role::Shading).filter(|(_, p)| *p == "shadow"))
    }

    /// The node a kernel walks (its storage, or geometry for ray queries).
    pub(super) fn walked(&self, kernel: &str) -> Option<&str> {
        let n = self.nodes.get(kernel)?;
        n.inputs
            .get("storage")
            .or(n.inputs.get("geometry"))
            .map(String::as_str)
    }

    /// Whether the graph's executor builds it (`Graph::check`, its timings, the nodes it
    /// declares: [`Checked::builder`], its GPUs and the APIs it declares). Fails with the reason.
    pub fn accept(&self) -> Result<(), String> {
        let ck = self.check()?;
        let region = ck.region.ok_or_else(|| {
            ck.built()
                .err()
                .unwrap_or_else(|| "no region builds this shape".into())
        })?;
        let who = region.who();
        // Timings a region lets the graph choose (and on the GPU, a world-side value read a
        // frame late: [`Checked::read_late`]); every other edge runs now.
        let gpu = region.executor() == "gpu";
        let free = |n: &Node, p: &str| {
            region
                .free_at(n.role, p)
                .or_else(|| (gpu && ck.world_side(n, p)).then_some(&[When::Now, When::Prev][..]))
        };
        for (id, n) in &ck.graph.nodes {
            for p in n.inputs.keys() {
                let w = &n.when(p);
                if let Some(ok) = free(n, p)
                    .or(Some(&[When::Now][..]))
                    .filter(|ok| !ok.contains(w))
                {
                    return Err(format!(
                        "`{id}`.{p}: {who} runs this edge {}, not {}",
                        ok.iter()
                            .map(|w| w.label())
                            .collect::<Vec<_>>()
                            .join(" or "),
                        w.label()
                    ));
                }
            }
        }
        ck.built()?;
        if let Some(why) = device_blocker(&ck)
            .or_else(|| (region.executor() == "gpu").then(|| ck.late_world().err()).flatten())
            .or_else(|| api_blocker(&ck))
            .or_else(|| lookup_blocker(&ck))
        {
            return Err(why);
        }
        Ok(())
    }

    /// Checks the graph and that its executor runs it.
    pub fn validate(&self) -> Result<(), String> {
        self.accept()
    }
}

impl Checked {
    /// When each of the GPU executor's copies of the world takes the world's changes
    /// ([`WorldTiming`]): a copy's readers read them alike (some `prev`, others not, is
    /// refused naming them); a geometry reading them otherwise than the GPU's storages gets a
    /// copy of its own.
    pub fn late_world(&self) -> Result<WorldTiming, String> {
        let group = |id: &str, n: &Node| -> WorldCopy {
            match n.role {
                Role::Meshes => WorldCopy::Meshes,
                Role::Geometry => WorldCopy::Geometry,
                Role::Storage if self.devices.get(id) == Some(&Device::Cpu) => WorldCopy::Sampler,
                _ => WorldCopy::Pool,
            }
        };
        let readers = |copy: WorldCopy| -> Result<Vec<(&str, When)>, String> {
            let mut v = Vec::new();
            for (id, n) in self.graph.nodes.iter().filter(|(id, n)| group(id, n) == copy && !is_host_role(n.role)) {
                let Some(src) = n.inputs.get("changes") else { continue };
                if !self.graph.nodes.get(src).is_some_and(|s| matches!(s.role, Role::World | Role::Client)) {
                    continue;
                }
                let late = self.read_late(id)?;
                if late && n.when("changes") == When::Prev {
                    return Err(format!(
                        "`{id}` takes the world's changes a frame late and is read a frame late: its copy of the world is held one frame, not two (time one of them now)"
                    ));
                }
                v.push((id.as_str(), if late { When::Prev } else { n.when("changes") }));
            }
            Ok(v)
        };
        let late = |copy: WorldCopy| -> Result<Option<bool>, String> {
            let r = readers(copy)?;
            let (l, now): (Vec<_>, Vec<_>) = r.iter().partition(|(_, w)| *w == When::Prev);
            if !l.is_empty() && !now.is_empty() {
                let names = |v: &[&(&str, When)]| v.iter().map(|(id, _)| format!("`{id}`")).collect::<Vec<_>>().join(", ");
                return Err(format!(
                    "{} read the world's changes a frame late and {} this frame: one copy of the world {} serves them all (time those `changes` edges alike)",
                    names(&l),
                    names(&now),
                    copy.name()
                ));
            }
            Ok((!r.is_empty()).then_some(!l.is_empty()))
        };
        let (pool, geometry, sampler, meshes) = (late(WorldCopy::Pool)?, late(WorldCopy::Geometry)?, late(WorldCopy::Sampler)?, late(WorldCopy::Meshes)?);
        // The GPU's world (its lights too) goes with its storages, else with whoever reads.
        let world = pool.or(geometry).or(sampler).unwrap_or(false);
        Ok(WorldTiming { pool: world, geometry: geometry.filter(|&g| g != world), sampler: sampler.unwrap_or(world), meshes: meshes.unwrap_or(false) })
    }

    /// Whether edge `p` of `n` reads a world-side value: a geometry's or meshes' (a function
    /// of the world alone, the same from every camera).
    pub(super) fn world_side(&self, n: &Node, p: &str) -> bool {
        n.inputs
            .get(p)
            .and_then(|s| self.graph.nodes.get(s))
            .is_some_and(|s| matches!(s.role, Role::Geometry | Role::Meshes))
    }

    /// Whether world-side node `id` is read a frame late on edges its region does not hold
    /// itself: the same as the node taking the world's changes a frame late (its value is
    /// the world's alone), which the GPU executor runs by holding its copy of the world. Its
    /// readers read it alike (some late, others this frame, or late by the region's own
    /// means, is refused naming them: one copy serves them all).
    pub(super) fn read_late(&self, id: &str) -> Result<bool, String> {
        let declared = |n: &Node, p: &str| self.region.is_some_and(|b| b.free_at(n.role, p).is_some());
        let edges: Vec<(String, bool, bool)> = self
            .graph
            .nodes
            .iter()
            .flat_map(|(rid, n)| {
                n.inputs
                    .iter()
                    .filter(|(_, s)| s.as_str() == id)
                    .map(move |(p, _)| (format!("`{rid}`.{p}"), n.when(p) == When::Prev, declared(n, p)))
            })
            .collect();
        if !edges.iter().any(|(_, late, declared)| *late && !declared) {
            return Ok(false);
        }
        let other: Vec<&str> = edges.iter().filter(|(_, late, declared)| !late || *declared).map(|(e, ..)| e.as_str()).collect();
        if !other.is_empty() {
            return Err(format!(
                "`{id}` is read a frame late through its copy of the world, which serves {} too (time its readers alike)",
                other.join(", ")
            ));
        }
        Ok(true)
    }
}

/// The GPU executor's copies of the world a group of nodes reads.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WorldCopy {
    /// The GPU's world: the voxel pool, the storages' data, lights and sky.
    Pool,
    /// The geometry's (meshed faces, points, acceleration structures).
    Geometry,
    /// CPU storages' (the CPU discoverer's world).
    Sampler,
    /// The meshes'.
    Meshes,
}

impl WorldCopy {
    fn name(self) -> &'static str {
        match self {
            WorldCopy::Pool => "on the GPU",
            WorldCopy::Geometry => "for the geometry",
            WorldCopy::Sampler => "on the CPU",
            WorldCopy::Meshes => "of the meshes",
        }
    }
}

/// When the GPU executor's copies of the world take the world's changes (`true`: a frame
/// late, as the nodes reading them through `changes` say: [`Checked::late_world`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorldTiming {
    /// The GPU's world (pool, storages' data, lights, sky; the geometry's too unless it has
    /// its own).
    pub pool: bool,
    /// A copy of the world's chunks of the geometry's own, taking the changes at this timing,
    /// when it reads them otherwise than the pool.
    pub geometry: Option<bool>,
    /// The CPU storages' world (the CPU discoverer's).
    pub sampler: bool,
    /// The meshes.
    pub meshes: bool,
}

/// Why the GPUs `ck` places its nodes on cannot run, if they can't: a
/// pipeline runs on one GPU (any slot), or split over two at the hit records: ray casting's
/// shading (`placement = deferred`, with the walks compiled into it) on another GPU than the
/// rest, the records crossing between them (the schedule's transfer), this frame's or the
/// last frame's (`hits` timed `prev`, which only a split runs).
fn device_blocker(ck: &Checked) -> Option<String> {
    let g = &ck.graph;
    let devices = gpu_placed(ck);
    let mut slots: Vec<u8> = devices
        .values()
        .filter_map(|d| {
            if let Device::Gpu(i) = d {
                Some(*i)
            } else {
                None
            }
        })
        .collect();
    slots.sort();
    slots.dedup();
    if slots.len() < 2 {
        // The CPU executor keeps any edge's value a frame (`Builds::late`).
        if ck.region.is_some_and(|b| b.late) {
            return None;
        }
        // Hit records a frame late on one GPU: kept on the device between the pass that
        // writes them and the shading's (rays write them whatever the placement; a forward
        // drawer runs unfused, drawing records as `gbuffer`: the executor's choice).
        return None;
    }
    let on = |d: Device| {
        let mut v: Vec<&str> = g
            .nodes
            .keys()
            .map(String::as_str)
            .filter(|id| devices[*id] == d)
            .collect();
        v.sort();
        v.iter()
            .map(|id| format!("`{id}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let used = slots
        .iter()
        .map(|&i| format!("{} ({})", Device::Gpu(i), on(Device::Gpu(i))))
        .collect::<Vec<_>>()
        .join("; ");
    if !ck.region.is_some_and(|b| b.split) {
        return Some(format!(
            "this pipeline runs on one GPU (here: {used}); a pipeline over two GPUs is split at the hit records, ray casting's deferred shading on the second"
        ));
    }
    // The split's ends: the shading and the node its hits come from (ray casting's
    // visibility, the face drawer).
    let shading = g.nodes.iter().find(|(_, n)| n.role == Role::Shading);
    let Some(((sid, sn), (hid, hn))) = shading.and_then(|s| {
        let h = s.1.inputs.get("hits")?;
        Some((s, g.nodes.get_key_value(h)?))
    }) else {
        return Some(format!(
            "a pipeline over two GPUs is split between its shading and the node its hits come from (here: {used})"
        ));
    };
    let (near, far) = (devices[hid], devices[sid]);
    // The nodes on the shading's GPU are the shading and what is compiled into it (the post;
    // fused nodes follow their callers), the rest on the hits' GPU.
    let stray: Vec<String> = g
        .nodes
        .iter()
        .filter(|(id, n)| {
            matches!(devices[*id], Device::Gpu(_))
                && devices[*id] != near
                && (far == near
                    || (*id != sid
                        && n.role != Role::Post
                        && !output(n.role, &n.component).fused()))
        })
        .map(|(id, _)| format!("`{id}` on {}", devices[id]))
        .collect();
    if slots.len() > 2 || far == near || !matches!(near, Device::Gpu(_)) || !stray.is_empty() {
        return Some(format!(
            "only the shading and the walks compiled into it run on a second GPU (here: {used}{})",
            if stray.is_empty() {
                String::new()
            } else {
                format!("; not so: {}", stray.join(", "))
            }
        ));
    }
    let mut why = Vec::new();
    // What crosses is the records: rays write them deferred, any drawer (a forward one as
    // `gbuffer`), splats always (ids decoded into records on the first GPU).
    match hn.role {
        // A forward drawer whose hits cross draws records as `gbuffer` does (the executor's
        // choice: its fragment shader cannot shade on the other GPU).
        Role::Draw => {}
        // Splatting settles visibility only once every point is in: its ids are deferred by
        // construction, decoded into records on the first GPU as a visbuffer's.
        Role::Visibility if hn.component == "splat" => {}
        _ if sn.knobs.get("placement").and_then(|v| v.as_str()) != Some("deferred") => why.push(format!(
            "`{sid}` on {far} shades the hit records `{hid}` writes on {near}: placement = deferred"
        )),
        _ => {}
    }
    // Mesh records name triangles of the shading GPU's own copy of the meshes. A face drawer
    // draws its meshes into its target as records (a gbuffer, or a forward drawer drawing as
    // one); a visbuffer's mesh ids are not decoded into records.
    let meshed = |id: &str| g.nodes.get(id).is_some_and(|m| m.component != "none");
    if hn.role == Role::Draw && hn.component == "visbuffer" && hn.inputs.get("meshes").is_some_and(|m| meshed(m)) {
        why.push(format!("`{hid}` draws meshes on {near} for `{sid}` on {far}: its mesh ids are not decoded into records there (draw = gbuffer or raster)"));
    }
    (!why.is_empty()).then(|| why.join("; "))
}

/// The GPU each node of `ck` holds its value on, for splitting over GPUs: a node made on the
/// host and uploaded to the GPU of the drawer reading it (the GPU rasteriser's culling, which
/// culls into indirect draws on the host in either place; the meshes, which the drawer's GPU
/// and a shading's on another keep a copy of each) counts as on the drawer's GPU wherever it
/// is placed: its upload is the transfer.
fn gpu_placed(ck: &Checked) -> std::collections::HashMap<String, Device> {
    let g = &ck.graph;
    let drawer = ck.find(Role::Draw).map(|d| (d, ck.devices[d]));
    let mut devices = ck.devices.clone();
    if let Some((d, at @ Device::Gpu(_))) = drawer {
        for (id, n) in &g.nodes {
            let culling = n.role == Role::Visibility
                && n.component == "faces"
                && g.nodes[d].inputs.get("faces") == Some(id)
                && ck.region.is_some_and(|b| b.build_for(Role::Visibility, crate::Kind::Cpu, "faces").is_some());
            let meshes = n.role == Role::Meshes && g.nodes[d].inputs.get("meshes") == Some(id);
            if (culling || meshes) && matches!(ck.devices[id], Device::Gpu(_)) {
                devices.insert(id.clone(), at);
            }
        }
    }
    for id in read_back_discovery(ck) {
        devices.insert(id, Device::Cpu);
    }
    devices
}

/// The nodes of a GPU discovery whose face set is read back to the host each frame (drawn on
/// another GPU, or by the CPU rasteriser): the discovery node and what only it reads (its
/// rays' walk and storages), a pipeline of their own on their GPU whose read-back is the
/// transfer. None in a region drawing GPU discovery's set on its GPU.
pub fn read_back_discovery(ck: &Checked) -> Vec<String> {
    let g = &ck.graph;
    if !ck.region.is_some_and(|b| matches!(b.id, RegionId::CpuSampler | RegionId::CpuDrawn)) {
        return vec![];
    }
    let Some(disc) = g.nodes.iter().find(|(id, n)| n.role == Role::Visibility && n.component == "quadtree" && matches!(ck.devices[*id], Device::Gpu(_))).map(|(id, _)| id.clone()) else {
        return vec![];
    };
    // Discovery's upstream nodes, then those another node reads dropped (to a fixed point).
    let mut set = std::collections::BTreeSet::from([disc.clone()]);
    let mut stack = vec![disc.clone()];
    while let Some(id) = stack.pop() {
        for s in g.nodes[&id].inputs.values() {
            if matches!(g.nodes[s].role, Role::Storage | Role::Traversal) && set.insert(s.clone()) {
                stack.push(s.clone());
            }
        }
    }
    loop {
        let shared: Vec<String> = set.iter().filter(|id| **id != disc && g.nodes.iter().any(|(r, n)| !set.contains(r) && n.inputs.values().any(|s| s == *id))).cloned().collect();
        if shared.is_empty() {
            return set.into_iter().collect();
        }
        for id in shared {
            set.remove(&id);
        }
    }
}

/// Why a face source cannot draw its faces, if it can't: quads merged across block types
/// (`merge = exposure`) look their blocks up per pixel in the storage bound to the face
/// source's `storage` input; unbound, nothing is looked up.
fn lookup_blocker(ck: &Checked) -> Option<String> {
    let g = &ck.graph;
    g.nodes.iter().find_map(|(id, n)| {
        let faces = n.inputs.get("faces").filter(|_| n.role == Role::Visibility)?;
        let merge = g.nodes[faces].knobs.get("merge").and_then(|v| v.as_str());
        (merge == Some("exposure") && !n.inputs.contains_key("storage")).then(|| {
            format!("`{id}`.storage: not bound, and `{faces}` merges faces across block types (merge = exposure), whose blocks are looked up per pixel in that storage (bind it, or merge = block)")
        })
    })
}

/// The drawers writing hit records (`a or b`).
pub(super) fn records_drawers() -> String {
    let v: Vec<&str> = crate::components(Role::Draw)
        .filter(|c| crate::caps::declares(Role::Draw, c.name, crate::Cap::Records))
        .map(|c| c.name)
        .collect();
    v.join(" or ")
}

/// Why the APIs set in `ck` cannot run on its executor, if they can't: a non-fused node's
/// API must be one its executor's declaration runs that role with on that device kind
/// ([`Build::at`]), the one a face drawer fixes for the shading behind it (the fragment shader
/// for a forward drawer, a deferred compute pass for one writing records) when the place has two and the API choice does
/// not set it; the stages its `api_choice` sets run with one API.
fn api_blocker(ck: &Checked) -> Option<String> {
    let g = &ck.graph;
    let b = ck.builder()?;
    let name = b.who();
    let drawer = ck.find(Role::Draw).map(|d| g.nodes[d].component.as_str());
    let mut why = Vec::new();
    for (id, &a) in ck.apis.iter().filter(|(id, _)| g.nodes[*id].api.is_some()) {
        // A fused node runs as the stages calling it (through other fused nodes) do.
        let mut stages = vec![id.as_str()];
        while let Some(i) = stages
            .iter()
            .position(|s| output(g.nodes[*s].role, &g.nodes[*s].component).fused())
        {
            let s = stages.remove(i);
            stages.extend(
                g.nodes
                    .iter()
                    .filter(|(_, n)| n.inputs.values().any(|x| x == s))
                    .map(|(k, _)| k.as_str()),
            );
        }
        stages.sort();
        stages.dedup();
        for st in stages {
            let role = g.nodes[st].role;
            let Some(place) = b
                .build_for(role, ck.devices[st].kind(), &g.nodes[st].component)
                .map(|d| d.at)
            else {
                continue;
            };
            let chosen = b.chooses(role);
            let at = if st == id {
                format!("`{id}`")
            } else {
                format!("`{id}` (in `{st}`)")
            };
            let fixed = match place.apis {
                [x] => Some(*x),
                _ if chosen => None,
                _ => drawer.map(|d| {
                    if !crate::caps::declares(Role::Draw, d, crate::Cap::Records) {
                        Api::Raster
                    } else {
                        Api::Compute
                    }
                }),
            };
            match fixed {
                Some(x) if x != a => why.push(format!(
                    "{at}: {name} runs its {} with {} here, not {}",
                    role.name(),
                    x.name(),
                    a.name()
                )),
                None if !place.apis.contains(&a) => why.push(format!(
                    "{at}: {name} runs its {} with {}, not {}",
                    role.name(),
                    place.label(),
                    a.name()
                )),
                _ => {}
            }
        }
    }
    if let Some(ch) = b.api_choice {
        let mut set: Vec<Api> = ck
            .apis
            .iter()
            .filter(|(id, _)| b.chooses(g.nodes[*id].role))
            .map(|(_, a)| *a)
            .collect();
        set.sort();
        set.dedup();
        if set.len() > 1 {
            why.push(format!(
                "{name} runs its {} with one api, its `{}` (have: {})",
                ch.roles
                    .iter()
                    .map(|s| s.name())
                    .collect::<Vec<_>>()
                    .join(", "),
                ch.knob,
                set.iter().map(|a| a.name()).collect::<Vec<_>>().join(", ")
            ));
        }
    }
    (!why.is_empty()).then(|| why.join("; "))
}

/// The graph the `kind` executor (`cpu`, `gpu`) runs: the host's
/// ([`mr_core::InitParams::graph_json`]), checked; its preset is the region that runs it.
pub fn of_init(kind: &str, p: &mr_core::InitParams) -> anyhow::Result<Checked> {
    anyhow::ensure!(
        !p.graph_json.trim().is_empty(),
        "the {kind} executor runs a graph; none was given"
    );
    let g: Graph = serde_json::from_str(&p.graph_json)?;
    anyhow::ensure!(
        g.runs_on() == kind,
        "a graph for the {} executor handed to the {kind} executor",
        g.runs_on()
    );
    anyhow::ensure!(
        g.region().is_some(),
        "the {kind} executor builds no pipeline of this shape"
    );
    g.validate().map_err(anyhow::Error::msg)?;
    g.check().map_err(anyhow::Error::msg)
}
