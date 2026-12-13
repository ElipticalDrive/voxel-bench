//! The scalar `narrow` of types whose value does not change with the parts held: a build
//! narrows a value to the parts its reader takes ([`mr_core::Port::code`] `narrow`), and a
//! value of such a type is as it was.
use std::marker::PhantomData;

/// A type `T` whose Rust value is the same whatever parts its edge holds (the parts change only
/// its stored form): state `"mr_parts::narrowing::{Unchanged::<T>::narrow, Unchanged::<T>::to}"` in
/// its scalar code.
pub struct Unchanged<T>(PhantomData<T>);

impl<T: Clone + Send + Sync + 'static> Unchanged<T> {
    /// The value `v` of `T`, whatever parts are taken.
    pub fn narrow(v: &mr_core::Value, _taken: u32) -> mr_core::Value {
        Box::new(v.downcast_ref::<T>().expect("a value of its type").clone())
    }
    /// The element `e` of `T`, whatever parts are taken.
    pub fn to(e: &T) -> T {
        e.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::Unchanged;

    #[test]
    fn an_unchanged_value_is_given_as_it_is() {
        let v: mr_core::Value = Box::new(vec![1u8, 2]);
        let n = Unchanged::<Vec<u8>>::narrow(&v, 3);
        assert_eq!(n.downcast_ref::<Vec<u8>>(), Some(&vec![1, 2]));
    }
}
