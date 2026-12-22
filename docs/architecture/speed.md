## Speed

- Whatever is compiled and run, fused or not, should be near or equal to the same thing
  written and compiled natively.
- Speed is reached only by general means. Where general rules fall short of a hand-written
  equivalent, the gap is recorded and closed by a better general rule or compiler.
- No cost from composition while running: no runtime flags in hot paths, no wider records or
  extra passes for those who do not use them.
- A pipeline that is slow because of what was asked of it (a poor structure for its algorithm,
  a costly shading model) is accepted as slow.
- **◇** Hand-written equivalents remain the yardstick where they exist. Differences beyond
  measurement noise are logged, explained or not.
- New hand-written versions are not made by default to check speed: an educated estimate
  (shader alone, known costs, existing yardsticks) that lands in the ballpark is enough; one is
  written only when numbers look clearly off and the cause cannot be found otherwise (owner,
  2026-11-29).
- Performance data is gathered in the background and nothing waits for it. Its format accepts
  new measures and new methods without invalidating old data.
