## Vocabulary

One word per thing and no word for two things (owner, 2026-12-21: a concrete vocabulary for
every piece, approved as set). In older lines, *part* reads as node, *kernel* as unit,
*frame* as the revision note says.

**What a program builds**

| Term | Meaning |
|---|---|
| **Program** | Rust code that builds a graph through the library's API, written by hand or generated; the system sets it up and runs it (owner, 2026-12-21). Never the compiler's output. |
| **Builder** | The API object a program calls to make nodes and edges. |
| **Graph** | Nodes, edges and knobs: the whole structure a program builds, the description of a renderer. Built by a Rust program only: graph files and graph text are retired (owner, 2026-12-21). |
| **Component** | A kind of reusable unit: its state, its functions, its typed inputs and outputs, its knobs. Like a struct type. |
| **Node** | An instance of a component in a graph, like an instance of a struct: it owns state and has callable functions. It has no control of its own. (*Part* in older lines.) |
| **Port** | A named input or output of a node. |
| **Edge** | A binding of one node's output port to another's input port, with a timing. |
| **Edge type** | The contract of what an edge carries: an interface, not one piece of data. |
| **Edge mark** | A property of one edge: fuse or apart, iterated, late, async. |
| **Value** | One piece of data an edge carries. |
| **Group** | Values marked as arriving together: synchronous with respect to each other, asynchronous with respect to everything else, and compiled so (owner, 2026-12-21). |
| **Split, piece** | A type's own way of dividing a value into pieces, joining pieces back, and running work on pieces (owner, 2026-12-21). |
| **Input node, output node** | Named nodes marking the boundary between the graph and its caller, which connects each to whatever it chooses. |
| **Opaque node** | Rust code the system schedules but does not see into (see [The program](program.md)). |
| **Knob** | A setting of a node or an edge from outside it. A *live knob* changes without recompilation; a *build knob* needs it (owner, 2026-12-08: a different kind of knob and no less a knob). |
| **Gate** | A simulated gap between units, placed on an edge. A gate and a unit are separate concepts: a unit places control, a gate simulates a gap for data; either can exist without the other. |

**What the caller states**

| Term | Meaning |
|---|---|
| **Caller** | Whatever calls the renderer. It is in charge: the system may place work inside what it is given, never beyond it (owner, 2026-12-21). |
| **View** | The caller's statement of what it wants: camera, image, the colour leaving the renderer, and the features requested. |
| **World** | The data rendered, held in world parts (voxels, meshes, lights, materials, textures). |
| **Feature** | An optional capability (lighting, textures, media, transparency, ...). *Supported*: a node or graph can give it. *Requested*: asked by the view, a build knob (see [Features](features.md)). |
| **Technique** | A way of rendering or of doing part of it. Often several nodes in a graph; never a unit the system knows. |

**Where it runs**

| Term | Meaning |
|---|---|
| **Topology** | The machines and units a program uses, how they are connected and what crosses between them, described through the API (owner, 2026-12-21). |
| **Machine** | One computer of the topology. |
| **Device** | A slot of the run's device configuration (`cpu`, `gpu`, `gpu1`, ...). Devices are generic: a CPU and a GPU are just different devices, told apart only by the APIs each supports. |
| **API** | The interface by which software speaks to a device's hardware (scalar code, WGSL through wgpu, AVX2, AVX-512). Rasterisation is a technique, not an API: it is a node type or a group of them, whose code uses the hardware rasteriser through an API that reaches it (owner, 2026-11-29); **◇** likewise hardware ray queries. |
| **Back end** | A pairing of device and API, nothing more; it is not a structure of execution. |
| **Unit** | A domain of control in the topology: a CPU or a group of CPUs, or a GPU's domain of control (owner, 2026-12-21). Replaces *kernel*, the word of older lines. |
| **Shader** | Code run on a GPU. (*Kernel* is not used for it, nor for anything else: a node walking rays through a structure is a *walk*.) |

**The system**

| Term | Meaning |
|---|---|
| **System** | Everything outside the nodes that drives them. |
| **Host** | The hard-compiled program of the system on each machine's CPU: sets programs up and runs them, compiles, swaps built code, logs failures (owner, 2026-12-21). |
| **Compiler** | What turns a graph into a compiled program. |
| **Compiled program** | The compiler's output. Always named in full, never *program* alone. |
| **Fused region** | Nodes compiled together into one piece of code. |
| **Folding** | The compiler removing everything the current request does not need. |
| **Scheduler** | The part of the system deciding what runs when and on which unit. |
| **Check** | A test of a graph's validity before compilation; a failed check is a refusal. |

**Correctness and people**

| Term | Meaning |
|---|---|
| **Reference** | A guaranteed-correct technique a result is compared with. |
| **Ideal-ness** | The degree, as a percentage, to which a result matches what a guaranteed-correct reference gives. |
| **Record** | Stored results that tests compare against. |
| **Role** | A group of node types (storage, shading, walk, ...) for people: menus, documents, the editor. It belongs to the node type, so every component of that type shares it (owner, 2026-12-01). Roles have no behaviour in the system. |
| **Frame** | Retired: no concept of the system (owner, 2026-12-21); nothing is aware of timing except what actually uses it. Before 2026-12-21: one output set of data, a new one requested when the previous one finished. **◇** Older lines' frames are read as the revision note above says. |
