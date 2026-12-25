# Checking a technique

Pictures are a poor test: a faulty renderer often looks right. So a technique is held against a
*reference*, a component of the same type that does the job in a slow and plain way. Both are run on
the same made cases, and the answers that are equal to the last bit are counted. That count is
the technique's score.

```sh
target/release/multirenderer scores edge_outline half_rays
```

The scores are kept in [`records/node-scores/`](../../records/node-scores/), and each new one is
compared with the last. In December 2026 they were, among others:

| Technique | Reference | On | Equal answers |
|---|---|---|---|
| `dda` | `brute_walk` | CPU | 12,276 of 12,276 |
| `edge_outline` | `sobel_reference` | CPU | 23,012 of 24,552 |
| `half_rays` | `pixel_rays` | CPU | 24,789 of 49,104 |

`dda` must be exact and is. `edge_outline` adds its numbers in another order than its reference, so it
rounds otherwise, and it states by how much at most. `half_rays` is meant to lose something.

The reference itself is trusted through a few answers worked out by hand. For
[`sobel_reference`](../../crates/mr-parts/components/sobel_reference/known.rs) they are frames of one
to four pixels.

## A technique that loses on purpose

`half_rays` casts a ray for every second pixel and fills in the rest. A low score is no fault here;
it says what the saving costs. In the overview's picture, with `prim=half_rays`, 4,774 of 144,000
pixels differ, along the edges:

![Red dots along the outlines of the trees and the ground, where pixels differ](pictures/half-rays-difference.webp)

## A fault the eye misses

`fixed_step_march` follows a ray in steps of a fixed length and so passes over thin corners. This is
`spine` with `walk=fixed_step_march`, and the 6,002 pixels it gets wrong:

| The picture | What is wrong in it |
|---|---|
| ![The forest, with slight speckles on the ground](pictures/fixed-steps.webp) | ![Red dots all over the forest, densest on the ground](pictures/fixed-steps-difference.webp) |

Had `dda` this fault, its score would fall from 12,276 equal answers to 3,940, and the check would say
so with the kinds of difference found, such as `wrong cell`. The repository's tests plant faults like
it to make sure that the check still notices.

## Running the checks

```sh
python3 scripts/check.py one edge_outline
```

checks one component as the run of all checks does each.

Renderers are not compared with one another: a combination rests on the checks of its parts, and on
tests that a compiled renderer gives what its parts give alone.

The rules are in the architecture: [node types and references](../architecture/node-references.md),
[checking a component](../architecture/component-checks.md) and
[checking a pipeline](../architecture/pipeline-checks.md). Next: [refusals](refusals.md).
