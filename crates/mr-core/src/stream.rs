//! Serialization: how a value of a type becomes a raw stream of bytes and is read back, stated by
//! the type ([`Way`]), and the two generic nodes calling it.
//!
//! **What a type states.** Any number of ways, each of a name of its own, on its port
//! ([`Port::streams`]): what it writes, how it reads that back or why it cannot, its knobs, what
//! it loses, and what it makes of a stream some of whose pieces are missing. A type with a stored
//! form has one way without stating it, first of all ([`STORED`]): the words by which its values
//! cross devices.
//!
//! **The stream.** It begins with its type, its way and the values of the way's knobs ([`header`]),
//! then says how many bytes follow; a stream is whole words of four bytes, zeros filling the last,
//! so its words are its stored form as they stand. Bytes do not say what they are, so whoever reads one back
//! names all three, and one beginning with others is refused saying which ([`Streaming::read`]).
//!
//! **What a program states.** A node `write` ([`GENERIC`]) takes a value on `value` and gives its
//! stream on `stream`; a node `read` takes a stream and gives the value, of the type the program
//! names ([`crate::structure::Node::of`]). Both are made for that type ([`crate::split::typed`]),
//! by what it states alone. Which way is their knob [`WAY`], whose modes are the ways of the type,
//! and the knobs of the ways are the node's own; those of a way not chosen do nothing. A type of no
//! way is refused by name: an open function holds no data, and a type of members is written a
//! member at a time. A value is written without the parts its type gives on demand.
use std::any::Any;
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};

use crate::split::bare;
use crate::wire::kept;
use crate::{Access, Category, Component, Domain, DynNode, Field, FnDecl, Io, KnobDecl, Knobs, Library, Mode, Number, Out, Port, Read, Stored, Value, Write};

/// A way of turning values of a type into a raw stream and back, stated once by the type.
pub trait Way: 'static {
    /// Its name, one of its own among the ways of its type: a mode of the knob [`WAY`].
    const NAME: &'static str;
    /// Its parameters, knobs of the node calling it; no two ways of a type name one alike.
    const KNOBS: &'static [KnobDecl] = &[];
    /// The most rounding steps, in the type's own measure ([`crate::Element::MEASURE`]), a number of a
    /// value read back may lie from the one written; `None`: it is the value written.
    const LOSES: Option<u64> = None;
    /// The value an edge of the type carries.
    type Value: Any + Send + Sync;
    /// `v` as bytes, at the values `knobs` of its knobs.
    fn write(v: &Self::Value, knobs: &Knobs) -> Vec<u8>;
    /// The value whose bytes, written at the same values of its knobs, are `bytes`, or why they are
    /// those of none.
    fn read(bytes: &[u8], knobs: &Knobs) -> Result<Self::Value, String>;
    /// What it makes of a stream missing the pieces `missing` (never empty, ascending, their
    /// places among the bytes it wrote): `bytes` are those there, what stands at a missing place
    /// among them meaning nothing. A way not stating otherwise refuses it.
    fn read_lacking(_bytes: &[u8], missing: &[Range<usize>], _knobs: &Knobs) -> Result<Self::Value, String> {
        let all: Vec<String> = missing.iter().map(|m| format!("{} to {}", m.start, m.end)).collect();
        Err(format!("the stream is cut short: its bytes {} are missing", all.join(", ")))
    }
}

/// The name of the way every stored form gives.
pub const STORED: &str = "stored";

/// The knob of the generic nodes saying which way.
pub const WAY: &str = "way";

/// A way of a type as its ports carry it: its own [`Way`], or its stored form.
#[derive(Clone)]
pub struct Streaming {
    name: &'static str,
    knobs: &'static [KnobDecl],
    loses: Option<u64>,
    by: Arc<dyn Turns>,
}

impl std::fmt::Debug for Streaming {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Streaming").field("name", &self.name).finish_non_exhaustive()
    }
}

impl Streaming {
    /// The way `W`.
    pub fn of<W: Way>() -> Streaming {
        Streaming { name: W::NAME, knobs: W::KNOBS, loses: W::LOSES, by: Arc::new(Own::<W>(PhantomData)) }
    }
    /// The way every stored form gives: its words, the low byte of each first.
    pub(crate) fn as_stored(stored: Stored) -> Streaming {
        Streaming { name: STORED, knobs: &[], loses: None, by: Arc::new(stored) }
    }
    /// Its name among those of its type ([`Way::NAME`]).
    pub fn name(&self) -> &'static str {
        self.name
    }
    /// Its parameters ([`Way::KNOBS`]).
    pub fn knobs(&self) -> &'static [KnobDecl] {
        self.knobs
    }
    /// What it loses ([`Way::LOSES`]).
    pub fn loses(&self) -> Option<u64> {
        self.loses
    }
    /// The value `v` of the type of `port` as a stream, at the values `knobs` give its knobs.
    pub fn write(&self, port: &Port, v: &Value, knobs: &Knobs) -> Stream {
        let body = self.by.write(v, knobs);
        let mut out = self.header(port, knobs);
        out.extend((body.len() as u64).to_le_bytes());
        out.extend(body);
        Stream::new(out)
    }
    /// The value of the type of `port` that `stream` is of, written by this way at the values
    /// `knobs` give its knobs, or why it is none; `missing`: the places of the stream, ascending, not
    /// there, beside what lies past its end where it is shorter than it says.
    pub fn read(&self, port: &Port, stream: &[u8], missing: &[Range<usize>], knobs: &Knobs) -> Result<Value, String> {
        let head = self.header(port, knobs);
        let begins = head.len() + 8;
        let there = missing.first().map_or(stream.len(), |m| m.start.min(stream.len()));
        if there < begins && head.starts_with(&stream[..there.min(head.len())]) {
            return Err(format!("the stream is cut short: only {there} bytes of its header are there"));
        }
        if !stream.starts_with(&head) {
            return Err(self.other_header(port, stream, knobs));
        }
        let after = &stream[begins..];
        let stated = u64::from_le_bytes(stream[head.len()..begins].try_into().expect("eight bytes"));
        let whole = usize::try_from(stated).map_err(|_| format!("the stream says {stated} bytes follow its header"))?;
        if after.len().saturating_sub(whole) >= FOUR {
            return Err(format!("the stream goes on: {} bytes follow its header, which says {whole}", after.len()));
        }
        let body = &after[..whole.min(after.len())];
        let mut lacking: Vec<Range<usize>> = missing.iter().map(|m| m.start - begins..(m.end - begins).min(body.len())).collect();
        lacking.push(body.len()..whole);
        lacking.retain(|m| !m.is_empty());
        if lacking.is_empty() { self.by.read(body, knobs) } else { self.by.read_lacking(body, &lacking, knobs) }
    }
    /// What a stream of it begins with: the type of `port`, its name, and each of its knobs with
    /// the value `knobs` gives it.
    fn header(&self, port: &Port, knobs: &Knobs) -> Vec<u8> {
        let mut out = vec![];
        let text = |out: &mut Vec<u8>, t: &str| {
            out.extend((t.len() as u32).to_le_bytes());
            out.extend(t.as_bytes());
            fill(out);
        };
        text(&mut out, &type_said(port));
        text(&mut out, self.name);
        out.extend((self.knobs.len() as u32).to_le_bytes());
        for k in self.knobs {
            text(&mut out, k.name);
            out.extend(knobs.get(k.name).to_le_bytes());
        }
        out
    }
    /// Why `stream`, which does not begin with this way's header, is not read: what it begins with
    /// in place of what is asked.
    fn other_header(&self, port: &Port, stream: &[u8], knobs: &Knobs) -> String {
        let Some((ty, way, values)) = Said(stream).header() else {
            return "the stream begins with no header: its type, its way and the way's knobs".into();
        };
        let asked = type_said(port);
        if ty != asked {
            return format!("the stream is of `{ty}`, and `{asked}` is to be read");
        }
        if way != self.name {
            return format!("the stream is written by the way `{way}`, and is to be read by `{}`", self.name);
        }
        let differs = values.iter().zip(self.knobs).find(|((n, v), k)| n != k.name || v.to_bits() != knobs.get(k.name).to_bits());
        match differs {
            Some(((n, v), k)) => format!("the stream is written at `{n}` {v}, and is to be read at `{}` {}", k.name, knobs.get(k.name)),
            None => format!("the stream states {} knobs of the way `{way}`, which has {}", values.len(), self.knobs.len()),
        }
    }
}

/// The type of `port` as a stream names it: its category, and the parts its values hold.
fn type_said(port: &Port) -> String {
    let parts = port.parts.as_ref().map_or(&[][..], |p| p.parts);
    let held: Vec<&str> = parts.iter().enumerate().filter(|(k, _)| port.held >> k & 1 == 1).map(|(_, p)| p.name).collect();
    if held.is_empty() { port.category_name() } else { format!("{} holding {}", port.category_name(), held.join(", ")) }
}

/// What is left to read of a stream's header.
struct Said<'a>(&'a [u8]);

/// What a stream begins with: its type, its way and the way's knobs with their values.
type Header = (String, String, Vec<(String, f64)>);

impl Said<'_> {
    fn header(mut self) -> Option<Header> {
        let (ty, way, count) = (self.text()?, self.text()?, self.number()?);
        // Grown as it is read: the count may be any number.
        let mut values = vec![];
        for _ in 0..count {
            let name = self.text()?;
            values.push((name, f64::from_le_bytes(self.take(8)?.try_into().ok()?)));
        }
        Some((ty, way, values))
    }
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let (now, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(now)
    }
    fn number(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn text(&mut self) -> Option<String> {
        let n = self.number()?;
        let text = self.take((n as usize).checked_next_multiple_of(FOUR)?)?;
        String::from_utf8(text[..n as usize].to_vec()).ok()
    }
}

/// What a [`Streaming`] does, over values whose type is not known.
trait Turns: Send + Sync {
    fn write(&self, v: &Value, knobs: &Knobs) -> Vec<u8>;
    fn read(&self, bytes: &[u8], knobs: &Knobs) -> Result<Value, String>;
    fn read_lacking(&self, bytes: &[u8], missing: &[Range<usize>], knobs: &Knobs) -> Result<Value, String>;
}

/// As the type's own [`Way`] says.
struct Own<W>(PhantomData<fn() -> W>);

impl<W: Way> Turns for Own<W> {
    fn write(&self, v: &Value, knobs: &Knobs) -> Vec<u8> {
        W::write(v.downcast_ref().expect("a value of the type written"), knobs)
    }
    fn read(&self, bytes: &[u8], knobs: &Knobs) -> Result<Value, String> {
        Ok(Box::new(W::read(bytes, knobs)?))
    }
    fn read_lacking(&self, bytes: &[u8], missing: &[Range<usize>], knobs: &Knobs) -> Result<Value, String> {
        Ok(Box::new(W::read_lacking(bytes, missing, knobs)?))
    }
}

/// The stored form as a [`Way`]: the one its values cross devices in.
struct AsStored;

impl Way for AsStored {
    const NAME: &'static str = STORED;
    type Value = Vec<u32>;
    fn write(words: &Vec<u32>, _: &Knobs) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }
    fn read(bytes: &[u8], _: &Knobs) -> Result<Vec<u32>, String> {
        let (words, rest) = bytes.as_chunks::<4>();
        match rest.is_empty() {
            true => Ok(words.iter().map(|w| u32::from_le_bytes(*w)).collect()),
            false => Err(format!("{} bytes are no whole words", bytes.len())),
        }
    }
}

impl Turns for Stored {
    fn write(&self, v: &Value, knobs: &Knobs) -> Vec<u8> {
        AsStored::write(&(self.upload)(v), knobs)
    }
    fn read(&self, bytes: &[u8], knobs: &Knobs) -> Result<Value, String> {
        let words = AsStored::read(bytes, knobs)?;
        if !words.len().is_multiple_of(self.words) {
            return Err(format!("{} words are no whole elements of {}", words.len(), self.words));
        }
        Ok((self.download)(&words, None, self.held))
    }
    fn read_lacking(&self, bytes: &[u8], missing: &[Range<usize>], knobs: &Knobs) -> Result<Value, String> {
        Err(AsStored::read_lacking(bytes, missing, knobs).expect_err("words are read whole"))
    }
}

/// The bytes of a word: a stream has a whole number of them.
const FOUR: usize = 4;

/// Fills the last word of `bytes` with zeros.
fn fill(bytes: &mut Vec<u8>) {
    bytes.resize(bytes.len().next_multiple_of(FOUR), 0);
}

/// A raw stream, what a `write` gives and a `read` takes: bytes, whatever they are of, a whole
/// number of words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stream(Arc<Vec<u8>>);

impl Stream {
    /// The stream of `bytes`, zeros filling its last word.
    pub fn new(mut bytes: Vec<u8>) -> Stream {
        fill(&mut bytes);
        Stream(Arc::new(bytes))
    }
    /// Its bytes.
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
    /// It in its stored form: its words, the low byte of each first.
    pub fn words(&self) -> Vec<u32> {
        self.0.as_chunks::<FOUR>().0.iter().map(|w| u32::from_le_bytes(*w)).collect()
    }
    /// The stream of the stored form `words` ([`Stream::words`]).
    pub fn of_words(words: &[u32]) -> Stream {
        Stream::new(words.iter().flat_map(|w| w.to_le_bytes()).collect())
    }
}

/// The category of a [`Stream`].
const CATEGORY: Category = Category::new("raw stream", "Bytes a value of some type was written as, to be read back as that type.");

/// A port carrying a [`Stream`].
pub fn port(name: &'static str) -> Port {
    let up = |v: &Value| v.downcast_ref::<Stream>().expect("a raw stream").words();
    let down = |words: &[u32], _: Option<Value>, _: u32| Box::new(Stream::of_words(words)) as Value;
    const FIELDS: &[Field] = &[Field { name: "word", word: 0, number: Number::U32 }];
    Port::of::<Stream>(name).category(CATEGORY).stored(Stored { fields: FIELDS, ..Stored::new(1, up, down) })
}

/// The generic nodes, by the name a node is given as its component; a library's own component of
/// the name goes before.
pub(crate) const GENERIC: [&str; 2] = [WRITE, READ];
pub(crate) const WRITE: &str = "write";
pub(crate) const READ: &str = "read";

/// Their ports.
pub(crate) const VALUE: &str = "value";
const STREAM: &str = "stream";

/// The knobs a generic node of the type of `port` has: which way, and those of every way.
pub fn knobs(port: &Port) -> Vec<KnobDecl> {
    let ways = port.ways();
    if ways.is_empty() {
        return vec![];
    }
    let way = KnobDecl {
        name: WAY,
        default: Some(0.0),
        doc: "which of the ways its type states turns a value into a stream and back",
        modes: modes(ways.iter().map(|w| w.name).collect()),
        step: 1.0,
        ..KnobDecl::NONE
    };
    let own = |w: &Streaming| {
        let name = w.name;
        w.knobs.iter().map(move |k| KnobDecl { doc: if k.doc.is_empty() { "" } else { kept(&format!("of the way `{name}`: {}", k.doc)) }, ..*k })
    };
    std::iter::once(way).chain(ways.iter().flat_map(own)).collect()
}

/// The modes named `names`, numbered in their order; those of the same names are kept once.
fn modes(names: Vec<&'static str>) -> &'static [Mode] {
    static ALL: Mutex<BTreeMap<Vec<&'static str>, &'static [Mode]>> = Mutex::new(BTreeMap::new());
    let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    all.entry(names).or_insert_with_key(|names| {
        names.iter().enumerate().map(|(k, &name)| Mode { value: k as f64, name }).collect::<Vec<_>>().leak()
    })
}

/// Why a value of the type of `port` is neither written nor read.
fn no_way(port: &Port) -> String {
    let why = if port.has_members() { "its members are values of their own, each written alone" } else { "it has no stored form" };
    format!("`{}` states no way into a raw stream and back: {why}", port.category_name())
}

/// The component of the generic node `word` for values of the type of `of`, run by any native API
/// of `lib`; or why there is none.
pub(crate) fn component(word: &str, of: &Port, lib: &Library) -> Result<(&'static str, Component), String> {
    if of.ways().is_empty() {
        return Err(no_way(of));
    }
    let (value, stream) = (bare(of, VALUE), Port { asynchronous: true, ..port(STREAM) });
    let writes = word == WRITE;
    let (doc, input, output, function) = match writes {
        true => ("Writes a value as a raw stream, by a way its type states.", value, stream, WRITE),
        false => ("Reads a value back from the raw stream it was written as.", stream, value.handed_on(), READ),
    };
    let held = of.clone();
    let c = Component {
        inputs: vec![input],
        outputs: vec![output],
        knobs: knobs(of),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            apis: lib.apis().iter().filter(|(_, a)| a.facts.native).map(|(n, _)| *n).collect(),
            ..FnDecl::new(function, Domain::Once)
        }],
        ..Component::new(doc, crate::node_maker(move |k| Box::new(Turning { port: held.clone(), knobs: k.clone(), writes })))
    };
    Ok((kept(&format!("{word} of {}", of.ty_name)), c))
}

/// A generic node: writes values of the type of `port`, or reads them back.
struct Turning {
    port: Port,
    knobs: Knobs,
    writes: bool,
}

impl DynNode for Turning {
    fn call(&mut self, _: usize, io: &mut Io) {
        let (ways, way) = (self.port.ways(), self.knobs.get(WAY));
        let Some(by) = ways.iter().enumerate().find(|(k, _)| *k as f64 == way).map(|(_, w)| w) else {
            crate::refuse(format!("`{}` states {} ways, and none is numbered {way}", self.port.category_name(), ways.len()));
        };
        if self.writes {
            let v = io.value(0).expect("a value bound");
            // Its writer's holds every part some reader reads; what is written, none.
            let narrowed = match (io.stored_in[0], self.port.stored) {
                (Some(gives), Some(takes)) => gives.handed_as(&takes, v),
                _ => None,
            };
            let stream = by.write(&self.port, narrowed.as_ref().unwrap_or(v), &self.knobs);
            io.put(0, stream);
        } else {
            match by.read(&self.port, io.input::<Stream>(0).bytes(), &[], &self.knobs) {
                Ok(v) => io.put_value(0, v),
                Err(why) => crate::refuse(why),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bytes as they are, however many.
    struct Plain;

    impl Way for Plain {
        const NAME: &'static str = "plain";
        type Value = Vec<u8>;
        fn write(v: &Vec<u8>, _: &Knobs) -> Vec<u8> {
            v.clone()
        }
        fn read(bytes: &[u8], _: &Knobs) -> Result<Vec<u8>, String> {
            Ok(bytes.to_vec())
        }
    }

    /// A stream is whole words, the same as its stored form, and a way is given back the bytes it
    /// wrote, not those filling the last word.
    #[test]
    fn a_way_is_given_back_the_bytes_it_wrote_whatever_their_number() {
        let (way, port, knobs) = (Streaming::of::<Plain>(), Port::of::<Vec<u8>>("value"), Knobs::default());
        for len in 0..9u8 {
            let value: Value = Box::new((1..=len).collect::<Vec<u8>>());
            let stream = way.write(&port, &value, &knobs);
            assert_eq!(Stream::of_words(&stream.words()), stream);
            let read = way.read(&port, stream.bytes(), &[], &knobs).unwrap();
            assert_eq!(read.downcast_ref::<Vec<u8>>(), value.downcast_ref::<Vec<u8>>());
        }
    }
}
