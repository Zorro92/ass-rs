//! Position tracking utilities for incremental parsing
//!
//! Provides efficient position tracking with line/column information
//! for accurate span generation during parsing.

mod lines;
mod tracker;

#[cfg(test)]
mod tests;

pub(in crate::parser) use lines::{after_first_line, first_line};
pub use tracker::PositionTracker;
