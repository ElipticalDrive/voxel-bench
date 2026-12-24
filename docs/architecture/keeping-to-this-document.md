## Keeping to this document

- **◇** Only the owner changes these rules or grants an exception. Anything in the code that
  differs is recorded as a violation, never reclassified as "by design". An open question stays
  open until the owner answers it.
- Where a question to the owner makes the vision clearer, the answer may be added to this
  document without asking. Removing or weakening anything in it is asked first.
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
