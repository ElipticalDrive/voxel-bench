//! WGSL through wgpu, on a GPU (or anything wgpu opens): compute, and the hardware rasteriser
//! for code given in the raster form below. Values are words in storage
//! buffers; a component's code is WGSL text ([`mr_core::Component::code`]); open functions are
//! compiled into their callers; code cannot allocate while it runs.
//!
//! Its device slots are the run's to say, in `MR_GPU`: a list separated by commas, an entry per
//! slot (`gpu`, `gpu2`, `gpu3`, ..), each part of the name of the adapter wanted there, or empty
//! for the best by kind that no slot before took. `MR_GPU=nvidia,intel` gives those two, `MR_GPU=,`
//! the two best, a card named twice serves both slots; not set, there is `gpu` alone, the best.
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
//!   the shader;
//! - `$corners.K`: the same over triangles, their corners the node's `K`-th words (nine floats each:
//!   a triangle's three; one primitive per triangle, its index the triangle's), met by the device
//!   itself: a query proceeds without candidates and its committed intersection is the nearest
//!   strictly within the ray's range (a device may leave out one at either end);
//! - `$len.K`: the number of words in the node's `K`-th words (as `u32`), as the system knows
//!   them: never read a count from a binding's size (`arrayLength`), since a buffer may be
//!   larger than what it holds (an empty value is bound as one element);
//! - `$knob.NAME`: the knob's value: of a knob needing recompilation reaching the node, written in
//!   as its lines are chosen ([`mr_core::chosen`], a whole value without a point); of a knob of
//!   the node's own, as a float literal;
//! - `$type.PORT`: the WGSL type of the element of its input or output `PORT` (by its stored
//!   form), as the value there holds it: for a type stating parts given on demand
//!   ([`mr_core::Parts`]), the type holding the parts that value holds;
//!   The element a type of open functions answers with ([`mr_core::Port::element`]) is named
//!   so too;
//! - `$as.PORT.FROM(value)`: `value`, an element of input or output `FROM`, as the element of
//!   `PORT`: itself where they are one type, else each field of `PORT`'s element taken from
//!   `value`'s of the same name, zero where it has none and the field is of a part either
//!   type states (a part `value` does not hold, at its value of none); any other field it
//!   lacks is an error naming the port and the field;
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
//!   pure and scatter the same values each time. The nearest key per index is kept where the
//!   system asks for it (`Bind::Keys`, `mr_core::nearest_key`), so the grids of
//!   rounds and of shares can be joined. From a function that declares it scatters
//!   there uniquely (each index written by at most one call, once), it writes the value at
//!   once and `distance` is ignored (beside a nearest-wins scatter, in the last of its runs).
//!   From one that declares it scatters as the element's type states, the value lands on the
//!   index's word by this API's code of the type's combine (`extension::COMBINES`), in any
//!   order, `distance` ignored. An element of several words whose type states the combine word
//!   by word lands each word so, each on its own atomic, by the code of the one-word combine
//!   (the word of a number is the element's member of the name its type gives that number).
//!   An ordered combine, an element of several words whose combine is not word by word and an
//!   empty element of other than zero words are refused by name.
//!   A function may scatter into several grids, each combined as it declares; beside a
//!   nearest-wins scatter only other scatters may be written.
//! - `$put.PORT(value)`: puts `value` at the call's own index of output `PORT`, from a function
//!   that declares it writes one value there and that output is not the first it writes so
//!   (the first is the function's return value).
//! - `$any.PORT(k)`: the element at index `k` of what is bound to input `PORT` (read at any
//!   index), its zero value past the end or when the input is not connected; `$count.PORT`:
//!   the number of its elements (0 when not connected).
//! - lines `$if PORT.NAME`, `$else`, `$end`: code with and without the optional function
//!   `NAME` of input `PORT`'s type, the one kept chosen by whether the node bound there offers
//!   it ([`mr_core::chosen_code`]); the other is left out of the shader. Alike, a line `$with
//!   FEATURE` chooses by whether the node is made with a feature, and a line `$holds PORT.PART`
//!   by whether the value on its input or output `PORT` holds the part `PART` of its type
//!   ([`mr_core::chosen`]). Lines `$each LIST` ... `$end` are repeated once per member of the
//!   list input `LIST`, `#` in them the member's number: `$any.LIST.#(k)` reads the member,
//!   `$count.LIST.#` counts it, `v#: $type.LIST.#,` takes it as an argument. Where a node calls
//!   `$PORT.NAME` of an optional function its provider does not offer, the type's default is
//!   compiled in as the provider's (its adapter where the node requires the function).
//!   Where the type gives parts of what a provider's function answers itself
//!   ([`mr_core::Follows`]: parts that follow which the provider does not give), the node calls
//!   the type's code around it, `$self.PORT.given_NAME`, compiled in as the provider's.
//!   A cursor ([`mr_core::Cursor`]) is such a function: its provider names its own type
//!   `$self.PORT.cursor` (a struct; the start is its zero value), a reader holds a
//!   `var at: $PORT.cursor;` and passes `&at` without naming its fields.
//!
//! The entry around a function is made from the facts it states, one rule per fact, so any
//! domain goes with any reads and writes. Its arguments: a function `NAME` over a grid is
//! `fn $self.NAME(px: vec2<u32>, extent: vec2<u32>, ...)`, after its index (column, row) and the
//! grid's width and height one argument per input it reads at its own index (in the order of
//! its reads), each the element of that input's stored form (its zero value when the input is
//! not connected). An items function `NAME` is `fn $self.NAME(i: u32, count: u32, area:
//! vec2<u32>, ...)`: the item's index, the number of items and the width and height of the
//! grid it scatters into first (0 when none), then the inputs read at its own index (the
//! item's element). A once function `NAME` is `fn $self.NAME()`, run
//! by one invocation; it has no index, so it reads its inputs whole (at any index). A function writing one value at its own index returns the element of the
//! first output it writes so (`-> E`), else nothing; whatever else it writes it writes through
//! `$bind`, `$put`, `$emit` and `$scatter`. An items function may
//! instead be given in the raster form, which draws each item on the hardware rasteriser:
//! `fn $self.NAME_cover(i: u32, count: u32, area: vec2<u32>, ...) -> vec4<u32>` gives the
//! indices of the grid it scatters into first (`area` wide and high) the item covers (`x0, y0,
//! x1, y1`, the last two excluded) and
//! `fn $self.NAME_at(i: u32, count: u32, area: vec2<u32>, ..., px: vec2<u32>)` runs once per
//! index covered (`px` its column and row), for every item in parallel (arguments as for `NAME`, then the pixel; it
//! returns nothing). The covers are computed first, then the items drawn over them. A function
//! in this form writes no value at its own index (an item has none or many such calls): the
//! API implements none that does. A function over items or a grid running its calls in bands of
//! `N` (`mr_core::FnDecl::band`, at most 256) has each band run as one workgroup of `N`
//! invocations, each a call with the arguments above, the band's calls consecutive in the
//! domain's order (over a grid, row by row). Its code declares the room a band
//! shares, `var<workgroup> $self.NAME: array<T, N>;`, and waits for the band's other calls with
//! `workgroupBarrier()`. Every call of a band runs to its end, those past the domain's end too
//! (an index at or past `count`, a pixel past the grid's last row), so the entry never returns
//! early; the value a call returns is stored only where it lies in the domain, and the function
//! writes nothing else. It is never in the raster form.
//! An open function has the name and
//! signature its edge type states. Every shader starts with [`PRELUDE`] and the declarations of
//! the types its nodes' ports carry.
mod fold;
mod gpu;
mod paint;
mod shared;
#[cfg(test)]
mod double_on_gpu;
#[cfg(test)]
mod structures;
#[cfg(test)]
mod fold_planted;
#[cfg(test)]
mod naga_patches;
mod owed;
mod places;
pub mod extension;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use gpu::{Binding, Geometry, Gpu, Groups, Held, Instances, Pipeline};
use mr_core::{
    Access, ApiDecl, ApiFacts, Backend, Bind, Buf, Built, Cache, Calls, Combine, Domain, Invalid, Join, Out,
    Plan, Port, Reach, Read, Tie, Use, Write, chosen,
};

/// This API's name, as components name it.
const API: &str = "wgsl";

/// What every shader may use: the core's shared values and the far value ([`crate::FAR`]).
const PRELUDE: &str = concat!(
    "struct Ray { origin: vec3<f32>, dir: vec3<f32> }\nstruct Vec3 { x: f32, y: f32, z: f32 }\nalias Rgb = Vec3;\n",
    "const FAR: f32 = ",
    crate::far!(),
    ";\n",
    "// floor(v) as an integer kept within lo ..= hi (a cell coordinate within a range).\n",
    "fn floor_within(v: f32, lo: i32, hi: i32) -> i32 { return clamp(i32(floor(v)), lo, hi); }\n",
    "// The pixel d away from px in a frame of size screen, clamped to the frame (field::clamped_at).\n",
    "fn clamped_px(px: vec2<u32>, d: vec2<i32>, screen: vec2<u32>) -> vec2<u32> {\n",
    "    return vec2<u32>(clamp(vec2<i32>(px) + d, vec2<i32>(0), vec2<i32>(screen) - vec2<i32>(1)));\n}\n"
);

fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid::new(at, reason)
}

/// The fields of the parts a port's type declares ([`mr_core::Parts`]): those of its type
/// holding every part; none for a port absent or of a type declaring none.
fn part_fields(p: Option<&Port>) -> Vec<&'static str> {
    let Some(parts) = p.and_then(|p| p.parts.as_ref()) else { return vec![] };
    let all = (parts.variant)((1u32 << parts.parts.len()) - 1);
    all.stored.or(all.element).map_or(vec![], |s| s.fields.iter().map(|f| f.name).collect())
}

/// Field `t` of `$as.PORT.FROM`'s result (`ports`: PORT and FROM) taken from `v`, of fields
/// `from`: `v`'s field of the same name, else zero where `t` is of a part a type declares
/// (`declared`: the fields of the parts of both types), else an error naming both.
fn taken(t: &mr_core::Field, from: &[mr_core::Field], declared: &[&str], ports: [&str; 2]) -> Result<String, String> {
    let [port, of] = ports;
    Ok(match t.number {
        _ if from.iter().any(|o| o.name == t.name) => format!("v.{}", t.name),
        _ if !declared.contains(&t.name) => {
            let n = t.name;
            return Err(format!(
                "`$as.{port}.{of}`: `{n}` of port `{port}` is no field of port `{of}` nor of a part their types declare"
            ));
        }
        mr_core::Number::F32 => "0.0".into(),
        mr_core::Number::I32 => "0i".into(),
        mr_core::Number::U32 => "0u".into(),
    })
}

/// The number an element of fields `fields` holds in its word `k`, by the name its type gives
/// it, which is its member's in code.
fn named(fields: &[mr_core::Field], k: usize) -> Option<&'static str> {
    fields.iter().find(|f| f.word == k).map(|f| f.name)
}

/// The WGSL type of a port's stored element (placement checked it has one).
fn element(p: &Port) -> &'static str {
    p.stored.and_then(|s| s.element(API)).expect("placement checked").name
}

struct Wgsl(Arc<Gpu>);

/// A built function: its pipeline and where its scatters' bindings are.
struct Shader {
    pipeline: Pipeline,
    scatters: Vec<Scatter>,
    /// With a nearest-wins scatter: the binding of the pass number, which the back end fills.
    pass: Option<usize>,
    /// Drawn on the rasteriser (the raster form): the bindings of the covers, four words per
    /// item, which the back end fills (written, then read by the vertex stage).
    raster: Option<[usize; 2]>,
    /// The binding of the words counts are read from (`sys_lens`), which the back end fills,
    /// and per word the binding whose elements it counts and their words each.
    lens: Option<(usize, Vec<(usize, usize)>)>,
    /// The calls of its band ([`mr_core::FnDecl::band`]; 1: each alone).
    band: u32,
    /// The bytes of its WGSL source.
    bytes: u64,
    /// Where its pipeline is, open while it is held.
    _gpu: Arc<Gpu>,
}

/// The bindings of a scatter: the output grid (with its element's words) and, with nearest
/// wins, the nearest key (`Bind::Keys`: the system's buffer where it asks for them, else the
/// back end's) and the lowest item per index (the back end's).
#[derive(Clone, Copy)]
struct Scatter {
    out: usize,
    words: usize,
    nearest: Option<[usize; 2]>,
}

fn held(b: &Buf) -> &Held {
    b.downcast_ref().expect("a buffer of this back end")
}

fn buffer(b: &Buf) -> &wgpu::Buffer {
    &held(b).buf
}

impl Backend for Wgsl {
    fn device_name(&self) -> String {
        self.0.name.clone()
    }
    fn offers(&self, plan: &Plan, n: usize, f: usize) -> Result<(), String> {
        let decl = &plan.nodes[n].decl.functions[f];
        let scatters = |c: Option<Combine>| {
            decl.writes.iter().any(|w| match *w {
                Write::Output { how: Out::Scatter(k, _), .. } => c.is_none_or(|c| c == k),
                _ => false,
            })
        };
        // The raster form's calls are per pixel an item covers, and return nothing.
        let one = |w: &Write| matches!(w, Write::Output { how: Out::One, .. });
        if drawn(plan, n, f) && decl.writes.iter().any(one) {
            return Err("no implementation in wgsl: its code is in the raster form, which runs once per pixel an item covers (none or many for an item) and returns nothing, so it cannot write one value at its own index".into());
        }
        // A band is one workgroup, all of whose calls run to its end, those past the domain's
        // too (they wait for each other): of its writes only the value returned is guarded.
        if decl.band > 1 && drawn(plan, n, f) {
            return Err("no implementation in wgsl: its code is in the raster form, which runs once per pixel an item covers, and it runs its calls in bands".into());
        }
        if decl.band > 1 && (decl.writes.len() > 1 || decl.writes.iter().any(|w| !one(w))) {
            return Err("no implementation in wgsl: it runs its calls in bands, whose calls past the end run too, and the API guards only the one value at its own index a band's call returns".into());
        }
        // Nearest wins runs the function three times per call (module doc): it must be pure
        // (that it writes nothing but scatters the declaration check holds, from the facts).
        if scatters(Some(Combine::Nearest)) && !decl.pure {
            return Err("a scatter in wgsl runs its function several times per call, so it must be pure".into());
        }
        // A stated combine lands one word at a time, in any order, on a grid of zero words.
        for w in &decl.writes {
            let Write::Output { port, how: Out::Scatter(Combine::Stated, _) } = *w else { continue };
            let stored = plan.ports[plan.nodes[n].slots[port]].stored.expect("placement checked");
            let c = stored.combine.expect("refused when the node was made: its type states a combine");
            if c.ordered {
                return Err(format!("the combine `{}` is ordered, and wgsl lands values in any order", c.name));
            }
            if stored.words != 1 {
                if !c.each_word {
                    return Err(format!("the combine `{}` is not stated word by word, and wgsl lands one word at a time; this element has {}", c.name, stored.words));
                }
                if let Some(k) = (0..stored.words).find(|&k| named(stored.fields, k).is_none()) {
                    return Err(format!("the combine `{}` lands word by word in wgsl, and the element's type names no number at its word {k}", c.name));
                }
            }
            if c.empty.iter().any(|&w| w != 0) {
                return Err(format!("the combine `{}` has an empty element of other than zero words, and wgsl starts every grid at zero", c.name));
            }
        }
        Ok(())
    }

    fn build(&self, plan: &Plan, n: usize, f: usize) -> Result<(Built, Vec<Bind>), Invalid> {
        let Assembled { src, binds, structures, scatters, pass, raster, lens } = shader(plan, n, f)?;
        let bindings: Vec<Binding> = binds
            .iter()
            .enumerate()
            .map(|(i, b)| {
                if let Some(&(_, geometry)) = structures.iter().find(|s| s.0 == i) {
                    Binding::Structure(geometry)
                } else if matches!(b, Bind::Output(_) | Bind::State(..) | Bind::Emit(_) | Bind::Count(_))
                    || scatters.iter().filter_map(|s| s.nearest).any(|k| k.contains(&i))
                    || raster.is_some_and(|r| i == r[0])
                {
                    Binding::Write
                } else {
                    Binding::Read
                }
            })
            .collect();
        // A capability the code declares and this device lacks: not reachable here.
        if !structures.is_empty() && !self.0.ray_query {
            return Err(Invalid::unreachable(plan.name(n, f), "this device offers no hardware ray queries"));
        }
        let pipeline = if raster.is_some() {
            self.0.render_pipeline(&src, &bindings, plan.fold)
        } else {
            self.0.pipeline_folded(&src, &bindings, plan.fold)
        };
        let pipeline = pipeline.map_err(|e| {
            invalid(plan.name(n, f), format!("its WGSL does not build: {e}\n{src}"))
        })?;
        let bytes = src.len() as u64;
        let band = plan.nodes[n].decl.functions[f].band;
        let shader = Shader { pipeline, scatters, pass, raster, lens, band, bytes, _gpu: self.0.clone() };
        Ok((Box::new(shader), binds))
    }

    fn source(&self, plan: &Plan, n: usize, f: usize) -> Option<String> {
        shader(plan, n, f).ok().map(|a| a.src)
    }

    fn build_note(&self, _: &Built) -> String {
        // Not cached here: knob values baked into shaders would grow a cache with every value
        // flown; drivers keep compiled shaders in caches of their own.
        "shader and pipeline made by wgpu and the driver".into()
    }

    fn build_size(&self, built: &Built) -> Option<u64> {
        built.downcast_ref::<Shader>().map(|s| s.bytes)
    }

    fn bakes_knobs(&self, plan: &Plan, n: usize) -> bool {
        plan.nodes[n].decl.code(API).is_some_and(|c| c.contains("$knob."))
            || plan.nodes[n].decl.outputs.iter().chain(&plan.nodes[n].decl.inputs).any(|p| {
                p.decls(API).iter().any(|c| c.contains("$knob."))
            })
    }

    fn run(&self, built: &Built, binds: &[Option<&Buf>], calls: Calls<'_>, extent: [u32; 2], limit: Option<Duration>) {
        self.0.call(limit, || self.submit(built, binds, calls, extent));
    }

    fn upload(&self, words: &[u32]) -> Buf {
        Arc::new(Held::new(&self.0, self.0.upload(words), words.len()))
    }
    fn write(&self, buf: &Buf, at: usize, words: &[u32]) -> bool {
        self.0.write(buffer(buf), at, words);
        true
    }
    fn alloc(&self, words: usize) -> Buf {
        Arc::new(Held::new(&self.0, self.0.output(words), words))
    }
    fn copy(&self, buf: &Buf, words: usize, into: Option<Buf>) -> Buf {
        let to = into.unwrap_or_else(|| self.alloc(words));
        self.0.copy(buffer(buf), buffer(&to), words);
        held(&to).set_words(words);
        to
    }
    fn share(&self, buf: &Buf, words: usize, into: Option<Buf>) -> Result<(Buf, String), String> {
        shared::share(&self.0, buffer(buf), words, into)
    }
    fn open_shared(&self, shared: &mr_core::compile::Shared) -> Result<Buf, String> {
        Ok(Arc::new(Held::opened(&self.0, shared)?))
    }
    fn joins(&self) -> bool {
        true
    }
    fn join(&self, join: Join<'_>, words: usize) {
        match join {
            Join::Append { from, into, at, count } => self.0.copy_at(buffer(from), buffer(into), at * words, count * words),
            Join::Unique { from, into, count } => self.0.join(buffer(from), buffer(into), None, count, words),
            Join::Nearest { from, keys, into, best, count } => {
                self.0.join(buffer(from), buffer(into), Some([buffer(keys), buffer(best)]), count, words)
            }
            Join::Stated { from, into, count, combine } => self.0.join_stated(buffer(from), buffer(into), count, words, combine),
        }
    }
    fn read(&self, bufs: &[(&Buf, usize)], into: &mut [Vec<u32>]) {
        let bufs: Vec<(&Held, usize)> = bufs.iter().map(|(b, w)| (held(b), *w)).collect();
        self.0.read(&bufs, into)
    }
}

impl Wgsl {
    /// Submits a call ([`Backend::run`]); the last it submitted.
    fn submit(&self, built: &Built, binds: &[Option<&Buf>], calls: Calls<'_>, extent: [u32; 2]) -> wgpu::SubmissionIndex {
        let shader: &Shader = built.downcast_ref().expect("built by this back end");
        // The calls per workgroup over items or a grid.
        let group = grouped(shader.band);
        let (sys, run_groups) = match calls {
            // The count stays on the device: it turns into the system words and workgroups
            // there, with no wait.
            Calls::Counted(count, room) => {
                let (sys, groups) = self.0.counted(buffer(count), room, extent, group);
                (sys, Err(groups))
            }
            Calls::Items(count) => {
                // Workgroups of `group` calls in rows of at most 65535 groups; the system words
                // hold the number of items, the calls per row and the grid it knows. No items:
                // no groups.
                let [gx, gy] = rows_of(count, group);
                (self.0.upload(&[count as u32, gx * group, extent[0], extent[1]]), Ok([gx, gy]))
            }
            Calls::Once => (self.0.upload(&[1, 1, extent[0], extent[1]]), Ok([1, 1])),
            // The grid's width and height: tiles of 8 by 8, or runs of 64 along a single row; in
            // bands, its cells in order, `group` per workgroup.
            Calls::Grid { extent: [w, h], cells: None } => {
                let groups = if shader.band > 1 {
                    rows_of(w as usize * h as usize, group)
                } else if h > 1 {
                    [w.div_ceil(8), h.div_ceil(8)]
                } else {
                    [w.div_ceil(64), h]
                };
                (self.0.upload(&[w, h, 0, 0]), Ok(groups))
            }
            // Of a node split: the cells of its share in order, 64 per workgroup, found by the
            // table of its runs (`SysShare`, never empty): the cells of the share before each,
            // and its first cell.
            Calls::Grid { extent: [w, h], cells: Some(cells) } => {
                let mut table = vec![w, h, cells.len() as u32, cells.runs().len() as u32];
                let mut before = 0;
                for run in cells.runs() {
                    table.extend([before, run.start]);
                    before += run.len() as u32;
                }
                if cells.is_empty() {
                    table.extend([0; 2]);
                }
                (self.0.upload(&table), Ok(rows_of(cells.len(), group)))
            }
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
        // The words each bound buffer holds, and the counts the code reads made of them.
        let words: Vec<Option<usize>> = binds.iter().map(|b| b.map(|b| held(b).words())).collect();
        let lens = shader.lens.as_ref().map(|(_, of)| {
            let counts: Vec<u32> = of.iter().map(|&(b, each)| (words[b].unwrap_or(0) / each) as u32).collect();
            self.0.upload(&counts)
        });
        let words = &words;
        let go = |refs: Vec<&wgpu::Buffer>| {
            let (Some(n), Some([w, r]), Some(spare)) = (&instances, shader.raster, &spare) else {
                return self.0.dispatch(&shader.pipeline, &refs, words, groups(&run_groups));
            };
            let with = |k: usize| {
                let mut refs = refs.clone();
                refs[k] = spare;
                refs
            };
            if !covers_done.replace(true) {
                self.0.dispatch(&shader.pipeline, &with(r), words, groups(&run_groups));
            }
            let size = extent;
            match n {
                Ok(n) => self.0.draw(&shader.pipeline, &with(w), words, Instances::Fixed(*n), size),
                Err(args) => self.0.draw(&shader.pipeline, &with(w), words, Instances::Indirect(args), size),
            }
        };
        let sys_or = |i: usize| match (&covers, &lens) {
            (Some(c), _) if shader.raster.is_some_and(|r| r.contains(&i)) => c,
            (_, Some(l)) if shader.lens.as_ref().is_some_and(|(at, _)| *at == i) => l,
            _ => &sys,
        };
        if shader.scatters.is_empty() {
            return go(binds.iter().enumerate().map(|(i, b)| b.map_or(sys_or(i), buffer)).collect());
        }
        // Scatters: every grid emptied, then, all unique, one pass, or, with nearest wins,
        // three passes (nearest distance, lowest item among the nearest, write) over fresh,
        // zeroed words of each nearest grid's size.
        let mut fresh: Vec<(usize, wgpu::Buffer)> = vec![];
        for s in &shader.scatters {
            let out = buffer(binds[s.out].expect("the grid is bound"));
            self.0.clear(out);
            if let Some(k) = s.nearest {
                let len = held(binds[s.out].expect("the grid is bound")).words() / s.words;
                // Keys the system asks for are its own buffer, emptied here.
                for k in k {
                    match binds[k] {
                        Some(b) => self.0.clear(buffer(b)),
                        None => fresh.push((k, self.0.output(len))),
                    }
                }
            }
        }
        let Some(pass) = shader.pass else {
            return go(binds.iter().enumerate().map(|(i, b)| b.map_or(sys_or(i), buffer)).collect());
        };
        let passes = [0, 1, 2].map(|p| {
            let pass_buf = self.0.upload(&[p]);
            let refs: Vec<&wgpu::Buffer> = binds
                .iter()
                .enumerate()
                .map(|(i, b)| match b {
                    Some(b) => buffer(b),
                    None if i == pass => &pass_buf,
                    None => fresh.iter().find(|f| f.0 == i).map_or(sys_or(i), |f| &f.1),
                })
                .collect();
            go(refs)
        });
        let [.., last] = passes;
        last
    }
}

/// The name programs know this API by, its directory's.
#[cfg(test)]
const NAME: &str = "wgsl";

/// How it makes pictures on a window's device ([`crate::paint`]).
pub fn painting() -> crate::paint::Painting {
    paint::PAINTING
}

pub fn api() -> ApiDecl {
    ApiDecl {
        facts: ApiFacts {
            native: false,
            shader: true,
            allocates: false,
            fuses: true,
            // Invocations race for an index: of values at the same distance any may win.
            ties: &[Tie { combine: Combine::Nearest, case: "tie", mode: "any" }],
            // Nearest wins runs in three passes (module doc).
            repeats: &[Combine::Nearest],
            // A band is one workgroup, of at most the invocations every device offers.
            band: 256,
        },
        reaches: || gpu::slots().iter().map(|s| Reach { device: s.name, host: false }).collect(),
        open: mr_core::opener(|slot| Ok(Box::new(Wgsl(Gpu::get(slot)?)))),
        cache: Cache::None("the GPU driver caches compiled code"),
        forms: extension::FORMS,
        combines: extension::COMBINES,
    }
}

/// The calls per workgroup of a function over items or a grid running its calls in bands of
/// `band`: the band, or 64 where each call runs alone.
fn grouped(band: u32) -> u32 {
    if band > 1 { band } else { 64 }
}

/// The workgroups of `group` calls running `calls` calls in order, in rows of at most 65535
/// groups (one group for none).
fn rows_of(calls: usize, group: u32) -> [u32; 2] {
    let gx = calls.div_ceil(group as usize).clamp(1, 65535) as u32;
    [gx, calls.div_ceil(group as usize * gx as usize) as u32]
}

/// Whether the code of function `f` of node `n` is in the raster form.
fn drawn(plan: &Plan, n: usize, f: usize) -> bool {
    let node = &plan.nodes[n].decl;
    let decl = &node.functions[f];
    matches!(decl.domain, Domain::Items { .. })
        && node.code(API).is_some_and(|c| c.contains(&format!("$self.{}_cover", decl.name)))
}

/// The code of `e`, a value node `n` writes to its output `port`, in the form of the port's
/// type where it states one ([`mr_core::Element::FORM`]): a call of the form's function, its
/// knobs reaching `n` baked, the function added to `entry` once per node and port.
fn formed(plan: &Plan, n: usize, port: usize, e: &str, entry: &mut String) -> String {
    let Some(form) = plan.nodes[n].decl.outputs[port].stored.and_then(|s| s.form) else { return e.to_string() };
    let name = format!("n{n}_form_{port}");
    if !entry.contains(&format!("fn {name}(")) {
        let Some(mr_core::FormCode::Text(text)) = form.in_api(extension::FORMS) else {
            unreachable!("refused when the node was made: no code of `{}`'s form", form.name)
        };
        *entry += &form.code(text, &form.values(&plan.nodes[n].knobs), &name);
    }
    format!("{name}({e})")
}

/// The arguments, after the index and extent or the item, count and area, of a call of function
/// `f` of node `n` at index `i`: per input it reads at its own index, the stored element bound
/// as `sys_sK` (K its binding) and read through `sys_ownK(i)` (its zero value past the
/// elements it holds: a value of another grid), its zero value if not connected, or, for a
/// fused read, a call
/// of the writer at the same index, whose own reads are made the same way. Writers called are
/// pushed to `todo`, to have their code included.
fn own_reads(
    plan: &Plan,
    n: usize,
    f: usize,
    todo: &mut Vec<usize>,
    binds: &mut Vec<Bind>,
    entry: &mut String,
    lens: &mut Vec<(usize, usize)>,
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
            let inner = own_reads(plan, p, g, todo, binds, entry, lens);
            // Over the same grid as its reader: called with the same index; fused, written in
            // the form of its type as unfused.
            let call = format!("n{p}_{}(px, extent{inner})", plan.nodes[p].decl.functions[g].name);
            let port = plan.nodes[p].slots.iter().position(|&s| s == slot).expect("the writer's slot");
            args += &format!(", {}", formed(plan, p, port, &call, entry));
            continue;
        }
        let words = node.decl.inputs[input].stored.expect("placement checked").words;
        let b = binds.iter().position(|x| *x == Bind::Input(slot)).unwrap_or_else(|| {
            binds.push(Bind::Input(slot));
            let b = binds.len() - 1;
            let l = len_of(lens, b, words);
            *entry += &format!(
                "@group(0) @binding({b}) var<storage, read> sys_s{b}: array<{element}>;\n\
                 fn sys_own{b}(k: u32) -> {element} {{\n\
                 \x20   if (k < sys_lens[{l}]) {{ return sys_s{b}[k]; }}\n\
                 \x20   return {element}();\n\
                 }}\n"
            );
            b
        });
        args += &format!(", sys_own{b}(i)");
    }
    args
}

/// The parameters (inside the parentheses) and the return type (` -> T`, or nothing) of
/// function `name` as `code` defines it.
fn signature(code: &str, name: &str) -> Option<(String, String)> {
    let at = code.find(&format!("fn {name}("))? + name.len() + 4;
    let rest = &code[at..];
    let (mut depth, mut close) = (1, None);
    for (i, c) in rest.char_indices() {
        depth += match c {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        if depth == 0 {
            close = Some(i);
            break;
        }
    }
    let close = close?;
    let ret = rest[close + 1..].split('{').next()?.trim_end();
    Some((rest[..close].to_string(), if ret.is_empty() { String::new() } else { format!(" {}", ret.trim_start()) }))
}

/// The names of `params` (`a: T, b: U`), in order.
fn arguments(params: &str) -> Vec<String> {
    let (mut names, mut depth, mut start) = (vec![], 0, 0);
    for (i, c) in params.char_indices().chain([(params.len(), ',')]) {
        match c {
            '<' | '(' => depth += 1,
            '>' | ')' => depth -= 1,
            ',' if depth == 0 => {
                let part = &params[start..i];
                if let Some(name) = part.split(':').next().map(str::trim).filter(|n| !n.is_empty()) {
                    names.push(name.to_string());
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    names
}

/// A shader's source, its bindings, which of them are structures and over what, where its
/// scatters' are, the nearest-wins pass number's, if drawn its covers' two, and the counts
/// it reads ([`Shader::lens`]).
struct Assembled {
    src: String,
    binds: Vec<Bind>,
    structures: Vec<(usize, Geometry)>,
    scatters: Vec<Scatter>,
    pass: Option<usize>,
    raster: Option<[usize; 2]>,
    lens: Option<(usize, Vec<(usize, usize)>)>,
}

/// The index in `sys_lens` of the count of binding `b`'s elements of `words` words each.
fn len_of(lens: &mut Vec<(usize, usize)>, b: usize, words: usize) -> usize {
    lens.iter().position(|&x| x == (b, words)).unwrap_or_else(|| {
        lens.push((b, words));
        lens.len() - 1
    })
}

/// The names among `ports` that are members' (`PORT.PART`, [`mr_core::Parts::members`]): one
/// word each in WGSL source.
fn dotted<'a>(ports: impl IntoIterator<Item = &'a mr_core::Port>) -> Vec<&'static str> {
    ports.into_iter().map(|p| p.name).filter(|n| n.contains('.')).collect()
}

/// A port's name as part of a WGSL name: a member's dots (`PORT.PART`) as `__`.
fn ident(port: &str) -> String {
    port.replace('.', "__")
}

/// The type's code in place of each optional function called whose provider does not offer
/// it (`lacking`: provider, output, name, whether the caller requires it): its adapter where
/// a caller requires it, else its default, compiled in as the provider's.
fn stand_ins(plan: &Plan, lacking: &[(usize, usize, &str, bool)]) -> Result<String, Invalid> {
    let mut code = String::new();
    let mut done = HashSet::new();
    for &(p, out, name, _) in lacking {
        if !done.insert((p, out, name)) {
            continue;
        }
        let port = &plan.nodes[p].decl.outputs[out];
        let f = port.type_fn_named(name).expect("recorded as the type's");
        let required = lacking.iter().any(|&(q, o, n, r)| (q, o, n) == (p, out, name) && r);
        let (what, given) = if required { ("adapter", f.adapter) } else { ("default", f.default) };
        let text = given.iter().find(|(a, _)| *a == API).map(|(_, t)| *t).ok_or_else(|| {
            invalid(&plan.nodes[p].id, format!("its output `{}` does not offer `{name}`, and its type has no {what} for it in WGSL", port.name))
        })?;
        let text = text.replace("$self.PORT.", &format!("$self.{}.", port.name));
        let text = gpu::rewrite(&text, &dotted([port]), |head, n, sub| match (head, sub) {
            ("self", Some(sub)) => Ok((format!("n{p}_{}__{sub}", ident(n)), true)),
            _ => Err(format!("`${head}.{n}`: a type's {what} calls only the type's functions (`$self.PORT.NAME`)")),
        })
        .map_err(|e| invalid(&plan.nodes[p].id, format!("its type's {what} of `{name}`: {e}")))?;
        code += &text;
        code.push('\n');
    }
    Ok(code)
}

/// The type's code around each function called whose provider's type gives parts of it itself
/// (`followed`: provider, output; [`mr_core::Follows`]): `$self.PORT.given_NAME`, its lines
/// `$holds PORT.PART` kept where the part is one the type gives there, compiled in as the
/// provider's.
fn givers(plan: &Plan, followed: &[(usize, usize)]) -> Result<String, Invalid> {
    let mut code = String::new();
    for &(p, out) in followed {
        let node = &plan.nodes[p];
        let port = &node.decl.outputs[out];
        let (Some(follows), Some(parts)) = (port.follows, &port.parts) else { continue };
        let bits = node.knobs.given_out(out, port);
        let text = follows.code.iter().find(|(a, _)| *a == API).map(|(_, t)| *t).expect("recorded as stated");
        let given = |_: &str, part: &str| parts.bits([part]) & bits != 0;
        let text = chosen(text, |_, _| false, |_| true, given, |_| vec![], |_| None).map_err(|e| invalid(&node.id, format!("its type's code giving parts: {e}")))?;
        let text = text.replace("$self.PORT.", &format!("$self.{}.", port.name)).replace("$type.PORT", &format!("$type.{}", port.name));
        let element = port.stored.or(port.element).and_then(|s| s.element(API)).map(|t| t.name);
        let text = gpu::rewrite(&text, &dotted([port]), |head, n, sub| match (head, sub) {
            ("self", Some(sub)) => Ok((format!("n{p}_{}__{sub}", ident(n)), true)),
            ("type", None) => element.map(|t| (t.to_string(), false)).ok_or(format!("`$type.{n}`: no element in WGSL")),
            _ => Err(format!("`${head}.{n}`: a type's code giving parts names only the type's functions and element")),
        })
        .map_err(|e| invalid(&node.id, format!("its type's code giving parts: {e}")))?;
        code += &text;
        code.push('\n');
    }
    Ok(code)
}

/// The WGSL of function `f` of node `n`: its node's code and every open function it calls,
/// compiled in, around a generated entry over its domain. The entry is made from the
/// function's facts, one rule per fact: its domain gives the calls and their own index, each
/// read its argument or helper, each write its binding and what code calls to make it.
fn shader(plan: &Plan, n: usize, f: usize) -> Result<Assembled, Invalid> {
    let (nodes, writer, ports) = (&plan.nodes, &plan.writer, &plan.ports);
    let mut binds = vec![];
    // The bindings that are acceleration structures (`$boxes.K`, `$corners.K`).
    let mut structures: Vec<(usize, Geometry)> = vec![];
    let mut decls: Vec<&str> = vec![];
    let mut code = String::new();
    let mut entry = String::new();
    // The arguments of the entry's call: each input read at its own index, bound stored or,
    // where the read is fused, computed in place by its writer's code (included below).
    let mut todo = vec![n];
    let decl = &nodes[n].decl.functions[f];
    // The counts code reads: (binding, words per element), each a word of `sys_lens`.
    let mut lens: Vec<(usize, usize)> = vec![];
    let args = own_reads(plan, n, f, &mut todo, &mut binds, &mut entry, &mut lens);
    let mut included = HashSet::new();
    // Every (node, output) whose `$emit.PORT` some included code names.
    let mut emit_names: Vec<(usize, usize)> = vec![];
    // Every (node, output) whose `$scatter.PORT` some included code names.
    let mut scatter_names: Vec<(usize, usize)> = vec![];
    // Every (node, output) whose `$put.PORT` some included code names.
    let mut put_names: Vec<(usize, usize)> = vec![];
    // Every (node, input) whose `$any.PORT` or `$count.PORT` some included code names.
    let mut any_names: Vec<(usize, usize)> = vec![];
    // Every optional function some included code calls whose provider does not offer it:
    // (provider, output, name, whether the caller requires it).
    let mut lacking: Vec<(usize, usize, &str, bool)> = vec![];
    // Every function called through a slot holding its type's empty value in some frames:
    // (slot, function name, the writer's function, the empty value's).
    let mut picks: Vec<(usize, String, String, String)> = vec![];
    // Every function some included code calls whose provider's type gives parts of it itself
    // ([`mr_core::Follows`]): (provider, output).
    let mut followed: Vec<(usize, usize)> = vec![];
    // The functions `$as.PORT.FROM` names, each once.
    let mut converters: Vec<String> = vec![];
    while let Some(m) = todo.pop() {
        if !included.insert(m) {
            continue;
        }
        let node = &nodes[m];
        // A port existing only with a feature the node is made without brings nothing.
        let ports = node.decl.inputs.iter().chain(&node.decl.outputs);
        for p in ports.filter(|p| p.exists(|f| node.knobs.with(f))) {
            for d in p.decls(API) {
                if !decls.contains(&d) {
                    decls.push(d);
                }
            }
        }
        let src = node.decl.code(API).expect("placement checked");
        let offered = |port: &str, name: &str| {
            node.decl.inputs.iter().position(|p| p.name == port).is_some_and(|i| node.knobs.offered(i, name))
        };
        let holds = |port: &str, part: &str| match node.decl.inputs.iter().position(|p| p.name == port) {
            Some(i) => node.knobs.input_holds(i, part),
            None => node.decl.outputs.iter().position(|p| p.name == port).is_some_and(|o| node.knobs.output_holds(o, part)),
        };
        let src = chosen(src, offered, |f| node.knobs.with(f), holds, |l| mr_core::lists::numbers(&node.decl.inputs, l), |k| node.knobs.recompiled(k)).map_err(|e| invalid(&node.id, format!("its WGSL: {e}")))?;
        if let Some(why) = node.knobs.undeclared(&node.decl) {
            return Err(invalid(&node.id, why));
        }
        // The element of port `name` in WGSL (its stored form's, or that its open functions
        // answer with), and its fields.
        let port = |name: &str| node.decl.inputs.iter().chain(&node.decl.outputs).find(|p| p.name == name);
        let element = |name: &str| {
            let p = port(name)?;
            let s = p.stored.or(p.element)?;
            Some((s.element(API)?, s.fields))
        };
        let text = gpu::rewrite(&src, &dotted(node.decl.inputs.iter().chain(&node.decl.outputs)), |head, name, sub| match head {
            // An open output's function: `$self.PORT.NAME`.
            "self" => Ok(match sub {
                Some(sub) if node.decl.functions.iter().flat_map(|f| &f.writes).any(|w| {
                    matches!(*w, Write::Output { port, how: Out::Callable } if node.decl.outputs[port].name == name)
                }) => {
                    (format!("n{m}_{}__{sub}", ident(name)), true)
                }
                _ => (format!("n{m}_{}", ident(name)), false),
            }),
            "bind" => {
                let k: usize = name
                    .parse()
                    .map_err(|_| format!("`$bind.{name}` is not a number"))?;
                let b = Bind::State(m, k);
                let i = (0..binds.len()).find(|&i| binds[i] == b && structures.iter().all(|s| s.0 != i)).unwrap_or_else(|| {
                    binds.push(b);
                    binds.len() - 1
                });
                Ok((i.to_string(), false))
            }
            "len" => {
                let k: usize = name
                    .parse()
                    .map_err(|_| format!("`$len.{name}` is not a number"))?;
                let b = Bind::State(m, k);
                let i = (0..binds.len()).find(|&i| binds[i] == b && structures.iter().all(|s| s.0 != i)).unwrap_or_else(|| {
                    binds.push(b);
                    binds.len() - 1
                });
                Ok((format!("sys_lens[{}]", len_of(&mut lens, i, 1)), false))
            }
            "boxes" | "corners" => {
                let k: usize = name
                    .parse()
                    .map_err(|_| format!("`${head}.{name}` is not a number"))?;
                let of = if head == "boxes" { Geometry::Boxes } else { Geometry::Triangles };
                let b = Bind::State(m, k);
                let i = match structures.iter().find(|&&(i, g)| binds[i] == b && g == of) {
                    Some(&(i, _)) => i,
                    None => {
                        binds.push(b);
                        structures.push((binds.len() - 1, of));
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
            "type" => element(name)
                .map(|(t, _)| (t.name.to_string(), false))
                .ok_or(format!("`$type.{name}`: no port `{name}` with a stored form in WGSL")),
            "as" => {
                let sub = sub.ok_or(format!("`$as.{name}` is not `$as.PORT.FROM`"))?;
                let no = |p: &str| format!("`$as.{name}.{sub}`: no port `{p}` with a stored form in WGSL");
                let ((to, into), (from, out)) = (element(name).ok_or_else(|| no(name))?, element(sub).ok_or_else(|| no(sub))?);
                if to.name == from.name {
                    return Ok((String::new(), true));
                }
                let f = format!("{}_of_{}", to.name, from.name);
                // A field `value` lacks is zero where it is of a part either type declares (not
                // held: its value of none); any other is a mistake.
                let declared: Vec<_> = [name, sub].into_iter().flat_map(|p| part_fields(port(p))).collect();
                let take = into.iter().map(|t| taken(t, out, &declared, [name, sub]));
                let take = take.collect::<Result<Vec<_>, _>>()?.join(", ");
                let made = format!("fn {f}(v: {}) -> {} {{\n    return {}({take});\n}}\n", from.name, to.name, to.name);
                if !converters.contains(&made) {
                    converters.push(made);
                }
                Ok((f, true))
            }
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
            "put" => {
                let p = node
                    .decl
                    .outputs
                    .iter()
                    .position(|p| p.name == name)
                    .ok_or(format!("`$put.{name}`: no output `{name}`"))?;
                if node.decl.outputs[p].stored.and_then(|s| s.element(API)).is_none() {
                    return Err(format!("`$put.{name}`: its type has no stored form on the GPU"));
                }
                if !put_names.contains(&(m, p)) {
                    put_names.push((m, p));
                }
                Ok((format!("n{m}_put_{p}"), false))
            }
            "any" | "count" => {
                let i = node
                    .decl
                    .inputs
                    .iter()
                    .position(|p| p.name == name)
                    .ok_or(format!("`${head}.{name}`: no input `{name}`"))?;
                let i = stood(&node.knobs, i);
                if node.decl.inputs[i].stored.and_then(|s| s.element(API)).is_none() {
                    return Err(format!("`${head}.{name}`: its type has no stored form on the GPU"));
                }
                if !any_names.contains(&(m, i)) {
                    any_names.push((m, i));
                }
                Ok((if head == "any" { format!("n{m}_any_{i}") } else { format!("n{m}_count_{i}()") }, false))
            }
            port => {
                let i = node
                    .decl
                    .inputs
                    .iter()
                    .position(|p| p.name == port)
                    .ok_or(format!("`${port}` is no input"))?;
                let i = stood(&node.knobs, i);
                let slot = node.bound[i].ok_or(format!(
                    "calls `${port}.{name}`, and input `{port}` is not connected (test `$bound.{port}`)"
                ))?;
                let (p, _) = writer[&slot];
                todo.push(p);
                let out = nodes[p].slots.iter().position(|&s| s == slot).expect("its writer's slot");
                let given = &nodes[p].decl.outputs[out];
                let mut lacks = |q: usize, o: usize| {
                    let given = &nodes[q].decl.outputs[o];
                    if let Some(f) = given.type_fn_named(name)
                        && !given.offers.contains(&f.name)
                    {
                        let requires = node.decl.inputs[i].uses.contains(&(f.name, Use::Requires));
                        lacking.push((q, o, f.name, requires));
                    }
                };
                lacks(p, out);
                // Where its type gives parts of it itself, its type's code around it is called.
                let around = given.follows.is_some_and(|f| f.code.iter().any(|(a, t)| *a == API && t.contains(&format!("fn $self.PORT.given_{name}("))));
                let called = match around && nodes[p].knobs.given_out(out, given) != 0 {
                    true => {
                        if !followed.iter().any(|x| x.0 == p && x.1 == out) {
                            followed.push((p, out));
                        }
                        format!("n{p}_{}__given_{name}", ident(given.name))
                    }
                    false => format!("n{p}_{}__{name}", ident(given.name)),
                };
                let Some(&z) = plan.empty.get(&slot) else {
                    return Ok((called, false));
                };
                // The writer's function or the empty value's, as the frame says.
                todo.push(z);
                lacks(z, 0);
                if !picks.iter().any(|x| x.0 == slot && x.1 == name) {
                    picks.push((slot, name.to_string(), called, format!("n{z}_value__{name}")));
                }
                Ok((format!("sys_pick{slot}_{name}"), false))
            }
        })
        .map_err(|e| invalid(&node.id, format!("its WGSL: {e}")))?;
        code.push_str(&text);
        code.push('\n');
    }
    code += &stand_ins(plan, &lacking)?;
    code += &givers(plan, &followed)?;
    // Ray queries are an extension of WGSL.
    let enable = if structures.is_empty() { "" } else { "enable wgpu_ray_query;\n" };
    let node = &nodes[n];
    let bind = |b: Bind, binds: &mut Vec<Bind>| {
        binds.push(b);
        binds.len() - 1
    };
    // A function called through a slot that may hold the empty value: the signature the
    // empty value's code gives it, calling that or the writer's as a bound word says.
    for (slot, name, called, empty) in &picks {
        let (params, ret) = signature(&code, empty)
            .ok_or_else(|| invalid(&nodes[n].id, format!("its WGSL: the empty value's code defines no `{name}`")))?;
        let b = match binds.iter().position(|x| *x == Bind::Empty(*slot)) {
            Some(b) => b,
            None => {
                let b = bind(Bind::Empty(*slot), &mut binds);
                entry += &format!("@group(0) @binding({b}) var<storage, read> sys_empty{b}: u32;\n");
                b
            }
        };
        let args = arguments(&params).join(", ");
        let (give, end) = if ret.is_empty() { ("", " return;") } else { ("return ", "") };
        entry += &format!(
            "fn sys_pick{slot}_{name}({params}){ret} {{\n\
             \x20   if (sys_empty{b} != 0u) {{ {give}{empty}({args});{end} }}\n\
             \x20   {give}{called}({args});\n\
             }}\n"
        );
    }
    let s = bind(Bind::System, &mut binds);
    let (share, grid) = match node.split && matches!(decl.domain, Domain::Grid(_)) {
        true => ("struct SysShare { extent: vec2<u32>, cells: u32, count: u32, runs: array<vec2<u32>> }\n", "SysShare"),
        false => ("", "vec4<u32>"),
    };
    // The call's item (for nearest wins) and where its own index's values go.
    entry += &format!(
        "{share}@group(0) @binding({s}) var<storage, read> sys_grid: {grid};\n\
         var<private> sys_item: u32;\n\
         var<private> sys_at: u32;\n"
    );
    // An input read at any index: its stored elements bound and their number, read through
    // `n{m}_any_{i}(k)` (the zero value past the end) and `n{m}_count_{i}()`; not connected,
    // no elements.
    for &(m, i) in &any_names {
        let element = element(&nodes[m].decl.inputs[i]);
        let Some(slot) = nodes[m].bound[i] else {
            entry += &format!(
                "fn n{m}_count_{i}() -> u32 {{ return 0u; }}\n\
                 fn n{m}_any_{i}(k: u32) -> {element} {{ return {element}(); }}\n"
            );
            continue;
        };
        let b = binds.iter().position(|x| *x == Bind::Input(slot)).unwrap_or_else(|| {
            let b = bind(Bind::Input(slot), &mut binds);
            entry += &format!("@group(0) @binding({b}) var<storage, read> sys_s{b}: array<{element}>;\n");
            b
        });
        let l = binds.iter().position(|x| *x == Bind::Length(slot)).unwrap_or_else(|| {
            let l = bind(Bind::Length(slot), &mut binds);
            entry += &format!("@group(0) @binding({l}) var<storage, read> sys_len{l}: u32;\n");
            l
        });
        let room = len_of(&mut lens, b, nodes[m].decl.inputs[i].stored.expect("placement checked").words);
        entry += &format!(
            "fn n{m}_count_{i}() -> u32 {{ return min(sys_len{l}, sys_lens[{room}]); }}\n\
             fn n{m}_any_{i}(k: u32) -> {element} {{\n\
             \x20   if (k < n{m}_count_{i}()) {{ return sys_s{b}[k]; }}\n\
             \x20   return {element}();\n\
             }}\n"
        );
    }
    // One value at its own index: each output bound, one element per call; the first returned
    // by the function, each further one put by `$put.PORT`. One nothing reads has no buffer: its
    // value returned is dropped, its put discards, as the puts other code names do.
    let ones: Vec<usize> = decl
        .writes
        .iter()
        .filter_map(|w| match w.output() {
            // A port of members is given no value: its members are.
            Some((port, Out::One)) if !node.decl.outputs[port].has_members() => Some(port),
            _ => None,
        })
        .collect();
    let mut returned = None;
    let mut put_here = vec![];
    for (k, &port) in ones.iter().enumerate().filter(|o| decl.writes_output(*o.1)) {
        let slot = node.slots[port];
        let element = element(&ports[slot]);
        let o = bind(Bind::Output(slot), &mut binds);
        entry += &format!("@group(0) @binding({o}) var<storage, read_write> sys_out{port}: array<{element}>;\n");
        if k == 0 {
            returned = Some(port);
        } else {
            let e = formed(plan, n, port, "e", &mut entry);
            entry += &format!("fn n{n}_put_{port}(e: {element}) {{ sys_out{port}[sys_at] = {e}; }}\n");
            put_here.push((n, port));
        }
    }
    for &(m, p) in &put_names {
        if !put_here.contains(&(m, p)) {
            let element = element(&nodes[m].decl.outputs[p]);
            entry += &format!("fn n{m}_put_{p}(e: {element}) {{}}\n");
        }
    }
    // What this function emits goes to a buffer of the room it is given, with a counter; the
    // emitters other code in the shader names (functions not run here), and those nothing reads,
    // discard.
    for w in &decl.writes {
        if let Write::Output { port, how } = *w
            && how.emits()
        {
            let slot = node.slots[port];
            let element = element(&ports[slot]);
            let b = bind(Bind::Emit(slot), &mut binds);
            let c = bind(Bind::Count(slot), &mut binds);
            let room = len_of(&mut lens, b, ports[slot].stored.expect("placement checked").words);
            let e = formed(plan, n, port, "e", &mut entry);
            entry += &format!(
                "@group(0) @binding({b}) var<storage, read_write> sys_emit{port}: array<{element}>;\n\
                 @group(0) @binding({c}) var<storage, read_write> sys_count{port}: atomic<u32>;\n\
                 fn n{n}_emit_{port}(e: {element}) {{\n\
                 \x20   let k = atomicAdd(&sys_count{port}, 1u);\n\
                 \x20   if (k < sys_lens[{room}]) {{ sys_emit{port}[k] = {e}; }}\n\
                 }}\n"
            );
        }
    }
    for &(m, p) in &emit_names {
        let emitted_here = m == n && decl.writes.iter().any(|w| matches!(*w, Write::Output { port, how } if port == p && how.emits()));
        if !emitted_here {
            let element = element(&nodes[m].decl.outputs[p]);
            entry += &format!("fn n{m}_emit_{p}(e: {element}) {{}}\n");
        }
    }
    // What this function scatters goes to the grids it is given: unique, written at once (with
    // nearest wins beside it, in the last pass); stated, landed alike through this API's code of
    // the combine, on the grid's words; nearest wins, in three passes (see the module's
    // documentation). The scatters other code names, and those nothing reads, discard.
    let nearest = decl.writes.iter().any(|w| matches!(w, Write::Output { how: Out::Scatter(Combine::Nearest, _), .. }));
    let pass = nearest.then(|| {
        let pass = bind(Bind::System, &mut binds);
        entry += &format!("@group(0) @binding({pass}) var<storage, read> sys_pass: u32;\n");
        pass
    });
    let mut scatters = vec![];
    for w in &decl.writes {
        let Write::Output { port, how: Out::Scatter(how, _) } = *w else { continue };
        let slot = node.slots[port];
        let element = element(&ports[slot]);
        let out = bind(Bind::Output(slot), &mut binds);
        let words = ports[slot].stored.expect("placement checked").words;
        // A stated combine lands on the grid's words.
        let array = if how == Combine::Stated { "atomic<u32>" } else { element };
        entry += &format!("@group(0) @binding({out}) var<storage, read_write> sys_grid{port}: array<{array}>;\n");
        let size = len_of(&mut lens, out, words);
        let e = formed(plan, n, port, "e", &mut entry);
        match how {
            Combine::Stated => {
                scatters.push(Scatter { out, words, nearest: None });
                let other = if nearest { " || sys_pass != 2u" } else { "" };
                let c = ports[slot].stored.and_then(|s| s.combine).expect("refused when the node was made");
                let landed = |at: String| {
                    extension::landed(c.name, &at, "w").expect("refused when the node was made")
                };
                // One word: the value's bits. Several (the combine word by word): each
                // number of the element on its own word of the grid.
                let body = if words == 1 {
                    let land = landed(format!("&sys_grid{port}[index]"));
                    format!("    let w = bitcast<u32>({e});\n{land}")
                } else {
                    let fields = ports[slot].stored.map_or(&[][..], |s| s.fields);
                    let each: Vec<String> = (0..words)
                        .map(|k| {
                            let number = named(fields, k).expect("refused when the node was made");
                            let land = landed(format!("&sys_grid{port}[index * {words}u + {k}u]"));
                            format!("    {{\n    let w = bitcast<u32>(v.{number});\n{land}\n    }}")
                        })
                        .collect();
                    format!("    let v = {e};\n{}", each.join("\n"))
                };
                entry += &format!(
                    "fn n{n}_scatter_{port}(index: u32, distance: f32, e: {element}) {{\n\
                     \x20   if (index >= sys_lens[{size}]{other}) {{ return; }}\n\
                     {body}\n\
                     }}\n"
                );
                continue;
            }
            Combine::Unique => {
                scatters.push(Scatter { out, words, nearest: None });
                let last = if nearest { " && sys_pass == 2u" } else { "" };
                entry += &format!(
                    "fn n{n}_scatter_{port}(index: u32, distance: f32, e: {element}) {{\n\
                     \x20   if (index < sys_lens[{size}]{last}) {{ sys_grid{port}[index] = {e}; }}\n\
                     }}\n"
                );
                continue;
            }
            Combine::Nearest => {}
        }
        let keys = bind(Bind::Keys(slot), &mut binds);
        let win = bind(Bind::System, &mut binds);
        scatters.push(Scatter { out, words, nearest: Some([keys, win]) });
        entry += &format!(
            "@group(0) @binding({keys}) var<storage, read_write> sys_keys{port}: array<atomic<u32>>;\n\
             @group(0) @binding({win}) var<storage, read_write> sys_win{port}: array<atomic<u32>>;\n\
             fn n{n}_scatter_{port}(index: u32, distance: f32, e: {element}) {{\n\
             \x20   if (index >= sys_lens[{size}]) {{ return; }}\n\
             \x20   let key = 0xffffffffu - bitcast<u32>(max(distance, 0.0));\n\
             \x20   if (sys_pass == 0u) {{ atomicMax(&sys_keys{port}[index], key); return; }}\n\
             \x20   if (atomicLoad(&sys_keys{port}[index]) != key) {{ return; }}\n\
             \x20   let me = 0xffffffffu - sys_item;\n\
             \x20   if (sys_pass == 1u) {{ atomicMax(&sys_win{port}[index], me); return; }}\n\
             \x20   if (atomicLoad(&sys_win{port}[index]) == me) {{ sys_grid{port}[index] = {e}; }}\n\
             }}\n"
        );
    }
    for &(m, p) in &scatter_names {
        let here = m == n
            && decl.writes.iter().any(|w| matches!(*w, Write::Output { port, how: Out::Scatter(..) } if port == p));
        if !here {
            let element = element(&nodes[m].decl.outputs[p]);
            entry += &format!("fn n{m}_scatter_{p}(index: u32, distance: f32, e: {element}) {{}}\n");
        }
    }
    let name = decl.name;
    // The value it returns in the form of its type: `$e` the value.
    let form = returned.map_or("$e".to_string(), |p| formed(plan, n, p, "$e", &mut entry));
    // The call, its first value at its own index stored where `sys_at` says.
    let call = |head: &str| {
        let call = format!("n{n}_{name}({head}{args})");
        match returned {
            Some(p) => format!("sys_out{p}[sys_at] = {};", form.replace("$e", &call)),
            None => format!("{call};"),
        }
    };
    // In bands: every call of a workgroup runs to its end (they wait for each other), its value
    // stored only where the call is in the domain (`live`).
    let banded = |head: &str, live: &str| {
        let call = format!("n{n}_{name}({head}{args})");
        match returned {
            Some(p) => {
                let e = form.replace("$e", "sys_e");
                format!("let sys_e = {call};\n    if ({live}) {{ sys_out{p}[sys_at] = {e}; }}")
            }
            None => format!("{call};"),
        }
    };
    let band = decl.band;
    let items = matches!(decl.domain, Domain::Items { .. });
    let mut covers = None;
    if band > 1 && items {
        // A band is a workgroup of `band` consecutive items; `sys_grid` as below.
        entry += &format!(
            "@compute @workgroup_size({band})\n\
             fn main(@builtin(global_invocation_id) g: vec3<u32>) {{\n\
             \x20   let count = sys_grid.x;\n\
             \x20   let i = g.y * sys_grid.y + g.x;\n\
             \x20   sys_item = i;\n\
             \x20   sys_at = i;\n\
             \x20   {}\n\
             }}\n",
            banded("i, count, sys_grid.zw", "i < count")
        );
    } else if band > 1 {
        // Over a grid in bands: a workgroup of `band` consecutive cells; `sys_grid` as below. A
        // node running its calls in bands is not split.
        entry += &format!(
            "@compute @workgroup_size({band})\n\
             fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, \
             @builtin(local_invocation_index) l: u32) {{\n\
             \x20   let extent = sys_grid.xy;\n\
             \x20   let i = (wg.y * nw.x + wg.x) * {band}u + l;\n\
             \x20   let px = vec2<u32>(i % max(extent.x, 1u), i / max(extent.x, 1u));\n\
             \x20   sys_item = i;\n\
             \x20   sys_at = i;\n\
             \x20   {}\n\
             }}\n",
            banded("px, extent", "i < extent.x * extent.y")
        );
    } else if drawn(plan, n, f) {
        // The covers computed by a compute entry (one call per item, workgroups as below),
        // then one instance of two triangles per item over its cover; each fragment is a call
        // at its index. `sys_grid` as below.
        let r = bind(Bind::System, &mut binds);
        let rr = bind(Bind::System, &mut binds);
        covers = Some([r, rr]);
        entry += &format!(
            "@group(0) @binding({r}) var<storage, read_write> sys_covers: array<vec4<u32>>;\n\
             @group(0) @binding({rr}) var<storage, read> sys_covered: array<vec4<u32>>;\n\
             @compute @workgroup_size(64)\n\
             fn main(@builtin(global_invocation_id) g: vec3<u32>) {{\n\
             \x20   let i = g.y * sys_grid.y + g.x;\n\
             \x20   if (i >= sys_grid.x) {{ return; }}\n\
             \x20   sys_covers[i] = n{n}_{name}_cover(i, sys_grid.x, sys_grid.zw{args});\n\
             }}\n\
             struct SysCover {{ @builtin(position) pos: vec4<f32>, @location(0) @interpolate(flat) i: u32 }}\n\
             @vertex\n\
             fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> SysCover {{\n\
             \x20   let area = sys_grid.zw;\n\
             \x20   let r = sys_covered[i];\n\
             \x20   let x = select(r.x, r.z, v == 1u || v == 4u || v == 5u);\n\
             \x20   let y = select(r.y, r.w, v == 2u || v == 3u || v == 5u);\n\
             \x20   var o: SysCover;\n\
             \x20   o.i = i;\n\
             \x20   o.pos = vec4<f32>(2.0 * f32(x) / f32(area.x) - 1.0, 1.0 - 2.0 * f32(y) / f32(area.y), 0.0, 1.0);\n\
             \x20   if (r.x >= r.z || r.y >= r.w) {{ o.pos = vec4<f32>(0.0); }}\n\
             \x20   return o;\n\
             }}\n\
             @fragment\n\
             fn fs(c: SysCover) {{\n\
             \x20   let i = c.i;\n\
             \x20   sys_item = i;\n\
             \x20   sys_at = i;\n\
             \x20   n{n}_{name}_at(i, sys_grid.x, sys_grid.zw{args}, vec2<u32>(c.pos.xy));\n\
             }}\n"
        );
    } else if items {
        // `sys_grid` holds the number of items, the calls per row of workgroups and the
        // grid it scatters into first.
        entry += &format!(
            "@compute @workgroup_size(64)\n\
             fn main(@builtin(global_invocation_id) g: vec3<u32>) {{\n\
             \x20   let count = sys_grid.x;\n\
             \x20   let i = g.y * sys_grid.y + g.x;\n\
             \x20   if (i >= count) {{ return; }}\n\
             \x20   sys_item = i;\n\
             \x20   sys_at = i;\n\
             \x20   {}\n\
             }}\n",
            call("i, count, sys_grid.zw")
        );
    } else if decl.domain == Domain::Once {
        // One call, with no index of its own; a value it writes is element 0.
        let args = args.strip_prefix(", ").unwrap_or(&args);
        let call = match returned {
            Some(p) => format!("sys_out{p}[0] = {};", form.replace("$e", &format!("n{n}_{name}({args})"))),
            None => format!("n{n}_{name}({args});"),
        };
        entry += &format!(
            "@compute @workgroup_size(1)\n\
             fn main() {{\n\
             \x20   let i = 0u;\n\
             \x20   {call}\n\
             }}\n"
        );
    } else if node.split {
        // Over a share of a grid: call `k` is the share's `k`th cell, in the last run beginning
        // at or before it (`SysShare`: per run, the cells of the share before it, its first cell);
        // its value goes to the share's `k`th, its reads come from the whole grid.
        entry += &format!(
            "@compute @workgroup_size(64)\n\
             fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, \
             @builtin(local_invocation_index) l: u32) {{\n\
             \x20   let extent = sys_grid.extent;\n\
             \x20   let k = (wg.y * nw.x + wg.x) * 64u + l;\n\
             \x20   if (k >= sys_grid.cells) {{ return; }}\n\
             \x20   var r = 0u;\n\
             \x20   for (var end = sys_grid.count; end - r > 1u;) {{\n\
             \x20       let mid = (r + end) / 2u;\n\
             \x20       if (sys_grid.runs[mid].x <= k) {{ r = mid; }} else {{ end = mid; }}\n\
             \x20   }}\n\
             \x20   let i = sys_grid.runs[r].y + k - sys_grid.runs[r].x;\n\
             \x20   let px = vec2<u32>(i % extent.x, i / extent.x);\n\
             \x20   sys_item = i;\n\
             \x20   sys_at = k;\n\
             \x20   {}\n\
             }}\n",
            call("px, extent")
        );
    } else {
        // Over a grid: `sys_grid` holds its width and height (tiles of 8 by 8 over several rows,
        // runs of 64 along one).
        entry += &format!(
            "@compute @workgroup_size(64)\n\
             fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_index) l: u32) {{\n\
             \x20   let extent = sys_grid.xy;\n\
             \x20   var px = vec2<u32>(wg.x * 64u + l, wg.y);\n\
             \x20   if (extent.y > 1u) {{ px = vec2<u32>(wg.x * 8u + l % 8u, wg.y * 8u + l / 8u); }}\n\
             \x20   if (px.x >= extent.x || px.y >= extent.y) {{ return; }}\n\
             \x20   let i = px.y * extent.x + px.x;\n\
             \x20   sys_item = i;\n\
             \x20   sys_at = i;\n\
             \x20   {}\n\
             }}\n",
            call("px, extent")
        );
    }
    // The counts read, filled by the back end from the words it knows each buffer holds.
    let lens = (!lens.is_empty()).then(|| {
        let l = bind(Bind::System, &mut binds);
        entry += &format!("@group(0) @binding({l}) var<storage, read> sys_lens: array<u32>;\n");
        (l, lens)
    });
    let src = format!("{enable}{PRELUDE}{}{}\n{code}\n{entry}", decls.concat(), converters.concat());
    Ok(Assembled { src, binds, structures, scatters, pass, raster: covers, lens })
}

/// Input `i`, or the member it stands as where it is a port of members holding one member
/// ([`mr_core::members::standing`]): what its node's code names by the input's name.
fn stood(knobs: &mr_core::Knobs, i: usize) -> usize {
    mr_core::members::standing(&knobs.members_in).into_iter().find(|s| s.0 == i).map_or(i, |s| s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mr_core::{Field, Number};
    use std::sync::OnceLock;

    const F: fn(&'static str) -> Field = |name| Field { name, word: 0, number: Number::F32 };

    /// A type of a word `k` declaring the parts `a` (fields `a0`, `a1`) and `b` (field `b0`):
    /// its element holding the parts whose bits are set in `held`.
    fn variant(held: u32) -> Port {
        const K: Field = Field { name: "k", word: 0, number: Number::U32 };
        const fn f(name: &'static str, word: usize) -> Field {
            Field { name, word, number: Number::F32 }
        }
        const ALL: [&[Field]; 4] =
            [&[K], &[K, f("a0", 1), f("a1", 2)], &[K, f("b0", 1)], &[K, f("a0", 1), f("a1", 2), f("b0", 3)]];
        let f = ALL[held as usize];
        let none = mr_core::Stored::new(f.len(), |_| vec![], |_, _, _| Box::new(()));
        let stored = mr_core::Stored { fields: f, ..none };
        let (a, b) = ("two words", "one word");
        let parts = [mr_core::TypePart { name: "a", doc: a, needs: &[] }, mr_core::TypePart { name: "b", doc: b, needs: &[] }];
        static PARTS: OnceLock<[mr_core::TypePart; 2]> = OnceLock::new();
        let parts = mr_core::Parts { parts: PARTS.get_or_init(|| parts), variant: mr_core::variant(variant), stated: &[], members: false, input_knobs: &[] };
        Port::of::<()>("x").stored(stored).parts(parts)
    }

    /// The fields of the parts a type declares come from its own declaration: those of its
    /// element holding every part; a port of a type declaring none has none.
    #[test]
    fn part_fields_come_from_the_types_declaration() {
        let mut fields = part_fields(Some(&variant(0)));
        fields.sort();
        assert_eq!(fields, ["a0", "a1", "b0", "k"]);
        assert!(part_fields(Some(&Port::of::<()>("y"))).is_empty());
        assert!(part_fields(None).is_empty());
    }

    /// A field held is taken; a declared part's field not held is its none, zero; any other
    /// name is refused, naming both ports and the name.
    #[test]
    fn as_takes_held_fields_zeroes_parts_and_refuses_others() {
        let (from, declared) = ([F("t"), F("material")], ["u", "v"]);
        assert_eq!(taken(&F("t"), &from, &declared, ["hits", "query"]), Ok("v.t".into()));
        assert_eq!(taken(&F("u"), &from, &declared, ["hits", "query"]), Ok("0.0".into()));
        let k = Field { number: Number::U32, ..F("v") };
        assert_eq!(taken(&k, &from, &declared, ["hits", "query"]), Ok("0u".into()));
        let e = taken(&F("tt"), &from, &declared, ["hits", "query"]).unwrap_err();
        assert_eq!(e, "`$as.hits.query`: `tt` of port `hits` is no field of port `query` nor of a part their types declare");
    }
}
