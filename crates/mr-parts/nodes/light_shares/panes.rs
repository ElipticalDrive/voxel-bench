//! Rays towards a light going on through surfaces letting light through (`ray_query::panes`): the
//! share of light going along one, and the share of a light seen by several across it ([`seen`],
//! [`across`]), for every technique casting rays towards the lights; and the same in WGSL, where
//! every surface stops a ray ([`seen_wgsl!`]).
use crate::edges::{
    light_share,
    ray_query::{RayQuery, Set, panes::{Panes, Passes, Way}},
    the_world::lighting::{lights::{self, Light}, sky::sun},
};
use mr_core::Ray;

/// The share of light going along `ray` from its origin up to `reach`, in `N` numbers
/// ([`light_share::numbers`]): 1 where it meets nothing, else the product of the shares the surfaces
/// met let through, 0 once one lets nothing through or `layers` surfaces were met. Each step
/// an f32 one.
#[inline]
fn passing<I: Set, Q: RayQuery<I> + ?Sized, S: Passes, const N: usize>(
    panes: &Panes<Q, S>, ray: &Ray, reach: f32,
) -> [f32; N] {
    let mut left = [1.0f32; N];
    let mut way = Way::first(panes.met(ray, reach), ray);
    for k in 1..=panes.layers {
        if way.h.material == 0 {
            return left;
        }
        let s: [f32; N] = light_share::numbers(panes.share(&way.h));
        (0..N).for_each(|k| left[k] *= s[k]);
        if left == [0.0; N] || k == panes.layers {
            break;
        }
        way = panes.behind(&way, |gone| reach - gone, |_| {});
    }
    [0.0; N]
}

/// The share of `light` seen from `origin`, in `N` numbers ([`light_share::numbers`]): the mean over
/// `rays` rays, ray `i` along `dir(i)` up to the light ([`lights::reach`], a direction light's
/// `far`), of what goes along each: without `panes` (transparency off) all or nothing, every surface stopping it; with them
/// the light the surfaces met let through (the product of their shares, summed exactly over the
/// rays). The one statement of it for a technique casting rays towards the lights.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn seen<I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized, S: Passes, const N: usize>(
    query: &Q, panes: Option<&Panes<B, S>>, origin: [f32; 3], light: &Light, far: f32, rays: u32, dir: impl Fn(u32) -> [f32; 3],
) -> [f32; N] {
    let reach = lights::reach(light, origin, far);
    let ray = |i| Ray { origin, dir: dir(i) };
    let Some(panes) = panes else {
        let free = (0..rays).filter(|&i| query.cast(&ray(i), reach).is_none()).count();
        return [free as f32 / rays as f32; N];
    };
    let mut sums = [crate::mean::Exact::default(); N];
    for i in 0..rays {
        let share: [f32; N] = passing(panes, &ray(i), reach);
        (0..N).for_each(|k| sums[k].add(share[k], 1));
    }
    sums.map(|s| s.mean())
}

/// The share of `light` seen from `origin`, `d` the direction towards it, at pixel `px` ([`seen`]):
/// by `rays` rays across its extent where `across` (made with the feature `extent`), ray i along
/// d + x u + y v, (u, v) its `lights::extent` and (x, y) the pixel's place i on its shape
/// (`lights::Shape::place` over 2048), each step an f32 one; else, or of no extent, by one ray
/// along `d`. By a query of hits holding `I`, through `panes` where given.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn across<I: Set, Q: RayQuery<I> + ?Sized, J: Set, B: RayQuery<J> + ?Sized, S: Passes, const N: usize>(
    query: &Q, panes: Option<&Panes<B, S>>, origin: [f32; 3], light: &Light, far: f32, d: [f32; 3], px: [u32; 2], rays: u32, across: bool,
) -> [f32; N] {
    let one = || seen(query, panes, origin, light, far, 1, |_| d);
    if !across {
        return one();
    }
    let (u, v) = lights::extent(light, origin);
    if u.iter().chain(&v).all(|&c| c == 0.0) {
        return one();
    }
    seen(query, panes, origin, light, far, rays, |i| {
        let [a, b] = lights::shape(light).place(px, i);
        let (x, y) = (a as f32 * (1.0 / sun::HALF as f32), b as f32 * (1.0 / sun::HALF as f32));
        [0, 1, 2].map(|k| d[k] + (x * u[k] + y * v[k]))
    })
}

/// [`across`] in WGSL, every surface stopping a ray, so one number:
/// `fn $self.seen(px: vec2<u32>, origin: vec3<f32>, l: Light, d: vec3<f32>) -> f32`, for a node
/// with the knob `rays`, the feature `extent` and an input `query`, holding `hash_wgsl!`,
/// `place_wgsl!` and `quotient_wgsl!`.
macro_rules! seen_wgsl {
    () => {
        "
// A light of no extent: one ray along d (one cast site only: a second one beside the loop's
// kept the GPU from ending).
// Made without the feature extent: the same, every light of no extent.
fn $self.seen(px: vec2<u32>, origin: vec3<f32>, l: Light, d: vec3<f32>) -> f32 {
    let e = light_extent(l, origin);
    let u = e[0];
    let v = e[1];
$with extent
    let none = all(u == vec3<f32>(0.0)) && all(v == vec3<f32>(0.0));
$else
    let none = true;
$end
    let reach = light_reach(l, origin, $knob.light_reach);
    let rays = select(clamp(u32($knob.rays), 1u, 16u), 1u, none);
    var free = 0;
    for (var i = 0u; i < rays; i++) {
        let p = $self.place(px, i, light_shape(l));
        let x = f32(p.x) * (1.0 / 2048.0);
        let y = f32(p.y) * (1.0 / 2048.0);
        let dir = select(d + (x * u + y * v), d, none);
        let q = $query.cast(Ray(origin, dir), reach);
        if (q.material == 0u) { free += 1; }
    }
    return $self.quotient(free, i32(rays));
}
"
    };
}
pub(crate) use seen_wgsl;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::ray_query::{Hit, Plain};

    /// As far as a light reaches here.
    const FAR: f32 = 1000.0;

    /// A roof: the plane y = 1 over x from `from` to `to` (every z), met within tmax.
    struct Roof {
        from: f32,
        to: f32,
    }

    impl RayQuery<Plain> for Roof {
        fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Plain>> {
            if ray.dir[1] <= 0.0 {
                return None;
            }
            let t = (1.0 - ray.origin[1]) / ray.dir[1];
            let x = ray.origin[0] + ray.dir[0] * t;
            (t <= tmax && x >= self.from && x <= self.to).then_some(Hit { material: 1, ..Hit::MISS })
        }
    }

    /// The share of `sun` seen at `p` under `roof` by `rays` rays across it at pixel `px`.
    fn share(roof: &Roof, p: [f32; 3], sun: &Light, px: [u32; 2], rays: u32) -> f32 {
        let dir = lights::toward(sun, p);
        let [s] = across::<Plain, _, Plain, Roof, _, 1>(roof, None::<&Panes<Roof>>, p, sun, FAR, dir, px, rays, true);
        s
    }

    /// In the open the whole sun, under a roof far wider than the disc none, at a shadow's edge
    /// strictly between at a radius above 0 (and wholly one or the other at radius 0).
    #[test]
    fn open_roofed_and_at_the_edge() {
        let seen = |from, to, radius: f32, rays| {
            let sun = Light::direction([0.0, 1.0, 0.0], [1.0; 3], 2.0 * radius.atan());
            share(&Roof { from, to }, [0.0, 0.0, 0.25], &sun, [3, 5], rays)
        };
        for rays in [1, 4, 8, 16] {
            assert_eq!(seen(1.0e9, 2.0e9, 0.0625, rays), 1.0);
            assert_eq!(seen(-100.0, 100.0, 0.0625, rays), 0.0);
        }
        for rays in [4, 8, 16] {
            let s = seen(0.0, 100.0, 0.0625, rays);
            assert!(s > 0.0 && s < 1.0, "{rays} rays at the edge: {s}");
        }
        assert!([0.0, 1.0].contains(&seen(0.0, 100.0, 0.0, 16)));
    }

    /// Angular size 0 is one ray along the light's direction, whatever `rays` says: random suns,
    /// roofs and points.
    #[test]
    fn angular_size_0_is_one_shadow_ray() {
        let mut s = 4242u64;
        let mut f = move || (mr_seeded::next(&mut s) >> 8) as f32 / 16_777_216.0;
        let mut hidden = 0;
        for i in 0..4000 {
            let d = lights::unit([f() * 2.0 - 1.0, f() + 1.0 / 16.0, f() * 2.0 - 1.0]);
            let sun = Light::direction(d, [1.0; 3], 0.0);
            let from = f() * 4.0 - 2.0;
            let roof = Roof { from, to: from + f() * 8.0 };
            let origin = [f() * 4.0 - 2.0, f() * 0.5, f()];
            let one = if roof.cast(&Ray { origin, dir: d }, FAR).is_none() { 1.0 } else { 0.0 };
            hidden += u32::from(one == 0.0);
            assert_eq!(share(&roof, origin, &sun, [i % 320, i % 200], 1 + i % 16), one, "case {i}");
        }
        assert!(hidden > 400 && hidden < 3600, "{hidden} hidden");
    }
}
