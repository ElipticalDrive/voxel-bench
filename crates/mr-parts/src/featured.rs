//! A component supporting features inside itself states each once: the features asked of a
//! node are one set ([`mr_core::Set`], each feature a member whose value is what it brings), its
//! element functions are generic over the set and do each feature's work where held
//! ([`mr_core::Set::get`]), its node object is made by [`mr_core::pick_with`], and its scalar
//! code per set asked comes from one statement of the features: [`featured`] makes the modules,
//! [`featured_code`] names the one the node's features choose. Components whose ray queries'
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

/// The set of shape `[(TYPE, Has|Not) ...]`, the first outermost.
macro_rules! set_of {
    ([]) => { mr_core::Nil };
    ([($x:ty, $w:ident) $($r:tt)*]) => {
        mr_core::$w<$x, $crate::featured::set_of!([$($r)*])>
    };
}
pub(crate) use set_of;

/// The set of every feature of a statement held: its shape, for [`mr_core::pick_with`].
macro_rules! features {
    ([]) => { mr_core::Nil };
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
            pub type Features = $crate::featured::features!([$($feat)*]);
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
macro_rules! featured_tree {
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
