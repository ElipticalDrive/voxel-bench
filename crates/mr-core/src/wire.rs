//! Messages over a connection: what the system sends between processes (or, later, through
//! anything that carries bytes) is put into a message field by field and sent with its
//! length; the other side takes the fields out in the same order. Little-endian; names no
//! type of the library: a value goes as the words of its stored form.
use std::{
    cell::RefCell,
    collections::BTreeSet,
    io::{self, Read, Write},
    sync::{Mutex, PoisonError},
    time::Duration,
};

/// A message being written.
#[derive(Default)]
pub struct Out {
    bytes: Vec<u8>,
}

impl Out {
    /// An empty message.
    pub fn new() -> Out {
        Out::default()
    }

    /// Appends `v`, four bytes.
    pub fn u32(mut self, v: u32) -> Out {
        self.bytes.extend(v.to_le_bytes());
        self
    }

    /// Appends `v`, eight bytes.
    pub fn u64(mut self, v: u64) -> Out {
        self.bytes.extend(v.to_le_bytes());
        self
    }

    /// Appends `v`'s bits, eight bytes.
    pub fn f64(self, v: f64) -> Out {
        self.u64(v.to_bits())
    }

    /// Appends a length (eight bytes), then `v`.
    pub fn bytes(mut self, v: &[u8]) -> Out {
        self = self.u64(v.len() as u64);
        self.bytes.extend(v);
        self
    }

    /// Appends `v` as bytes.
    pub fn str(self, v: &str) -> Out {
        self.bytes(v.as_bytes())
    }

    /// Words, such as a stored form's.
    pub fn words(mut self, v: &[u32]) -> Out {
        self = self.u64(v.len() as u64);
        self.bytes.extend(v.iter().flat_map(|w| w.to_le_bytes()));
        self
    }

    /// Sends the message: its length, then its bytes.
    pub(crate) fn send(&self, to: &mut impl Write) -> io::Result<()> {
        self.put(to)?;
        to.flush()
    }

    /// Writes the message as [`Out::send`] does, leaving it to the caller to flush (several
    /// messages sent at once).
    pub fn put(&self, to: &mut impl Write) -> io::Result<()> {
        to.write_all(&(self.bytes.len() as u64).to_le_bytes())?;
        to.write_all(&self.bytes)
    }
}

/// A message received, its fields taken out in the order they were put in.
pub(crate) struct In {
    bytes: Vec<u8>,
    at: usize,
}

fn malformed(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("malformed message: {what}"))
}

impl In {
    /// Waits for the next message.
    pub(crate) fn receive(from: &mut impl Read) -> io::Result<In> {
        let mut len = [0; 8];
        from.read_exact(&mut len)?;
        let len = usize::try_from(u64::from_le_bytes(len)).map_err(|_| malformed("its length"))?;
        let mut bytes = vec![];
        from.take(len as u64).read_to_end(&mut bytes)?;
        if bytes.len() != len {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(In { bytes, at: 0 })
    }

    fn take(&mut self, n: usize) -> io::Result<&[u8]> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.bytes.len());
        let end = end.ok_or_else(|| malformed("it ended early"))?;
        let taken = &self.bytes[self.at..end];
        self.at = end;
        Ok(taken)
    }

    /// Takes four bytes; fails if the message ends before.
    pub fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    /// Takes eight bytes; fails if the message ends before.
    pub fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    /// Takes eight bytes as the bits of an `f64`; fails if the message ends before.
    pub fn f64(&mut self) -> io::Result<f64> {
        Ok(f64::from_bits(self.u64()?))
    }

    fn len(&mut self, size: usize) -> io::Result<usize> {
        let n = usize::try_from(self.u64()?).map_err(|_| malformed("a length"))?;
        n.checked_mul(size).ok_or_else(|| malformed("a length"))
    }

    /// Takes a length, then that many bytes; fails if the message is shorter.
    pub fn bytes(&mut self) -> io::Result<Vec<u8>> {
        let n = self.len(1)?;
        Ok(self.take(n)?.to_vec())
    }

    /// Takes bytes as a string; fails if the message ends early or they are not UTF-8.
    pub fn str(&mut self) -> io::Result<String> {
        String::from_utf8(self.bytes()?).map_err(|_| malformed("a string"))
    }

    /// A string that lives as long as the process, for the names the library holds as
    /// `&'static str`: each distinct text is kept once, so a repeated one costs nothing more.
    pub fn name(&mut self) -> io::Result<&'static str> {
        Ok(kept(&self.str()?))
    }

    /// Takes a length (in words), then that many words; fails if the message is shorter.
    pub fn words(&mut self) -> io::Result<Vec<u32>> {
        let n = self.len(4)?;
        Ok(self
            .take(n)?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&w| u32::from_le_bytes(w))
            .collect())
    }
}

/// A value that goes over a connection: put into a message, taken out of one, field by field in
/// the same order. A struct declared with [`wired!`] has both from its fields, each once.
pub(crate) trait Wire: Sized {
    /// Appends `self`.
    fn put(&self, m: Out) -> Out;
    /// Takes one out, as `put` wrote it.
    fn take(m: &mut In) -> io::Result<Self>;
}

macro_rules! simple {
    ($($ty:ty: $put:expr, $take:expr;)*) => {$(
        impl Wire for $ty {
            fn put(&self, m: Out) -> Out {
                $put(m, self)
            }
            fn take(m: &mut In) -> io::Result<$ty> {
                $take(m)
            }
        }
    )*};
}

simple! {
    (): |m, _| m, |_| Ok(());
    u32: |m: Out, v: &u32| m.u32(*v), In::u32;
    u64: |m: Out, v: &u64| m.u64(*v), In::u64;
    f64: |m: Out, v: &f64| m.f64(*v), In::f64;
    bool: |m: Out, v: &bool| m.u32(*v as u32), |m: &mut In| Ok(m.u32()? != 0);
    usize: |m: Out, v: &usize| m.u64(*v as u64), |m: &mut In| Ok(m.u64()? as usize);
    String: |m: Out, v: &String| m.str(v), In::str;
    &'static str: |m: Out, v: &&str| m.str(v), In::name;
    Duration: |m: Out, v: &Duration| m.u64(v.as_nanos() as u64), |m: &mut In| Ok(Duration::from_nanos(m.u64()?));
}

impl<T: Wire> Wire for Vec<T> {
    fn put(&self, m: Out) -> Out {
        self.iter().fold(m.u64(self.len() as u64), |m, v| v.put(m))
    }
    fn take(m: &mut In) -> io::Result<Vec<T>> {
        (0..m.u64()?).map(|_| T::take(m)).collect()
    }
}

impl<T: Wire> Wire for Box<T> {
    fn put(&self, m: Out) -> Out {
        (**self).put(m)
    }
    fn take(m: &mut In) -> io::Result<Box<T>> {
        T::take(m).map(Box::new)
    }
}

impl<T: Wire> Wire for Option<T> {
    fn put(&self, m: Out) -> Out {
        match self {
            None => m.u32(0),
            Some(v) => v.put(m.u32(1)),
        }
    }
    fn take(m: &mut In) -> io::Result<Option<T>> {
        Ok(if m.u32()? == 0 { None } else { Some(T::take(m)?) })
    }
}

impl<T: Wire, E: Wire> Wire for Result<T, E> {
    fn put(&self, m: Out) -> Out {
        match self {
            Ok(v) => v.put(m.u32(1)),
            Err(e) => e.put(m.u32(0)),
        }
    }
    fn take(m: &mut In) -> io::Result<Result<T, E>> {
        Ok(if m.u32()? == 0 { Err(E::take(m)?) } else { Ok(T::take(m)?) })
    }
}

impl<A: Wire, B: Wire> Wire for (A, B) {
    fn put(&self, m: Out) -> Out {
        self.1.put(self.0.put(m))
    }
    fn take(m: &mut In) -> io::Result<(A, B)> {
        Ok((A::take(m)?, B::take(m)?))
    }
}

impl<A: Wire, B: Wire, C: Wire> Wire for (A, B, C) {
    fn put(&self, m: Out) -> Out {
        self.2.put(self.1.put(self.0.put(m)))
    }
    fn take(m: &mut In) -> io::Result<(A, B, C)> {
        Ok((A::take(m)?, B::take(m)?, C::take(m)?))
    }
}

/// Declares a struct of public fields as it is, and its [`Wire`]: every field once, in the
/// order written, put and taken by its type's own.
macro_rules! wired {
    ($(#[$meta:meta])* pub struct $name:ident {
        $($(#[$fmeta:meta])* pub $field:ident: $ty:ty,)*
    }) => {
        $(#[$meta])*
        pub struct $name {
            $($(#[$fmeta])* pub $field: $ty,)*
        }

        impl $crate::wire::Wire for $name {
            fn put(&self, m: $crate::wire::Out) -> $crate::wire::Out {
                $(let m = $crate::wire::Wire::put(&self.$field, m);)*
                m
            }
            fn take(m: &mut $crate::wire::In) -> std::io::Result<$name> {
                Ok($name { $($field: <$ty as $crate::wire::Wire>::take(m)?,)* })
            }
        }
    };
}
pub(crate) use wired;

/// `text` as a string that lives as long as the process ([`In::name`]): each distinct text is
/// kept once, so every caller is given the same string for it.
///
/// Each thread keeps what it was given: the checks ask from every core at once, many times a
/// check, and a lock all of them met on every call put them to sleep in turn. The shared set is
/// asked only for a text new to the thread.
pub(crate) fn kept(text: &str) -> &'static str {
    static ALL: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    thread_local! {
        static OWN: RefCell<BTreeSet<&'static str>> = const { RefCell::new(BTreeSet::new()) };
    }
    OWN.with_borrow_mut(|own| {
        if let Some(&k) = own.get(text) {
            return k;
        }
        #[cfg(test)]
        SHARED.set(SHARED.get() + 1);
        let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
        let k = all.get(text).copied().unwrap_or_else(|| {
            let k: &'static str = Box::leak(text.into());
            all.insert(k);
            k
        });
        own.insert(k);
        k
    })
}

#[cfg(test)]
thread_local! {
    /// How many times this thread asked the shared set.
    static SHARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_come_out_as_put_in() {
        let mut line = vec![];
        let out = Out::new().u32(7).f64(-0.5).str("é").words(&[1, u32::MAX]).bytes(&[9]);
        out.send(&mut line).unwrap();
        Out::new().u64(3).send(&mut line).unwrap();
        let mut from = &line[..];
        let mut m = In::receive(&mut from).unwrap();
        assert_eq!(m.u32().unwrap(), 7);
        assert_eq!(m.f64().unwrap(), -0.5);
        assert_eq!(m.str().unwrap(), "é");
        assert_eq!(m.words().unwrap(), [1, u32::MAX]);
        assert_eq!(m.bytes().unwrap(), [9]);
        assert!(m.u32().is_err(), "past its end");
        assert_eq!(In::receive(&mut from).unwrap().u64().unwrap(), 3);
        assert!(In::receive(&mut from).is_err(), "no more");
    }

    #[test]
    fn a_text_kept_again_and_again_on_threads_asks_the_shared_set_once_a_thread() {
        let on_a_thread = || {
            std::thread::spawn(|| {
                let first = kept("kept_on_threads");
                assert!((0..1000).all(|_| std::ptr::eq(kept("kept_on_threads"), first)));
                (first as *const str as *const u8 as usize, SHARED.get())
            })
        };
        let (a, b) = (on_a_thread(), on_a_thread());
        let (a, b) = (a.join().unwrap(), b.join().unwrap());
        assert_eq!(a.0, b.0, "every thread is given the same string");
        assert_eq!((a.1, b.1), (1, 1), "each thread asked the shared set once");
        assert_eq!(kept("kept_on_threads"), "kept_on_threads");
    }
}
