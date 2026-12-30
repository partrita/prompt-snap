//! prompt-snap: snapshot-style regression tests for prompts and tool-using agents.
//!
//! Pure Rust rewrite (v0.2.0) of the v0.1.0 Python CLI; output is byte-identical
//! to the Python implementation (version string aside).

pub mod adapter;
pub mod assertions;
pub mod cassette;
pub mod cli;
pub mod evaluate;
pub mod init_cmd;
pub mod json;
pub mod models;
pub mod report;
pub mod suite;
pub mod toml;

mod helptext;
mod printable_table;
mod pyfmt;
mod pytext;

pub const TOOL_NAME: &str = "prompt-snap";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
