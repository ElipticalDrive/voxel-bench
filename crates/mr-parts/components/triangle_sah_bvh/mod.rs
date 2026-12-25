//! Rays against a mesh ([`crate::tree_mesh`]) through a bounding volume hierarchy built by the
//! surface area heuristic ([`tree`]) over the triangles' boxes.
use crate::box_tree::sah as tree;
use crate::nodes::triangles_query::two_level;
use crate::tree_mesh::{Rule, boxes};

pub type Is<'s> = crate::nodes::triangles_query::TrianglesQuery<'s>;

pub fn component() -> mr_core::Component {
    two_level::component(
        "The nearest of a mesh's triangles along the ray, through a bounding volume hierarchy built by the surface area heuristic.",
        rule(),
    )
}

fn rule() -> Rule<tree::Tree> {
    Rule {
        knobs: vec![],
        build: |c, _| tree::build(&boxes(c)),
    }
}

#[cfg(test)]
#[test]
fn the_sah_tree_answers_as_every_triangle_tried() {
    two_level::answers_as_every_triangle_tried(rule);
}
