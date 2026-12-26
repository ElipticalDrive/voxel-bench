//! Asynchronous edges: values arriving at times not known in advance, their reader never waiting.
//!
//! An edge marked `async` splits the structure into parts joined by the other edges, but for those
//! from an input node: an input node joins no parts by being read, every part reading it holding it
//! and reading the value the caller set (only what requires alignment with it, a group joining it,
//! is one part with it). Its producer is the part joined to its source; that part is a program of
//! its own, a task of the scheduler ([`crate::scheduler`]), which runs it again and again as long
//! as what it needs is there, each run finishing one value of every asynchronous output it has. The
//! rest (the part holding the structure's outputs where one does, and any part feeding no
//! asynchronous edge of another part) is the caller's part, run each time the caller asks for its
//! outputs' next values. Every part reading an asynchronous edge of another program, the caller's
//! or a producer alike, holds where the source node was a node of the system's own with the same id
//! and outputs ([`Arrival`]), whose one function hands on, once a run of that part's program, the
//! value it took when the run started: the oldest the producer finished and the part had not taken,
//! in its stored form, so each value in exactly one run of each reading part, oldest first; the
//! empty value of its type in a run in which none had arrived. An edge whose source the reading
//! program runs itself (the caller's part feeding itself, a producer feeding itself) is a late edge
//! of that program: each value its source finishes reaches the input in the program's next run, the
//! empty value in its first.
//!
//! Outputs made by different parts are asynchronous to each other: where two or more parts that
//! run something (not made only of input nodes) make the structure's outputs, each of them is a
//! producer, its outputs reaching the caller's part as an asynchronous edge's values do, through
//! a node standing for each output (`output NAME`); in a run in which none arrived the output
//! holds the last value that did (the empty value before the first). The producer runs one value
//! ahead, waiting until the caller took it. What makes outputs that
//! must arrive together is one part: they are one group's, whose makers are one part, or joined
//! by ordinary edges. The caller's part then holds those nodes and the rest.
//!
//! Two producers provably in lockstep are one: the asynchronous edges between them are ordinary
//! ones of one part, fused by the rules of fusion ([`crate::lockstep`]).
//!
//! How many finished values may wait is a knob of each asynchronous edge, `waiting`
//! ([`KNOBS`]): a producer starts its next run only while, for every edge from it, fewer values
//! than that wait for the part reading it (several edges from one source into one part share the
//! values waiting, so the smallest holds). By default that is one: the producer is never more
//! than one value ahead and nothing queues. A producer nothing that runs reads (only an output
//! not asked for does, [`crate::compile`], itself or through other producers) starts no run, and
//! what waits for such a part holds nobody ([`producer::mark_read`]). Producers so feed
//! producers to any depth, in chains, trees and cycles; on a cycle (a producer reading,
//! through asynchronous edges only, a producer reading it), a producer starts its next run
//! whatever waits for the producers on its cycle, and gives what it finished once there is
//! room: a reading producer takes a value when it starts a run (none in its first), so
//! neither waits for the other. The caller's program owns every producer, and
//! dropping it stops them all. An input node in a producer's part is set by the caller as in its
//! own part, in every part holding it; the value reaches each one's next run, the last where
//! several were set since a run began, the caller never waiting for a run under way.
//!
//! Where the caller's part is the source and a producer the reader, the caller never waits: after
//! each run its value joins those waiting for the producer, and when as many as the edge's knob
//! lets wait are waiting untaken, the newest value replaces the oldest of them (of a type of
//! changes, it joins the newest of them); how many were replaced is counted ([`Program::replaced`]). With `waiting=inf` none is. A part
//! made only of input nodes runs nothing: the caller is its producer, each value it sets
//! joining the values waiting for each part reading it in the same way, the caller never
//! waiting. A part made only of gates is an asynchronous node with an asynchronous input (the
//! gates of an asynchronous edge, [`crate::gate`]): it runs only when a value waits for it (or
//! what it reads failed), each value crossing once, in order; a value joining what it reads
//! wakes it, and the producers it reads start once it is started.
//!
//! A group read asynchronously ([`crate::groups`]) arrives whole: the nodes its joining part
//! joins are one part, as are the gates its joined value passes into one reader, so its members
//! are of one run, given and taken together. One joining input nodes alone is refused: the
//! caller sets them one at a time.
//!
//! The input taking an asynchronous edge must declare it ([`crate::Port::asynchronous`]);
//! binding one to any other is a type mismatch. A producer that fails gives its failure to the
//! parts reading it (their programs fail, as for a crash in them), and so on to the caller's. A
//! knob of a producer's node, at any depth, is changed by the thread asking, between two
//! of its runs; the values already waiting still arrive, as they were made (open functions
//! with the knobs their nodes' state was made with, which cross beside it).
//!
//! A type may state that its values are changes and how two of them join ([`Port::changes`],
//! [`crate::ChangesJoin`]): then a run of a part reading it takes every value waiting, joined by
//! that join in one call ([`queue::Queue::take`]), not only the oldest, so a reader slower than its writer holds its writer back no further than the edge's
//! knob says and loses none; an output another part makes holds no change twice (in a run in
//! which none arrived, the empty value); an input node of such a type in a producer's part,
//! set several times since a run began, takes them all, joined, and the empty value in a run
//! after one in which nothing was set; where as many wait as the knob lets and the writer is
//! not held back, a value of changes joins the newest waiting ([`queue::Queue::put`]), none lost or
//! counted as replaced. That join is the only one. A value waiting stays on its
//! line, as the producer's state does, across a recompile or a feature switch keeping the
//! producer and the part reading it ([`Split::install`]): a producer is kept where its part holds
//! the same nodes. One whose nodes are others then starts fresh: its state, what it
//! finished and what waited for it are gone; the parts beside it go on with it. The caller's part
//! is kept whatever its nodes. A value carries the switches it was made since, so what a switch
//! makes otherwise starts over the state made of it in every part, as it arrives
//! ([`crate::compile::Since`]). While it works a part may ask whether a newer value waits
//! for it ([`crate::Io::newer_waits`]); one that never asks pays nothing.
//!
//! A type with neither an empty value nor a stored form, or open functions whose type states
//! no empty value, is a type mismatch on an asynchronous edge, as on a late one.
//!
//! Open functions cross as the state of the nodes they are made over ([`open::closure`]: the source
//! and every node they call, at any depth): the producer hands on those nodes' state words as
//! they stand when its run ends ([`Program::closure_words`]), and the reading program makes
//! the same nodes again from the library, their open functions only, giving them the words
//! that arrived at the start of each run; with none, the empty value of the type. A stored
//! value those functions read is part of that state: its stored words follow the nodes', once
//! however many of them read it, and the reading program gives it to them as it arrived. The
//! words are the same however they travel, so a gate can carry them as any stored value.
//! Open functions they call through a late edge are called as the sending program holds them
//! (over its source's state as the run before ended), through an asynchronous edge as they
//! arrived there: those nodes made again cross too, and whether each such call holds its
//! type's empty value crosses after the stored values, so the reading program calls what the
//! sender would have called when it sent them.
//!
//! Not yet: the nodes made again follow a knob changed on the producer's node only when the
//! program is compiled anew.

mod open;
mod parts;
mod producer;
mod queue;
mod run;
mod whole;

pub(crate) use open::{Called, Gift, HandedClosure, empties, handed, stored_beside, values};
pub(crate) use parts::{AsyncEdge, Split, Together, split};
pub use producer::AskedInRuns;
pub(crate) use producer::{Lines, Instead, Producer, asked_in_runs, mark_read, round, settled, stand_in, standing};
pub(crate) use queue::{KNOBS, PartId, Words, waiting};
pub(crate) use run::{Arrival, Feed, Gives, Tap, arrive_as, feeds};
