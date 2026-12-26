//! The query through a tree over items ([`crate::tree_mesh`]), the one body of every component
//! whose tree a rule builds: its hits, its node's calls and the component, given the items'
//! port, the family's code and the rule. A hit names the cell just behind its point along the
//! ray (how far, the knob `behind`), and where asked the item's orientation.
use super::{
    BEHIND, EXIT, Exit, Finds, Hit, Members, ORIENTATION, WEIGHTS, Weights, cell_behind, held_out, port, put,
};
use crate::tree_mesh::{Corners, Items, Meets, Mesh, Node, Rule, Walk};
use mr_core::{
    Access, Component, Domain, DynNode, FnDecl, Io, KnobDecl, Out, Port, Ray, Read, Write,
};

impl<I: Items, T: Walk> Finds for Mesh<I, T> {
    fn find<O: Members>(&self, ray: &Ray, tmax: f32, none: O) -> Option<Hit<O>> {
        hit(&self.items, ray, self.behind, self.nearest(ray.origin, ray.dir, tmax), none).map(thin)
    }
}

/// Hit `h` given where the ray leaves what it hit: at its `t`, a triangle having no thickness.
#[inline]
pub fn thin<O: Members>(h: Hit<O>) -> Hit<O> {
    h.with::<Exit>(|| h.t)
}

/// The hit of a ray on the item of `items` met (t, its index, the side; [`Nearest`]): its cell
/// `behind` past it, its material and, where asked, its orientation and the item's weights.
///
/// [`Nearest`]: crate::tree_mesh::Nearest
#[inline]
pub fn hit<I: Meets, O: Members>(
    items: &I,
    ray: &Ray,
    behind: f32,
    met: Option<(f32, u32, bool)>,
    none: O,
) -> Option<Hit<O>> {
    let (t, i, facing) = met?;
    let n = items.orientation(i, facing);
    let hit = Hit::of(none, t, cell_behind(ray, t, n, behind), items.material(i)).orientation(|| n);
    Some(hit.with::<Weights>(|| items.weights(i, ray.origin, ray.dir).into()))
}

impl<I: Items, T: Walk> DynNode for Node<I, T> {
    fn call(&mut self, f: usize, io: &mut Io) {
        if f == 0 {
            self.update(&I::input(io, 0));
        } else {
            put(io, 0, self.query());
        }
    }
    fn words_version(&self) -> u64 {
        self.version
    }
    fn words(&self) -> Vec<Vec<u32>> {
        Node::words(self)
    }
    fn takes_words(&self) -> bool {
        true
    }
    fn take_words(&mut self, words: Vec<Vec<u32>>) {
        self.take(I::read(&words[0]));
    }
}

/// The component `doc` reading items `I` on the port `items`, with the code of its family
/// (its walk in WGSL, the path of its scalar query), its tree built by `rule`.
pub fn component<I: Items, T: Walk>(
    doc: &'static str,
    items: Port,
    family: (&'static str, &'static str),
    rule: Rule<T>,
) -> Component {
    let build = rule.build;
    declared(doc, vec![items], family, rule.knobs, I::LOSS, move |k| Box::new(node::<I, T>(build, k)))
}

/// The node made with the knobs `k` whose tree over items `I` `build` builds.
pub fn node<I: Items, T: Walk>(build: fn(&[Corners], &mr_core::Knobs) -> T, k: &mr_core::Knobs) -> Node<I, T> {
    Node::new(build, k, held_out(k, 0), k.get("behind") as f32)
}

/// The component `doc` reading `inputs` when they change and answering from what `make` then
/// holds of them, with its code (its walk in WGSL, the path of its scalar query), its `knobs`
/// after the query's and its `loss`: what every query through a tree declares.
pub fn declared(
    doc: &'static str,
    inputs: Vec<Port>,
    (wgsl, scalar): (&'static str, &'static str),
    knobs: Vec<KnobDecl>,
    loss: mr_core::Loss,
    make: impl Fn(&mr_core::Knobs) -> Box<dyn DynNode> + Send + Sync + 'static,
) -> Component {
    let behind = KnobDecl {
        name: "behind",
        default: Some(BEHIND as f64),
        doc: "how far past a hit along the ray, at the least, in units of length, the point \
              naming its cell is taken",
        ..Default::default()
    };
    let reads = (0..inputs.len()).map(|input| Read::Input { input, how: Access::AtAny }).collect();
    Component {
        inputs,
        outputs: vec![port("query").gives(ORIENTATION).gives(WEIGHTS).gives(EXIT)],
        knobs: std::iter::once(behind).chain(knobs).collect(),
        functions: vec![
            FnDecl {
                reads,
                writes: vec![Write::State],
                apis: vec!["scalar"],
                ..FnDecl::new("update", Domain::Once)
            },
            FnDecl {
                reads: vec![Read::State],
                writes: vec![Write::Output { port: 0, how: Out::Callable }],
                apis: vec!["scalar", "wgsl"],
                ..FnDecl::new("query", Domain::Open)
            },
        ],
        code: vec![("wgsl", wgsl), ("scalar", scalar)],
        meta: &[("is", "technique")],
        cases: mr_core::Cases {
            // Of items met at one distance the one whose computed t rounds lower is hit (of
            // equal ones the first listed).
            keeps: [("edge", "closed"), ("overlap", "any"), ("plane", "miss"), ("start", "met")]
                .map(|(case, mode)| mr_core::Keeps { case, mode, ..Default::default() })
                .to_vec(),
            ..Default::default()
        },
        loss,
        ..Component::new(doc, mr_core::node_maker(make))
    }
}

/// The hit of a ray trying every one of `count` items in turn, the nearest kept by the computed t (of equal ones
/// the first listed): what a query through any tree answers.
#[cfg(test)]
pub(crate) fn every_item_tried<I: Meets, O: Members>(
    items: &I,
    count: usize,
    ray: &Ray,
    tmax: f32,
    behind: f32,
    none: O,
) -> Option<Hit<O>> {
    let mut want: Option<(f32, u32, bool)> = None;
    for i in 0..count as u32 {
        if let Some((t, facing)) = items.meet(i, ray.origin, ray.dir, tmax)
            && want.is_none_or(|(bt, ..)| t < bt)
        {
            want = Some((t, i, facing));
        }
    }
    hit(items, ray, behind, want, none)
}

/// The knobs of `c` at their defaults.
#[cfg(test)]
pub(crate) fn defaults(c: &Component) -> mr_core::Knobs {
    let values = c.knobs.iter().map(|k| (k.name, k.default_value())).collect();
    mr_core::Knobs { values, ..Default::default() }
}

/// A random ray on a coarse grid (through corners and in planes of items on one), one in four
/// along no more than two axes; none where it would go nowhere.
#[cfg(test)]
pub(crate) fn random_ray(r: &mut dyn FnMut(u32) -> u32) -> Option<Ray> {
    let point = |r: &mut dyn FnMut(u32) -> u32| [0, 1, 2].map(|_| r(17) as f32 * 0.5 - 4.0);
    let origin = point(r).map(|x| x * 1.5);
    let mut dir = point(r).map(|x| x - 0.25 * r(2) as f32);
    if r(4) == 0 {
        dir[r(3) as usize] = 0.0;
    }
    (dir != [0.0; 3]).then_some(Ray { origin, dir })
}

/// Through the tree `rule` builds (its knobs at their defaults) the query answers as trying
/// every item in turn does, over random items ([`Items::random`]) and random rays (through
/// corners and in planes).
#[cfg(test)]
pub(crate) fn answers_as_every_item_tried<I: Items, T: Walk>(rule: Rule<T>) {
    use super::{Full, RayQuery, Set};
    use mr_seeded::next;
    let build = rule.build;
    let c = component::<I, T>("", Port::of::<I>("items"), ("", ""), rule);
    let knobs = defaults(&c);
    let mut s = 11u64;
    let mut met = 0;
    for round in 0..400 {
        let mut r = |m: u32| next(&mut s) % m;
        let items = I::random(&mut r);
        let mut node = Node::<I, T>::new(build, &knobs, 0, BEHIND);
        node.take(items.clone());
        let mesh = node.query();
        for _ in 0..200 {
            let Some(ray) = random_ray(&mut r) else { continue };
            let got: Option<Hit<Full>> = mesh.cast(&ray, 1000.0);
            let want: Option<Hit<Full>> = every_item_tried(&items, items.corners().len(), &ray, 1000.0, BEHIND, Full::NONE).map(thin);
            met += want.is_some() as u32;
            assert_eq!(got, want, "round {round}, ray {ray:?}");
        }
    }
    assert!(met > 5000, "only {met} rays met");
}

/// The hit along `ray` through the tree `rule` builds over `items` is at `t`, of `material`.
#[cfg(test)]
pub(crate) fn hits_at<I: Items, T: Walk>(rule: Rule<T>, items: I, ray: Ray, t: f32, material: u16) {
    let mut node = Node::<I, T>::new(rule.build, &mr_core::Knobs::default(), 0, BEHIND);
    node.take(items);
    use super::RayQuery;
    let hit: Hit<super::Full> = node.query().cast(&ray, 100.0).unwrap();
    assert_eq!((hit.t, hit.material), (t, material));
}
