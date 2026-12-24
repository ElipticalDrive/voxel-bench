## Derived principles

The owner's general way of judging the work, as the agent reads it from what the owner says.
This is a reading, not the owner's text: [Philosophy](philosophy.md) and the rest of this
document win where they differ. Each principle puts what the owner meant into the agent's words,
with the date it was said. The agent refines this page as the owner speaks, and holds every
brief and verdict against it. The owner corrects it by saying so.

1. **Work grows with what is added, never with what can be combined.** N techniques give a
   combinatorial number of pipelines; adding one costs one unit of work: code, tests, records,
   references, review. A hard requirement: what grows per combination is removed, not weighed
   (2026-12-22).
2. **Test the pieces, not the structures.** If every piece is right and every joint between
   pieces is right, the structure is taken as right: a weak guarantee in practice, kept because
   it keeps testing linear (2026-12-23). What a structure adds beyond its pieces (a crossing
   between devices) is a piece of its own, tested once per kind. No pipeline is a test of
   another (2026-12-23).
3. **Derive, don't hand-write.** What can be computed from what is already stated is computed
   (a check's inputs from its name), so nothing has to be kept in step by hand. A node states
   its own test sequence, or the sequence is derived from it deterministically, so that no test
   needs knowledge from elsewhere (2026-12-23).
4. **A name means one thing, everywhere.** A test, a record or a component is identified by
   what it is, not by the incidental means used to produce it; changing a means renames
   nothing (2026-12-23, on record keys).
5. **Generic by default; a special case only when the owner names it** (2026-11-15,
   2026-11-29). A concept that serves only an old special case is removed, not renamed.
   Names too: a name narrower than the thing (sun, for any light) suggests a difference that
   does not exist; only distinctions that should exist are made (2026-12-23).
6. **Correctness is measured, never guessed** (2026-11-24). Tests measure how far a result is
   from ideal; they do not demand bit equality, and no technique is made exact for a test's
   sake. A GPU version is an implementation of its own, scored by its closeness to the
   reference like any other (2026-12-13, 2026-12-23). Full sweeps at scale are
   impossible by nature, not a defect to fix.
7. **Foundation before scale.** Scaling waits until the ground it stands on is verified,
   checked more than once (2026-12-22).
8. **Small parts that point to each other.** Files, documents and items each with a narrow
   scope, never one wall (2026-12-22); what is void goes at once (2026-11-30).
9. **Judge by purpose, not by the letter.** The owner states the aim and expects the agent to
   find the best way to it (2026-12-23), to say when a step is wrong or could
   be better, and to stop and ask when the meaning is the owner's.
10. **A guarantee is offered, and paid for only by who requires it.** A joined value (the view)
    is read by many at whatever time suits them; only the few that need the alignment ask for it
    and are held to it (2026-12-23).
11. **Nothing grows without matching gain, and nothing is more elaborate than its purpose.**
    Bloat (code, documents, tests, records, tools) and contrivance (a mechanism more artificial
    than its purpose needs) scale as badly as work per combination, and are looked for in the
    same way (2026-12-23).
12. **Repeated code is a question to the library.** Wherever boilerplate or commonly repeated
    code appears, consider if and how the library should change so that less of it exists
    (2026-12-24), weighed against principle 11: the change must not itself be bloat or
    contrivance. Two components that are the same
    algorithm are consolidated into one (2026-12-24).
