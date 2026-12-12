//! Analytics module for data export and querying
//!
//! This module provides:
//! - Parquet export for trades, orders, and positions
//! - DuckDB integration for analytics queries
//! - Pre-built analytics queries for common metrics

pub mod duckdb_query;
pub mod parquet_export;

pub use duckdb_query::*;
pub use parquet_export::*;
