//! A volume coarsened by distance: the level of detail as a step from volume to volume, so that
//! every walk reads it. What its components share: its knobs ([`knobs`]) and which level each
//! cell is at ([`Levels`]).
use crate::edges::{
    camera::{self, Camera, Cast},
    camera_data::View,
    voxel_volume,
};
use mr_core::{EdgeOf, KnobDecl, Knobs, MetaField, NodeType, Spacing};

/// Which of a cube's cells stands for it.
const RULE: MetaField = MetaField {
    name: "rule",
    doc: "Which material stands for a cube of cells; the values are those its references state, each its own.",
    subtype: true,
    ..MetaField::NONE
};

pub fn node_type() -> NodeType {
    NodeType {
        doc: "Each cell answers its type's rule over the aligned cube of side 2^k that holds it, k = clamp(floor(log2 f + coarseness), 0, levels) with f the footprint at the cell's centre of the ray through the view's middle pixel (k = 0 where f = 0); the bounds are the input's, rounded outward to multiples of 2^levels.",
        inputs: vec![EdgeOf::of::<voxel_volume::Value>(), EdgeOf::of::<camera::Value>(), EdgeOf::of::<View>()],
        outputs: vec![EdgeOf::of::<voxel_volume::Value>()],
        form: &[MetaField::IS_COMPARED, RULE],
        ..Default::default()
    }
}

/// The knobs every component of the type declares.
pub fn knobs() -> Vec<KnobDecl> {
    vec![
        KnobDecl {
            name: "coarseness",
            default: 0.0,
            doc: "how many footprints wide a block may be, in stops: 2^coarseness",
            range: Some((-2.0, 3.0)),
            step: 0.25,
            ..KnobDecl::NONE
        },
        KnobDecl {
            name: "levels",
            default: 3.0,
            doc: "the coarsest level: blocks of 2^levels cells a side",
            range: Some((0.0, 6.0)),
            step: 1.0,
            spacing: Spacing::Linear,
            ..KnobDecl::NONE
        },
    ]
}

/// The knobs' values.
#[derive(Clone, Copy)]
pub struct Detail {
    pub coarseness: f64,
    pub levels: u32,
}

impl Detail {
    pub fn of(k: &Knobs) -> Detail {
        Detail { coarseness: k.get("coarseness"), levels: k.get("levels").max(0.0) as u32 }
    }
}

/// Which level each cell is at for one view.
#[derive(Clone, Copy)]
pub struct Levels {
    cast: Cast,
    detail: Detail,
}

impl Levels {
    /// For the camera's ray through the middle pixel of `view`'s frame.
    pub fn of<C: Camera + ?Sized>(cam: &C, view: &View, detail: Detail) -> Levels {
        Levels { cast: cam.ray([view.w / 2, view.h / 2], [view.w, view.h]), detail }
    }

    /// The level of `cell`, by the footprint at its centre's distance.
    pub fn level(&self, cell: [i32; 3]) -> u32 {
        let origin = self.cast.ray.origin;
        let d: f64 = (0..3).map(|a| (f64::from(cell[a]) + 0.5 - f64::from(origin[a])).powi(2)).sum();
        // No width: log2 gives minus infinity, clamped to 0.
        let k = (self.cast.cone.at(d.sqrt()).log2() + self.detail.coarseness).floor();
        k.clamp(0.0, f64::from(self.detail.levels)) as u32
    }
}

/// `bounds` rounded outward to multiples of 2^levels; an empty box stays empty.
pub fn rounded((lo, hi): ([i32; 3], [i32; 3]), levels: u32) -> ([i32; 3], [i32; 3]) {
    if (0..3).any(|a| hi[a] <= lo[a]) {
        return ([0; 3], [0; 3]);
    }
    let mask = !((1 << levels) - 1);
    (lo.map(|v| v & mask), hi.map(|v| v.saturating_add(!mask) & mask))
}
