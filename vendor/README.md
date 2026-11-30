# Vendored crates

Patched copies of upstream crates, used through `[patch.crates-io]` in the workspace
`Cargo.toml`. Each is the crates.io release unchanged except for the lines marked `Patched`.
Remove a copy (and its patch entry) once a release contains its fixes.

## naga 30.0.2

- `src/front/wgsl/lower/mod.rs`: `rayQueryGenerateIntersection`'s `hit_t` argument is emitted
  before the statement, so an expression such as `e.x` passes validation ("used by a statement
  before it was introduced into the scope"). Upstream: gfx-rs/wgpu#10694 (open).
- `src/back/spv/ray/query.rs`: SPIR-V's generated intersection compares against the committed
  t, not the candidate's (undefined for boxes). Upstream: gfx-rs/wgpu#10698 (merged
  2026-11-14, not released in 30.0.2).
