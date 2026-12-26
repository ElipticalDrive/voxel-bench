//! A map per pixel over a field, written once for the techniques that are one (tone curves,
//! dithers) to draw on: its function ([`function`]), its run in Rust
//! generic over the element function ([`run`]), the known answer of one ([`case`], of a pixel
//! of greys [`greys`]), and in WGSL
//! a colour mapped channel by channel ([`channels!`]).
use std::any::Any;
use std::sync::Arc;

use super::{Field, Value};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::{Access, Domain, Extent, FnDecl, Io, Out, Read, Write};

/// The function `name` of a map: its field at input 0, per index of the grid input 1 states by
/// `shape`, its own value in, one value out; pure, in scalar code and WGSL.
pub fn function(name: &'static str, shape: &'static mr_core::Shape) -> FnDecl {
    FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::AtOwn }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis: vec!["scalar", "wgsl"],
        ..FnDecl::new(name, Domain::Grid(Extent { input: 1, shape }))
    }
}

/// `map` (a [`function`]) also reading its node's input `input` whole, at any index (as a value
/// the map's every pixel reads alike).
pub(crate) fn also_whole(map: FnDecl, input: usize) -> FnDecl {
    let mut reads = map.reads;
    reads.push(Read::Input { input, how: Access::AtAny });
    FnDecl { reads, ..map }
}

/// A map's run: output 0 the field of `f`, its element function, of each pixel of the grid and its
/// value of the field at input 0, over the cells the node is given.
pub fn run<N, A: Any, B: Any + Send + Sync>(
    node: &N, io: &mut Io, f: impl Fn(&N, [u32; 2], [u32; 2], &A) -> B,
) {
    run_into(node, io, 0, f);
}

/// [`run`], its field given at output `output`.
fn run_into<N, A: Any, B: Any + Send + Sync>(
    node: &N, io: &mut Io, output: usize, f: impl Fn(&N, [u32; 2], [u32; 2], &A) -> B,
) {
    let (size, input): (_, &Value<A>) = (io.extent, io.input(0));
    let out = Field::from_fn(io, |px| f(node, px, size, &input.values[(px[1] * size[0] + px[0]) as usize]));
    io.put::<Value<B>>(output, Arc::new(out));
}

/// The functions of a reference giving a truth: `contract`, writing its node's output 0, and
/// one alike writing output 1, the truth of output 0 ([`mr_core::Port::truth_of`]). They share
/// no work, so each is a function of its own: the truth is worked out only where it is read.
pub(crate) fn with_truth(contract: FnDecl) -> Vec<FnDecl> {
    let truth = FnDecl { name: "truth", writes: vec![Write::Output { port: 1, how: Out::One }], ..contract.clone() };
    vec![contract, truth]
}

/// The run of function `function` of two maps [`with_truth`] made: the field of `contract` or
/// that of `truth`, each an element function as [`run`] takes it.
pub(crate) fn run_with_truth<N, A: Any, B: Any + Send + Sync>(
    node: &N, function: usize, io: &mut Io, contract: impl Fn(&N, [u32; 2], [u32; 2], &A) -> B,
    truth: impl Fn(&N, [u32; 2], [u32; 2], &A) -> B,
) {
    match function {
        0 => run_into(node, io, 0, contract),
        _ => run_into(node, io, 1, truth),
    }
}

/// A known answer of a map: with `grid` the value of input 1, the values `input` give `want`,
/// each given as anything that converts into the field's element (`case::<A, B, _>`).
pub fn case<A: Any + Send + Sync, B: Any + Send + Sync, G: Any + Send + Sync>(
    name: &'static str, grid: G, input: Vec<impl Into<A>>, want: Vec<impl Into<B>>,
) -> Known {
    let input: Value<A> = Arc::new(Field { values: input.into_iter().map(Into::into).collect() });
    let want: Value<B> = Arc::new(Field { values: want.into_iter().map(Into::into).collect() });
    Known { name, at: vec![], frames: vec![Frame { inputs: vec![given(input), given(grid)], expect: vec![Some(Expect::stored(want))] }] }
}

/// The case `name` of a reference of a node type taking a picture to one of its size: a picture
/// over `grid` of the greys `values`, of whose pixels number `pixel` alone is asked, which is to be
/// the grey `want`.
pub(crate) fn greys<G: Any + Send + Sync>(name: &'static str, grid: G, values: &[f32], pixel: usize, want: f32) -> Known {
    let input: Value<Rgb> = Arc::new(Field { values: values.iter().map(|&v| Rgb([v; 3])).collect() });
    let asked = move |out: &Value<Rgb>| match out.values.get(pixel) {
        Some(&c) if c == Rgb([want; 3]) => vec![],
        got => vec![format!("pixel {pixel} is {got:?}, expected the grey {want}")],
    };
    Known { name, at: vec![], frames: vec![Frame { inputs: vec![given(input), given(grid)], expect: vec![Some(Expect::asked(asked))] }] }
}

/// The WGSL of a colour map channel by channel: `fn $self.NAME(px, screen, c: Rgb) -> Rgb` of
/// `$self.channel(c)` per channel, `channel` the map's own (reading its knobs as it needs), the
/// colour (the system puts it in its form).
macro_rules! channels {
    ($name:literal) => {
        concat!(
            "fn $self.", $name, "(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {\n",
            "    return Rgb($self.channel(c.x), $self.channel(c.y), $self.channel(c.z));\n",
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

#[cfg(test)]
mod tests {
    use super::super::{Field, Value, port};
    use super::{function, run};
    use crate::image::Rgb;
    use mr_core::{Component, Shape};
    use std::sync::Arc;

    struct Node;

    /// The grid's width and height, and its own index as one number.
    fn sized(_: &Node, [x, y]: [u32; 2], [w, h]: [u32; 2], c: &Rgb) -> Rgb {
        Rgb([w as f32, h as f32, (y * w + x) as f32 - c[0]])
    }

    crate::called::called!(Node, run, sized);

    /// The grid the first element of the input states, in its first two numbers.
    static STATED: Shape = Shape::new(|words| [f32::from_bits(words[0]) as u32, f32::from_bits(words[1]) as u32]);

    /// Over a grid 5 wide and 3 high every call is given the grid's size, not its own index, and
    /// the value at its own index.
    #[test]
    fn the_element_function_is_given_the_grid() {
        let c = Component {
            inputs: vec![port::<Rgb>("colour"), port::<Rgb>("size")],
            outputs: vec![port::<Rgb>("colour")],
            functions: vec![function("sized", &STATED)],
            ..Component::new("Gives the size of its grid.", mr_core::node_maker(|_| Box::new(Node)))
        };
        let field = |values| Box::new(Arc::new(Field { values }) as Value<Rgb>) as mr_core::Value;
        let inputs = [field((0..15).map(|i| Rgb([i as f32, 0.0, 0.0])).collect()), field(vec![Rgb([5.0, 3.0, 0.0])])];
        let out = mr_core::known::call(&c, &inputs.each_ref().map(Some)).expect("it runs");
        let out: &Value<Rgb> = out[0].as_ref().and_then(|v| v.downcast_ref()).expect("its field");
        assert_eq!(out.values, vec![Rgb([5.0, 3.0, 0.0]); 15]);
    }
}
