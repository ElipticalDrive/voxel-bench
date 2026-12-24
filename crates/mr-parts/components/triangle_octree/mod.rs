//! Rays against a mesh ([`crate::tree_mesh`]) through an octree built as a kd-tree ([`tree`])
//! over the triangles' boxes, walked front to back with a stack of (node, tmin, tmax).
mod tree;
use crate::edges::{ray_query::trees, triangles::{self, Value, trees::KD_TREE}};
use crate::tree_mesh::{Rule, boxes};

pub type Is<'s> = crate::nodes::triangles_query::TrianglesQuery<'s>;

pub fn component() -> mr_core::Component {
    let triangles = triangles::port("triangles");
    trees::component::<Value, _>(
        "The nearest of a mesh's triangles along the ray, through an octree (space cut at the middle of each cube) built as a kd-tree.",
        triangles,
        KD_TREE,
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
fn the_octree_answers_as_every_triangle_tried() {
    trees::answers_as_every_item_tried::<Value, _>(rule());
}
