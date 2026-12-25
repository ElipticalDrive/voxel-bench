//! A shader reading pictures, stated once for every shader (as `ray_query::casting` is for
//! casters): its ports after its own ([`seen_ports`]: `pictures`, only with textures, then
//! what the filters read), its function's reads ([`seen_reads`]), the read of a surface's colour
//! ([`Seen::surface`] of a [`Spot`], which a hit gives; in WGSL [`seen_wgsl!`]) and the arguments
//! of its scalar code built together ([`seen_holdings!`], [`seen_code!`]). What the read takes of
//! a hit, its hits read by `ray_query::seeing`.
//!
//! The read chooses the filter by the features the node is made with: with mip levels (levels
//! fed on the port `levels`) the texel of the level the ray's footprint at the hit chooses
//! ([`levels`]); without, the nearest texel. A hit holding no footprint, or one of zero width (a
//! hit along a ray no camera made: a shadow or bounce ray, or no feature footprint), is read at
//! a point, level 0. So no shader names a filter: a filter added later is its feature, its ports
//! and its arm of the read here, in Rust and in WGSL, and a shader added later reads through
//! this whatever the filters.
use super::{levels::{self, Levels, Mipped}, pictures::{self, Textures, Textured}};
use crate::cone::Cone;
use crate::spot::Spot;
use mr_core::{Access, Io, Members, Port, Read, Vec3};

/// The ports a shader reading pictures takes after its own, in this order: `pictures` (only
/// with textures), `levels` (only with mip levels).
pub(crate) fn seen_ports() -> Vec<Port> {
    vec![pictures_port(), levels::port("levels")]
}

/// The port of the pictures alone (only with textures), of a reader taking no levels.
pub(crate) fn pictures_port() -> Port {
    super::super::port("pictures").reads("materials.pictures").only_with(crate::featured::TEXTURES).optional()
}

/// The reads of [`seen_ports`] for a function, the first at input `first`.
pub(crate) fn seen_reads(first: usize) -> Vec<Read> {
    (first..first + seen_ports().len()).map(|input| Read::Input { input, how: Access::AtAny }).collect()
}

/// What a shader reads of pictures, as its features chose: the textures (with textures) and
/// their levels (with mip levels); none of either, every surface its material's colour.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen<'a> {
    pictures: Option<&'a Textures>,
    levels: Option<&'a Levels>,
}

impl<'a> Seen<'a> {
    /// Of the values of [`seen_ports`], each where its feature is on (the scalar code built together).
    #[inline]
    pub fn of(pictures: Option<&'a pictures::Value>, levels: Option<&'a levels::Value>) -> Seen<'a> {
        Seen { pictures: pictures.map(|p| &**p), levels: levels.map(|l| &**l) }
    }

    /// Of the inputs of [`seen_ports`] of `io`, the first at `first`, each read where the node is
    /// made with its feature (`f`).
    pub fn read(io: &'a Io, f: &impl Members, first: usize) -> Seen<'a> {
        let pictures = f.holds::<Textured>().then(|| io.input::<pictures::Value>(first));
        let levels = f.holds::<Mipped>().then(|| io.input_if::<levels::Value>(first + 1)).flatten();
        Seen::of(pictures, levels)
    }

    /// The textures, for a read of them as data (none without textures).
    #[inline]
    pub fn textures(&self) -> Option<&'a Textures> {
        self.pictures
    }

    /// The colour of the surface met at `at` (a hit gives it): the material's colour, or where
    /// it has a picture at the place on the side met, the texel the filter in force reads there.
    /// With levels: the texel of the level the ray's footprint there chooses (the footprint in
    /// `f64` by its definition, [`levels::footprint64`]; zero width, level 0); else the nearest
    /// texel.
    #[inline]
    pub fn surface(&self, at: impl Into<Spot>, list: &[super::Material]) -> Vec3 {
        let s: Spot = at.into();
        match (self.pictures, self.levels) {
            (Some(p), Some(l)) if s.cone != Cone::POINT => {
                let foot = |size| levels::footprint64(size, f64::from(s.t), s.dir.map(f64::from), s.n.map(f64::from), s.cone);
                l.texel(p, s.material, s.side, s.place, foot).unwrap_or_else(|| super::colour(list, s.material))
            }
            _ => pictures::surface(list, self.pictures, s.material, || (s.side, s.place)),
        }
    }
}

/// `seen_holdings!([HOLDINGS] NAME<GENERICS>(ARGS) -> R; [FEATURES BEFORE] $(; [FEATURES AFTER])?)`: the
/// modules of `holdings!` (named by the caller, `[ray_query::holdings]`) for a shader reading
/// pictures, the read's features between
/// the two lists (their arguments those of [`seen_ports`], in that order), its generic `NAME` taking
/// one [`Seen`] in their place, after the arguments of the features before.
macro_rules! seen_holdings {
    ([$($m:tt)*] $f:ident <$($g:ident: $b:path),*> ($($a:ident: $t:ty),* $(,)?) -> $r:ty; [] $(; [$($post:tt)+])?) => {
        $crate::edges::the_world::materials::seen_holdings!(@group [$($m)*] [] [$(, $($post)+)?] $f<$($g: $b),*>($($a: $t),*) -> $r);
    };
    ([$($m:tt)*] $f:ident <$($g:ident: $b:path),*> ($($a:ident: $t:ty),* $(,)?) -> $r:ty; [$($pre:tt)+] $(; [$($post:tt)+])?) => {
        $crate::edges::the_world::materials::seen_holdings!(@group [$($m)*] [$($pre)+,] [$(, $($post)+)?] $f<$($g: $b),*>($($a: $t),*) -> $r);
    };
    (@group [$($m:tt)*] [$($pre:tt)*] [$($post:tt)*] $f:ident <$($g:ident: $b:path),*> ($($a:ident: $t:ty),*) -> $r:ty) => {
        $($m)*!($f<$($g: $b),*>($($a: $t),*) -> $r; [$($pre)*
            group $crate::edges::the_world::materials::Seen::of {
                textures: $crate::edges::the_world::materials::pictures::Textured
                    => pics: Option<&$crate::edges::the_world::materials::pictures::Value>,
                mip_levels: $crate::edges::the_world::materials::levels::Mipped
                    => mips: Option<&$crate::edges::the_world::materials::levels::Value>
            }
            $($post)*]);
    };
}
pub(crate) use seen_holdings;

/// `seen_code!([HOLDINGS_CODE] (HEAD); [FEATURES BEFORE] $(; [FEATURES AFTER])?)`: the code
/// naming the modules of [`seen_holdings!`] by `holdings_code!` (named by the caller,
/// `[ray_query::holdings_code]`; `HEAD` as it takes it before its features).
macro_rules! seen_code {
    ([$($m:tt)*] ($($head:tt)*); [$($pre:ident),*] $(; [$($post:ident),*])?) => {
        $($m)*!($($head)*; [$($pre,)* textures, mip_levels $($(, $post)*)?])
    };
}
pub(crate) use seen_code;

/// [`Seen::surface`] in WGSL, for `concat!` into a shader's WGSL (inside nothing: it states its
/// own `$with textures`), its hits on the port `$hits`: `$self.surface(h, c)` the colour of the
/// surface of hit `h` (holding its orientation and place) whose material's colour is `c`, called
/// only with textures. With mip levels, `$self.level_texel(m, side, place, t, dir, n, cone, c)`
/// the texel of the level the footprint (`levels_footprint`, the levels port's) chooses;
/// without, `$self.texel(m, side, place, c)` (`pictures::texel_wgsl!`).
macro_rules! seen_wgsl {
    ($hits:literal) => {
        concat!(
            "\n$with textures\n",
            $crate::edges::the_world::materials::pictures::texel_wgsl!(),
            "$with mip_levels\n",
            $crate::edges::the_world::materials::level_texel_wgsl!(),
            "$end
fn $self.surface(h: $type.", $hits, ", c: vec3<f32>) -> vec3<f32> {
    let n = vec3<f32>(h.nx, h.ny, h.nz);
    let place = vec2<f32>(h.u, h.v);
$with mip_levels
    var dir = vec3<f32>(0.0);
$holds ", $hits, ".direction
    dir = vec3<f32>(h.dx, h.dy, h.dz);
$end
    var cone = vec2<f32>(0.0);
$holds ", $hits, ".footprint
    cone = vec2<f32>(h.fw, h.fs);
$end
    return $self.level_texel(h.material, ray_query_side(n), place, h.t, dir, n, cone, c);
$else
    return $self.texel(h.material, ray_query_side(n), place, c);
$end
}
$end
"
        )
    };
}
pub(crate) use seen_wgsl;

/// The level read of [`seen_wgsl!`], its levels on the port `levels` (in the stored form
/// [`levels`] states): `$self.level_texel(m, side, place, t, dir, n, cone, c)`, as
/// [`Levels::texel`] reads with the footprint [`levels::footprint64`] states (in `f32`); a cone
/// of zero width, level 0: `$self.texel(m, side, place, c)`; `c` where it has no texture there.
macro_rules! level_texel_wgsl {
    () => {
        "fn $self.level_texel(m: u32, side: u32, place: vec2<f32>, t: f32, dir: vec3<f32>, n: vec3<f32>, cone: vec2<f32>, c: vec3<f32>) -> vec3<f32> {
    if ($count.pictures == 0u || $count.levels == 0u || (cone.x == 0.0 && cone.y == 0.0)) { return $self.texel(m, side, place, c); }
    if (m == 0u || m > $any.pictures(0u).w) { return c; }
    let f = 1u + 5u * (6u * (m - 1u) + side);
    let id = $any.pictures(f).w;
    if (id == 0u || id > $any.levels(0u).w) { return $self.texel(m, side, place, c); }
    let foot = levels_footprint(max($any.pictures(f + 3u).w, $any.pictures(f + 4u).w), t, dir, n, cone);
    let count = $any.levels(2u * id).w;
    if (!(foot > 1.0) || count == 0u) { return $self.texel(m, side, place, c); }
    let l = min(u32(min(floor(log2(foot)), 64.0)), count);
    if (l == 0u) { return $self.texel(m, side, place, c); }
    let head = 2u + 2u * $any.levels(0u).w + 3u * ($any.levels(2u * id - 1u).w + l - 1u);
    let w = $any.levels(head + 1u).w;
    let hh = $any.levels(head + 2u).w;
    if (w == 0u || hh == 0u) { return c; }
    let x = min(u32(place.x * f32(w)), w - 1u);
    let y = min(u32(place.y * f32(hh)), hh - 1u);
    let i = $any.levels(head).w + 3u * (y * w + x);
    return vec3<f32>(bitcast<f32>($any.levels(i).w), bitcast<f32>($any.levels(i + 1u).w), bitcast<f32>($any.levels(i + 2u).w));
}
"
    };
}
pub(crate) use level_texel_wgsl;
