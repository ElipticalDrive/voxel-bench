//! The triangles a query keeps as its node's state and gives the device as words, for the
//! queries that build nothing over them of their own.
use super::Value;
use crate::tree_mesh::Items;

/// The triangles given last, and how many times they changed.
#[derive(Default)]
pub struct Kept {
    pub tris: Value,
    pub version: u64,
}

impl Kept {
    /// Takes the triangles given, when they are not those held word for word ([`Items::same`]):
    /// what makes them may have run again and given the same.
    pub fn take(&mut self, tris: &Value) {
        if !self.tris.same(tris) {
            self.tris = tris.clone();
            self.version += 1;
        }
    }
    /// Their stored form, ten words each.
    pub fn words(&self) -> Vec<u32> {
        self.tris.words()
    }
    /// Takes them back from [`Kept::words`].
    pub fn take_words(&mut self, words: &[u32]) {
        self.tris = Items::read(words);
        self.version += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edges::triangles::{Triangle, none};
    use std::sync::Arc;

    /// A mesh differing from the last only in the sign of a zero is another: its words differ.
    #[test]
    fn a_mesh_differing_only_in_a_zeros_sign_is_taken() {
        let one = |z: f32| -> Value {
            let corners = [[0.0, 1.0, z], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
            Arc::new(vec![Triangle { corners, material: 1, parts: none() }])
        };
        let mut kept = Kept::default();
        kept.take(&one(0.0));
        let version = kept.version;
        kept.take(&one(0.0));
        assert_eq!(kept.version, version);
        kept.take(&one(-0.0));
        assert_eq!(kept.version, version + 1);
        assert_eq!(kept.words()[2], (-0.0f32).to_bits());
    }
}
