//! Shared implementation for the `cargo xtask` development tasks.
//!
//! The binary entry point in `main.rs` stays a thin dispatcher so the repository checks can
//! live behind a library target that the integration tests under `xtask/tests/` exercise
//! against synthetic workspace roots.

pub mod tasks;
