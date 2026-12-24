//! Rays against a mesh ([`crate::tree_mesh`]) through a bounding volume hierarchy built with
//! spatial splits ([`tree`]) over the triangles' corners (a triangle across a split plane held
//! by both sides).
mod tree;
use crate::edges::{ray_query::trees, triangles::{self, Value, trees::BOX_TREE}};
use crate::tree_mesh::{Rule};

pub type Is<'s> = crate::nodes::triangles_query::TrianglesQuery<'s>;

pub fn component() -> mr_core::Component {
    let triangles = triangles::port("triangles");
    trees::component::<Value, _>(
        "The nearest of a mesh's triangles along the ray, through a bounding volume hierarchy built with spatial splits (Stich, Friedrich and Dietrich): a triangle across a split plane is in the leaves of both sides.",
        triangles,
        BOX_TREE,
        rule(),
    )
}

fn rule() -> Rule<tree::Tree> {
    Rule {
        knobs: vec![],
        build: |c, _| tree::build(c),
    }
}

#[cfg(test)]
#[test]
fn the_spatial_split_tree_answers_as_every_triangle_tried() {
    trees::answers_as_every_item_tried::<Value, _>(rule());
}
