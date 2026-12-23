## Status, Library and Log

**Status.** For each open graph, foldable, its name and state; each group below is foldable
and remembered. `What follows is of the last graph that compiled` appears when the shown graph
does not compile. The groups: `what is wrong` (where, why); `frames` (per recent period: frames
per second, mean, 99th percentile, worst, count, and a plot of the last 10 seconds with the rate
wanted marked); `against the rate wanted` (the judgements per circumstance: speed, lateness,
interval); `counts` (device waits, functions run and batches run in the last frame, bytes passed
on and pieces dropped by gates); `asynchronous values` (arrived and replaced); `devices`; `placement` (each node's
component, unit and what it runs in); `builds` (function, API, when, seconds, size, how;
failures and those under way); `swap checks`; `joining parts` (of the graph's groups, where there are any); `features` (per output: supported, left out,
unsupported); `edges` (how each came out; folded at first); `builds kept on disk` (per
API, with the limit, and `clear`); `check against the reference` (per output, the equal share
and each kind of difference; the corner cases). A node's or edge's name in a table selects it on the canvas.

**Library.** What there is, filtered by words typed (each anywhere): components by node type
with their form, ports, knobs (default, modes, documentation), APIs they have code for and
recorded scores (`records/node-scores` found as the shipped graphs are, wherever the editor
was started); the node types (what each takes and gives, optional functions, parts given
on demand, the fields it states); edge types; APIs (with the device slots reached here and, for
each, the device's name); worlds (what they feed, their settings). Dragging a component onto
the canvas adds a node of it there.

**Log.** Every event with its time in seconds, graph, kind and text, newest at the bottom.
The kinds are `compiled`, `reasons`, `refused`, `failures`, `restarts`, `builds`, `swaps`,
`checks`, `files`, `commands` and `other`, each with a tick to show or hide it. `copy` puts the
lines shown on the clipboard. A line that names a node or edge, a click selects it on the canvas
(showing its graph). Reasons, refused knobs and failures are red.
