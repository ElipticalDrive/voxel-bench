### Loading a world in parts

- Every world can be loaded in parts while the renderer runs. This holds for every world edge,
  always, and is no mode and no kind of world (owner, 2026-12-26).
- What is asked for is that a region be part of the world: any region, not necessarily a chunk.
  The wish goes back along the world edge until something can provide the region, by generating or
  by retrieving it, and the region goes forward into the storage that lacks it. Where nothing can
  provide it, the answer that comes back is that the region failed (owner, 2026-12-26).
- The storages, the nodes that take a world edge directly as their input, coordinate through that
  edge. It carries both ways, also where it is serialized: one pipe (owner, 2026-12-26).
  - **◇** What travels is a state, never a single message: back, the regions wanted, each with its
    detail and its priority; between the storages, what each of them holds. The newest state counts.
  - **◇** A region stays while it is wanted; any other may go when space is needed.
  - **◇** Where nobody states a wish, everything is wanted, and this costs nothing.
  - **◇** A storage may provide a region to another storage on the same edge, only at the detail
    asked for. The providers behind the source (memory, disk, a generator, a server) are a chain,
    each passing on what it cannot give.
  - **◇** A region that cannot be given is marked *cannot ever* or *not now*; the second is asked
    for again. Empty space is a region given, no failure. The mark reaches whoever stated the wish,
    never a technique.
- The program's loader decides what is loaded. The renderer gives it a heuristic, so that whoever
  writes a loader need not find out what matters: from the view it can be computed approximately,
  without rendering, what is visible and what affects the image (owner, 2026-12-26).
  - **◇** The wish is stated by a replaceable node over the view and the world, or by the program;
    a storage knows no view.
  - **◇** That node counts an absent part as see-through. It takes in what lies towards the lights
    where shadows are requested, and a radius around what is visible where bounces are.
- **◇** Nothing waits for a region: it arrives in a later run, as an ordinary change of the world.
  What is made from a storage and not from the world edge follows that storage.
- Every technique is agnostic to whether it reads part of a world or all of it, and is never
  told that something is missing. What stands in the place of an absent part is decided by
  what supplies the world, written in the program's Rust (owner, 2026-12-24). Worlds larger
  than memory may be queried and serialised by nodes and by the program's code (owner,
  2026-12-23). A program's own supplier gives what changes and, to a reader made anew, all that
  is held now, as a shipped world's does.
- The renderer knows of no server: the parts of a world arrive as changes of the world input,
  wherever they come from (owner, 2026-12-26).
