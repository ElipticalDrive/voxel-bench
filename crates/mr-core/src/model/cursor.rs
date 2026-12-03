//! Cursors: positions an edge type's open functions hand back and take again.
#[cfg(doc)]
use super::*;

/// A position an edge type's open functions may hand back and take again (a *cursor*), so a
/// walk through a hierarchy resumes where the last call left it instead of starting at the
/// top. A type states it as an optional function ([`TypeFn`], conventionally named `cursor`)
/// whose functions take it; a provider offering it chooses its value's type, private to its
/// code; a provider not offering it has the empty cursor, and a reader choosing ([`Use`])
/// builds its code without it, as if cursors did not exist. The caller keeps the value
/// between calls and never looks inside; it is no part of what a node gives (it lives within
/// one caller's code) and every value starts as all zero words.
///
/// As native code holds it: [`Cursor::WORDS`] words, fixed at compile time, of which the
/// provider's type ([`CursorValue`]) uses its own number; only the provider's code reads
/// them. Text code holds the provider's own type, named per provider by its API (in WGSL
/// `$INPUT.cursor`).
#[derive(Clone, Copy, Default)]
pub struct Cursor {
    words: [u32; Cursor::WORDS],
}

impl Cursor {
    /// The words a native cursor holds; a provider's type uses at most these.
    pub const WORDS: usize = 8;
    /// For the provider's code: the value it last put (all zero words before).
    #[inline]
    pub fn get<T: CursorValue>(&self) -> T {
        const { assert!(T::WORDS <= Cursor::WORDS, "a cursor value larger than a cursor") };
        T::load(&self.words[..T::WORDS])
    }
    /// For the provider's code: keeps `value` for the next call.
    #[inline]
    pub fn put<T: CursorValue>(&mut self, value: T) {
        const { assert!(T::WORDS <= Cursor::WORDS, "a cursor value larger than a cursor") };
        value.store(&mut self.words[..T::WORDS]);
    }
}

/// A provider's cursor value as native code keeps it in a [`Cursor`]: its words, all zero for
/// the value a walk starts from.
pub trait CursorValue: Copy {
    /// The words of its stored form; at most [`Cursor::WORDS`].
    const WORDS: usize;
    /// The value from `WORDS` words.
    fn load(words: &[u32]) -> Self;
    /// Writes the value into `WORDS` words.
    fn store(self, words: &mut [u32]);
}
