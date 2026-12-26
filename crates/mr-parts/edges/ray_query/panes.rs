//! A ray going on through the surfaces it meets that let light through: what it needs ([`Panes`]:
//! the query asked again behind each, what light one lets through, given by the reader), a
//! step behind a surface ([`leaving`], [`from`]), what it meets there ([`Panes::behind`]), one
//! surface after another ([`Panes::each`]), and the share of light going along rays through them
//! ([`seen`], in WGSL [`passing_wgsl!`]): asked towards a light and of the open sky alike. As
//! plainly as it is stated, for the references: the surfaces met listed ([`met`]), what passes them
//! ([`exactly`]) and their colours composited along the ray ([`through`]).
//!
//! What a surface is, is decided here alone, for rays from the eye and towards a light alike
//! ([`Panes::behind`]): a cell letting no light through that touches one letting it through has its
//! surface there, met at the face the ray crosses; two touching cells whose materials both let
//! light through have none between them, so no face there dims, colours or counts. Of one material
//! they are one body; of two the ray crosses a border, told to whoever asks where the matter changes.
use super::{Exit, Full, Hit, Orientation, Place, RayQuery, Set, side};
use crate::{cone::Cast, image::Rgb};
use mr_core::{Members, Ray};

/// The knob `layers` of a component seeing through surfaces ([`Panes`]): the most surfaces met
/// along one ray, the light let through the last of them lost; its technique and its reference
/// state it alike.
pub(crate) fn layers_knob() -> mr_core::KnobDecl {
    mr_core::KnobDecl {
        name: "layers",
        default: Some(8.0),
        doc: "the most surfaces met along one ray, 1 or more (whole); the light let through the last of them is lost",
        range: Some((1.0, 64.0)),
        step: 1.0,
        spacing: mr_core::Spacing::Logarithmic,
        ..Default::default()
    }
}

/// The knob `layers` of `k` ([`layers_knob`]), at least 1.
pub fn layers(k: &mr_core::Knobs) -> u32 {
    (k.get("layers") as u32).max(1)
}

/// How far a ray goes on behind the place it leaves a surface, in units of its direction.
pub(crate) const OFFSET: f32 = 1.0 / 1024.0;

/// How far a query behind a surface along the camera's ray reaches, in units of its direction.
pub(crate) const BEHIND: f32 = 1000.0;

/// What light the things a ray meets let through, as a reader finds it.
pub trait Passes {
    /// The share of light, per colour, the surface `h` lets through (none on a miss).
    fn share(&self, h: &Hit<Full>) -> [f32; 3];
    /// Whether cells of `material` let light through, whatever a texture on a side of them says: a
    /// border between two has no side.
    fn clear(&self, material: u16) -> bool;
}

/// [`Passes`] as two functions say it.
pub struct Lets<S, C> {
    pub share: S,
    pub clear: C,
}

impl<S: Fn(&Hit<Full>) -> [f32; 3], C: Fn(u16) -> bool> Passes for Lets<S, C> {
    #[inline]
    fn share(&self, h: &Hit<Full>) -> [f32; 3] {
        (self.share)(h)
    }
    #[inline]
    fn clear(&self, material: u16) -> bool {
        (self.clear)(material)
    }
}

/// Where everything stops light: what a reader seeing through nothing names ([`Panes`] of none).
pub struct Opaque;

impl Passes for Opaque {
    fn share(&self, _: &Hit<Full>) -> [f32; 3] {
        [0.0; 3]
    }
    fn clear(&self, _: u16) -> bool {
        false
    }
}

/// What a ray needs to go on through the surfaces letting light through: the query asked again
/// behind each, what light a hit lets through ([`Passes`]), and the most surfaces met along one
/// ray ([`layers_knob`]).
pub struct Panes<'a, Q: ?Sized, S = Opaque> {
    query: &'a Q,
    passes: S,
    pub(crate) layers: u32,
}

/// The most cells a ray crosses from one surface to the next ([`Panes::behind`]), more than lie
/// along one in any world made: past them the next is taken for a surface, so a ray ends.
const TOUCHING: u32 = 4096;

/// How far a ray has come: a hit, the ray it was met by, and how far from the first ray's origin
/// that one starts, in units of its direction.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub h: Hit<Full>,
    pub ray: Ray,
    pub gone: f32,
}

impl Way {
    /// At `h`, the first met, by `ray`.
    #[inline]
    pub fn first(h: Hit<Full>, ray: &Ray) -> Way {
        Way { h, ray: *ray, gone: 0.0 }
    }
}

impl<'a, Q: ?Sized, S: Passes> Panes<'a, Q, S> {
    #[inline]
    pub fn new(query: &'a Q, layers: u32, passes: S) -> Self {
        Panes { query, passes, layers }
    }

    /// The share of light, per colour, hit `h` lets through; none on a miss.
    #[inline]
    pub(crate) fn share(&self, h: &Hit<Full>) -> [f32; 3] {
        self.passes.share(h)
    }

    /// Whether no surface lies between `a` and `b`, met by a ray cast from where it left `a`: both
    /// have an inside, `b` begins where `a` ends (the ray starts within it), and both let light
    /// through.
    #[inline]
    fn joined(&self, a: &Hit<Full>, b: &Hit<Full>) -> bool {
        let inside = |h: &Hit<Full>| h.part::<Exit>() > h.t;
        b.material != 0 && b.t <= 0.0 && inside(a) && inside(b) && self.passes.clear(a.material) && self.passes.clear(b.material)
    }

    /// The next surface behind that of `way`, which lets light through (a miss where nothing is
    /// met): the query asked again from where the ray leaves it plus 1/1024, up to `reach` of how
    /// far the ray has gone, and so on through every cell touching the one before with no surface
    /// between them ([`Panes::joined`]), each told to `crossed` on the way. A surface touching what
    /// the ray leaves is met at the face it crosses ([`entered`]).
    #[inline]
    pub fn behind<I: Set>(&self, way: &Way, reach: impl Fn(f32) -> f32, mut crossed: impl FnMut(&Way)) -> Way
    where
        Q: RayQuery<I>,
    {
        let mut at = *way;
        for _ in 0..TOUCHING {
            let t = leaving(&at.h);
            let (ray, gone) = (from(&at.ray, t), at.gone + t);
            let next = Way { h: self.met(&ray, reach(gone)), ray, gone };
            if !self.joined(&at.h, &next.h) {
                return Way { h: entered(next.h, &ray), ..next };
            }
            crossed(&next);
            at = next;
        }
        at
    }

    /// Tells `on` the surfaces met along a ray one after another from `way`, the first, on, each
    /// with `true`, and before each but the first the cells crossed on the way to it with no surface
    /// between them, with `false` ([`Panes::behind`], up to `reach` of how far the ray has gone):
    /// until `on` says of a surface that no light is left to go on, nothing is met (a miss, told
    /// last) or `layers` surfaces were. Whether it ended where nothing is met.
    #[inline]
    pub fn each<I: Set>(&self, mut way: Way, reach: impl Fn(f32) -> f32, mut on: impl FnMut(&Way, bool) -> bool) -> bool
    where
        Q: RayQuery<I>,
    {
        for k in 1..=self.layers {
            if !on(&way, true) || way.h.material == 0 || k == self.layers {
                break;
            }
            way = self.behind(&way, &reach, |crossed| _ = on(crossed, false));
        }
        way.h.material == 0
    }

    /// The share of light going along `ray` from its origin up to `reach`, in the `N` numbers
    /// `numbers` makes of the colours' share of a surface: 1 where it meets nothing, else the
    /// product of what the surfaces met let through, 0 once one lets nothing through or `layers`
    /// surfaces were met. Each step an f32 one.
    #[inline]
    fn passing<I: Set, const N: usize>(&self, ray: &Ray, reach: f32, numbers: impl Fn([f32; 3]) -> [f32; N]) -> [f32; N]
    where
        Q: RayQuery<I>,
    {
        let mut left = [1.0f32; N];
        let open = self.each(Way::first(self.met(ray, reach), ray), |gone| reach - gone, |way, surface| {
            if surface && way.h.material != 0 {
                let s = numbers(self.share(&way.h));
                (0..N).for_each(|k| left[k] *= s[k]);
            }
            left != [0.0; N]
        });
        if open { left } else { [0.0; N] }
    }

    /// The hit of the query along `ray` up to `reach`, holding every part: those it gives, and
    /// the place its caster gives ([`Hit::placed`]); a miss where it meets nothing, or `reach`
    /// is below 0.
    #[inline]
    pub(crate) fn met<I: Set>(&self, ray: &Ray, reach: f32) -> Hit<Full>
    where
        Q: RayQuery<I>,
    {
        let met = if reach < 0.0 { None } else { self.query.cast(ray, reach) };
        met.map_or(Hit::MISS, |b| b.to::<Full>().placed(&Cast::point(*ray)))
    }
}

/// `h`, met by `ray` going on behind a surface, on the face the ray came into its cell by where it
/// starts within it, a little behind the ray's origin: as it is met with nothing before it.
#[inline]
fn entered(h: Hit<Full>, ray: &Ray) -> Hit<Full> {
    let within = h.material != 0 && h.t <= 0.0 && h.part::<Exit>() > h.t;
    let Some((t, n)) = within.then(|| super::entry_of(ray, h.cell)).flatten() else { return h };
    Hit { t, ..h }.orientation(|| n).placed(&Cast::point(*ray))
}

/// Where on a cell's surface `h` lies: the side it names and the place on it.
#[inline]
pub(crate) fn on(h: &Hit<Full>) -> (usize, [f32; 2]) {
    (side(h.part::<Orientation>()), h.part::<Place>())
}

/// Where a ray goes on behind the surface `h` it met: where it leaves it plus [`OFFSET`], in
/// units of its direction.
#[inline]
pub(crate) fn leaving(h: &Hit<Full>) -> f32 {
    h.part::<Exit>() + OFFSET
}

/// `ray` from `t` along it on.
#[inline]
pub(crate) fn from(ray: &Ray, t: f32) -> Ray {
    Ray { origin: [0, 1, 2].map(|k| ray.origin[k] + ray.dir[k] * t), dir: ray.dir }
}

/// The mean over `rays` rays, `ray(i)` the i-th, of the share of light going along each up to
/// `reach`, in the `N` numbers `numbers` makes of a surface's: without `panes` (transparency off) all or
/// nothing, every surface stopping it; with them what the surfaces met let through (the product of
/// their shares, summed exactly over the rays). The one statement of it for a technique casting
/// rays towards the lights or the open sky.
#[inline]
pub fn seen<I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized, S: Passes, const N: usize>(
    query: &Q, panes: Option<&Panes<B, S>>, reach: f32, rays: u32, ray: impl Fn(u32) -> Ray, numbers: impl Fn([f32; 3]) -> [f32; N],
) -> [f32; N] {
    let Some(panes) = panes else {
        let free = (0..rays).filter(|&i| query.cast(&ray(i), reach).is_none()).count();
        return [free as f32 / rays as f32; N];
    };
    let mut sums = [crate::mean::Exact::default(); N];
    for i in 0..rays {
        let share = panes.passing(&ray(i), reach, &numbers);
        (0..N).for_each(|k| sums[k].add(share[k], 1));
    }
    sums.map(|s| s.mean())
}

/// The share of light going along `ray` up to `reach` for the references, in `N` numbers: all where
/// it meets nothing of `query` and else nothing, or with `panes` of the surfaces [`met`] the
/// product in f64 of what `numbers` makes of the shares they let through, 0 where the list ends in one.
pub fn exactly<I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized, S: Passes, const N: usize>(
    query: &Q, panes: Option<&Panes<B, S>>, ray: &Ray, reach: f32, numbers: impl Fn([f32; 3]) -> [f64; N],
) -> [f64; N] {
    let Some(panes) = panes else {
        return [if query.cast(ray, reach).is_none() { 1.0 } else { 0.0 }; N];
    };
    let met = met(panes, panes.met(ray, reach), ray, |gone| reach - gone);
    let (last, before) = met.split_last().expect("the first");
    if last.way.h.material != 0 {
        return [0.0; N];
    }
    before.iter().fold([1.0; N], |out, met| {
        let s = numbers(panes.share(&met.way.h));
        std::array::from_fn(|k| out[k] * s[k])
    })
}

/// The share of light going along a ray in WGSL, one number, as `Panes::passing` states it:
/// `fn $self.passing(ray: Ray, reach: f32) -> f32`, for a node with the knob `layers` and an input
/// `query` whose hits hold their orientation and exit, holding what a hit `h` met along `r` lets
/// through, `fn $self.let_through(r: Ray, h: $type.query) -> f32`, and whether cells of a material
/// do, `fn $self.clear(material: u32) -> bool`. The next surface ([`Panes::behind`]):
/// `$self.behind`, where the ray came into what it starts within ([`entered`]): `$self.entered`.
macro_rules! passing_wgsl {
    () => {
        "
struct $self.Way { h: $type.query, ray: Ray, gone: f32 }

fn $self.entered(ray: Ray, h: $type.query) -> $type.query {
    if (h.material == 0u || h.t > 0.0 || h.exit <= h.t) { return h; }
    let cell = vec3<f32>(vec3<i32>(h.cx, h.cy, h.cz));
    var at = 0.0;
    var axis = -1;
    for (var a = 0; a < 3; a++) {
        if (ray.dir[a] == 0.0) { continue; }
        let t = (cell[a] + select(1.0, 0.0, ray.dir[a] > 0.0) - ray.origin[a]) / ray.dir[a];
        if (axis < 0 || t >= at) {
            at = t;
            axis = a;
        }
    }
    if (axis < 0) { return h; }
    var n = vec3<f32>(0.0);
    n[axis] = select(1.0, -1.0, ray.dir[axis] > 0.0);
    var out = h;
    out.t = min(at, 0.0);
    out.nx = n.x;
    out.ny = n.y;
    out.nz = n.z;
    return out;
}

// The hit along the ray from gone on; nothing beyond the reach.
fn $self.met(ray: Ray, gone: f32, reach: f32) -> $self.Way {
    var h = $query.cast(ray, max(reach - gone, 0.0));
    if (reach - gone < 0.0) { h.material = 0u; }
    return $self.Way(h, ray, gone);
}

fn $self.behind(way: $self.Way, reach: f32) -> $self.Way {
    var at = way;
    for (var i = 0; i < 4096; i++) {
        let t = at.h.exit + 0.0009765625;
        let next = $self.met(Ray(at.ray.origin + at.ray.dir * t, at.ray.dir), at.gone + t, reach);
        let inside = at.h.exit > at.h.t && next.h.exit > next.h.t;
        if (!(next.h.material != 0u && next.h.t <= 0.0 && inside && $self.clear(at.h.material) && $self.clear(next.h.material))) {
            return $self.Way($self.entered(next.ray, next.h), next.ray, next.gone);
        }
        at = next;
    }
    return at;
}

fn $self.passing(ray: Ray, reach: f32) -> f32 {
    let layers = max(u32($knob.layers), 1u);
    var left = 1.0;
    var way = $self.met(ray, 0.0, reach);
    for (var k = 1u; k <= layers; k++) {
        if (way.h.material == 0u) { return left; }
        left *= $self.let_through(way.ray, way.h);
        if (left == 0.0 || k == layers) { break; }
        way = $self.behind(way, reach);
    }
    return 0.0;
}
"
    };
}
pub(crate) use passing_wgsl;

/// A surface met along a ray, and the cells crossed on the way to it from the one before, with no
/// surface between them and it ([`Panes::behind`]).
pub struct Met {
    pub crossed: Vec<Way>,
    pub way: Way,
}

/// The surfaces met along a ray from `h`, met along `ray`, each with the ray it was met by: behind
/// each letting light through the next ([`Panes::behind`]), up to `reach` of how far the ray has
/// gone from `ray`'s origin, until a surface lets nothing through, nothing is met (a miss, listed
/// last), or `layers` were met.
pub fn met<J: Set, B: RayQuery<J> + ?Sized, S: Passes>(
    panes: &Panes<B, S>, h: Hit<Full>, ray: &Ray, reach: impl Fn(f32) -> f32,
) -> Vec<Met> {
    let mut met = vec![Met { crossed: vec![], way: Way::first(h, ray) }];
    while met.len() < panes.layers as usize {
        let last = &met[met.len() - 1].way;
        if last.h.material == 0 || panes.share(&last.h) == [0.0; 3] {
            break;
        }
        let mut crossed = vec![];
        let way = panes.behind(last, &reach, |c| crossed.push(*c));
        met.push(Met { crossed, way });
    }
    met
}

/// The colour seen along `ray`, whose first hit is `h`, each surface shaded by
/// `shade`: without `panes` (transparency off), the first surface alone; with it, of the surfaces
/// [`met`] along the ray, up to `reach` of how far it has gone, from the last the colour so far is
/// the surface's colour times the share it does not let through plus the colour behind it times the
/// share it lets through ([`Panes::share`]), each step an f64 one; the light let through the last
/// met is lost. The colour leaving surface i (from 1 on) arrives at the one before it as
/// `arrives(met, i, colour)`.
pub fn through<O: Members, J: Set, B: RayQuery<J> + ?Sized, S: Passes>(
    h: &Hit<O>, ray: &Ray, panes: Option<&Panes<B, S>>, reach: impl Fn(f32) -> f32, arrives: impl Fn(&[Met], usize, [f64; 3]) -> [f64; 3],
    shade: impl Fn(&Hit<Full>, &Ray) -> Rgb,
) -> Rgb {
    let h = h.kept_in(Full::NONE);
    let Some(panes) = panes else { return shade(&h, ray) };
    let met = met(panes, h, ray, reach);
    let mut out = [0.0f64; 3];
    for (i, Met { way, .. }) in met.iter().enumerate().rev() {
        let (c, s) = (shade(&way.h, &way.ray), panes.share(&way.h));
        out = [0, 1, 2].map(|j| c[j] as f64 * (1.0 - s[j] as f64) + out[j] * s[j] as f64);
        if i > 0 {
            out = arrives(&met, i, out);
        }
    }
    Rgb(out.map(|x| x as f32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::{Rules, nearest_cell_in};

    /// Solid cells, each with its material: 1 lets no light through, the others all of it.
    struct Cells(Vec<([i32; 3], u16)>);

    impl RayQuery<Full> for Cells {
        fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
            let h: Hit<Full> = nearest_cell_in(&self.0, ray, tmax, Rules::default(), Full::NONE)?;
            Some(h.with::<Exit>(|| crate::edges::ray_query::exit_of(ray, h.cell)))
        }
    }

    /// The first thing letting no light through along `ray` among `cells`, and where it is met.
    fn last(cells: &Cells, ray: &Ray) -> (Hit<Full>, [f32; 3]) {
        let share = |h: &Hit<Full>| if h.material > 1 { [1.0; 3] } else { [0.0; 3] };
        let panes = Panes::new(cells, 64, Lets { share, clear: |m| m > 1 });
        let met = met(&panes, panes.met(ray, 1000.0), ray, |gone| 1000.0 - gone);
        let way = met.last().expect("the first").way;
        (way.h, from(&way.ray, way.h.t).origin)
    }

    /// A floor under blocks letting light through, of two materials side by side, and a wall beside
    /// them.
    fn covered(blocks: bool) -> Cells {
        let floor = (-6..6).flat_map(|x| (-6..6).map(move |z| ([x, -1, z], 1)));
        let wall = (0..2).flat_map(|y| (0..2).map(move |z| ([2, y, z], 1)));
        let block = (0..8).map(|i| ([i & 1, i >> 1 & 1, i >> 2], 2 + (i & 1) as u16)).filter(|_| blocks);
        Cells(floor.chain(wall).chain(block).collect())
    }

    /// By hand: a ray coming in by the top of the blocks at (0.375, 2, 0.5) leaves them by their
    /// bottom at (0.625, 0, 0.5), on the floor's top; one coming in by their side at (0, 1.75, 0.5)
    /// leaves them at (2, 1.25, 0.5), on the wall's side.
    #[test]
    fn what_touches_a_block_seen_through_it_is_met_at_the_face_the_ray_crosses() {
        let cases = [
            ([0.25, 3.0, 0.5], [0.125, -1.0, 0.0], [0, -1, 0], [0.0, 1.0, 0.0], [0.625, 0.0, 0.5]),
            ([-1.0, 2.0, 0.5], [0.5, -0.125, 0.0], [2, 1, 0], [-1.0, 0.0, 0.0], [2.0, 1.25, 0.5]),
        ];
        for (origin, dir, cell, n, at) in cases {
            let ray = Ray { origin, dir };
            for blocks in [false, true] {
                let (h, p) = last(&covered(blocks), &ray);
                assert_eq!((h.cell, h.part::<Orientation>()), (cell, n), "blocks {blocks}");
                assert!((0..3).all(|k| (p[k] - at[k]).abs() < 1.0e-6), "blocks {blocks}: {p:?}, not {at:?}");
            }
        }
    }

    /// Along random rays the floor and the wall are met as if the blocks were not there: the cell,
    /// the orientation, the place and where on the side.
    #[test]
    fn behind_a_block_all_is_met_as_without_it() {
        let mut s = 77u64;
        let mut f = move || (mr_seeded::next(&mut s) >> 8) as f32 / 16_777_216.0;
        let (bare, blocks) = (covered(false), covered(true));
        let (mut touching, mut off) = (0, 0);
        for _ in 0..4000 {
            let origin = [f() * 6.0 - 5.0, 3.0 + f(), f() * 6.0 - 2.0];
            let to = [f() * 3.0 - 0.25, f() * 1.5 - 0.25, f() * 2.0];
            let ray = Ray { origin, dir: [0, 1, 2].map(|k| to[k] - origin[k]) };
            let ((a, p), (b, q)) = (last(&bare, &ray), last(&blocks, &ray));
            touching += u32::from(b.material == 1 && b.t <= 0.0);
            let near = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.0e-5);
            let same = a.cell == b.cell && a.part::<Orientation>() == b.part::<Orientation>();
            if !(same && near(&p, &q) && near(&a.part::<Place>(), &b.part::<Place>())) {
                // Only where the step a ray goes on by takes it past an edge.
                let step = ray.dir.map(|d| 2.0 * OFFSET * d.abs());
                let planes = (0..3).filter(|&k| (p[k] - p[k].round()).abs() <= step[k]).count();
                assert!(planes >= 2, "{ray:?}: {b:?} at {q:?}, without the blocks {a:?} at {p:?}");
                off += 1;
            }
        }
        assert!(touching > 1000 && off * 100 < touching, "{touching} met touching a block, {off} past an edge");
    }
}
