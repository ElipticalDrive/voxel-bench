## Correctness and ideal-ness

In files of their own: [Node types and references](node-references.md) ·
[Checking a component](component-checks.md) · [Corner cases](corner-cases.md) ·
[Checking a pipeline](pipeline-checks.md).

**The scale.**

- Results are not graded pass or fail. They get a percentage scale of ideal-ness; everything in
  that range is valid, some further from ideal than others. The same scale admits algorithms
  that produce slight artifacts on purpose for gains elsewhere.
- A technique lossy by design has no standard it must reach. Its score measures the algorithm, whose
  correct implementation is verified before; whether it passes is the judgement of whoever
  weighs that measurement against what the renderer is to achieve (owner, 2026-12-24).
- Quality is subjective, but an objective number is wanted, which also guards against quality
  regressions. **◇** It is this scale.
- A score says how many elements are equal and how far off the others are, in the type's own
  measure, so a wrong cell and a distance one rounding step away are told apart. No tolerance
  is fixed (owner, 2026-11-30).
- A score is compared with the last one recorded for the same check, with no fixed floors.
  Some techniques and knobs lower quality in exchange for something else; that is a trade and
  is tolerated (owner, 2026-11-30). A score worse than its record fails nothing: it is
  reported as an output of the test, so that whoever runs it gets the feedback (owner,
  2026-12-23). **◇** Lost coverage is no lower score: an output recorded and no longer
  compared, or fewer elements compared than recorded, fails until recorded anew.
  - A check that makes no score where the component has code (a refusal, a failed run) is a
    failure, said with the error. Only what cannot be reached on this machine (a device that
    cannot be opened, or lacks a capability the code declares) leaves it not checked; the
    error says which kind it is where it arises.
- Over random inputs a score is a distribution, not one number: of the inputs fuzzed, how
  often each score occurred. It is recorded and shown for every technique, since it says more
  than a single score; where one number is needed, it is taken from the distribution by
  standard statistical practice (owner, 2026-12-01). **◇** The one number is the median with
  the range from the 5th to the 95th percentile. A new set of scores is judged against the
  recorded distribution by a two-sample rank test (Mann-Whitney), and worse is a finding; a
  technique recorded as exact is found worse at any score below 100 %; a single score below
  everything recorded is reported with its seed and is no failure by itself. The search for such
  scores (`multirenderer fuzz`) ends non-zero when it finds one: something was found, not failed.
  A new set that is better
  by the same test at the same level replaces the recorded distribution, so that a later fall
  back to the old scores is found as worse; the replacement is shown when it happens (owner,
  2026-12-01).
- Testing measures exist to catch compiler bugs that a continuous score could otherwise hide.

**Two levels** (owner, 2026-11-30): nodes are checked during development; a compiled pipeline
is checked at compile time, for following the rules: its results are scored against nothing
(owner, 2026-12-23).
