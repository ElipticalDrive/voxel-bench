//! The integration tests of mr-core as one test target, so that a change builds one test crate
//! here, not one per file: each file of `tests/` is a module of it, kept where it is (a module
//! shared by several loaded once here); the guard `every_test_file_is_a_module` of mr-parts'
//! tests holds that each is listed. A test starting this binary again names
//! its child test by its module path (`mr_testing::test_name`); `scripts/check.py` runs each
//! module in processes of its own.

#[path = "cores.rs"] mod cores;
#[path = "declarations.rs"] mod declarations;
#[path = "on_disk.rs"] mod on_disk;
#[path = "requested.rs"] mod requested;
#[path = "shares.rs"] mod shares;
#[path = "unreachable.rs"] mod unreachable;

