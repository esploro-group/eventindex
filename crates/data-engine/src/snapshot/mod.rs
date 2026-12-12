//! Snapshot module for deterministic state capture and replay
//!
//! This module provides:
//! - Rkyv-based zero-copy serialization for system state
//! - Snapshot creation with integrity verification
//! - Snapshot management (list, load, delete, verify)
//! - Support for deterministic replay from any snapshot point

mod manager;
mod types;

pub use manager::*;
pub use types::*;
