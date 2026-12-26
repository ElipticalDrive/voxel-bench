//! The reference of the view's colours seen through the world's media (node type `medium`): per
//! pixel the cells the camera's ray meets are listed, the query asked again behind each that lets
//! light through (`medium::Follows`), up to `cells` of them (a knob); the stretches between the eye
//! and the last of them stated from that list (`ray_query::bodies::stretches`: the space around
//! the cells, each body of touching cells of one material), their bounds in f64; and the colour c
//! given brought from the farthest to the eye, in f64, rounded once: at each stretch times what its
//! medium keeps plus what it adds, as the node giving them says. Without the feature `media` the
//! colour as it is. A ray meeting an edge of cells exactly (the corner case [`EDGE`]) meets the
//! cells of the side it is cast on all along, or is answered on any.
mod known;

use crate::edges::{
    camera::{Camera, EDGE},
    medium_stretch::{Stretches, exact},
    ray_query::{self, Finds, Full, Hit, beside, bodies::{Stretch, cells, stretches}, panes::leaving},
    the_world::materials::transmission::{self, Transmission},
};
use crate::image::Rgb;
use crate::nodes::medium::{self, Follows};
use crate::through::Through;
use mr_core::{Component, DynNode, Io, Members, Ray};

/// The node: how it follows a ray, and the features it is made with.
pub struct Node {
    follows: Follows,
    features: mr_core::Chosen<holds::Features>,
    /// Whether a ray meeting an edge exactly is answered on any side of it, else as it is cast.
    any_side: bool,
    rank: usize,
}

impl Node {
    /// What the ray meets in turn, each letting light through but perhaps the last (a miss the end
    /// of the media), and whether that one ends the ray (else the count did).
    fn met<Q: Finds + ?Sized>(&self, ray: &Ray, query: &Q, list: &[Transmission]) -> (Vec<Hit<Full>>, bool) {
        let (mut gone, mut met) = (0.0, vec![]);
        for _ in 0..self.follows.cells {
            let h = self.follows.met(query, ray, gone);
            met.push(h);
            if !self.follows.goes_on(list, h.material) {
                return (met, true);
            }
            gone += leaving(&h);
        }
        (met, false)
    }

    /// [`Node::walked`] with the query's answers along the ray as cast, or where that is left free on
    /// each side of an edge `through`, the ray without rounding, meets exactly.
    #[allow(clippy::too_many_arguments)]
    fn seen<Q: Finds + ?Sized, M: Stretches + ?Sized>(
        &self, px: [u32; 2], c: Rgb, ray: &Ray, through: impl Fn() -> Option<Through>, query: &Q, stretch: &M, list: &[Transmission],
    ) -> Rgb {
        let free = if self.any_side { through() } else { None };
        beside::on_each_side(query, self.follows.far, free, self.rank, |q| self.walked(px, c, ray, q, stretch, list))
    }

    /// The colour `c` of pixel `px` seen along `ray` through the media crossed before the first
    /// thing `query` meets that `list` says lets no light through.
    fn walked<Q: Finds + ?Sized, M: Stretches + ?Sized>(&self, px: [u32; 2], c: Rgb, ray: &Ray, query: &Q, stretch: &M, list: &[Transmission]) -> Rgb {
        let (met, ends) = self.met(ray, query, list);
        let eye = Stretch { from: 0.0, to: 0.0, which: 0 };
        let mut crossed: Vec<Stretch> = [eye].into_iter().chain(cells(&met, self.follows.far)).collect();
        let last = crossed[crossed.len() - 1];
        if ends {
            crossed.pop();
        }
        let way = stretches(&crossed, if ends { last.from } else { last.to });
        let seen = way.iter().rev().fold(c.map(f64::from), |c, s| exact(stretch, ray, [s.from, s.to], s.which, px, c));
        Rgb(seen.map(|x| x as f32))
    }
}

/// `through` per pixel, for scalar code built together: the colour given seen along the camera's
/// ray through the world's media where the node is made with them (then what they do over a stretch
/// is given, and the light the
/// materials let through), else as it is.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn through<C: Camera + ?Sized, Q: Finds + ?Sized, M: Stretches + ?Sized, F: Members>(
    node: &Node, px: [u32; 2], extent: [u32; 2], c: &Rgb, cam: &C, query: &Q, stretch: Option<&M>, _: F,
    transmission: Option<&transmission::Value>,
) -> Rgb {
    stretch.zip(transmission).map_or(*c, |(m, list)| node.seen(px, *c, &cam.ray(px, extent), || cam.exact(px, extent), query, m, list))
}
crate::featured::featured!(through<C: Camera, Q: Finds, M: Stretches>(node: &Node, px: [u32; 2], extent: [u32; 2], c: &Rgb,
    cam: &C, query: &Q, stretch: Option<&M>) -> Rgb; [media: medium::Mediated => ref transmission: &transmission::Value]);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        medium::run(io, self.features, |px, c, ray, i| self.seen(px, c, ray, || i.camera.exact(px, i.extent), i.query, i.stretch, i.list));
    }
}

pub type Is<'s> = crate::nodes::medium::Medium<'s>;

pub fn component() -> Component {
    crate::featured::by_view(Component {
        inputs: medium::ports(),
        outputs: vec![medium::colour()],
        knobs: vec![medium::cells_knob(), EDGE.knob(), ray_query::rank_knob()],
        functions: vec![medium::function(vec!["scalar"])],
        code: vec![("scalar", crate::featured::featured_code!("through"; [media]))],
        meta: &[("is", "reference")],
        known: mr_core::known_maker(known::answers),
        cases: mr_core::Cases { covers: vec![mr_core::Covers::of(EDGE)], rank: Some(ray_query::RANK), ..Default::default() },
        ..Component::new(
            "Reference, in f64: the colour given seen through the world's media: the cells the camera's ray meets listed up to the first letting no light through (the first at all without transparency or with media between surfaces) or the end of the media's reach, the space around them and each body of touching cells of one material a stretch of its own medium, from the farthest the light times what it keeps plus what it adds.",
            mr_core::node_maker(|k| Box::new(Node { follows: Follows::of(k), features: mr_core::made_with::<holds::Features>(k), any_side: k.get("edge") > 0.0, rank: k.get("rank") as usize })),
        )
    })
}

/// Media are gathered as far as the view says: up to 4 from the eye.
#[cfg(test)]
#[test]
fn media_end_where_the_view_says() {
    let c = component();
    let new = c.new.clone();
    let nearer = move |k: &mr_core::Knobs| {
        let recompiling = k.recompiling.iter().map(|&(n, v)| (n, if n == "media_reach" { 4.0 } else { v })).collect();
        let held_in = k.held_in.iter().copied().filter(|(_, held)| *held != "media_between_surfaces").collect();
        new(&mr_core::Knobs { recompiling, held_in, ..k.clone() })
    };
    let c = Component { new: mr_core::node_maker(nearer), ..c };
    for k in known::near() {
        mr_core::known::run(&c, &k).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// Made for a view asking for less, the node gives the answers of the rest: without media between
/// surfaces it goes on through what lets light through, without transparency (whatever else is
/// asked) up to the first thing met.
#[cfg(test)]
#[test]
fn a_view_asking_for_less_is_answered_so() {
    for (left_out, answers) in [(&["media_between_surfaces"][..], known::through()), (&["transparency"], known::answers()), (&["transparency", "media_between_surfaces"], known::answers())] {
        let c = component();
        let new = c.new.clone();
        let asked = move |k: &mr_core::Knobs| {
            let held_in = k.held_in.iter().copied().filter(|(_, held)| !left_out.contains(held)).collect();
            new(&mr_core::Knobs { held_in, ..k.clone() })
        };
        let c = Component { new: mr_core::node_maker(asked), ..c };
        for k in answers {
            mr_core::known::run(&c, &k).unwrap_or_else(|e| panic!("without {left_out:?}: {e}"));
        }
    }
}
