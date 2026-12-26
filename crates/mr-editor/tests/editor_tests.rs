//! The integration tests of mr-editor as one test target, so that a change builds one test crate
//! here, not one per file: each file of `tests/` is a module of it, kept where it is (a module
//! shared by several loaded once here); the guard `every_test_file_is_a_module` of mr-parts'
//! tests holds that each is listed. A test starting this binary again names
//! its child test by its module path (`mr_testing::test_name`); `scripts/check.py` runs each
//! module in processes of its own.

// Shared by several modules, loaded once.
#[path = "common/mod.rs"] mod common;

#[path = "boundary.rs"] mod boundary;
#[path = "contract.rs"] mod contract;
#[path = "editor.rs"] mod editor;
#[path = "graphs.rs"] mod graphs;
#[path = "hosted.rs"] mod hosted;
#[path = "inside.rs"] mod inside;
#[path = "palette.rs"] mod palette;
#[path = "panes.rs"] mod panes;
#[path = "pointer.rs"] mod pointer;
#[path = "shown_names.rs"] mod shown_names;
#[path = "timing.rs"] mod timing;
#[path = "tour.rs"] mod tour;
#[path = "words.rs"] mod words;

