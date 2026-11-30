//! WGSL through wgpu, on a GPU (or anything wgpu opens): compute, and the hardware rasteriser
//! for code given in the raster form below. Values are words in storage
//! buffers; a component's code is WGSL text ([`mr_core::Component::code`]); open functions are
//! compiled into their callers; code cannot allocate while it runs.
//!
//! A component's WGSL is written with these names, which are rewritten per node:
//!
//! - `$self.NAME`: every top-level name it defines (functions, bindings), so two nodes of one
//!   component never collide;
//! - `$self.PORT.NAME`: the open function `NAME` its open output `PORT` provides (as that
//!   output's edge type states it), so one node may give several outputs whose types name
//!   the same functions (top-level names never contain `__`);
//! - `$PORT.NAME`: the open function `NAME` of whatever is bound to its input `PORT`, compiled
//!   in (an open function is always compiled into its caller);
//! - `$bind.K`: the binding number of its `K`-th binding, declared
//!   `@group(0) @binding($bind.K) var<storage, read_write> $self.NAME: TYPE;`, whose words the
//!   node gives ([`mr_core::DynNode::words`]) from its state, wherever that lives (always
//!   `read_write`: every shader compiling in some of the node's code gets all of it, its
//!   state-writing functions too);
//! - `$boxes.K`: the binding number of a hardware acceleration structure over the boxes in the
//!   node's `K`-th words (six floats each: lowest corner, highest corner; one primitive per
//!   box, its index the box's), declared
//!   `@group(0) @binding($boxes.K) var $self.NAME: acceleration_structure;` and asked with
//!   WGSL's ray queries (box candidates met by the code, `rayQueryGenerateIntersection`). Built
//!   before every run of a shader binding it; a device without hardware ray queries refuses
//!   the shader.
//! - `$knob.NAME`: the knob's value, as a float literal;
//! - `$bound.PORT`: `true` if its input `PORT` is connected, else `false` (calling an
//!   unconnected input's functions is an error, so only optional or alternative inputs need it).
//! - `$emit.PORT(item)`: emits one item into its output `PORT` (a set of items with a stored
//!   form), from a function that declares it emits there; items land in any order, and
//!   emitting more than the room given runs the call again with more room, from the node's
//!   state as it was before the call.
//! - `$scatter.PORT(index, distance, value)`: puts `value` (the element of output `PORT`'s
//!   stored form) at `index` of that output's grid (`index: u32`, `distance: f32`, at least 0),
//!   from a function that declares it scatters there with nearest wins: of the values landing
//!   on one index the nearest is kept, among equally near ones that of the lowest item; an
//!   index nothing lands on holds the element's zero value. The function runs three times per
//!   call (keeping the nearest distance, then the lowest item, then writing), so it must be
//!   pure and scatter the same values each time. From a function that declares it scatters
//!   there uniquely (each index written by at most one call, once), it writes the value at
//!   once and `distance` is ignored.
//!
//! A screen function `NAME` is `fn $self.NAME(px: vec2<u32>, screen: vec2<u32>, ...) -> E`:
//! after the pixel and the frame size, one argument per input it reads at its own index (in
//! the order of its reads), each the element of that input's stored form (its zero value when
//! the input is not connected); `E` is its output's element. An items function `NAME` is
//! `fn $self.NAME(i: u32, count: u32, screen: vec2<u32>, ...)`: the item's index, the number of
//! items and the frame size, then one argument per input it reads at its own index (the item's
//! element); it writes the node's state and emits items, or scatters. An items function may
//! instead be given in the raster form, which draws each item on the hardware rasteriser:
//! `fn $self.NAME_cover(i: u32, count: u32, screen: vec2<u32>, ...) -> vec4<u32>` gives the
//! pixels the item covers (`x0, y0, x1, y1`, the last two excluded) and
//! `fn $self.NAME_at(i: u32, count: u32, screen: vec2<u32>, ..., px: vec2<u32>)` runs once per
//! pixel covered, for every item in parallel (arguments as for `NAME`, then the pixel). The
//! covers are computed first, then the items drawn over them. A grid function `NAME` (once
//! per index of a grid the frame sizes) is `fn $self.NAME(i: u32, count: u32, screen:
//! vec2<u32>)`: the index, the grid's size and the frame size; it scatters.
//! A once function `NAME` is `fn $self.NAME()`, run by one invocation;
//! it reads no stored input, writes state and emits. An open function has the name and
//! signature its edge type states. Every shader starts with [`PRELUDE`] and the declarations of
//! the types its nodes' ports carry.
mod gpu;
#[cfg(test)]
mod naga_patches;

use std::collections::HashSet;
use std::sync::Arc;

use gpu::{Binding, Gpu, Groups, Held, Instances, Pipeline};
use mr_core::{
    Access, ApiDecl, ApiFacts, Backend, Bind, Buf, Built, Calls, Combine, Domain, Invalid, Out,
    Plan, Port, Reach, Read, Screen, Write,
};

/// This API's name, as components name it.
const API: &str = "wgsl";

/// What every shader may use: the core's shared values.
const PRELUDE: &str = "struct Ray { origin: vec3<f32>, dir: vec3<f32> }\nstruct Rgb { r: f32, g: f32, b: f32 }\n";

fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid {
        at: at.to_string(),
        reason: reason.to_string(),
    }
}

/// The WGSL type of a port's stored element (placement checked it has one).
fn element(p: &Port) -> &'static str {
    p.stored.and_then(|s| s.element(API)).expect("placement checked").name
}

struct Wgsl(Arc<Gpu>);

/// A built function: its pipeline and, for a scatter, where its bindings are.
struct Shader {
    pipeline: Pipeline,
    scatter: Option<Scatter>,
    /// Drawn on the rasteriser (the raster form): the bindings of the covers, four words per
    /// item, which the back end fills (written, then read by the vertex stage).
    raster: Option<[usize; 2]>,
}

/// The bindings of a scatter: the output grid (with its element's words) and, with nearest
/// wins, those the back end fills itself: the pass number, the nearest distance and the lowest
/// item per index.
#[derive(Clone, Copy)]
struct Scatter {
    out: usize,
    words: usize,
    nearest: Option<Nearest>,
}

#[derive(Clone, Copy)]
struct Nearest {
    pass: usize,
    keys: usize,
    win: usize,
}

fn held(b: &Buf) -> &Held {
    b.downcast_ref().expect("a buffer of this back end")
}

fn buffer(b: &Buf) -> &wgpu::Buffer {
    &held(b).buf
}

impl Backend for Wgsl {
    fn offers(&self, plan: &Plan, n: usize, f: usize) -> Result<(), String> {
        let decl = &plan.nodes[n].decl.functions[f];
        let one_output =
            decl.writes.len() == 1 && matches!(decl.writes[0], Write::Output { how: Out::One, .. });
        let screen = decl.domain == Domain::Screen && one_output && !decl.reads_state();
        let state_or_emit = decl
            .writes
            .iter()
            .all(|w| matches!(w, Write::State | Write::Output { how: Out::Emit, .. }));
        let indexed = matches!(decl.domain, Domain::Items { .. } | Domain::Grid { .. });
        // Nearest wins runs the function three times, so it scatters and writes nothing else;
        // a unique scatter is one pass, and may go with state and emitted items.
        let nearest = matches!(decl.writes[..], [Write::Output { how: Out::Scatter(Combine::Nearest), .. }]);
        if indexed && nearest && !decl.pure {
            return Err("a scatter in wgsl runs its function several times per call, so it must be pure".into());
        }
        let uniques = decl
            .writes
            .iter()
            .filter(|w| matches!(w, Write::Output { how: Out::Scatter(Combine::Unique), .. }))
            .count();
        let one_pass = uniques <= 1
            && decl.writes.iter().all(|w| {
                matches!(w, Write::State | Write::Output { how: Out::Emit | Out::Scatter(Combine::Unique), .. })
            });
        let items = indexed && (one_pass || nearest);
        let reads_stored = decl
            .reads
            .iter()
            .any(|r| matches!(r, Read::Input { how, .. } if *how != Access::Calls));
        let once = decl.domain == Domain::Once && state_or_emit && !reads_stored;
        if !screen && !items && !once {
            return Err("not yet in wgsl: only screen functions writing one value per pixel and reading no state, items and grid functions writing state, emitting items and scattering uniquely (into one grid) or scattering nearest-wins alone, and once functions writing state and emitting with no stored input".into());
        }
        let gathers = decl.reads.iter().any(|r| {
            matches!(r, Read::Input { input, how: Access::AtAny } if plan.nodes[n].bound[*input].is_some())
        });
        if gathers {
            return Err("not yet in wgsl: reading an input other than at the call's own index".into());
        }
        Ok(())
    }

    fn build(&self, plan: &Plan, n: usize, f: usize) -> Result<(Built, Vec<Bind>), Invalid> {
        let (src, binds, boxes, scatter, raster) = shader(plan, n, f)?;
        let bindings: Vec<Binding> = binds
            .iter()
            .enumerate()
            .map(|(i, b)| {
                if boxes.contains(&i) {
                    Binding::Boxes
                } else if matches!(b, Bind::Output(_) | Bind::State(..) | Bind::Emit(_) | Bind::Count(_))
                    || scatter.and_then(|s| s.nearest).is_some_and(|s| i == s.keys || i == s.win)
                    || raster.is_some_and(|r| i == r[0])
                {
                    Binding::Write
                } else {
                    Binding::Read
                }
            })
            .collect();
        let pipeline = if raster.is_some() {
            self.0.render_pipeline(&src, &bindings)
        } else {
            self.0.pipeline(&src, &bindings)
        };
        let pipeline = pipeline.map_err(|e| {
            invalid(plan.name(n, f), format!("its WGSL does not build: {e}\n{src}"))
        })?;
        Ok((Box::new(Shader { pipeline, scatter, raster }), binds))
    }

    fn build_note(&self, _: &Built) -> String {
        // Not cached here: knob values baked into shaders would grow a cache with every value
        // flown; drivers keep compiled shaders in caches of their own.
        "shader and pipeline made by wgpu and the driver".into()
    }

    fn bakes_knobs(&self, plan: &Plan, n: usize) -> bool {
        plan.nodes[n].decl.code(API).is_some_and(|c| c.contains("$knob."))
            || plan.nodes[n].decl.outputs.iter().chain(&plan.nodes[n].decl.inputs).any(|p| {
                p.decls(API).iter().any(|c| c.contains("$knob."))
            })
    }

    fn run(&self, built: &Built, binds: &[Option<&Buf>], calls: Calls<'_>, screen: Screen) {
        let shader: &Shader = built.downcast_ref().expect("built by this back end");
        let (sys, run_groups) = match calls {
            // The count stays on the device: it turns into the system words and workgroups
            // there, with no wait.
            Calls::Counted(count, room) => {
                let (sys, groups) = self.0.counted(buffer(count), room, [screen.w, screen.h]);
                (sys, Err(groups))
            }
            Calls::Items(count) => {
                // Workgroups of 64 in rows of at most 65535 groups; the system words hold the
                // number of items, the calls per row and the frame size. No items: no groups.
                let gx = count.div_ceil(64).clamp(1, 65535) as u32;
                let gy = count.div_ceil(64 * gx as usize) as u32;
                (self.0.upload(&[count as u32, gx * 64, screen.w, screen.h]), Ok([gx, gy]))
            }
            Calls::Once => (self.0.upload(&[1, 1, screen.w, screen.h]), Ok([1, 1])),
            // The frame's size and the rows covered.
            Calls::Pixels([a, b]) => (
                self.0.upload(&[screen.w, screen.h, a, b]),
                Ok([screen.w.div_ceil(8), (b - a).div_ceil(8)]),
            ),
        };
        fn groups(g: &Result<[u32; 2], wgpu::Buffer>) -> Groups<'_> {
            match g {
                Ok(g) => Groups::Fixed(*g),
                Err(b) => Groups::Indirect(b),
            }
        }
        // Drawn: the covers computed (a buffer of four words per item, the most items the run
        // can have), then one instance per item, as many as the system words' first word says.
        let covers = shader.raster.map(|_| {
            let most = match calls {
                Calls::Items(count) | Calls::Counted(_, count) => count,
                _ => unreachable!("only items functions are drawn"),
            };
            self.0.output(4 * most)
        });
        let instances = shader.raster.map(|_| match calls {
            Calls::Items(count) => Ok(count as u32),
            _ => {
                let args = self.0.upload(&[6, 0, 0, 0]);
                self.0.copy_word(&sys, 0, &args, 1);
                Err(args)
            }
        });
        // A drawn function's covers are written by the first pass's compute entry and read
        // by the draws; each sees a spare buffer in place of the other binding of them (one
        // buffer cannot be bound both writable and read in one pass).
        let spare = covers.as_ref().map(|_| self.0.output(4));
        let covers_done = std::cell::Cell::new(false);
        let go = |refs: Vec<&wgpu::Buffer>| {
            let (Some(n), Some([w, r]), Some(spare)) = (&instances, shader.raster, &spare) else {
                return self.0.dispatch(&shader.pipeline, &refs, groups(&run_groups));
            };
            let with = |k: usize| {
                let mut refs = refs.clone();
                refs[k] = spare;
                refs
            };
            if !covers_done.replace(true) {
                self.0.dispatch(&shader.pipeline, &with(r), groups(&run_groups));
            }
            let size = [screen.w, screen.h];
            match n {
                Ok(n) => self.0.draw(&shader.pipeline, &with(w), Instances::Fixed(*n), size),
                Err(args) => self.0.draw(&shader.pipeline, &with(w), Instances::Indirect(args), size),
            }
        };
        let sys_or = |i: usize| match &covers {
            Some(c) if shader.raster.is_some_and(|r| r.contains(&i)) => c,
            _ => &sys,
        };
        let Some(s) = shader.scatter else {
            return go(binds.iter().enumerate().map(|(i, b)| b.map_or(sys_or(i), buffer)).collect());
        };
        // A scatter: the grid emptied, then, unique, one pass, or, nearest wins, three passes
        // (nearest distance, lowest item among the nearest, write) over fresh, zeroed words of
        // the grid's size.
        let out = buffer(binds[s.out].expect("the grid is bound"));
        let len = (out.size() / 4) as usize / s.words;
        self.0.clear(out);
        let Some(s) = s.nearest else {
            return go(binds.iter().enumerate().map(|(i, b)| b.map_or(sys_or(i), buffer)).collect());
        };
        let (keys, win) = (self.0.output(len), self.0.output(len));
        for pass in 0..3u32 {
            let pass_buf = self.0.upload(&[pass]);
            let refs: Vec<&wgpu::Buffer> = binds
                .iter()
                .enumerate()
                .map(|(i, b)| match b {
                    Some(b) => buffer(b),
                    None if i == s.pass => &pass_buf,
                    None if i == s.keys => &keys,
                    None if i == s.win => &win,
                    None => sys_or(i),
                })
                .collect();
            go(refs);
        }
    }

    fn upload(&self, words: &[u32]) -> Buf {
        Arc::new(Held::new(self.0.upload(words)))
    }
    fn alloc(&self, words: usize) -> Buf {
        Arc::new(Held::new(self.0.output(words)))
    }
    fn copy(&self, buf: &Buf, words: usize, into: Option<Buf>) -> Buf {
        let to = into.unwrap_or_else(|| self.alloc(words));
        self.0.copy(buffer(buf), buffer(&to), words);
        to
    }
    fn read(&self, bufs: &[(&Buf, usize)], into: &mut [Vec<u32>]) {
        let bufs: Vec<(&Held, usize)> = bufs.iter().map(|(b, w)| (held(b), *w)).collect();
        self.0.read(&bufs, into)
    }
}

pub fn api() -> ApiDecl {
    ApiDecl {
        facts: ApiFacts {
            native: false,
            allocates: false,
            fuses: true,
        },
        reaches: || {
            vec![Reach {
                device: "gpu",
                host: false,
            }]
        },
        open: |_| Ok(Box::new(Wgsl(Gpu::get()?))),
    }
}

/// The arguments, after the pixel and frame size or the item and count, of a call of function
/// `f` of node `n` at index `i`: per input it reads at its own index, the stored element bound
/// as `sys_sK` (K its binding), its zero value if not connected, or, for a fused read, a call
/// of the writer at the same index, whose own reads are made the same way. Writers called are
/// pushed to `todo`, to have their code included.
fn own_reads(
    plan: &Plan,
    n: usize,
    f: usize,
    todo: &mut Vec<usize>,
    binds: &mut Vec<Bind>,
    entry: &mut String,
) -> String {
    let node = &plan.nodes[n];
    let mut args = String::new();
    for r in &node.decl.functions[f].reads {
        let Read::Input { input, how: Access::AtOwn } = *r else { continue };
        let element = element(&node.decl.inputs[input]);
        let Some(slot) = node.bound[input] else {
            args += &format!(", {element}()");
            continue;
        };
        if plan.inline.contains(&(n, f, input)) {
            let (p, g) = plan.writer[&slot];
            todo.push(p);
            let inner = own_reads(plan, p, g, todo, binds, entry);
            args += &format!(", n{p}_{}(px, screen{inner})", plan.nodes[p].decl.functions[g].name);
            continue;
        }
        let b = binds.iter().position(|x| *x == Bind::Input(slot)).unwrap_or_else(|| {
            binds.push(Bind::Input(slot));
            *entry += &format!(
                "@group(0) @binding({}) var<storage, read> sys_s{}: array<{element}>;\n",
                binds.len() - 1,
                binds.len() - 1
            );
            binds.len() - 1
        });
        args += &format!(", sys_s{b}[i]");
    }
    args
}

/// A shader's source, its bindings, which of them are structures over boxes, where a scatter's
/// are and, if drawn, its covers' two.
type Assembled = (String, Vec<Bind>, Vec<usize>, Option<Scatter>, Option<[usize; 2]>);

/// The WGSL of function `f` of node `n`: its node's code and every open function it calls,
/// compiled in, around a generated entry over its domain. Returns it with its bindings and,
/// for a scatter, where the scatter's are, and, if drawn (the raster form), its covers'.
fn shader(plan: &Plan, n: usize, f: usize) -> Result<Assembled, Invalid> {
    let (nodes, writer, ports) = (&plan.nodes, &plan.writer, &plan.ports);
    let mut binds = vec![];
    // The bindings that are acceleration structures (`$boxes.K`).
    let mut boxes: Vec<usize> = vec![];
    let mut decls: Vec<&str> = vec![];
    let mut code = String::new();
    let mut entry = String::new();
    // The arguments of the entry's call: each input read at its own index, bound stored or,
    // where the read is fused, computed in place by its writer's code (included below).
    let mut todo = vec![n];
    let mut args = String::new();
    let decl = &nodes[n].decl.functions[f];
    if decl.domain != Domain::Once {
        args = own_reads(plan, n, f, &mut todo, &mut binds, &mut entry);
    }
    let mut included = HashSet::new();
    // Every (node, output) whose `$emit.PORT` some included code names.
    let mut emit_names: Vec<(usize, usize)> = vec![];
    // Every (node, output) whose `$scatter.PORT` some included code names.
    let mut scatter_names: Vec<(usize, usize)> = vec![];
    while let Some(m) = todo.pop() {
        if !included.insert(m) {
            continue;
        }
        let node = &nodes[m];
        for p in node.decl.inputs.iter().chain(&node.decl.outputs) {
            for d in p.decls(API) {
                if !decls.contains(&d) {
                    decls.push(d);
                }
            }
        }
        let src = node.decl.code(API).expect("placement checked");
        let text = gpu::rewrite(src, |head, name, sub| match head {
            // An open output's function: `$self.PORT.NAME`.
            "self" => Ok(match sub {
                Some(sub) if node.decl.functions.iter().flat_map(|f| &f.writes).any(|w| {
                    matches!(*w, Write::Output { port, how: Out::Callable } if node.decl.outputs[port].name == name)
                }) => {
                    (format!("n{m}_{name}__{sub}"), true)
                }
                _ => (format!("n{m}_{name}"), false),
            }),
            "bind" => {
                let k: usize = name
                    .parse()
                    .map_err(|_| format!("`$bind.{name}` is not a number"))?;
                let b = Bind::State(m, k);
                let i = (0..binds.len()).find(|&i| binds[i] == b && !boxes.contains(&i)).unwrap_or_else(|| {
                    binds.push(b);
                    binds.len() - 1
                });
                Ok((i.to_string(), false))
            }
            "boxes" => {
                let k: usize = name
                    .parse()
                    .map_err(|_| format!("`$boxes.{name}` is not a number"))?;
                let b = Bind::State(m, k);
                let i = match boxes.iter().find(|&&i| binds[i] == b) {
                    Some(&i) => i,
                    None => {
                        binds.push(b);
                        boxes.push(binds.len() - 1);
                        binds.len() - 1
                    }
                };
                Ok((i.to_string(), false))
            }
            "knob" => node
                .knobs
                .values
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| (format!("({v:?})"), false))
                .ok_or(format!("no knob `{name}`")),
            "bound" => {
                let i = node
                    .decl
                    .inputs
                    .iter()
                    .position(|p| p.name == name)
                    .ok_or(format!("`$bound.{name}`: no input `{name}`"))?;
                Ok((node.bound[i].is_some().to_string(), false))
            }
            "emit" => {
                let p = node
                    .decl
                    .outputs
                    .iter()
                    .position(|p| p.name == name)
                    .ok_or(format!("`$emit.{name}`: no output `{name}`"))?;
                if node.decl.outputs[p].stored.and_then(|s| s.element(API)).is_none() {
                    return Err(format!(
                        "`$emit.{name}`: its type has no stored form on the GPU"
                    ));
                }
                if !emit_names.contains(&(m, p)) {
                    emit_names.push((m, p));
                }
                Ok((format!("n{m}_emit_{p}"), false))
            }
            "scatter" => {
                let p = node
                    .decl
                    .outputs
                    .iter()
                    .position(|p| p.name == name)
                    .ok_or(format!("`$scatter.{name}`: no output `{name}`"))?;
                if node.decl.outputs[p].stored.and_then(|s| s.element(API)).is_none() {
                    return Err(format!(
                        "`$scatter.{name}`: its type has no stored form on the GPU"
                    ));
                }
                if !scatter_names.contains(&(m, p)) {
                    scatter_names.push((m, p));
                }
                Ok((format!("n{m}_scatter_{p}"), false))
            }
            port => {
                let i = node
                    .decl
                    .inputs
                    .iter()
                    .position(|p| p.name == port)
                    .ok_or(format!("`${port}` is no input"))?;
                let slot = node.bound[i].ok_or(format!(
                    "calls `${port}.{name}`, and input `{port}` is not connected (test `$bound.{port}`)"
                ))?;
                let (p, _) = writer[&slot];
                todo.push(p);
                let out = nodes[p].slots.iter().position(|&s| s == slot).expect("its writer's slot");
                Ok((format!("n{p}_{}__{name}", nodes[p].decl.outputs[out].name), false))
            }
        })
        .map_err(|e| invalid(&node.id, format!("its WGSL: {e}")))?;
        code.push_str(&text);
        code.push('\n');
    }
    // Ray queries are an extension of WGSL.
    let enable = if boxes.is_empty() { "" } else { "enable wgpu_ray_query;\n" };
    let node = &nodes[n];
    let bind = |b: Bind, binds: &mut Vec<Bind>| {
        binds.push(b);
        binds.len() - 1
    };
    let s = bind(Bind::System, &mut binds);
    entry += &format!("@group(0) @binding({s}) var<storage, read> sys_screen: vec4<u32>;\n");
    // What this function emits goes to a buffer of the room it is given, with a counter; the
    // emitters other code in the shader names (functions not run here) discard.
    for w in &decl.writes {
        if let Write::Output {
            port,
            how: Out::Emit,
        } = *w
        {
            let slot = node.slots[port];
            let element = element(&ports[slot]);
            let b = bind(Bind::Emit(slot), &mut binds);
            let c = bind(Bind::Count(slot), &mut binds);
            entry += &format!(
                "@group(0) @binding({b}) var<storage, read_write> sys_emit{port}: array<{element}>;\n\
                 @group(0) @binding({c}) var<storage, read_write> sys_count{port}: atomic<u32>;\n\
                 fn n{n}_emit_{port}(e: {element}) {{\n\
                 \x20   let k = atomicAdd(&sys_count{port}, 1u);\n\
                 \x20   if (k < arrayLength(&sys_emit{port})) {{ sys_emit{port}[k] = e; }}\n\
                 }}\n"
            );
        }
    }
    for &(m, p) in &emit_names {
        let emitted_here = m == n && decl.writes.contains(&Write::Output { port: p, how: Out::Emit });
        if !emitted_here {
            let element = element(&nodes[m].decl.outputs[p]);
            entry += &format!("fn n{m}_emit_{p}(e: {element}) {{}}\n");
        }
    }
    // What this function scatters goes to the grid it is given, in three passes (see the
    // module's documentation); the scatters other code names discard.
    let mut scatter = None;
    for w in &decl.writes {
        if let Write::Output {
            port,
            how: Out::Scatter(Combine::Unique),
        } = *w
        {
            let slot = node.slots[port];
            let element = element(&ports[slot]);
            let out = bind(Bind::Output(slot), &mut binds);
            let words = ports[slot].stored.expect("placement checked").words;
            scatter = Some(Scatter { out, words, nearest: None });
            entry += &format!(
                "@group(0) @binding({out}) var<storage, read_write> sys_grid{port}: array<{element}>;\n\
                 var<private> sys_item: u32;\n\
                 fn n{n}_scatter_{port}(index: u32, distance: f32, e: {element}) {{\n\
                 \x20   if (index < arrayLength(&sys_grid{port})) {{ sys_grid{port}[index] = e; }}\n\
                 }}\n"
            );
        }
        if let Write::Output {
            port,
            how: Out::Scatter(Combine::Nearest),
        } = *w
        {
            let slot = node.slots[port];
            let element = element(&ports[slot]);
            let out = bind(Bind::Output(slot), &mut binds);
            let pass = bind(Bind::System, &mut binds);
            let keys = bind(Bind::System, &mut binds);
            let win = bind(Bind::System, &mut binds);
            let words = ports[slot].stored.expect("placement checked").words;
            scatter = Some(Scatter { out, words, nearest: Some(Nearest { pass, keys, win }) });
            entry += &format!(
                "@group(0) @binding({out}) var<storage, read_write> sys_grid{port}: array<{element}>;\n\
                 @group(0) @binding({pass}) var<storage, read> sys_pass: u32;\n\
                 @group(0) @binding({keys}) var<storage, read_write> sys_keys: array<atomic<u32>>;\n\
                 @group(0) @binding({win}) var<storage, read_write> sys_win: array<atomic<u32>>;\n\
                 var<private> sys_item: u32;\n\
                 fn n{n}_scatter_{port}(index: u32, distance: f32, e: {element}) {{\n\
                 \x20   if (index >= arrayLength(&sys_grid{port})) {{ return; }}\n\
                 \x20   let key = 0xffffffffu - bitcast<u32>(max(distance, 0.0));\n\
                 \x20   if (sys_pass == 0u) {{ atomicMax(&sys_keys[index], key); return; }}\n\
                 \x20   if (atomicLoad(&sys_keys[index]) != key) {{ return; }}\n\
                 \x20   let me = 0xffffffffu - sys_item;\n\
                 \x20   if (sys_pass == 1u) {{ atomicMax(&sys_win[index], me); return; }}\n\
                 \x20   if (atomicLoad(&sys_win[index]) == me) {{ sys_grid{port}[index] = e; }}\n\
                 }}\n"
            );
        }
    }
    for &(m, p) in &scatter_names {
        let here = m == n
            && decl.writes.iter().any(|w| matches!(*w, Write::Output { port, how: Out::Scatter(_) } if port == p));
        if !here {
            let element = element(&nodes[m].decl.outputs[p]);
            entry += &format!("fn n{m}_scatter_{p}(index: u32, distance: f32, e: {element}) {{}}\n");
        }
    }
    if decl.domain == Domain::Once {
        entry += &format!(
            "@compute @workgroup_size(1)\nfn main() {{\n    n{n}_{}();\n}}\n",
            decl.name
        );
        let src = format!("{enable}{PRELUDE}{}\n{code}\n{entry}", decls.concat());
        return Ok((src, binds, boxes, None, None));
    }
    let items = matches!(decl.domain, Domain::Items { .. } | Domain::Grid { .. });
    let raster = items
        && nodes[n].decl.code(API).is_some_and(|c| c.contains(&format!("$self.{}_cover", decl.name)));
    if raster {
        // The covers computed by a compute entry (one call per item, workgroups as below),
        // then one instance of two triangles per item over its cover; each fragment is a call
        // at its pixel. `sys_screen` as below.
        let r = bind(Bind::System, &mut binds);
        let rr = bind(Bind::System, &mut binds);
        let item = if scatter.is_some() { "sys_item = i;\n    " } else { "" };
        let name = decl.name;
        entry += &format!(
            "@group(0) @binding({r}) var<storage, read_write> sys_covers: array<vec4<u32>>;\n\
             @group(0) @binding({rr}) var<storage, read> sys_covered: array<vec4<u32>>;\n\
             @compute @workgroup_size(64)\n\
             fn main(@builtin(global_invocation_id) g: vec3<u32>) {{\n\
             \x20   let i = g.y * sys_screen.y + g.x;\n\
             \x20   if (i >= sys_screen.x) {{ return; }}\n\
             \x20   sys_covers[i] = n{n}_{name}_cover(i, sys_screen.x, sys_screen.zw{args});\n\
             }}\n\
             struct SysCover {{ @builtin(position) pos: vec4<f32>, @location(0) @interpolate(flat) i: u32 }}\n\
             @vertex\n\
             fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> SysCover {{\n\
             \x20   let screen = sys_screen.zw;\n\
             \x20   let r = sys_covered[i];\n\
             \x20   let x = select(r.x, r.z, v == 1u || v == 4u || v == 5u);\n\
             \x20   let y = select(r.y, r.w, v == 2u || v == 3u || v == 5u);\n\
             \x20   var o: SysCover;\n\
             \x20   o.i = i;\n\
             \x20   o.pos = vec4<f32>(2.0 * f32(x) / f32(screen.x) - 1.0, 1.0 - 2.0 * f32(y) / f32(screen.y), 0.0, 1.0);\n\
             \x20   if (r.x >= r.z || r.y >= r.w) {{ o.pos = vec4<f32>(0.0); }}\n\
             \x20   return o;\n\
             }}\n\
             @fragment\n\
             fn fs(c: SysCover) {{\n\
             \x20   let i = c.i;\n\
             \x20   {item}n{n}_{name}_at(i, sys_screen.x, sys_screen.zw{args}, vec2<u32>(c.pos.xy));\n\
             }}\n"
        );
        let src = format!("{enable}{PRELUDE}{}\n{code}\n{entry}", decls.concat());
        return Ok((src, binds, boxes, scatter, Some([r, rr])));
    }
    if items {
        // `sys_screen` holds the number of items, the calls per row of workgroups and the
        // frame size.
        let item = if scatter.is_some() { "sys_item = i;\n    " } else { "" };
        entry += &format!(
            "@compute @workgroup_size(64)\n\
             fn main(@builtin(global_invocation_id) g: vec3<u32>) {{\n\
             \x20   let count = sys_screen.x;\n\
             \x20   let i = g.y * sys_screen.y + g.x;\n\
             \x20   if (i >= count) {{ return; }}\n\
             \x20   {item}n{n}_{}(i, count, sys_screen.zw{args});\n\
             }}\n",
            decl.name
        );
        let src = format!("{enable}{PRELUDE}{}\n{code}\n{entry}", decls.concat());
        return Ok((src, binds, boxes, scatter, None));
    }
    let Write::Output { port, .. } = decl.writes[0] else {
        unreachable!("placement checked")
    };
    let slot = node.slots[port];
    let element = element(&ports[slot]);
    let o = bind(Bind::Output(slot), &mut binds);
    entry += &format!(
        "@group(0) @binding({o}) var<storage, read_write> sys_out: array<{element}>;\n\
         @compute @workgroup_size(8, 8)\n\
         fn main(@builtin(global_invocation_id) g: vec3<u32>) {{\n\
         \x20   let screen = sys_screen.xy;\n\
         \x20   let px = vec2<u32>(g.x, g.y + sys_screen.z);\n\
         \x20   if (px.x >= screen.x || px.y >= sys_screen.w) {{ return; }}\n\
         \x20   let i = px.y * screen.x + px.x;\n\
         \x20   sys_out[g.y * screen.x + g.x] = n{n}_{}(px, screen{args});\n\
         }}\n",
        decl.name
    );
    let src = format!("{enable}{PRELUDE}{}\n{code}\n{entry}", decls.concat());
    Ok((src, binds, boxes, None, None))
}
