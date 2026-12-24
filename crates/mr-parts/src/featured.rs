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
    concerns: &[COLOUR],
};

/// Transparency: a material letting through a share of the light, described by a texture of the
/// world's map used as data; what lies behind seen through it. Without it every surface is
/// opaque.
pub(crate) const TRANSPARENCY: Feature = Feature {
    name: "transparency",
    doc: "a surface letting through the share of light its material's texture describes, what lies behind seen through it; without it: every surface opaque",
    concerns: &[COLOUR],
};

/// Media: the world's media ([`crate::edges::the_world::lighting::media`]) between the eye and
/// what it sees, taking light away and scattering it in. Without it the view is seen as if
/// through empty space.
pub const MEDIA: Feature = Feature {
    name: "media",
    doc: "the world's media between the eye and what it sees, taking light away and scattering it in; without it: empty space",
    concerns: &[COLOUR],
};

/// Textures on meshes: each corner of a triangle holds where it lies in the world's texture map
/// (the triangles' part `coordinates`), a feature of its own beside [`TEXTURES`]. Without it a
/// triangle holds no coordinates.
pub const MESH_TEXTURES: Feature = Feature {
    name: "mesh_textures",
    doc: "texture coordinates on the corners of triangles, into the world's one texture map; without it: triangles hold none",
    concerns: &[COLOUR],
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
    concerns: &[COLOUR],
};

/// The features a view can request ([`crate::edges::camera_data`]), in the order its parts
/// hold them: a feature requested by the view is declared above and listed here, nowhere else.
pub(crate) const VIEWED: &[Feature] = &[LIGHTING, EXTENT, TEXTURES, MIP_LEVELS, FOOTPRINT, TRANSPARENCY, MEDIA];

/// A feature as a part of a type holding it: of a node's set of features
/// ([`mr_core::ElementPart`]), or of a type stating it ([`mr_core::Parts::stated`](field@mr_core::Parts::stated)).
pub const fn part(f: Feature) -> TypePart {
    TypePart { name: f.name, doc: f.doc, needs: &[] }
}

/// The set of shape `[(TYPE, Has|Not) ...]`, the first outermost.
macro_rules! set_of {
    ([]) => { mr_core::Nil };
    ([($x:ty, $w:ident) $($r:tt)*]) => {
        mr_core::$w<$x, $crate::featured::set_of!([$($r)*])>
    };
}
pub(crate) use set_of;

/// The set of every feature of a statement held: its shape, for [`mr_core::made_with`].
macro_rules! features {
    ([]) => { mr_core::Nil };
    ([group $c:path { $($g:tt)* } $(, $($rest:tt)*)?]) => {
        $crate::featured::features!([$($g)* $(, $($rest)*)?])
    };
    ([$n:ident: $x:ty => ref $fa:ident: $ft:ty $(, $($rest:tt)*)?]) => {
        mr_core::Has<$x, $crate::featured::features!([$($($rest)*)?])>
    };
    ([$n:ident: $x:ty $(=> $fa:ident: $ft:ty)? $(, $($rest:tt)*)?]) => {
        mr_core::Has<$x, $crate::featured::features!([$($($rest)*)?])>
    };
}
pub(crate) use features;

/// `featured!(NAME<GENERICS>(ARGS) -> R; [FEATURES])` makes a module `holds` holding the shape
/// of the features (`Features`) and per feature, in order, a module of its name holding modules
/// `on` (made with it) and `off`, the innermost each with a `NAME` taking ARGS and the arguments
/// of the features on and calling the component's generic `NAME` with ARGS and the set `F` of
/// the features on, each at its value (ARGS, R and the bounds of GENERICS may name `F`), and the
/// component's other public functions. [`featured_code`] names the one the node's features
/// choose.
macro_rules! featured {
    ($f:ident <$($g:ident: $b:path),*> ($($a:ident: $t:ty),* $(,)?) $(-> $r:ty)?; [$($feat:tt)*]) => {
        pub mod holds {
            #[allow(unused_imports)]
            use super::*;
            /// The features stated, every one held.
            pub(crate) type Features = $crate::featured::features!([$($feat)*]);
            $crate::featured::featured_tree!(@level [$($feat)*] [] [] [] [] [super::]
                [$crate::featured::featured_leaf] { $f <$($g: $b),*> ($($a: $t),*) $(-> $r)? });
        }
    };
}
pub(crate) use featured;

/// The modules of [`featured`], two levels per feature; at the end `CONT!(@features [SET]
/// [ARGS] [VALUE] [REFS] [UP] SIG)`: the set's shape, the features' arguments, the calls giving
/// the set its values, the arguments passed by reference after the set, the path up to the
/// component's module.
///
/// A group `group CTOR { NAME: TYPE => ARG: T, .. }` is its features' levels in turn, each
/// argument given where its feature is on, and passes the component's generic one value in
/// their place, `CTOR(ARG or None, ..)`: a statement shared by components gives them a group,
/// so a feature added to it changes none of them.
macro_rules! featured_tree {
    (@level [group $c:path { $($g:tt)* } $(, $($rest:tt)*)?] [$($s:tt)*] [$($fargs:tt)*]
        [$($v:tt)*] [$($rf:tt)*] [$($up:tt)*] [$($cont:tt)*] $sig:tt) => {
        $crate::featured::featured_tree!(@group [$($g)*] [] [$c] [$($($rest)*)?] [$($s)*] [$($fargs)*]
            [$($v)*] [$($rf)*] [$($up)*] [$($cont)*] $sig);
    };
    (@group [$n:ident: $x:ty => $fa:ident: $ft:ty $(, $($more:tt)*)?] [$($ga:tt)*] [$c:path] [$($rest:tt)*]
        [$($s:tt)*] [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*] [$($up:tt)*] [$($cont:tt)*] $sig:tt) => {
        pub mod $n {
            #[allow(unused_imports)]
            use super::$($up)* *;
            const _: () = assert!(mr_core::named(stringify!($n), <$x as mr_core::ElementPart>::PART.name),
                "a feature's module and member are named alike");
            pub mod on {
                $crate::featured::featured_tree!(@group [$($($more)*)?] [$($ga)* $fa,] [$c] [$($rest)*]
                    [$($s)* ($x, Has)] [$($fargs)*, $fa: $ft] [$($v)*] [$($rf)*] [$($up)* super::super::]
                    [$($cont)*] $sig);
            }
            pub mod off {
                $crate::featured::featured_tree!(@group [$($($more)*)?] [$($ga)* None,] [$c] [$($rest)*]
                    [$($s)* ($x, Not)] [$($fargs)*] [$($v)*] [$($rf)*] [$($up)* super::super::]
                    [$($cont)*] $sig);
            }
        }
    };
    (@group [] [$($ga:tt)*] [$c:path] [$($rest:tt)*] [$($s:tt)*] [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*]
        [$($up:tt)*] [$($cont:tt)*] $sig:tt) => {
        $crate::featured::featured_tree!(@level [$($rest)*] [$($s)*] [$($fargs)*] [$($v)*] [$($rf)*, $c($($ga)*)]
            [$($up)*] [$($cont)*] $sig);
    };
    (@level [$n:ident: $x:ty => ref $fa:ident: $ft:ty $(, $($rest:tt)*)?] [$($s:tt)*] [$($fargs:tt)*]
        [$($v:tt)*] [$($rf:tt)*] [$($up:tt)*] [$($cont:tt)*] $sig:tt) => {
        pub mod $n {
            #[allow(unused_imports)]
            use super::$($up)* *;
            const _: () = assert!(mr_core::named(stringify!($n), <$x as mr_core::ElementPart>::PART.name),
                "a feature's module and member are named alike");
            pub mod on {
                $crate::featured::featured_tree!(@level [$($($rest)*)?] [$($s)* ($x, Has)] [$($fargs)*, $fa: $ft]
                    [$($v)*] [$($rf)*, ($fa).into()] [$($up)* super::super::] [$($cont)*] $sig);
            }
            pub mod off {
                $crate::featured::featured_tree!(@level [$($($rest)*)?] [$($s)* ($x, Not)] [$($fargs)*]
                    [$($v)*] [$($rf)*, None] [$($up)* super::super::] [$($cont)*] $sig);
            }
        }
    };
    (@level [$n:ident: $x:ty $(=> $fa:ident: $ft:ty)? $(, $($rest:tt)*)?] [$($s:tt)*] [$($fargs:tt)*]
        [$($v:tt)*] [$($rf:tt)*] [$($up:tt)*] [$($cont:tt)*] $sig:tt) => {
        pub mod $n {
            #[allow(unused_imports)]
            use super::$($up)* *;
            const _: () = assert!(mr_core::named(stringify!($n), <$x as mr_core::ElementPart>::PART.name),
                "a feature's module and member are named alike");
            pub mod on {
                $crate::featured::featured_tree!(@level [$($($rest)*)?] [$($s)* ($x, Has)] [$($fargs)* $(, $fa: $ft)?]
                    [$($v)* $(.with::<$x>(|| *$fa))?] [$($rf)*] [$($up)* super::super::] [$($cont)*] $sig);
            }
            pub mod off {
                $crate::featured::featured_tree!(@level [$($($rest)*)?] [$($s)* ($x, Not)] [$($fargs)*]
                    [$($v)*] [$($rf)*] [$($up)* super::super::] [$($cont)*] $sig);
            }
        }
    };
    (@level [] [$($s:tt)*] [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*] [$($up:tt)*] [$($cont:tt)*] $sig:tt) => {
        $($cont)*!(@features [$($s)*] [$($fargs)*] [$($v)*] [$($rf)*] [$($up)*] $sig);
    };
}
pub(crate) use featured_tree;

/// The innermost module of [`featured`].
macro_rules! featured_leaf {
    (@features [$($s:tt)*] [$($fargs:tt)*] [$($v:tt)*] [$($rf:tt)*] [$($up:tt)*]
        { $f:ident <$($g:ident: $b:path),*> ($($a:ident: $t:ty),*) $(-> $r:ty)? }) => {
        #[allow(unused_imports)]
        pub use $($up)* *;
        #[allow(dead_code)]
        type F = $crate::featured::set_of!([$($s)*]);
        #[inline]
        #[allow(clippy::too_many_arguments)]
        pub fn $f<$($g: $b + ?Sized),*>($($a: $t),* $($fargs)*) $(-> $r)? {
            $($up)* $f($($a,)* <F as mr_core::Set>::NONE $($v)* $($rf)*)
        }
    };
}
pub(crate) use featured_leaf;

/// The scalar code naming element functions `f` (`"NAME"` or `"NAME, OTHER"`) of the modules
/// [`featured`] makes, the one the node's features choose: `featured_code!("NAME"; [FEATURE
/// NAMES])`, in the order stated.
macro_rules! featured_code {
    ($f:literal; [$($n:ident),*]) => {
        $crate::featured::featured_lines!([$($n),*] [, "::holds"] [$crate::featured::featured_end] $f)
    };
}
pub(crate) use featured_code;

/// The lines choosing per feature, `$with NAME` its module `on`, else `off`; at the end
/// `CONT!(@segments [SEGMENTS] ARGS)`, the segments of the path each after a comma.
macro_rules! featured_lines {
    ([$n:ident $(, $rest:ident)*] [$($seg:tt)*] [$($cont:tt)*] $($a:tt)*) => {
        concat!(
            "$with ", stringify!($n), "\n",
            $crate::featured::featured_lines!([$($rest),*] [$($seg)*, "::", stringify!($n), "::on"] [$($cont)*] $($a)*),
            "$else\n",
            $crate::featured::featured_lines!([$($rest),*] [$($seg)*, "::", stringify!($n), "::off"] [$($cont)*] $($a)*),
            "$end\n"
        )
    };
    ([] [$($seg:tt)*] [$($cont:tt)*] $($a:tt)*) => {
        $($cont)*!(@segments [$($seg)*] $($a)*)
    };
}
pub(crate) use featured_lines;

/// The line naming the innermost module of [`featured_code`].
macro_rules! featured_end {
    (@segments [$($seg:tt)*] $f:literal) => {
        concat!(module_path!() $($seg)*, "::{", $f, "}\n")
    };
}
pub(crate) use featured_end;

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
