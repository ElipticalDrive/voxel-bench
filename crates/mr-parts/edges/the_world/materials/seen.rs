//! A shader reading pictures, stated once for every shader (as `ray_query::casting` is for
//! casters): its ports after its own ([`seen_ports`]: `pictures`, only with textures, then
//! what the filters read), its function's reads ([`seen_reads`]), the read of a surface's colour
//! ([`Seen::surface`] of a [`Spot`], which a hit gives; in WGSL [`seen_wgsl!`]) and the arguments
//! of its scalar code built together ([`seen_holdings!`], [`seen_code!`]). What the read takes of
//! a hit, its hits read by `ray_query::seeing`.
//!
//! A node handing over an open function keeps what it reads ([`Kept`], stated by [`kept_featured!`]
//! and [`kept_code!`]); both read a picture through its mapping by the one value [`Shown`], which
//! holds whether the coordinates the corners state count (the feature `fractional_coordinates`,
//! declared by [`pictures_port`]): no shader names it.
//!
//! The read chooses the filter by the features the node is made with: with mip levels (levels
//! fed on the port `levels`) the texel of the level the ray's footprint at the hit chooses
//! ([`levels`]), or the mean of as many samples along the footprint's long side as the view's knob
//! `anisotropy` lets it take (the value of the feature's member, a constant of built code); without,
//! the nearest texel. A hit holding no footprint, or one of zero width (a
//! hit along a ray no camera made: a shadow or bounce ray, or no feature footprint), is read at
//! a point, level 0. So no shader names a filter: a filter added later is its feature, its ports
//! and its arm of the read here, in Rust and in WGSL, and a shader added later reads through
//! this whatever the filters.
use super::{levels::{self, Levels, Mipped}, pictures::{self, Fractional, Shown, Textured}};
use crate::cone::Cone;
use crate::spot::Spot;
use mr_core::{Access, Has, Io, Members, Port, Read, Vec3};

/// The ports a shader reading pictures takes after its own, in this order: `pictures` (only
/// with textures), `levels` (only with mip levels).
pub(crate) fn seen_ports() -> Vec<Port> {
    vec![pictures_port(), levels::port("levels")]
}

/// The port of the pictures alone (only with textures), of a reader taking no levels; with the
/// feature `fractional_coordinates` they are read at the coordinates stated.
pub(crate) fn pictures_port() -> Port {
    super::super::port("pictures")
        .reads("materials.pictures")
        .reads_with("materials.pictures", pictures::FRACTIONAL_COORDINATES)
        .only_with(crate::featured::TEXTURES)
        .optional()
}

/// The reads of [`seen_ports`] for a function, the first at input `first`.
pub(crate) fn seen_reads(first: usize) -> Vec<Read> {
    (first..first + seen_ports().len()).map(|input| Read::Input { input, how: Access::AtAny }).collect()
}

/// The features of the read of pictures, every one held, before those of `R`: for a node stating its
/// set itself.
pub(crate) type Features<R> = Has<Textured, Has<Fractional, Has<Mipped, R>>>;

/// What a shader reads of pictures, as its features chose: the textures (with textures) and
/// their levels (with mip levels); none of either, every surface its material's colour.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen<'a> {
    pictures: Option<Shown<'a>>,
    levels: Option<(&'a Levels, i64)>,
}

impl<'a> Seen<'a> {
    /// Of the values of [`seen_ports`], each where its feature is on (the scalar code built together),
    /// `fractional` with fractional coordinates, the levels beside the most samples a read takes.
    #[inline]
    pub fn of(pictures: Option<&'a pictures::Value>, fractional: bool, levels: Option<(&'a levels::Value, i64)>) -> Seen<'a> {
        Seen { pictures: pictures.map(|p| Shown::of(p, fractional)), levels: levels.map(|(l, most)| (&**l, most)) }
    }

    /// Of the inputs of [`seen_ports`] of `io`, the first at `first`, each read where the node is
    /// made with its feature (`f`).
    pub fn read(io: &'a Io, f: &impl Members, first: usize) -> Seen<'a> {
        let pictures = f.holds::<Textured>().then(|| io.input::<pictures::Value>(first));
        let levels = f.get::<Mipped>().and_then(|most| Some((io.input_if::<levels::Value>(first + 1)?, most)));
        Seen::of(pictures, f.holds::<Fractional>(), levels)
    }

    /// The textures, for a read of them as data (none without textures).
    #[inline]
    pub fn textures(&self) -> Option<Shown<'a>> {
        self.pictures
    }

    /// The colour of the surface met at `at` (a hit gives it): the material's colour, or where
    /// it has a picture at the place on the side met, the texel the filter in force reads there; of
    /// a hit stating its own place in the map ([`crate::spot::InPicture`]) the texel there, filtered alike.
    /// With levels: the texel of the level the ray's footprint there chooses (the footprint in
    /// `f64` by its definition, [`levels::footprint64`]; zero width, level 0), or on a block's face
    /// the mean of the samples along it the view lets the read take ([`Levels::along`]); else the
    /// nearest texel.
    #[inline]
    pub fn surface(&self, at: impl Into<Spot>, list: &[super::Material]) -> Vec3 {
        let s: Spot = at.into();
        let levels = self.levels.filter(|_| s.cone != Cone::POINT);
        let foot = |texels| levels::footprint64(texels, f64::from(s.t), s.dir.map(f64::from), s.n.map(f64::from), s.cone);
        if let (Some(p), stated @ 1..) = (self.pictures, s.mapped.picture) {
            let texel = stated.checked_sub(2).and_then(|n| levels.map_or_else(|| p.at(n, s.mapped.at), |(l, _)| l.at(p, n, &s.mapped, foot)));
            return texel.unwrap_or_else(|| super::colour(list, s.material));
        }
        match (self.pictures, levels) {
            (Some(p), Some((l, most))) => {
                let seen = if most > 1 {
                    let axes = levels::axes(s.side, f64::from(s.t), s.dir.map(f64::from), s.n.map(f64::from), s.cone);
                    l.along(p, s.material, s.side, s.place, axes, most)
                } else {
                    l.texel(p, s.material, s.side, s.place, foot)
                };
                seen.unwrap_or_else(|| super::colour(list, s.material))
            }
            _ => pictures::surface(list, self.pictures, s.material, || (s.side, s.place)),
        }
    }
}

/// What an open function keeps of pictures, as its node's features chose: the textures (with
/// textures), read at a point.
#[derive(Clone, Debug, Default)]
pub struct Kept {
    pictures: Option<pictures::Value>,
    fractional: bool,
}

impl Kept {
    /// Of the value of [`pictures_port`], given with textures; `fractional` with fractional
    /// coordinates.
    #[inline]
    pub fn of(pictures: Option<&pictures::Value>, fractional: bool) -> Kept {
        Kept { pictures: pictures.cloned(), fractional }
    }

    /// Of the input `input` of `io` ([`pictures_port`]), read where the node is made with
    /// textures (`f`).
    pub fn read(io: &Io, f: &impl Members, input: usize) -> Kept {
        Kept::of(f.holds::<Textured>().then(|| io.input_if::<pictures::Value>(input)).flatten(), f.holds::<Fractional>())
    }

    /// The pictures kept, as a shader reads them.
    #[inline]
    pub fn seen(&self) -> Seen<'_> {
        Seen::of(self.pictures.as_ref(), self.fractional, None)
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
                fractional_coordinates: $crate::edges::the_world::materials::pictures::Fractional,
                mip_levels: $crate::edges::the_world::materials::levels::Mipped
                    => with mips: Option<&$crate::edges::the_world::materials::levels::Value>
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
        $($m)*!($($head)*; [$($pre,)* textures, fractional_coordinates, mip_levels(anisotropy) $($(, $post)*)?])
    };
}
pub(crate) use seen_code;

/// `kept_featured!(NAME<GENERICS>(ARGS) -> R; [FEATURES BEFORE]; [FEATURES AFTER])`: the module of
/// `featured!(..; open)` for a component keeping pictures for its open function, the read's
/// features between the two lists, its generic `NAME` taking one [`Kept`] in their place.
macro_rules! kept_featured {
    ($($f:ident),+ <$($g:ident: $b:path),*> ($($a:ident: $t:ty),* $(,)?) -> $r:ty; [$($($pre:tt)+)?]; [$($($post:tt)+)?]) => {
        $crate::featured::featured!($($f),+ <$($g: $b),*>($($a: $t),*) -> $r; [$($($pre)+,)?
            group $crate::edges::the_world::materials::Kept::of {
                textures: $crate::edges::the_world::materials::pictures::Textured
                    => pics: Option<&$crate::edges::the_world::materials::pictures::Value>,
                fractional_coordinates: $crate::edges::the_world::materials::pictures::Fractional
            }
            $(, $($post)+)?]; open);
    };
}
pub(crate) use kept_featured;

/// `kept_code!("NAMES"; [FEATURES BEFORE]; [FEATURES AFTER])`: the code naming the module of
/// [`kept_featured!`] (`featured_code!`, its names as there).
macro_rules! kept_code {
    ($f:literal $(and $more:literal)*; [$($pre:ident),*]; [$($post:ident),*]) => {
        $crate::featured::featured_code!($f $(and $more)*; [$($pre,)* textures, fractional_coordinates $(, $post)*])
    };
}
pub(crate) use kept_code;

/// WGSL naming the features of the read of pictures in a function they change nothing of, for
/// `concat!`: `WHY` says why.
macro_rules! unread_wgsl {
    ($why:literal) => {
        concat!("$with textures\n    // ", $why, "\n$end\n$with fractional_coordinates\n    // ", $why, "\n$end\n")
    };
}
pub(crate) use unread_wgsl;

/// [`Seen::surface`] in WGSL, for `concat!` into a shader's WGSL (inside nothing: it states its
/// own `$with textures`), its hits on the port `$hits`: `$self.surface(h, c)` the colour of the
/// surface of hit `h` (holding its orientation and place) whose material's colour is `c`, called
/// only with textures. With mip levels, `$self.level_texel(m, side, place, t, dir, n, cone, c)`
/// the texel of the level the footprint (`levels_footprint`, the levels port's) chooses;
/// without, `$self.texel(m, side, place, c)` (`pictures::texel_wgsl!`). A hit stating its place in
/// the map is read there: `$self.stated_texel(n, at, c)` (`pictures::stated_texel_wgsl!`), with mip
/// levels `$self.stated_level_texel(n, at, stretch, t, dir, n, cone, c)`.
macro_rules! seen_wgsl {
    ($hits:literal) => {
        concat!(
            "\n$with textures\n",
            $crate::edges::the_world::materials::pictures::texel_wgsl!(),
            "$with mip_levels\n",
            $crate::edges::the_world::materials::level_texel_wgsl!(),
            "$end
$holds ", $hits, ".mapped
",
            $crate::edges::the_world::materials::pictures::stated_texel_wgsl!(),
            "$with mip_levels
",
            $crate::edges::the_world::materials::stated_level_texel_wgsl!(),
            "$end
$end
fn $self.surface(h: $type.", $hits, ", c: vec3<f32>) -> vec3<f32> {
$holds ", $hits, ".mapped
    if (h.tex == 1u) { return c; }
$end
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
$holds ", $hits, ".mapped
    if (h.tex > 1u) {
        return $self.stated_level_texel(h.tex - 2u, vec2<f32>(h.tu, h.tv), vec2<f32>(h.su, h.sv), h.t, dir, n, cone, c);
    }
$end
    return $self.level_texel(h.material, ray_query_side(n), place, h.t, dir, n, cone, c);
$else
$holds ", $hits, ".mapped
    if (h.tex > 1u) { return $self.stated_texel(h.tex - 2u, vec2<f32>(h.tu, h.tv), c); }
$end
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
/// of zero width, level 0: `$self.texel(m, side, place, c)`; `c` where it has no texture there. With
/// the view's `anisotropy` above 1 (a constant of the code, nothing of it left at 1) as
/// [`Levels::along`] reads; `$self.sampled(m, f, id, side, place, l, c)` one sample, of level `l`.
/// `$self.level(id, foot)` the level the footprint `foot` chooses of the texture of number plus one
/// `id`, `$self.nearest(id, l, p, c)` the texel of its level `l` nearest the coordinates `p`.
macro_rules! level_texel_wgsl {
    () => {
        "fn $self.level_texel(m: u32, side: u32, place: vec2<f32>, t: f32, dir: vec3<f32>, n: vec3<f32>, cone: vec2<f32>, c: vec3<f32>) -> vec3<f32> {
    if ($count.pictures == 0u || $count.levels == 0u || (cone.x == 0.0 && cone.y == 0.0)) { return $self.texel(m, side, place, c); }
    let f = $self.mapping(m, side);
    if (f == 0u) { return c; }
    let id = $any.pictures(f).w;
    if (id > $any.levels(0u).w) { return $self.texel(m, side, place, c); }
    let r = $self.rect(id);
$with fractional_coordinates
    let s = $self.face_steps(f, side, place);
    let texels = max(f32(r.z) * length(s.xz), f32(r.w) * length(s.yw));
$else
    let s = select(vec4<f32>(1.0, 0.0, 0.0, 1.0), vec4<f32>(0.0, 1.0, 1.0, 0.0), ($any.pictures(f + 1u).w & 1u) != 0u);
    let texels = f32(max(r.z, r.w));
$end
    var foot = levels_footprint(texels, t, dir, n, cone);
    if ($knob.anisotropy > 1) {
        let way = levels_way(side, dir);
        let long = levels_footprint(1.0, t, dir, n, cone) * way;
        let wide = (cone.x + cone.y * t * length(dir)) * vec2<f32>(-way.y, way.x);
        let size = vec2<f32>(f32(r.z), f32(r.w));
        let a = length(size * (long.x * s.xy + long.y * s.zw));
        let b = length(size * (wide.x * s.xy + wide.y * s.zw));
        let axis = select(long, wide, b > a);
        foot = max(a, b);
        let short = min(a, b);
        if (foot > short) {
            var taps = i32($knob.anisotropy);
            if (foot < short * f32($knob.anisotropy)) { taps = i32(ceil(foot / short)); }
            let l = $self.level(id, foot / f32(taps));
            let on = levels_within(levels_within(vec2<f32>(-0.5, 0.5), place.x, axis.x), place.y, axis.y);
            var sum = vec3<f32>(0.0);
            for (var i = 0; i < $knob.anisotropy; i++) {
                if (i >= taps) { break; }
                let at = place + (on.x + (on.y - on.x) * (f32(i) + 0.5) / f32(taps)) * axis;
                sum += $self.sampled(m, f, id, side, clamp(at, vec2<f32>(0.0), vec2<f32>(1.0)), l, c);
            }
            return sum / f32(taps);
        }
    }
    return $self.sampled(m, f, id, side, place, $self.level(id, foot), c);
}
fn $self.sampled(m: u32, f: u32, id: u32, side: u32, place: vec2<f32>, l: u32, c: vec3<f32>) -> vec3<f32> {
    if (l == 0u) { return $self.texel(m, side, place, c); }
    return $self.nearest(id, l, $self.coordinates(f, side, place), c);
}
fn $self.level(id: u32, foot: f32) -> u32 {
    if (!(foot > 1.0)) { return 0u; }
    return min(u32(min(floor(log2(foot)), 64.0)), $any.levels(2u * id).w);
}
fn $self.nearest(id: u32, l: u32, p: vec2<f32>, c: vec3<f32>) -> vec3<f32> {
    let head = 2u + 2u * $any.levels(0u).w + 3u * ($any.levels(2u * id - 1u).w + l - 1u);
    let w = $any.levels(head + 1u).w;
    let hh = $any.levels(head + 2u).w;
    if (w == 0u || hh == 0u) { return c; }
    let x = min(u32(p.x * f32(w)), w - 1u);
    let y = min(u32(p.y * f32(hh)), hh - 1u);
    let i = $any.levels(head).w + 3u * (y * w + x);
    return vec3<f32>(bitcast<f32>($any.levels(i).w), bitcast<f32>($any.levels(i + 1u).w), bitcast<f32>($any.levels(i + 2u).w));
}
"
    };
}
pub(crate) use level_texel_wgsl;

/// The level read of a place a hit states, after [`level_texel_wgsl!`] and
/// `pictures::stated_texel_wgsl!`: `$self.stated_level_texel(k, at, stretch, t, dir, n, cone, c)`,
/// as [`Levels::at`] reads texture `k`; a cone of zero width, level 0.
macro_rules! stated_level_texel_wgsl {
    () => {
        "fn $self.stated_level_texel(k: u32, at: vec2<f32>, stretch: vec2<f32>, t: f32, dir: vec3<f32>, n: vec3<f32>, cone: vec2<f32>, c: vec3<f32>) -> vec3<f32> {
    if ($count.pictures == 0u || $count.levels == 0u || (cone.x == 0.0 && cone.y == 0.0)) { return $self.stated_texel(k, at, c); }
    if (k >= $any.levels(0u).w) { return $self.stated_texel(k, at, c); }
    let r = $self.rect(k + 1u);
    let texels = max(f32(r.z) * stretch.x, f32(r.w) * stretch.y);
    let l = $self.level(k + 1u, levels_footprint(texels, t, dir, n, cone));
    if (l == 0u) { return $self.stated_texel(k, at, c); }
    return $self.nearest(k + 1u, l, $self.stated_held(at), c);
}
"
    };
}
pub(crate) use stated_level_texel_wgsl;
