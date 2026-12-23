//! Messages over a connection: what the system sends between processes (or, later, through
//! anything that carries bytes) is put into a message field by field and sent with its
//! length; the other side takes the fields out in the same order. Little-endian; names no
//! type of the library: a value goes as the words of its stored form.
use std::{
    collections::BTreeSet,
    io::{self, Read, Write},
    sync::{Mutex, PoisonError},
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
        Ok(kept(self.str()?))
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

/// `text` as a string that lives as long as the process ([`In::name`]): each distinct text is
/// kept once.
pub(crate) fn kept(text: String) -> &'static str {
    static KEPT: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    match kept.get(text.as_str()) {
        Some(&k) => k,
        None => {
            let k: &'static str = Box::leak(text.into_boxed_str());
            kept.insert(k);
            k
        }
    }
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
}
