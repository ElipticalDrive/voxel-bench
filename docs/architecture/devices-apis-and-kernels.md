## Devices, APIs and kernels

**Topology.**

- A topology states which specific machines and devices are used, how they are connected and
  what data is transferred; it is described through the API (owner, 2026-12-21).
- The system runs what the program states and never moves work from one device to another by
  itself. It may show a suggestion with the gain expected of it. A program is free to hold code
  that does move work (owner, 2026-12-26).
- Its items are units of two kinds, CPUs and GPUs. A CPU unit is one CPU, or a group of CPUs
  standing in its place (a work group, under Splitting in [Edge types](edge-types.md)) (owner,
  2026-12-21). **◇** How many cores a unit owns is the program's choice.
  Units may together own more cores than the machine has: it is allowed, and said where it
  happens. It probably means more processes than cores, balanced by the operating system
  (owner, 2026-12-23).
- GPU code invoked through draw calls is no breach of the architecture. Where GPU code has a
  domain of control of its own, it runs as a different, very specialised unit of the
  topology, the data bridge to it optimised in compilation. Persistent GPU kernels are not
  relied on everywhere (owner, 2026-12-21).
- In the topology's eyes a whole GPU is one unit, which describes inside it how its work is
  divided: calls in bands (sharing room, waiting for each other) are supported inside it
  (owner, 2026-12-23).
- **◇** Units on one machine share its memory; units on different machines are linked by the
  network, an edge between them a gate with a real far end. The purposes a machine serves
  (server, client, a farm) are no concepts of the system: they are programs and where their
  parts are placed.
- A machine may name a fallback, a unit of the machine the program runs on: where the machine
  does not answer, at compile or in the middle of a run, what stood on it runs there instead,
  with a warning naming both. It is allowed only where every node there has code for the
  fallback, and refused by the node's name otherwise. What the lost machine held is gone: its
  sections start fresh, as a section made anew does, and what was made of them starts over;
  everything else keeps its state. How long a silent machine is waited for is a setting with no
  limit by default (owner, 2026-12-25).
- **◇** Whether every node has code for the fallback is judged at every compile, the machine
  answering or not. A program diverted stays so until it is restarted.
- **◇** A structure names device slots only, each GPU of a machine a slot of its own; the run
  says which hardware each slot is. A slot the run does not give is refused by name: no other
  device stands in for it.
- **◇** The two ends of an edge between machines compare what each runs: the structure's cut
  (each unit, node and edge), and per component it uses its declared ports and functions and
  the digest of each part of code it runs. A component a program defines counts as a shipped
  one does where its code is known (its program built from source through the host); one whose
  code is not known stands on no far machine. A difference is named by the part that differs,
  both values said, never found by a wrong value.

**Devices.**

- Devices are generic. CPUs and GPUs are merely different devices: apart from which APIs each
  supports, the structure treats them all the same, even where that makes unwise things possible.
  The architecture is implemented the exact same way on every device, with no separate
  architecture for CPUs, and every rule (scheduling, state, growth, emission, crossings, fusion)
  is stated over devices and APIs, never for one kind of device.
- No component holds an opinion about hardware or opens a device; the host maps device slots to
  hardware.
- Edges may cross devices, and so kernels; the cost is known and accepted. **◇** Stored values
  cross devices through their type's stored form.

**APIs.**

- A component has an implementation for each API it supports; an API is supported by some
  devices and not others.
- **◇** An API is a part of the library, like a component or an edge type: it states its facts
  (whether values are its own language's values or words in the device's buffers; whether its
  code can allocate while it runs; whether its code can be compiled together), the device
  slots it reaches on the host, and how to open a back end on one. The core names no API and
  no device; adding an API touches only its own files. Value types of the core itself are
  declared by every API that needs them.
- Some APIs share resources across APIs (CUDA with Vulkan, for example), so nodes of
  different APIs in one kernel can share data.

**Units.** A unit of the topology is a domain of separate executive control, such as a
coprocessor.

- A unit lives on one or more specific devices, and every node within it runs on that unit's
  devices. Nodes carry no device outside their unit: inside it a node chooses its API (how it
  interfaces with that unit's hardware) and, when the unit has several devices, which of them
  it runs on.
- **◇** A structure says which unit drives which nodes, the compiler places control accordingly,
  and no node knows which unit drives it.
- Rules may say which features of the structure a kind of unit offers; a GPU unit, for one, may
  simply refuse something ("you can't do that here"). **◇** What a unit offers follows from
  the APIs its devices support, not from naming a kind of device.
- **◇** An open function runs where its caller runs, compiled into it, whatever unit its node
  is in: its component needs code for the caller's API, and the state it reads reaches the
  caller's device in a form the component itself gives (its layout stays private).
- **◇** A unit's control runs on its device: consecutive calls on one back end that holds
  words run as one batch with no host step between them. A count the device wrote (items
  emitted) is read there by the calls after it; the checks (an emission outgrowing its room, a
  state needing to grow) are made once at the batch's end, in one wait, and the batch runs again
  from the states it started with (the grown ones moved across by their own code) when one
  fails. A node names the bindings its growth decides on, so they are read with that check.

**Kernels of several devices** (may come later than the rest).

- A node runs on any single one of the kernel's devices, chosen by the node, or is split
  across several (screen tiles, ray batches).
- **◇** A split node runs a share of its calls on each of its devices: a function over a grid
  covers the part the system gives it and writes one value per index of it; the system joins
  the shares through each output's stored form. Only work whose every call depends on its own
  index alone and writes no state splits; open functions run where their callers run, so a
  node of only those splits trivially.

**Devices that cannot allocate while they work** (a GPU).

- A node's state grows by readback: the node's code there says how much room it needs, the
  system reads that back and, when more is needed, gives the node larger room with its old
  contents moved across by the node's own code, then runs the call again. The cost is a wait
  for the device when it checks.
- **◇** Items a function emits there go into room the system gives; when a call emits more
  than that room holds, the system gives more and runs the call again from the node's state
  as it was before the call, so a call that writes state may emit too.
- Every API whose values are words in the device's buffers runs by these two rules, whatever
  its code can do. Whether an API's code can allocate while it runs matters only for an API
  whose values are its own language's (owner, 2026-12-01).
- APIs and nodes may hold state and memory of their own; some APIs rely on such things. A
  node is agnostic to any state changing except that which an edge connecting it to that
  state explicitly describes (owner, 2026-12-01).
