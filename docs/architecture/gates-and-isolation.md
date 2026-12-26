## Gates and isolation

- A **gate** can sit on any edge whose value is bytes, in one place or several. Serialization
  cost is part of the simulation.
  - A gate sends bytes, and a value is bytes only in its type's stored form (an open
    function's being the state it runs over, below). A gate on a value with none is a type
    mismatch (owner, 2026-12-01).
- An edge carrying an open function is gated like any other: what crosses is the state the
  function runs over (the words of its node and of every node it calls), rebuilt on the far
  side, where the function then runs over it (owner, 2026-11-30). A stored value such a
  function reads is part of that state: its stored words cross beside the nodes' words
  (owner, 2026-12-01).
- Network emulation goes through the network stack itself, to emulate fully what networking is
  like: a local server and a local client actually run on the machine and talk over real
  connections, on any platform, not one operating system's stack in particular.
- What loss does to a value is its type's to handle ([Edge types](edge-types.md),
  Serialization); a gate adds no safeguard of its own (owner, 2026-12-26). Renderers need not
  share a server side.
- A gate is, for all intents and purposes, a network with a loss emulator on it: everything
  sent through is really serialized, sent to itself through a local server and a local
  client, and deserialized, by standard network programming; latency, bandwidth and loss act on
  the bytes as over a real network. **◇** They are applied by a relay of the bench's own between
  the server and the client, which needs no administrator rights. A lost piece leaves a hole of
  zeros; a type's encoding and decoding may do what they please, but must work with those
  zeros (owner, 2026-11-30). **◇** A knob of the gate chooses resending instead (the piece
  arrives late, as over a reliable connection); further knobs (jitter, reordering) are added
  as wanted.
- A gate keeps its edge's timing: an in-frame edge waits for what crosses, so the gate's
  latency is added to the frame; an asynchronous edge does not wait. Where possible, something
  that would normally be in frame can be forced asynchronous, as an option (owner,
  2026-11-30).
- A gate's waits cannot be known in advance, so a gate needs an asynchronous input itself: a
  gate and the node it gives values to are together simply an asynchronous node with an
  asynchronous input (owner, 2026-12-02). So values a caller sets on an input led through a
  gate to an asynchronous edge wait their turn as they would ungated: each arrives once, in
  order, as many waiting as the edge's knob lets.
- A renderer is isolated by its worker process (see [The program](program.md)): a process
  survives any crash and costs a copy of the world and frame transfers.
- A worker that hangs is not timed out by the system (a frame may take any time); a limit, if
  wanted, is the user's setting, never a number built in (owner, 2026-11-30).
- A call of a function that runs on a GPU under the CPU's management (a draw or a dispatch the
  host submits, the GPU having no kernel of its own in charge) has a time limit as a knob, in
  milliseconds, and the limit is enforced: a call that exceeds it fails the program, naming the
  call; 0 is no limit (owner, 2026-12-24). **◇** The knob has a default far beyond any honest
  call, so that a hung driver is reported; calls submitted together may take the sum of their
  limits, and have none if one of them has none. A device computed on the processor is no GPU:
  it is slow without being stuck, so its calls have no limit.
