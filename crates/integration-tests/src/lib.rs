//! Integration tests for EventIndex platform
//!
//! This crate provides comprehensive integration tests that span multiple
//! platform modules, including:
//! - Oracle → Dispute workflow tests with deterministic fixtures
//! - Liquidity API load tests
//! - Market maker bot simulation
//! - End-to-end EQC certification tests

pub mod fixtures;
pub mod liquidity_load;
pub mod mm_simulation;
pub mod oracle_dispute;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fixtures_load() {
        let fixture = fixtures::OracleFixture::fda_approval_granted();
        assert_eq!(fixture.surface_id, "FDA-APPROVAL-XYZ-2024");
        assert!(fixture.expected_resolution);
    }
}
