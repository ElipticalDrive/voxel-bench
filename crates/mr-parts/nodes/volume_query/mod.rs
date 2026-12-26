//! A ray query over a volume. Its components stepping cell by cell share all but how they step
//! ([`walks`]).
use crate::edges::{ray_query, voxel_volume};
use mr_core::MetaField;

pub mod walks;

mr_core::node_type! {
    VolumeQuery: "A ray query over a volume.";
    takes { volume: voxel_volume::Value }
    gives { query: ray_query::Value }
    cases { ray_query::CONTACT, ray_query::CROSSING, ray_query::TIE }
    form: &[MetaField::IS_COMPARED],
}
