//! Post-processing: a tone curve over a field of colour, each channel `c` (negative ones taken
//! as 0) mapped to `c (1 + c / w²) / (1 + c)`, `w` the knob `white`: 0 stays 0, `w` becomes 1,
//! brighter ones go above 1 ever more slowly. Only additions, products and quotients of f32,
//! in this order, each correctly rounded (the WGSL divides by `field::divide`, its own division
//! being up to 2.5 units in the last place off): every API gives the same words, those of the
//! reference's f32 contract, a few rounding steps from its truth in f64.
use crate::edges::{
    camera_data,
    field,
};
use crate::image::Rgb;
use mr_core::{Component, DynNode, Io};

/// One channel through the curve whose white is `w2` squared.
#[inline]
fn channel(c: f32, w2: f32) -> f32 {
    let c = if c > 0.0 { c } else { 0.0 };
    c * (1.0 + c / w2) / (1.0 + c)
}

const WGSL: &str = concat!(
    field::divide::divide_wgsl!(),
    "
fn $self.channel(c0: f32) -> f32 {
    let w = f32($knob.white);
    let w2 = w * w;
    let c = select(0.0, c0, c0 > 0.0);
    return $self.divide(c * (1.0 + $self.divide(c, w2)), 1.0 + c);
}
",
    field::map::channels!("toned")
);

pub struct Node<const H: u32> {
    /// The knob `white`, squared.
    w2: f32,
}

/// `toned` per pixel, for scalar code built together.
impl<const H: u32> Node<H> {
    #[inline]
    pub fn toned(node: &Self, _: [u32; 2], _: [u32; 2], c: &Rgb) -> Rgb {
        Rgb::at::<H>(c.map(|c| channel(c, node.w2)))
    }
}

impl<const H: u32> DynNode for Node<H> {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::map::run(io, |px, c: &Rgb| Self::toned(self, px, px, c));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("toned").carries("colour")],
        knobs: crate::edges::field::knobs::WHITE.to_vec(),
        functions: vec![field::map::function("toned", camera_data::pixels)],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{Node::<$knob.headroom>::toned}"))],
        meta: &[("is", "technique"), ("effect", "curve")],
        ..Component::new(
            "A tone curve: each channel c >= 0 to c (1 + c / white²) / (1 + c); white becomes 1.",
            mr_core::node_maker(|k| {
                let w = k.get("white") as f32;
                crate::image::formed!(k, H => Box::new(Node::<H> { w2: w * w }))
            }),
        )
    }
}
