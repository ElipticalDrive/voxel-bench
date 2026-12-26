## Keeping to this document

- The owner and the agent may both change this document. A change by the agent is never
  short-sighted (owner, 2026-12-26).
- The document looks forward, is concise and clear, and repeats nothing (owner, 2026-12-26).
- **◇** Anything in the code that differs from it is recorded as a violation, never reclassified
  as "by design". A question open to the owner stays open until the owner answers it.
- **◇** Binding tests, run with every change:
  - adding a component of existing types touches only its own files;
  - adding a new type of node or edge touches only it and the components using it;
  - the build fails if code outside a component names it; a component names, besides its
    own files, the module of each of its ports' edge types and that of its node type, for code
    several components of that type share (owner, 2026-12-08);
  - with fusion off, sampled valid structures run, and their fused outputs' ideal-ness is
    measured.
- They judge code: what a part's code refers to (paths, items, identifiers). Texts shown to
  people (a type's sentence, hints, labels) and comments are outside them.
- **◇** Progress is never counted by cases made to work.
