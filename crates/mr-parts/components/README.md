One directory per component, named by the component (lower snake case), holding a `mod.rs`
and the component's other files. No code of the library outside the directory names the
component; the shipped programs (`programs/`) and the tests, which state structures, do.

`mod.rs` has `pub fn component() -> mr_core::Component`: the component's ports, knobs and, per
function, the facts it states; and its dynamic form (`mr_core::DynNode`).

`scripts/check.py one NAME` checks the component alone as the whole run checks each (known
answers, the check against its reference, its scores printed and guarded): seconds, warm.

## Adding a component

1. `scripts/new_component.py NAME --like PATTERN` copies PATTERN's directory to `NAME/`,
   renames it, and marks every place holding PATTERN's own algorithm or statement
   (`// NEW(NAME) code:`, `doc:`, `fact:`, `test:`), left in place so the copy builds and
   passes PATTERN's checks until rewritten. It prints the parts each port of the node type
   gives or reads in the type's other techniques and the checks to come. `--dry-run` writes
   nothing.
2. Rewrite each marked place and drop its mark (`grep -n 'NEW(NAME)' .../NAME/`): the module
   doc and the component's doc, the facts (cases, regions, knobs, `loss`: `Loss::Design`
   where it is lossy by design, `Loss::Rounding` where it rounds otherwise than its reference, with the largest difference in steps seen per device
   (`Loss::RoundingAt` where that depends on a knob or a feature: at each such value), `settles` where it builds up its result from frame to frame: within how many frames, the APIs it has code for), its scalar code, its WGSL where PATTERN has some.
3. Its unit test first: its scalar function against its type's reference, bit for bit, over a
   few thousand made inputs with ties, in seconds; the helper is
   `use crate::same_bits::{Made, same_bits};` in the test module.
4. `scripts/check.py component NAME`: everything it meets, cheapest first, stopping at the
   first failure: (0) clippy, (a) its unit tests, (b) naming and metadata rules, (c) its WGSL,
   (d) `one NAME` (a probe through the first technique whose output it probes), the scores it
   made then written as its record (`records/node-scores/NAME.txt`; `--no-record`: not), (f)
   it in the place of a node of its type in the smallest shipped structure that can show it, (g)
   a few sampled structures grown from it. A new key below 100 % of a component stating no `loss`
   is printed loudly.
   After a change to a component others are scored against, `scripts/check.py changed` holds
   their scores against their records too, in one run.

## Arguments of a function's code

Scalar (`apis/scalar/mod.rs`): `fn NAME(node, INDEX, ARGS, WRITES) -> E`: its choices first
where its code chooses by what its inputs offer; `&Node` (`&mut` if it writes state); INDEX
over a grid `px: [u32; 2], extent: [u32; 2]`, over items `i: u32, count: u32, area: [u32; 2]`,
once a frame none; ARGS one per input it reads, in input order: `&E` for a read at its own
index (a field port read so gives its element), the carried value `&V` otherwise, `Option` of
either where the input need not be connected; its first write of one value at its own index is
returned, WRITES one `&mut Vec<..>` per other write, in write order.
E.g. `aces_tone`: `toned(_: &Node, px, extent, c: &Rgb) -> Rgb` (a field read at its own
index); `bloom`: `bloomed(node, px, size, colours: &field::Value<Rgb>)` (read at any index).

WGSL (`apis/wgsl/mod.rs`): over a grid `fn $self.NAME(px: vec2<u32>, extent: vec2<u32>, ...)`,
over items `fn $self.NAME(i: u32, count: u32, area: vec2<u32>, ...)`, then one argument per
input read at its own index, in the order of its reads (its zero value when not connected);
once a frame `fn $self.NAME()`. An input read at any index is not an argument:
`$any.PORT(k)` is its element at index `k` (the zero value past the end or when not
connected), `$count.PORT` the number of its elements (0 when not connected).
E.g. `bloom`: `if i < $count.colour { c = $any.colour(i); }`.
