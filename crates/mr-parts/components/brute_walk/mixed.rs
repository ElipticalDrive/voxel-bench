//! Case `contact` left free is free of each ray, with planted queries of cells.
use crate::edges::{
    ray_query::{
        self, Contact, Hit, Orient, RayQuery, Rules,
        mixed::{Resolve, free_of_each_ray, like, resolved},
    },
    voxel_volume,
};
use mr_core::{Component, DynNode, Io, Knobs, Ray};

/// Cells met by one of two rules, touched or stepped through, per ray.
struct Contacts(Vec<ray_query::Cell>, Resolve);

impl<O: Orient> RayQuery<O> for Contacts {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<O>> {
        let contact = [Contact::Touch, Contact::Step];
        resolved(self.1, ray, |mode| ray_query::nearest_cell_in(&self.0, ray, tmax, Rules { contact: contact[mode], ..Rules::default() }))
    }
}

/// A node giving [`Contacts`]; whether its hits hold the orientation.
struct Node(Resolve, bool);

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let volume: &voxel_volume::Value = io.input(0);
        ray_query::put(io, 0, self.1, Contacts(super::filled(volume), self.0));
    }
}

fn mixed(k: &Knobs) -> Box<dyn DynNode> {
    Box::new(Node(Resolve::Mixed, k.output_holds(0, ray_query::ORIENTATION)))
}

fn off(k: &Knobs) -> Box<dyn DynNode> {
    Box::new(Node(Resolve::Off, k.output_holds(0, ray_query::ORIENTATION)))
}

fn planted(new: fn(&Knobs) -> Box<dyn DynNode>, mode: &'static str) -> Component {
    like(super::component(), new, "contact", mode)
}

#[test]
fn a_free_contact_allows_each_ray_its_own_mode_and_no_answer_of_none() {
    free_of_each_ray(|| planted(mixed, "any"), [|| planted(mixed, "touch"), || planted(mixed, "step")], || planted(off, "any"));
}
