//! What a part declares about itself: ports typed by the value they carry, knobs, and per
//! function the facts the system needs to drive it (domain, reads, writes, purity, APIs). The
//! system holds no list of types or components; it compares what parts declare.
use std::any::{Any, TypeId};

mod port;
mod type_parts;
mod type_fns;
mod choices;
mod part_set;
mod cursor;
mod empty;
mod region;
mod stored;
mod knobs;
mod function;
mod component;
mod declare;
mod node_type;
mod node;
mod library;

pub use port::*;
pub use type_parts::*;
pub use type_fns::*;
pub use choices::*;
pub use part_set::*;
pub use cursor::*;
pub use empty::*;
pub use region::*;
pub use stored::*;
pub use knobs::*;
pub use function::*;
pub use component::*;
pub use declare::*;
pub use node_type::*;
pub use node::*;
pub use library::*;
