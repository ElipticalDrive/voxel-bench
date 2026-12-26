## Status, Library and Log

**Status.** For each open program, foldable, its name and state; each group below is foldable
and remembered. `What follows is of the last program that compiled` appears when the shown program
does not compile. The groups: `what is wrong` (where, why); `frames` (per recent period: frames
per second, mean, 99th percentile, worst, count, and a plot of the last 10 seconds with the rate
wanted marked); `against the rate wanted` (the judgements per circumstance: speed, lateness,
interval); `counts` (device waits, functions run and batches run in the last frame, bytes passed
on and pieces dropped by gates); `asynchronous values` (arrived and replaced); `devices`; `placement` (each node's
component, unit and what it runs in); `builds` (function, API, when, seconds, size, how;
failures and those under way); `swap checks`; `inputs of different data` (each node two of whose
inputs are expected to be of the same data and not known to be, what each is of and where they
part; where there are any);
`joining parts` (of the program's groups, where there are any); `features` (per output: supported, left out,
unsupported); `edges` (how each came out; folded at first); `builds kept on disk` (per
API, with the limit, and `clear`); `data kept on disk` (what nodes keep, the same, cleared apart). A node's or edge's name in a table selects it.

**Library.** What there is, filtered by words typed (each anywhere): components by node type
with their form, ports, knobs (default, modes, documentation), APIs they have code for and
recorded scores (`records/node-scores`, taken from beside the executable, else from the source tree it was
built from); the node types (what each takes and gives, optional functions, parts given
on demand, the fields it states); edge types; APIs (with the device slots reached here and, for
each, the device's name); worlds (what they feed, their settings).

**Log.** Every event with its time in seconds, program, kind and text, newest at the bottom.
The kinds are `compiled`, `reasons`, `refused`, `failures`, `restarts`, `builds`, `swaps`,
`files`, `commands` and `other`, each with a tick to show or hide it. `copy` puts the
lines shown on the clipboard. A line that names a node or edge, a click selects it
(showing its program). Reasons, refused knobs and failures are red.
