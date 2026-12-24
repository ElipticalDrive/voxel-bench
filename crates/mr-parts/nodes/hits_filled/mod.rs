//! Hits of a view at every pixel, of which those at half of the pixels count as not cast. In a
//! graph's reference the node casting half of the rays is replaced by its own type's reference,
//! which casts at every pixel, and this type's reference keeps every hit: the two together give
//! the hits cast at every pixel. What its components share: their declaration and run
//! ([`filler`]), which pixels are cast, and the nearest of a pixel's cast neighbours.
use crate::edges::{
    camera_data, field,
    ray_query::{self, Held, Hit, laid},
};
use mr_core::{Access, Component, Domain, DynNode, EdgeOf, Extent, FnDecl, Io, MetaField, NodeType, Out, Read, Write};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Hits of a view at every pixel, from hits of which those at the pixels of odd x + y (one colour of a checkerboard) count as not cast: a technique must not read them, whatever they hold. Ideal: at every pixel the hit cast there.",
        inputs: vec![EdgeOf::of::<ray_query::laid::Value>(), EdgeOf::of::<camera_data::View>()],
        outputs: vec![EdgeOf::of::<ray_query::laid::Value>()],
        form: &[MetaField::IS_COMPARED],
        ..Default::default()
    }
}

/// The hit a filler gives a pixel, from the hits it is given, the pixel and the grid's size (an
/// index outside the hits a miss).
type Fill = fn(&laid::HitField, [u32; 2], [u32; 2]) -> Hit<Held>;

struct Node {
    /// The parts its output's hits hold.
    held: u32,
    fill: Fill,
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let hits = io.input::<laid::Value>(0).clone();
        laid::run(io, self.held, |px, screen, _| (self.fill)(&hits, px, screen));
    }
}

/// A component of this type stating itself as `doc`, whose function gives each pixel by `fill`,
/// reading the hits as `how` says, in `apis`.
pub fn filler(doc: &'static str, how: Access, apis: Vec<&'static str>, fill: Fill) -> Component {
    Component {
        inputs: vec![field::parted::<ray_query::Hits>("hits"), camera_data::port("view")],
        outputs: vec![field::parted::<ray_query::Hits>("filled").carries("hits")],
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis,
            ..FnDecl::new("filled", Domain::Grid(Extent { input: 1, shape: &camera_data::PIXELS }))
        }],
        ..Component::new(doc, mr_core::node_maker(move |k| Box::new(Node { held: ray_query::held_out(k, 0), fill })))
    }
}

/// Whether pixel `px` is cast: x + y even.
#[inline]
pub fn cast(px: [u32; 2]) -> bool {
    (px[0] + px[1]).is_multiple_of(2)
}

/// Whether `a` is nearer the eye than `b`: a hit before a miss, then the smaller t.
#[inline]
pub fn nearer<S>(a: &Hit<S>, b: &Hit<S>) -> bool {
    a.material != 0 && (b.material == 0 || a.t < b.t)
}

/// The nearest of the neighbours of pixel `px` inside a `screen` whose hits are `hits`: the
/// first of left, above, right and below among equally near ones; a miss if there is none.
pub fn nearest<S: Copy, H: laid::Indexed<S> + ?Sized>(hits: &H, px: [u32; 2], screen: [u32; 2]) -> Hit<S> {
    let at = |x: u32, y: u32| hits.hit((y * screen[0] + x) as usize);
    let [x, y] = px;
    let mut best: Option<Hit<S>> = None;
    let mut take = |h: Hit<S>| {
        if best.is_none_or(|b| nearer(&h, &b)) {
            best = Some(h);
        }
    };
    if x > 0 {
        take(at(x - 1, y));
    }
    if y > 0 {
        take(at(x, y - 1));
    }
    if x + 1 < screen[0] {
        take(at(x + 1, y));
    }
    if y + 1 < screen[1] {
        take(at(x, y + 1));
    }
    best.unwrap_or(hits.miss())
}
