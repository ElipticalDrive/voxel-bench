//! A component supporting features inside itself states each once: the features asked of a
//! node are one set ([`mr_core::Set`], each feature a member whose value is what it brings), its
//! element functions are generic over its members ([`mr_core::Members`]) and do each feature's
//! work where held ([`mr_core::Members::get`]), its node object is made once with the set known
//! at run time ([`mr_core::made_with`]), and its scalar code per set asked comes from one statement
//! of the features: [`featured`] makes the modules, [`featured_code`] names the one the node's
//! features choose. Components whose ray queries'
//! hits hold parts state their features in `ray_query::holdings!` and `holdings_code!` alike.
//!
//! The statement lists each feature as `NAME: TYPE`, or `NAME: TYPE => ARG: &T` where the input
//! existing only with it is read (its element or value `T`, the feature's value, a copy), or
//! `NAME: TYPE => ref ARG: &T` where that input is passed by reference instead (a value not to
//! be copied, the member's value then saying only that the feature is on): the name is the
//! feature's, the type its member (`ElementPart`, its name the same), the argument the one the
//! scalar convention passes for that read. The features' arguments come after the others, in the
//! order the features are listed. The generic element function takes, after the set, an
//! `Option<&T>` per feature passed by reference, in the order listed: `None` where it is off,
//! where on the argument the scalar convention passes (`&T`, or `Option<&T>` of an optional
//! input, then stated so) made one.
// Some macros serve only components without ray queries, of which the library may have none.
#![allow(unused_macros, unused_imports)]

use mr_core::{Feature, TypePart};

use crate::image::COLOUR;

/// How much of a light is seen from a point: the kind of information a light's share carries
/// (`edges::light_share`), apart from the colour made of it.
pub(crate) const LIGHT_SEEN: mr_core::Kind =
    mr_core::Kind { name: "light seen", doc: "how much of a light is seen from a point, what lies between taken away" };

/// The light arriving at a surface from other surfaces: the kind of information what a technique
/// finding it gives carries (`edges::arriving_light`), apart from the colour made of it.
pub(crate) const LIGHT_ARRIVING: mr_core::Kind =
    mr_core::Kind { name: "light arriving", doc: "the light arriving at a surface from other surfaces, their colours in it" };

/// Lighting: the light falling on a face by its side, and the sky where a ray meets nothing.
/// Without it a face shows its material's colour as it is and a miss is black; a port reading
/// lights exists only with it.
pub const LIGHTING: Feature = Feature {
    name: "lighting",
    doc: "light on each face by the side it faces, the sky on a miss; without it: material colours as they are, a miss black",
    concerns: &[COLOUR],
};

/// Textures: a picture on the faces of a block in place of its material's one flat colour.
/// Without it every face shows its material's colour; a port reading pictures exists only with
/// it.
pub const TEXTURES: Feature = Feature {
    name: "textures",
    doc: "a picture on the faces of blocks, the texel at the place hit in place of the material's flat colour; without it: flat colours",
    concerns: &[COLOUR, LIGHT_ARRIVING],
};

/// Fractional coordinates: a face shows its texture at the coordinates its corners state, a part of
/// the picture where they cover a part, repeated where they pass its edge. Without it a face shows
/// its texture once, whole (`edges::the_world::materials::pictures`).
pub(crate) const FRACTIONAL_COORDINATES: Feature = Feature {
    name: "fractional_coordinates",
    doc: "with textures, a face showing its texture at the coordinates its corners state, a part of the picture or the picture repeated; without it: the picture once, whole",
    concerns: &[COLOUR, LIGHT_ARRIVING],
};

/// Transparency: a material letting through a share of the light, a number of its own that a
/// texture may refine (`edges::the_world::materials::transmission`); what lies behind is seen
/// through it, and a light behind shines through it. Without it every surface is opaque.
pub(crate) const TRANSPARENCY: Feature = Feature {
    name: "transparency",
    doc: "a surface letting through its material's share of light (a number, a texture refining it), what lies behind seen and lit through it; without it: every surface opaque",
    concerns: &[COLOUR, LIGHT_SEEN, LIGHT_ARRIVING],
};

/// Media: the world's media ([`crate::edges::the_world::lighting::media`]) between the eye and
/// what it sees, taking light away and scattering it in. Without it the view is seen as if
/// through empty space.
pub const MEDIA: Feature = Feature {
    name: "media",
    doc: "the world's media between the eye and what it sees, taking light away and scattering it in; without it: empty space",
    concerns: &[COLOUR],
};

/// Media between surfaces: where a view goes on through surfaces, the light of each dimmed by the
/// media before that surface alone, the shading asking what they do over the stretches behind the
/// first (`edges::medium_stretch`). Without it the media of the whole ray are applied to the
/// finished colour, so any shading goes with them.
pub(crate) const MEDIA_BETWEEN_SURFACES: Feature = Feature {
    name: "media_between_surfaces",
    doc: "with media, the light of each surface seen through others taken away and scattered in by the media before that surface alone; without it: by those of the whole ray, on the finished colour",
    concerns: &[COLOUR],
};

/// Textures on meshes: each corner of a triangle holds the texture it shows and its coordinates
/// there, in the picture's own units (the triangles' part `coordinates`), and a hit on one its
/// place in the texture map (the hits' part `mapped`), a feature of its own beside [`TEXTURES`].
/// Without it a triangle holds no coordinates and shows its material as a block's face does.
pub const MESH_TEXTURES: Feature = Feature {
    name: "mesh_textures",
    doc: "texture coordinates on the corners of triangles, into the world's one texture map, with textures a mesh showing its texels by them; without it: triangles hold none",
    concerns: &[COLOUR, LIGHT_ARRIVING],
};

/// Mip levels: with textures, a texture seen far away or aslant shows the mean of its texels
/// under the pixel, from the texture's level of means whose texels the pixel covers about one
/// of; without it (or no levels fed): the nearest texel. A port reading levels exists only with
/// it and with textures.
pub const MIP_LEVELS: Feature = Feature {
    name: "mip_levels",
    doc: "with textures, a texture far away or aslant showing the mean of its texels under the pixel (its level of means by the pixel's footprint); without it: the nearest texel",
    concerns: &[COLOUR],
};

/// Footprint: a texture read covers the ray's footprint at the hit, its width there as its
/// camera stated it (the part `footprint` of hits, given by whoever casts the ray); without it
/// every read is a sample at a point, zero width. A port reading the footprint declares it.
pub const FOOTPRINT: Feature = Feature {
    name: "footprint",
    doc: "a texture read covering the ray's footprint at the hit (as wide as the ray is there, as its camera states it), which mip levels choose their level by; without it: each read a sample at a point, zero width",
    concerns: &[COLOUR],
};

/// Extent: a light's size, a direction light's disc and an area light's parallelogram alike,
/// shadow rays cast towards places across it. Without it every light is seen at its centre (one
/// ray along `lights::toward`, the hard shadow); a port reading lights across their extent
/// declares it.
pub const EXTENT: Feature = Feature {
    name: "extent",
    doc: "a light's size (a direction light's disc, an area light's parallelogram), shadow rays towards places across it; without it: each light seen at its centre, one ray towards it",
    concerns: &[COLOUR, LIGHT_SEEN, LIGHT_ARRIVING],
};

/// Bounces: light reaching a surface off what a ray leaving it meets, beside the light it takes
/// from the lights and the sky's side. A shading takes it from another node, by an input existing
/// only with it (`edges::arriving_light`).
pub(crate) const BOUNCES: Feature = Feature {
    name: "bounces",
    doc: "light reaching a surface off other surfaces, by rays leaving it; without it: only the lights' own light and the sky's by side",
    concerns: &[COLOUR],
};

/// Occlusion: the sky's light on a surface dimmed by the share of it the surfaces near hide. It
/// approximates bounced light, so with [`BOUNCES`] asked too the bounces alone are done.
/// A shading takes that share from another node, by an input existing only with it
/// (`edges::sky_openness`).
pub(crate) const OCCLUSION: Feature = Feature {
    name: "occlusion",
    doc: "the sky's light on a surface dimmed by what the surfaces near it hide (with bounces asked too, only those are done); without it: undimmed",
    concerns: &[COLOUR],
};

/// Coloured shadows: the share of a light seen from a point followed per colour, so what lets
/// through one colour more than another colours the light behind it. Without it a share is one
/// number. It concerns the share alone: a technique giving shares states the part `colour` it gives,
/// a reader of shares reads that part only with it (`edges::light_share`).
pub(crate) const COLOURED_SHADOWS: Feature = Feature {
    name: "coloured_shadows",
    doc: "the share of a light seen from a point one number per colour, a coloured pane colouring the light behind it; without it: one number",
    concerns: &[LIGHT_SEEN],
};

/// The features a view can request ([`crate::edges::camera_data`]), in the order its parts
/// hold them: a feature requested by the view is declared above and listed here, nowhere else.
pub(crate) const VIEWED: &[Feature] = &[
    LIGHTING, EXTENT, TEXTURES, FRACTIONAL_COORDINATES, MIP_LEVELS, FOOTPRINT, TRANSPARENCY, MEDIA, MEDIA_BETWEEN_SURFACES, BOUNCES, OCCLUSION,
    COLOURED_SHADOWS, MESH_TEXTURES,
];

/// A feature as a part of a type holding it: of a node's set of features
/// ([`mr_core::ElementPart`]), or of a type stating it ([`mr_core::Parts::stated`](field@mr_core::Parts::stated)).
pub const fn part(f: Feature) -> TypePart {
    TypePart { name: f.name, doc: f.doc, needs: &[] }
}

/// The set of every feature of a statement held: its shape, for [`mr_core::made_with`].
macro_rules! features {
    ([]) => { mr_core::Nil };
    ([group $c:path { $($g:tt)* } $(, $($rest:tt)*)?]) => {
        $crate::featured::features!([$($g)* $(, $($rest)*)?])
    };
    ([$n:ident: $x:ty => ref $fa:ident: $ft:ty $(, $($rest:tt)*)?]) => {
        mr_core::Has<$x, $crate::featured::features!([$($($rest)*)?])>
    };
    ([$n:ident: $x:ty => with $fa:ident: $ft:ty $(, $($rest:tt)*)?]) => {
        mr_core::Has<$x, $crate::featured::features!([$($($rest)*)?])>
    };
    ([$n:ident: $x:ty $(=> $fa:ident: $ft:ty)? $(, $($rest:tt)*)?]) => {
        mr_core::Has<$x, $crate::featured::features!([$($($rest)*)?])>
    };
}
pub(crate) use features;

/// `featured!(NAME<GENERICS>(ARGS) -> R; [FEATURES])` makes a module `holds` holding the shape
/// of the features (`Features`), a module `features` naming each feature's type by the
/// feature's name, the component's other public functions and a type `Featured<F>` whose
/// `NAME` takes ARGS and per feature with an argument that argument (`Option` of it, given where
/// the node is made with the feature; a group's members as they are stated) and calls the
/// component's generic `NAME` with ARGS and the set `F` of the features held, each at its value
/// (ARGS, R and the bounds of GENERICS may name `F`): one function however many features are
/// stated. [`featured_code`] names the one the node's features choose.
/// `featured!(..; [FEATURES]; open)`: of a component giving open functions, which takes the open
/// functions it calls by value, so its GENERICS are sized; of several of one signature
/// (`NAME, OTHER<GENERICS>(ARGS) -> R`), `Featured<F>` has each.
macro_rules! featured {
    ($($f:ident),+ <$($g:ident: $b:path),*> ($($a:ident: $t:ty),* $(,)?) $(-> $r:ty)?; [$($feat:tt)*]; open) => {
        pub mod holds {
            #[allow(unused_imports)]
            pub use super::*;
            /// The features stated, every one held.
            pub(crate) type Features = $crate::featured::features!([$($feat)*]);
            $crate::featured::featured_set!(@level [$($feat)*] [] [] [] [] [$crate::featured::featured_open]
                { [$($f)+] (<$($g: $b),*> ($($a: $t),*) $(-> $r)?) });
        }
    };
    ($f:ident <$($g:ident: $b:path),*> ($($a:ident: $t:ty),* $(,)?) $(-> $r:ty)?; [$($feat:tt)*]) => {
        pub mod holds {
            #[allow(unused_imports)]
            pub use super::*;
            /// The features stated, every one held.
            pub(crate) type Features = $crate::featured::features!([$($feat)*]);
            $crate::featured::featured_set!(@level [$($feat)*] [] [] [] [] [$crate::featured::featured_leaf]
                { $f <$($g: $b),*> ($($a: $t),*) $(-> $r)? });
        }
    };
}
pub(crate) use featured;

/// The features of [`featured`] in turn; at the end `CONT!(@features [ARGS] [VALUE] [REFS] SIG)`:
/// the features' arguments, the calls giving the set its values, the arguments passed after the
/// set; and the module `features`, naming each feature's type by the feature's name.
///
/// A group `group CTOR { NAME: TYPE => ARG: T, .. }` is its features in turn, each argument
/// taken as stated, and passes the component's generic one value in their place, `CTOR(ARG, ..)`
/// (each `None` where the node is made without its feature: the input it reads is then not
/// given; of a feature stated without an argument, `NAME: TYPE`, whether it is on; of one stated
/// `NAME: TYPE => with ARG: Option<T>`, the argument beside the feature's value): a statement shared by components gives them a group, so a feature added to it
/// changes none of them.
macro_rules! featured_set {
    (@level [group $c:path { $($g:tt)* } $(, $($rest:tt)*)?] [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*]
        [$($nm:tt)*] [$($cont:tt)*] $sig:tt) => {
        $crate::featured::featured_set!(@group [$($g)*] [] [$c] [$($($rest)*)?] [$($fargs)*] [$($v)*] [$($rf)*]
            [$($nm)*] [$($cont)*] $sig);
    };
    (@group [$n:ident: $x:ty => with $fa:ident: $ft:ty $(, $($more:tt)*)?] [$($ga:tt)*] [$c:path] [$($rest:tt)*]
        [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*] [$($nm:tt)*] [$($cont:tt)*] $sig:tt) => {
        $crate::featured::featured_set!(@group [$($($more)*)?]
            [$($ga)* $fa.zip(mr_core::Members::get::<$x>(&<F as mr_core::Set>::NONE)),] [$c] [$($rest)*]
            [$($fargs)*, $fa: $ft] [$($v)*] [$($rf)*] [$($nm)* ($n, $x)] [$($cont)*] $sig);
    };
    (@group [$n:ident: $x:ty => $fa:ident: $ft:ty $(, $($more:tt)*)?] [$($ga:tt)*] [$c:path] [$($rest:tt)*]
        [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*] [$($nm:tt)*] [$($cont:tt)*] $sig:tt) => {
        $crate::featured::featured_set!(@group [$($($more)*)?] [$($ga)* $fa,] [$c] [$($rest)*] [$($fargs)*, $fa: $ft]
            [$($v)*] [$($rf)*] [$($nm)* ($n, $x)] [$($cont)*] $sig);
    };
    (@group [$n:ident: $x:ty $(, $($more:tt)*)?] [$($ga:tt)*] [$c:path] [$($rest:tt)*]
        [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*] [$($nm:tt)*] [$($cont:tt)*] $sig:tt) => {
        $crate::featured::featured_set!(@group [$($($more)*)?]
            [$($ga)* mr_core::Members::holds::<$x>(&<F as mr_core::Set>::NONE),] [$c] [$($rest)*] [$($fargs)*]
            [$($v)*] [$($rf)*] [$($nm)* ($n, $x)] [$($cont)*] $sig);
    };
    (@group [] [$($ga:tt)*] [$c:path] [$($rest:tt)*] [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*] [$($nm:tt)*]
        [$($cont:tt)*] $sig:tt) => {
        $crate::featured::featured_set!(@level [$($rest)*] [$($fargs)*] [$($v)*] [$($rf)*, $c($($ga)*)] [$($nm)*]
            [$($cont)*] $sig);
    };
    (@level [$n:ident: $x:ty => ref $fa:ident: $ft:ty $(, $($rest:tt)*)?] [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*]
        [$($nm:tt)*] [$($cont:tt)*] $sig:tt) => {
        $crate::featured::featured_set!(@level [$($($rest)*)?] [$($fargs)*, $fa: Option<$ft>] [$($v)*] [$($rf)*, $fa]
            [$($nm)* ($n, $x)] [$($cont)*] $sig);
    };
    (@level [$n:ident: $x:ty $(=> $fa:ident: $ft:ty)? $(, $($rest:tt)*)?] [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*]
        [$($nm:tt)*] [$($cont:tt)*] $sig:tt) => {
        $crate::featured::featured_set!(@level [$($($rest)*)?] [$($fargs)* $(, $fa: Option<$ft>)?]
            [$($v)* $(.with::<$x>(|| *$fa.expect("given with its feature")))?] [$($rf)*] [$($nm)* ($n, $x)]
            [$($cont)*] $sig);
    };
    (@level [] [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*] [$(($n:ident, $x:ty))*] [$($cont:tt)*] $sig:tt) => {
        /// Each feature's type by the feature's name, as the code choosing the set names it.
        pub mod features {
            #[allow(unused_imports)]
            use super::super::*;
            $(
                const _: () = assert!(mr_core::named(stringify!($n), <$x as mr_core::ElementPart>::PART.name),
                    "a feature and its member are named alike");
                #[allow(non_camel_case_types)]
                pub type $n = $x;
            )*
        }
        $($cont)*!(@features [$($fargs)*] [$($v)*] [$($rf)*] $sig);
    };
}
pub(crate) use featured_set;

/// The type `Featured<F>` of [`featured`].
macro_rules! featured_leaf {
    (@features [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*]
        { $f:ident <$($g:ident: $b:path),*> ($($a:ident: $t:ty),*) $(-> $r:ty)? }) => {
        /// The element function made with the features `F`.
        #[allow(dead_code)]
        pub struct Featured<F>(std::marker::PhantomData<F>);
        impl<F: mr_core::Set> Featured<F> {
            #[inline]
            #[allow(clippy::too_many_arguments)]
            pub fn $f<$($g: $b + ?Sized),*>($($a: $t),* $($fargs)*) $(-> $r)? {
                super::$f($($a,)* <F as mr_core::Set>::NONE $($v)* $($rf)*)
            }
        }
    };
}
pub(crate) use featured_leaf;

/// The type `Featured<F>` of [`featured`] giving open functions: [`featured_leaf`]'s, one per
/// name, the open functions called taken by value.
macro_rules! featured_open {
    (@features $fargs:tt $v:tt $rf:tt { [$($f:ident)+] $sig:tt }) => {
        /// The element functions made with the features `F`.
        #[allow(dead_code)]
        pub struct Featured<F>(std::marker::PhantomData<F>);
        $($crate::featured::featured_open!(@one $fargs $v $rf $f $sig);)+
    };
    (@one [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*] $f:ident
        (<$($g:ident: $b:path),*> ($($a:ident: $t:ty),*) $(-> $r:ty)?)) => {
        impl<F: mr_core::Set> Featured<F> {
            #[inline]
            #[allow(clippy::too_many_arguments)]
            pub fn $f<$($g: $b),*>($($a: $t),* $($fargs)*) $(-> $r)? {
                super::$f($($a,)* <F as mr_core::Set>::NONE $($v)* $($rf)*)
            }
        }
    };
}
pub(crate) use featured_open;

/// The scalar code naming element functions `f` (`"NAME"` or `"NAME, OTHER"`) of the module
/// [`featured`] makes, `NAME` of the `Featured` the node's features choose: `featured_code!("NAME";
/// [FEATURE NAMES])`, in the order stated. `"NAME" and "OTHER"`: both of `Featured`.
macro_rules! featured_code {
    ($f:literal $(and $more:literal)*; $n:tt) => {
        concat!(module_path!(), "::holds::{Featured::<\n", $crate::featured::featured_lines!($n), ">::", $f,
            $(", Featured::<\n", $crate::featured::featured_lines!($n), ">::", $more,)* "}\n")
    };
}
pub(crate) use featured_code;

/// The lines choosing the set of the features named, in order: each `Has` its type where the
/// node is made with it (`$with NAME`), else `Not`; each feature once. One written `NAME(KNOB)` is
/// held at the value of that knob needing recompilation ([`mr_core::Valued`]).
macro_rules! featured_lines {
    (@close $n:ident) => { ">" };
    (@open $k:ident) => { "::mr_core::Valued<" };
    ([$($n:ident $(($k:ident))?),*]) => {
        concat!(
            $("$with ", stringify!($n), "\n::mr_core::Has<", $($crate::featured::featured_lines!(@open $k),)?
                "::", module_path!(), "::holds::features::", stringify!($n), $(", $knob.", stringify!($k), ">",)?
                ",\n$else\n::mr_core::Not<::", module_path!(), "::holds::features::", stringify!($n), ",\n$end\n",)*
            "::mr_core::Nil", $($crate::featured::featured_lines!(@close $n),)* "\n"
        )
    };
}
pub(crate) use featured_lines;

/// `c` taking its features from its view: each input of a type whose input nodes state
/// features ([`mr_core::Parts::stated`](field@mr_core::Parts::stated), the view's) reads every
/// one of them that a port of `c` declares ([`mr_core::Port::features`]), so `c` is made with
/// those its view holds (`mr_core::features`), none where it holds none. Nothing of its work reads the view for it.
pub(crate) fn by_view(mut c: mr_core::Component) -> mr_core::Component {
    let own: Vec<&'static str> = c.inputs.iter().chain(&c.outputs).flat_map(mr_core::Port::features).map(|f| f.name).collect();
    for input in &mut c.inputs {
        let stated = input.parts.as_ref().map_or(&[][..], |p| p.stated);
        for &name in stated.iter().filter(|n| own.contains(n)) {
            if !input.reads.iter().any(|(r, _)| *r == name) {
                *input = input.clone().reads(name);
            }
        }
    }
    c
}
