//! Rays against a mesh ([`crate::tree_mesh`]) through a bounding volume hierarchy built by the
//! surface area heuristic ([`tree`]) over the triangles' boxes.
use crate::box_tree::sah as tree;
use crate::edges::{ray_query::trees, triangles::{self, Value, trees::BOX_TREE}};
use crate::tree_mesh::{Rule, boxes};

pub type Is<'s> = crate::nodes::triangles_query::TrianglesQuery<'s>;

pub fn component() -> mr_core::Component {
    let triangles = triangles::port("triangles");
    trees::component::<Value, _>(
        "The nearest of a mesh's triangles along the ray, through a bounding volume hierarchy built by the surface area heuristic.",
        triangles,
        BOX_TREE,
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
    trees::answers_as_every_item_tried::<Value, _>(rule());
}
