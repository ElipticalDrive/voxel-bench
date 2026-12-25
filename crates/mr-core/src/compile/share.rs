//! The format an output is given in, as whoever reads it asks ([`Program::give_as`]): its words,
//! where it lives, or memory of its device shared between processes. The program makes and keeps
//! that memory through its back ends ([`crate::Backend::share`]); how a device does it, none but
//! they know.
use std::{
    any::Any,
    io,
    sync::{
        Arc, Weak,
        atomic::{AtomicU64, Ordering},
    },
};

use super::{Program, run::ON_HOST};
use crate::{Buf, scheduler::waiting, wire::{In, Out, Wire}};

/// How an output is given to its reader.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    /// As its words, read back to the host where it lives on a device.
    #[default]
    Words,
    /// Where it lives ([`super::Output::lives`]), for a reader sharing the program's device.
    Here,
    /// In memory of its device that other processes of the machine open
    /// ([`super::Output::shared`]).
    Shared,
}

impl Wire for Format {
    fn put(&self, m: Out) -> Out {
        m.u32(*self as u32)
    }

    fn take(m: &mut In) -> io::Result<Format> {
        Ok(match m.u32()? {
            0 => Format::Words,
            1 => Format::Here,
            2 => Format::Shared,
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "a format of an output")),
        })
    }
}

/// An output in memory of its device that any process of the machine opens
/// ([`crate::Backend::open_shared`] of the API `api`, on the same device). While any clone of it is
/// held, or what was opened from it, the memory keeps this value: what the program gives next is in
/// other memory.
#[derive(Clone)]
pub struct Shared {
    /// The API, by name, whose back end gave it.
    pub api: String,
    /// What names the memory to that API's back ends; only they read it.
    pub token: String,
    /// The memory's number among those its process gave: the same memory, given again with
    /// another value, has the same.
    pub id: u64,
    /// How many words the value fills.
    pub words: usize,
    /// Held as long as the memory is to stay as it is: where it was made, its buffer; across a
    /// connection, what tells whether anything here still holds it.
    held: Buf,
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Shared {{ api: {:?}, token: {:?}, id: {}, words: {} }}", self.api, self.token, self.id, self.words)
    }
}

/// The same memory, as much of it.
impl PartialEq for Shared {
    fn eq(&self, o: &Shared) -> bool {
        (&self.api, &self.token, self.id, self.words) == (&o.api, &o.token, o.id, o.words)
    }
}

impl Eq for Shared {}

impl Shared {
    /// What tells whether anything still holds it.
    pub(crate) fn holders(&self) -> Weak<dyn Any + Send + Sync> {
        Arc::downgrade(&self.held)
    }
}

impl Wire for Shared {
    fn put(&self, m: Out) -> Out {
        m.str(&self.api).str(&self.token).u64(self.id).u64(self.words as u64)
    }

    fn take(m: &mut In) -> io::Result<Shared> {
        Ok(Shared { api: m.str()?, token: m.str()?, id: m.u64()?, words: m.u64()? as usize, held: Arc::new(()) })
    }
}

/// Memory made to share an output in, kept to be used again once nothing outside holds it.
pub(super) struct Kept {
    /// The engine whose back end made it.
    engine: usize,
    /// How many words it was made for.
    room: usize,
    /// What it was last given as; its `held` is the buffer.
    given: Shared,
    /// Its writer's runs and the run when it was given ([`Program::output_words`]).
    at: (u64, u64),
}

impl Kept {
    fn free(&self) -> bool {
        Arc::strong_count(&self.given.held) == 1
    }
}

impl Program {
    /// Names the format each output of `formats` is given in from the next run on; any not named
    /// is given as its words, as a program starts. One not given as words is not read back to the
    /// host. Where it cannot be given so, it is given as its words with the reason
    /// ([`super::Output::instead`]). A name of no output is refused, the formats as before.
    pub fn give_as(&mut self, formats: &[(&str, Format)]) -> Result<(), String> {
        self.known_outputs(&formats.iter().map(|f| f.0).collect::<Vec<_>>())?;
        self.caller.formats = formats.iter().map(|(n, f)| (n.to_string(), *f)).collect();
        let formats = &self.caller.formats;
        self.shares.retain(|n, _| formats.get(n) == Some(&Format::Shared));
        self.not_read();
        Ok(())
    }

    /// The format output `name` is given in ([`Program::give_as`]).
    pub(super) fn format(&self, name: &str) -> Format {
        self.caller.formats.get(name).copied().unwrap_or_default()
    }

    /// Output `name`, slot `slot`'s value, copied on its device into memory other processes open,
    /// there when this returns: memory given before that nothing outside holds any more, or else
    /// new; what was given last again, where no run wrote the value since. Or why it is not.
    pub(super) fn share(&mut self, name: &str, slot: usize) -> Result<Shared, String> {
        let lives = self.where_it_lives(slot).ok_or(ON_HOST)?;
        let (unwritten, run) = (self.unwritten(slot), self.counted.runs_begun);
        let mut kept = self.shares.remove(name).unwrap_or_default();
        // The last is the one last given.
        if let Some(k) = kept.last().filter(|k| k.engine == lives.engine && k.given.words == lives.words)
            && (k.at.1 == run || Some(k.at.0) == unwritten)
        {
            let again = k.given.clone();
            self.shares.insert(name.into(), kept);
            return Ok(again);
        }
        let fits = |k: &Kept| k.engine == lives.engine && (lives.words..=2 * lives.words.max(1)).contains(&k.room);
        let into = kept.iter().position(|k| k.free() && fits(k)).map(|i| kept.remove(i));
        kept.retain(|k| !k.free());
        let was = into.as_ref().map(|k| (k.given.token.clone(), k.given.id, k.room));
        let (limit, engine) = (self.options.wait_limit(), &self.engines[lives.engine]);
        let made = waiting(|| engine.backend.share(&lives.buffer, lives.words, into.map(|k| k.given.held), limit));
        let made = made.map_err(|why| format!("{}: {why}", engine.on()));
        let api = engine.api.to_string();
        let given = made.map(|(held, token)| {
            self.has_read(lives.engine, 1, 0);
            static MADE: AtomicU64 = AtomicU64::new(0);
            let (id, room) = match was {
                Some((t, id, room)) if t == token => (id, room),
                _ => (MADE.fetch_add(1, Ordering::Relaxed), lives.words),
            };
            let given = Shared { api, token, id, words: lives.words, held };
            kept.push(Kept { engine: lives.engine, room, given: given.clone(), at: (self.writes(slot), run) });
            given
        });
        self.shares.insert(name.into(), kept);
        given
    }
}
