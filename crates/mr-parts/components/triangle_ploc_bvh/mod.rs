//! Rays against a mesh ([`crate::tree_mesh`]) through a bounding volume hierarchy built by
//! parallel locally ordered clustering ([`tree`]) over the triangles' boxes, the window of the
//! clustering on each side of a cluster its knob `radius`.
mod tree;
use crate::nodes::triangles_query::two_level;
use crate::tree_mesh::{Rule, boxes};

pub type Is<'s> = crate::nodes::triangles_query::TrianglesQuery<'s>;

pub fn component() -> mr_core::Component {
    two_level::component(
        "The nearest of a mesh's triangles along the ray, through a bounding volume hierarchy built by parallel locally ordered clustering (Meister and Bittner), merging the nearest neighbours of a Morton-sorted list.",
        rule(),
    )
}

fn rule() -> Rule<tree::Tree> {
    Rule {
        knobs: vec![mr_core::KnobDecl {
            name: "radius",
            default: Some(8.0),
            doc: "how many places on each side of a cluster in the Morton order its nearest \
                  neighbour is looked for (1 to 32)",
            step: 1.0,
            ..Default::default()
        }],
        build: |c, k| tree::build(&boxes(c), (k.get("radius") as usize).clamp(1, 32)),
    }
}

#[cfg(test)]
#[test]
fn the_ploc_tree_answers_as_every_triangle_tried() {
    two_level::answers_as_every_triangle_tried(rule);
}
