//! Blocks drawn into a frame of the size given: each block is entered exactly by the ray of
//! every pixel the camera bounds it to (the projection of its up to three visible sides is the
//! bounds' hull of its eight corners, each pixel in it entered by the slab method, as
//! `box_rays` does), and the nearest hit per pixel wins (a scatter), of equally near ones the
//! first. A ray starting inside a block does not meet it. Nothing hit: `Hit::MISS`. In WGSL a
//! ray entering at an edge or corner takes the first axis (x, y, z) of equal entries, where
//! the scalar code takes the face of least order, as `box_rays` does.
use std::sync::Arc;

use crate::edges::{
    blocks::{self, Block},
    camera::{self, Camera},
    camera_data,
    faces::{self, Face},
    field::{self, Field},
    ray_query::{self, Hit, Set},
};
use mr_core::{Access, Combine, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

pub struct Node {
    tmax: f32,
    /// The parts its hits hold.
    held: u32,
}

/// Where the ray from `o` along `d` enters `b` from outside, within `tmax`: the distance and
/// the face entered, as a face of the cell of the box it belongs to.
pub fn enter(b: &Block, o: [f32; 3], d: [f32; 3], tmax: f32) -> Option<(f32, Face)> {
    let lo = b.cell.map(|c| c as f32);
    let hi: [f32; 3] = [0, 1, 2].map(|a| lo[a] + b.extent[a] as f32);
    let (mut near, mut far) = (f32::NEG_INFINITY, f32::INFINITY);
    let mut entries = [f32::NEG_INFINITY; 3];
    for a in 0..3 {
        if d[a] == 0.0 {
            if o[a] < lo[a] || o[a] > hi[a] {
                return None;
            }
            continue;
        }
        let (t1, t2) = ((lo[a] - o[a]) / d[a], (hi[a] - o[a]) / d[a]);
        entries[a] = t1.min(t2);
        near = near.max(entries[a]);
        far = far.min(t1.max(t2));
    }
    if near > far || !(0.0..=tmax).contains(&near) {
        return None;
    }
    // Of the axes entered at the nearest t (an edge or corner), the face of least order.
    (0..3)
        .filter(|&a| entries[a] == near)
        .map(|a| {
            let mut cell = b.cell;
            let mut normal = [0i8; 3];
            if d[a] > 0.0 {
                normal[a] = -1;
            } else {
                normal[a] = 1;
                cell[a] += b.extent[a] as i32 - 1;
            }
            for c in (0..3).filter(|&c| c != a) {
                let v = if d[c] == 0.0 { o[c] } else { o[c] + near * d[c] };
                let mut i = v.floor() as i32;
                if v == i as f32 {
                    i -= 1;
                }
                cell[c] = i.clamp(b.cell[c], b.cell[c] + b.extent[c] as i32 - 1);
            }
            (near, Face { cell, normal, material: b.material })
        })
        .min_by_key(|(_, f)| faces::tie_key(f))
}

/// The block's eight corners.
fn corners(b: &Block) -> [[f32; 3]; 8] {
    let lo = b.cell.map(|c| c as f32);
    let hi: [f32; 3] = [0, 1, 2].map(|a| lo[a] + b.extent[a] as f32);
    [0, 1, 2, 3, 4, 5, 6, 7].map(|k| [0, 1, 2].map(|a| if k >> a & 1 == 1 { hi[a] } else { lo[a] }))
}

/// The same in WGSL, one call per block.
const WGSL: &str = "
fn $self.hits(i: u32, count: u32, screen: vec2<u32>, blk: Block) {
    let base = vec3<i32>(blk.cx, blk.cy, blk.cz);
    let ext = vec3<i32>(i32(blk.ex), i32(blk.ey), i32(blk.ez));
    let lo = vec3<f32>(base);
    let hi = lo + vec3<f32>(ext);
    let tmax = f32($knob.tmax);
    let r = $camera.bounds(lo, hi, screen);
    for (var y = r.y; y < r.w; y++) {
        for (var x = r.x; x < r.z; x++) {
            let ray = $camera.ray(vec2<u32>(x, y), screen);
            var near = -1.0e30;
            var far = 1.0e30;
            var axis = 3u;
            var inside = true;
            for (var a = 0u; a < 3u; a++) {
                let d = ray.dir[a];
                if (d == 0.0) {
                    if (ray.origin[a] < lo[a] || ray.origin[a] > hi[a]) { inside = false; }
                    continue;
                }
                let t1 = (lo[a] - ray.origin[a]) / d;
                let t2 = (hi[a] - ray.origin[a]) / d;
                let e = min(t1, t2);
                if (e > near) { near = e; axis = a; }
                far = min(far, max(t1, t2));
            }
            if (!inside || axis == 3u || near > far || !(near >= 0.0 && near <= tmax)) { continue; }
            var cell = base;
            var n = vec3<f32>(0.0);
            if (ray.dir[axis] > 0.0) {
                n[axis] = -1.0;
            } else {
                n[axis] = 1.0;
                cell[axis] += ext[axis] - 1;
            }
            for (var c = 0u; c < 3u; c++) {
                if (c == axis) { continue; }
                var v = ray.origin[c];
                if (ray.dir[c] != 0.0) { v = ray.origin[c] + near * ray.dir[c]; }
                var k = i32(floor(v));
                if (v == f32(k)) { k -= 1; }
                cell[c] = clamp(k, base[c], base[c] + ext[c] - 1);
            }
            var h: $type.hits;
            h.t = near; h.cx = cell.x; h.cy = cell.y; h.cz = cell.z; h.material = blk.material;
$holds hits.orientation
            h.nx = n.x; h.ny = n.y; h.nz = n.z;
$end
            $scatter.hits(y * screen.x + x, near, h);
        }
    }
}
";

/// Block `block` drawn into the `screen`: each pixel it is entered through, with the distance
/// and the hit, for scalar code built together (the camera compiled in where the build gives
/// it as its provider's own value) and its node's own `call` alike.
#[inline]
pub fn hits<O: Set, C: Camera + ?Sized>(
    node: &Node,
    _: u32,
    _: u32,
    screen: [u32; 2],
    cam: &C,
    block: &Block,
    hits: &mut Vec<(u32, f32, Hit<O>)>,
) {
    let [x0, y0, x1, y1] = cam.bounds(&corners(block), screen);
    for y in y0..y1 {
        for x in x0..x1 {
            let ray = cam.ray([x, y], screen);
            if let Some((t, f)) = enter(block, ray.origin, ray.dir, node.tmax) {
                let hit = Hit::new(t, f.cell, f.material).orientation(|| f.normal.map(f32::from));
                hits.push((y * screen[0] + x, t, hit));
            }
        }
    }
}
ray_query::holdings!(hits<C: Camera>(node: &Node, i: u32, count: u32, screen: [u32; 2], cam: &C,
    block: &Block, hits: &mut Vec<(u32, f32, Hit<O>)>));

impl Node {
    fn run<O: Set>(&self, io: &mut Io) {
        let cam: &camera::Value = io.input(0);
        let set: &blocks::Value = io.input(1);
        let screen = io.extent;
        let size = screen[0] as usize * screen[1] as usize;
        let mut near = vec![f32::INFINITY; size];
        let mut values = vec![Hit::<O>::MISS; size];
        let mut landed = vec![];
        let count = set.len() as u32;
        for (i, block) in set.iter().enumerate() {
            hits(self, i as u32, count, screen, &**cam, block, &mut landed);
            // The nearest wins, of equally near ones the first.
            for (k, t, hit) in landed.drain(..) {
                if t < near[k as usize] {
                    (near[k as usize], values[k as usize]) = (t, hit);
                }
            }
        }
        io.put::<field::Value<Hit<O>>>(0, Arc::new(Field { values }));
        if io.wants_keys(0) {
            io.put_keys(0, &near.iter().map(|&t| t.is_finite().then_some(t)).collect::<Vec<_>>());
        }
    }
}

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        Node::run::<S>(self, io)
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![camera::port("camera"), blocks::port("blocks"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("hits").gives(ray_query::ORIENTATION)],
        knobs: vec![KnobDecl { name: "tmax", default: 1000.0, doc: "how far rays go", ..Default::default() }],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::Calls }, Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::Scatter(Combine::Nearest, Extent { input: 2, shape: camera_data::pixels }) }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("hits", Domain::Items { input: 1 })
        }],
        code: vec![("wgsl", WGSL), ("scalar", ray_query::holdings_code!("hits", "hits"))],
        meta: &[("is", "technique")],
        ..Component::new(
            "The nearest block hit through each pixel, blocks scattered into the screen.",
            mr_core::node_maker(|k| Box::new(Node { tmax: k.get("tmax") as f32, held: ray_query::held_out(k, 0) })),
        )
    }
}
