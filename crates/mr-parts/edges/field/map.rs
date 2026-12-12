//! A map per pixel over a field, written once for the techniques that are one (tone curves,
//! dithers) to draw on: its function ([`function`]), its run in Rust
//! generic over the element function ([`run`]), the known answer of one ([`case`]), and in WGSL
//! a colour mapped channel by channel ([`channels!`]).
use std::any::Any;
use std::sync::Arc;

use super::{Field, Value};
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::{Access, Domain, Extent, FnDecl, Io, Out, Read, Write};

/// The function `name` of a map: its field at input 0, per index of the grid input 1 states by
/// `shape`, its own value in, one value out; pure, in scalar code and WGSL.
pub fn function(name: &'static str, shape: fn(&[u32]) -> [u32; 2]) -> FnDecl {
    FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        pure: true,
        apis: vec!["scalar", "wgsl"],
        ..FnDecl::new(name, Domain::Grid(Extent { input: 1, shape }))
    }
}

/// `map` (a [`function`]) also reading its node's input `input` whole, at any index (as a value
/// the map's every pixel reads alike).
pub fn also_whole(map: FnDecl, input: usize) -> FnDecl {
    let mut reads = map.reads;
    reads.push(Read::Input { input, how: Access::AtAny });
    FnDecl { reads, ..map }
}

/// A map's run: output 0 the field of `f` of each pixel and its value of the field at input 0,
/// over the rows the node is given.
pub fn run<A: Any, B: Any + Send + Sync>(io: &mut Io, mut f: impl FnMut([u32; 2], &A) -> B) {
    let (extent, rows) = (io.extent, io.rows);
    let input: &Value<A> = io.input(0);
    let row = input.rows(extent[0], rows);
    let w = extent[0] as usize;
    let out = Field::from_fn(extent, rows, |px| f(px, &row[(px[1] - rows[0]) as usize * w + px[0] as usize]));
    io.put::<Value<B>>(0, Arc::new(out));
}

/// `map` (a [`function`]) also writing its node's output 1, the truth of output 0
/// ([`mr_core::Port::truth_of`]).
pub fn with_truth(map: FnDecl) -> FnDecl {
    let mut writes = map.writes;
    writes.push(Write::Output { port: 1, how: Out::One });
    FnDecl { writes, ..map }
}

/// A map's run giving a truth beside its output ([`with_truth`]): outputs 0 and 1 the fields of
/// the two values `f` gives of each pixel and its value of the field at input 0.
pub fn run_with_truth<A: Any, B: Any + Send + Sync>(io: &mut Io, mut f: impl FnMut([u32; 2], &A) -> (B, B)) {
    let (extent, rows) = (io.extent, io.rows);
    let input: &Value<A> = io.input(0);
    let row = input.rows(extent[0], rows);
    let w = extent[0] as usize;
    let (mut contract, mut truth) = (vec![], vec![]);
    for y in rows[0]..rows[1] {
        for x in 0..extent[0] {
            let (a, b) = f([x, y], &row[(y - rows[0]) as usize * w + x as usize]);
            contract.push(a);
            truth.push(b);
        }
    }
    io.put::<Value<B>>(0, Arc::new(Field { values: contract }));
    io.put::<Value<B>>(1, Arc::new(Field { values: truth }));
}

/// A known answer of a map: with `grid` the value of input 1, the values `input` give `want`,
/// each given as anything that converts into the field's element (`case::<A, B, _>`).
pub fn case<A: Any + Send + Sync, B: Any + Send + Sync, G: Any + Send + Sync>(
    name: &'static str, grid: G, input: Vec<impl Into<A>>, want: Vec<impl Into<B>>,
) -> Known {
    let input: Value<A> = Arc::new(Field { values: input.into_iter().map(Into::into).collect() });
    let want: Value<B> = Arc::new(Field { values: want.into_iter().map(Into::into).collect() });
    Known { name, frames: vec![Frame { inputs: vec![given(input), given(grid)], expect: vec![Some(Expect::stored(want))] }] }
}

/// The WGSL of a colour map channel by channel: `fn $self.NAME(px, screen, c: Rgb) -> Rgb` of
/// `$self.channel(c)` per channel, `channel` the map's own (reading its knobs as it needs), the
/// colour in the form (`$self.at`, [`crate::image::at_wgsl`], which it states).
macro_rules! channels {
    ($name:literal) => {
        concat!(
            $crate::image::at_wgsl!(),
            "fn $self.", $name, "(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {\n",
            "    return $self.at(vec3<f32>($self.channel(c.x), $self.channel(c.y), $self.channel(c.z)));\n",
            "}\n"
        )
    };
}
pub(crate) use channels;

/// The WGSL of `fn $self.quotient(k: i32, n: i32) -> f32`: k / n rounded correctly to the
/// nearest f32, for whole numbers 0 <= k <= n, 1 <= n <= 255: what `k as f32 / n as f32` gives
/// in Rust. WGSL's own division may be 2.5 units in the last place off; so of the seven floats
/// around it the one whose residual k - n q is least is taken, the residual computed exactly:
/// q split into its upper 12 significant bits and the rest, each times n exact in 20 bits, k
/// less the first exact (they are within 2^-11 of each other) and the residual itself a few
/// units of q's last place (exact once more, fused or not). k / n is never halfway between two
/// floats (a quotient of such small whole numbers is either a float or no dyadic number), so
/// the least residual is unique.
macro_rules! quotient_wgsl {
    () => {
        "fn $self.quotient(k: i32, n: i32) -> f32 {
    if k == 0 {
        return 0.0;
    }
    let kf = f32(k);
    let nf = f32(n);
    let q0 = bitcast<i32>(kf / nf);
    var best = 0.0;
    var least = 3.0e38;
    for (var d = -3; d <= 3; d++) {
        let q = bitcast<f32>(q0 + d);
        let upper = bitcast<f32>(bitcast<u32>(q) & 0xfffff000u);
        let r = abs((kf - nf * upper) - nf * (q - upper));
        if r < least {
            least = r;
            best = q;
        }
    }
    return best;
}
"
    };
}
pub(crate) use quotient_wgsl;
