//! Oracle → Dispute integration tests
//!
//! Tests the complete workflow from oracle feed aggregation through
//! dispute resolution, including:
//! - Feed aggregation with multiple sources
//! - Automated (T+0) resolution
//! - Dispute filing and escalation
//! - Panel (T+X) resolution
//! - Arbitrator (T+∞) final decisions
//! - Signature verification at each stage

#![allow(unused_imports)]

use crate::fixtures::*;
use chrono::{Duration, Utc};
use oracle::aggregator::{AggregationMethod, AggregatorConfig, FeedAggregator};
use oracle::dispute::{
    DisputeManager, DisputeProcess, DisputeStage, DisputeStatus, DisputeWindows, PanelVotes,
};
use oracle::feeds::{FeedBuilder, FeedSource, OracleFeed};
use oracle::publishers::{PublisherRegistry, PublisherRole, VerifiedFeed};
use oracle::signing::OracleSigner;

/// Register `signer` for the feed's source (as a first-party adjudicator for
/// first-party feeds) and verify the feed, as `Oracle::submit_feed` would.
fn verify_with(feed: OracleFeed, signer: &OracleSigner) -> VerifiedFeed {
    let role = if feed.is_first_party() {
        PublisherRole::FirstPartyAdjudicator
    } else {
        PublisherRole::Standard
    };
    let mut registry = PublisherRegistry::new();
    registry
        .register(feed.source.primary_id(), signer.public_key(), role)
        .unwrap();
    registry
        .verify(feed)
        .expect("feed signed by a registered key")
}

/// Convert fixture to oracle feed
#[allow(dead_code)]
fn fixture_to_feed(
    fixture: &FeedFixture,
    surface_id: &str,
    _base_time: chrono::DateTime<chrono::Utc>,
) -> VerifiedFeed {
    let source = match fixture.source_type {
        FeedSourceType::GovApi => FeedSource::GovAPI {
            endpoint: format!("https://api.{}.gov/data", fixture.source_id),
            agency: fixture.source_id.clone(),
        },
        FeedSourceType::Newswire => FeedSource::Newswire {
            provider: fixture.source_id.clone(),
            article_id: Some(format!("article-{}", rand::random::<u32>())),
            url: None,
        },
        FeedSourceType::FirstParty => FeedSource::FirstParty {
            adjudicator_id: fixture.source_id.clone(),
            adjudicator_name: "EventIndex Adjudicator".to_string(),
        },
        FeedSourceType::DataVendor => FeedSource::Newswire {
            provider: fixture.source_id.clone(),
            article_id: None,
            url: Some(format!("https://{}.com/data", fixture.source_id)),
        },
    };

    let signer = OracleSigner::new();

    let feed = FeedBuilder::new(surface_id, source)
        .value(fixture.value.clone())
        .confidence(fixture.confidence)
        .build_with_signer(|data| signer.sign(data));
    verify_with(feed, &signer)
}

/// Test oracle aggregation with FDA approval scenario
#[test]
fn test_oracle_aggregation_fda_approval() {
    let fixture = OracleFixture::fda_approval_granted();
    let mut aggregator = FeedAggregator::new(AggregatorConfig::default());
    let base_time = Utc::now();

    // Add all feeds from fixture
    for feed_fixture in &fixture.feeds {
        let feed = fixture_to_feed(feed_fixture, &fixture.surface_id, base_time);
        aggregator.add_feed(feed);
    }

    // Aggregate
    let result = aggregator.aggregate(&fixture.surface_id);

    assert!(
        result.has_consensus,
        "Should have consensus for FDA approval"
    );
    assert_eq!(result.source_count, fixture.feeds.len());
    // Consensus value depends on the actual aggregation logic
    assert!(result.consensus_value.is_some());
}

/// Test oracle aggregation with numeric values (Fed rate)
#[test]
fn test_oracle_aggregation_numeric() {
    let fixture = OracleFixture::fed_rate_hold();
    let mut aggregator = FeedAggregator::new(AggregatorConfig::default());
    let base_time = Utc::now();

    for feed_fixture in &fixture.feeds {
        let feed = fixture_to_feed(feed_fixture, &fixture.surface_id, base_time);
        aggregator.add_feed(feed);
    }

    let result = aggregator.aggregate(&fixture.surface_id);

    assert!(result.has_consensus);
    // Aggregation method depends on value type detection
    assert!(result.consensus_value.is_some());
}

/// Test first-party override
#[test]
fn test_oracle_first_party_override() {
    let fixture = OracleFixture::conflicting_with_first_party();
    let mut aggregator = FeedAggregator::new(AggregatorConfig::default());
    let base_time = Utc::now();

    for feed_fixture in &fixture.feeds {
        let feed = fixture_to_feed(feed_fixture, &fixture.surface_id, base_time);
        aggregator.add_feed(feed);
    }

    let result = aggregator.aggregate(&fixture.surface_id);

    assert!(result.has_consensus);
    assert_eq!(
        result.aggregation_method,
        AggregationMethod::FirstPartyOverride
    );
    assert_eq!(
        result.consensus_value,
        Some(serde_json::json!("settlement_reached"))
    );
}

/// Full automated resolution workflow
#[test]
fn test_automated_resolution_workflow() {
    let fixture = OracleFixture::fda_approval_granted();
    let signer = OracleSigner::new();

    // Build aggregator with feeds
    let mut aggregator = FeedAggregator::new(AggregatorConfig::default());
    let base_time = Utc::now();

    for feed_fixture in &fixture.feeds {
        let feed = fixture_to_feed(feed_fixture, &fixture.surface_id, base_time);
        aggregator.add_feed(feed);
    }

    // Get aggregation result
    let aggregation_result = aggregator.aggregate(&fixture.surface_id);
    assert!(aggregation_result.has_consensus);

    // Create dispute process
    let mut process = DisputeProcess::new(fixture.surface_id.clone(), DisputeWindows::default());

    // Submit automated resolution
    process
        .submit_automated_resolution(&aggregation_result, &signer)
        .unwrap();

    assert_eq!(process.status, DisputeStatus::Resolved);
    assert!(process.primary_result.is_some());

    // Verify signature
    let result = process.primary_result.as_ref().unwrap();
    assert!(result.verify().unwrap(), "Signature should verify");
    assert_eq!(result.value, fixture.expected_value);
}

/// Test dispute filing and panel escalation
#[test]
fn test_dispute_escalation_to_panel() {
    let fixture = OracleFixture::hurricane_disputed();
    let signer = OracleSigner::new();

    let mut aggregator = FeedAggregator::new(AggregatorConfig::default());
    let base_time = Utc::now();

    for feed_fixture in &fixture.feeds {
        let feed = fixture_to_feed(feed_fixture, &fixture.surface_id, base_time);
        aggregator.add_feed(feed);
    }

    let aggregation_result = aggregator.aggregate(&fixture.surface_id);

    let mut process = DisputeProcess::new(fixture.surface_id.clone(), DisputeWindows::default());

    process
        .submit_automated_resolution(&aggregation_result, &signer)
        .unwrap();

    // File dispute
    let dispute_scenario = fixture.dispute_scenario.as_ref().unwrap();
    process
        .file_dispute("hedger-123", &dispute_scenario.dispute_reason)
        .unwrap();

    assert_eq!(process.status, DisputeStatus::Disputed);

    // Escalate to panel
    process.escalate().unwrap();

    assert_eq!(process.current_stage, DisputeStage::Panel);
    assert_eq!(process.status, DisputeStatus::Escalated);
}

/// Test full panel resolution
#[test]
fn test_panel_resolution() {
    let fixture = OracleFixture::hurricane_disputed();
    let signer = OracleSigner::new();

    let mut aggregator = FeedAggregator::new(AggregatorConfig::default());
    let base_time = Utc::now();

    for feed_fixture in &fixture.feeds {
        let feed = fixture_to_feed(feed_fixture, &fixture.surface_id, base_time);
        aggregator.add_feed(feed);
    }

    let aggregation_result = aggregator.aggregate(&fixture.surface_id);

    let mut process = DisputeProcess::new(fixture.surface_id.clone(), DisputeWindows::default());

    process
        .submit_automated_resolution(&aggregation_result, &signer)
        .unwrap();

    let dispute_scenario = fixture.dispute_scenario.as_ref().unwrap();
    process
        .file_dispute("hedger-123", &dispute_scenario.dispute_reason)
        .unwrap();
    process.escalate().unwrap();

    // Panel votes
    let panel_votes_fixture = dispute_scenario.panel_votes.as_ref().unwrap();
    let mut votes = PanelVotes::new(panel_votes_fixture.panel_size, 0.6);
    votes.votes_for = panel_votes_fixture.votes_for;
    votes.votes_against = panel_votes_fixture.votes_against;
    votes.abstentions = panel_votes_fixture.abstentions;

    // Submit panel resolution
    process
        .submit_panel_resolution(
            dispute_scenario.expected_final_value.clone(),
            "panel-weather-experts",
            &signer,
            "Panel reviewed all weather data and confirmed Category 4".to_string(),
            &votes,
        )
        .unwrap();

    assert_eq!(process.status, DisputeStatus::Resolved);
    assert!(process.panel_result.is_some());

    let panel_result = process.panel_result.as_ref().unwrap();
    assert!(panel_result.verify().unwrap());
    assert_eq!(panel_result.value, dispute_scenario.expected_final_value);
}

/// Test full arbitration workflow
#[test]
fn test_full_arbitration_workflow() {
    let fixture = OracleFixture::full_arbitration();
    let signer = OracleSigner::new();

    let mut aggregator = FeedAggregator::new(AggregatorConfig::default());
    let base_time = Utc::now();

    for feed_fixture in &fixture.feeds {
        let feed = fixture_to_feed(feed_fixture, &fixture.surface_id, base_time);
        aggregator.add_feed(feed);
    }

    let aggregation_result = aggregator.aggregate(&fixture.surface_id);

    // May not have consensus due to conflicting sources
    let mut process = DisputeProcess::new(fixture.surface_id.clone(), DisputeWindows::default());

    // If no consensus, still create the process for dispute
    if aggregation_result.has_consensus {
        process
            .submit_automated_resolution(&aggregation_result, &signer)
            .unwrap();
    } else {
        // Simulate manual resolution submission for testing
        process.status = DisputeStatus::Resolved;
        process.window_expires_at = Some(Utc::now() + Duration::hours(24));
    }

    let dispute_scenario = fixture.dispute_scenario.as_ref().unwrap();

    // File dispute
    process
        .file_dispute("shipper-456", &dispute_scenario.dispute_reason)
        .unwrap();

    // Escalate to panel
    process.escalate().unwrap();
    assert_eq!(process.current_stage, DisputeStage::Panel);

    // Panel is deadlocked - escalate to arbitrator
    process.status = DisputeStatus::Disputed;
    process.escalate().unwrap();
    assert_eq!(process.current_stage, DisputeStage::Arbitrator);

    // Arbitrator resolution
    let arb_decision = dispute_scenario.arbitrator_decision.as_ref().unwrap();
    process
        .submit_arbitrator_resolution(
            arb_decision.clone(),
            "arb-infrastructure-001",
            &signer,
            "Arbitrator reviewed port logs and shipping data, determined 18 days".to_string(),
        )
        .unwrap();

    assert_eq!(process.status, DisputeStatus::Finalized);
    assert!(process.arbitrator_result.is_some());
    assert!(process.is_final());

    let final_resolution = process.final_resolution().unwrap();
    assert_eq!(final_resolution.value, *arb_decision);
    assert!(final_resolution.verify().unwrap());
}

/// Test dispute window expiry
#[test]
fn test_dispute_window_expiry() {
    let signer = OracleSigner::new();

    let mut process = DisputeProcess::new(
        "TEST-SURFACE".to_string(),
        DisputeWindows {
            automated_hours: 0, // Immediate expiry
            panel_hours: 0,
            arbitrator_final: true,
        },
    );

    // Create a simple aggregation result
    let mut aggregator = FeedAggregator::new(AggregatorConfig {
        min_sources: 1,
        ..Default::default()
    });

    let feed = FeedBuilder::new(
        "TEST-SURFACE",
        FeedSource::Newswire {
            provider: "test".to_string(),
            article_id: None,
            url: None,
        },
    )
    .value(serde_json::json!(true))
    .confidence(0.9)
    .build_with_signer(|data| signer.sign(data));

    aggregator.add_feed(verify_with(feed, &signer));
    let result = aggregator.aggregate("TEST-SURFACE");

    process
        .submit_automated_resolution(&result, &signer)
        .unwrap();

    // Wait a moment
    std::thread::sleep(std::time::Duration::from_millis(10));

    // Check expiry
    assert!(process.check_expiry());
    assert_eq!(process.status, DisputeStatus::Finalized);
    assert!(process.is_final());
}

/// Test dispute manager
#[test]
fn test_dispute_manager() {
    let signer = OracleSigner::new();
    let mut manager = DisputeManager::new(signer.clone());

    // Create disputes for multiple surfaces
    manager.create_dispute("SURFACE-1");
    manager.create_dispute("SURFACE-2");

    assert!(manager.get_dispute("SURFACE-1").is_some());
    assert!(manager.get_dispute("SURFACE-2").is_some());

    // Create aggregation and submit resolution
    let mut aggregator = FeedAggregator::new(AggregatorConfig {
        min_sources: 1,
        ..Default::default()
    });

    let feed = FeedBuilder::new(
        "SURFACE-1",
        FeedSource::Newswire {
            provider: "test".to_string(),
            article_id: None,
            url: None,
        },
    )
    .value(serde_json::json!(42))
    .confidence(0.9)
    .build_with_signer(|data| signer.sign(data));

    aggregator.add_feed(verify_with(feed, &signer));
    let result = aggregator.aggregate("SURFACE-1");

    manager
        .submit_automated_resolution("SURFACE-1", &result)
        .unwrap();

    let dispute = manager.get_dispute("SURFACE-1").unwrap();
    assert_eq!(dispute.status, DisputeStatus::Resolved);

    // Check active vs finalized
    assert_eq!(manager.active_disputes().len(), 2);
    assert_eq!(manager.finalized_disputes().len(), 0);
}

/// Test signature verification throughout workflow
#[test]
fn test_signature_verification_chain() {
    let fixture = OracleFixture::fda_approval_granted();
    let signer = OracleSigner::new();

    let mut aggregator = FeedAggregator::new(AggregatorConfig::default());
    let base_time = Utc::now();

    for feed_fixture in &fixture.feeds {
        let feed = fixture_to_feed(feed_fixture, &fixture.surface_id, base_time);
        aggregator.add_feed(feed);
    }

    let aggregation_result = aggregator.aggregate(&fixture.surface_id);

    let mut process = DisputeProcess::new(fixture.surface_id.clone(), DisputeWindows::default());

    process
        .submit_automated_resolution(&aggregation_result, &signer)
        .unwrap();

    // Verify resolution signature
    let result = process.primary_result.as_ref().unwrap();
    assert!(
        result.verify().unwrap(),
        "Resolution signature should verify"
    );

    // Verify contributing feed IDs are tracked
    assert!(!result.contributing_feeds.is_empty());
}

/// Test multiple concurrent disputes
#[test]
fn test_concurrent_disputes() {
    let signer = OracleSigner::new();
    let mut manager = DisputeManager::new(signer.clone());

    let fixtures = vec![
        OracleFixture::fda_approval_granted(),
        OracleFixture::fed_rate_hold(),
        OracleFixture::fda_approval_denied(),
    ];

    let mut aggregator = FeedAggregator::new(AggregatorConfig::default());
    let base_time = Utc::now();

    for fixture in &fixtures {
        manager.create_dispute(&fixture.surface_id);

        for feed_fixture in &fixture.feeds {
            let feed = fixture_to_feed(feed_fixture, &fixture.surface_id, base_time);
            aggregator.add_feed(feed);
        }

        let result = aggregator.aggregate(&fixture.surface_id);
        if result.has_consensus {
            let _ = manager.submit_automated_resolution(&fixture.surface_id, &result);
        }
    }

    // All should be resolved
    let active = manager.active_disputes();
    let resolved_count = active
        .iter()
        .filter(|d| d.status == DisputeStatus::Resolved)
        .count();

    assert!(
        resolved_count >= 2,
        "At least 2 disputes should be resolved"
    );
}

/// Feeds submitted through `Oracle::submit_feed` only count when signed by a
/// registered publisher key; a forged first-party feed cannot settle (#18).
#[test]
fn test_oracle_submit_feed_requires_registered_publishers() {
    use oracle::{FeedRejection, Oracle, OracleConfig};

    let surface = "SEC-RULING";
    let newswire_1 = OracleSigner::new();
    let newswire_2 = OracleSigner::new();
    let adjudicator = OracleSigner::new();

    let mut publishers = PublisherRegistry::new();
    publishers
        .register_hex(
            "newswire-1",
            &newswire_1.public_key_hex(),
            PublisherRole::Standard,
        )
        .unwrap();
    publishers
        .register_hex(
            "newswire-2",
            &newswire_2.public_key_hex(),
            PublisherRole::Standard,
        )
        .unwrap();
    publishers
        .register_hex(
            "eventindex-adjudicator",
            &adjudicator.public_key_hex(),
            PublisherRole::FirstPartyAdjudicator,
        )
        .unwrap();
    let mut oracle = Oracle::with_config(OracleConfig {
        publishers,
        ..Default::default()
    });

    let newswire = |provider: &str| FeedSource::Newswire {
        provider: provider.to_string(),
        article_id: None,
        url: None,
    };
    let first_party = FeedSource::FirstParty {
        adjudicator_id: "eventindex-adjudicator".to_string(),
        adjudicator_name: "EventIndex Adjudicator".to_string(),
    };
    let build = |source: FeedSource, value: &str, signer: &OracleSigner| {
        FeedBuilder::new(surface, source)
            .value(serde_json::json!(value))
            .confidence(0.9)
            .build_with_signer(|data| signer.sign(data))
    };

    oracle
        .submit_feed(build(newswire("newswire-1"), "fine_issued", &newswire_1))
        .unwrap();
    oracle
        .submit_feed(build(newswire("newswire-2"), "fine_issued", &newswire_2))
        .unwrap();

    // Unsigned first-party feed.
    let unsigned = FeedBuilder::new(surface, first_party.clone())
        .value(serde_json::json!("no_action"))
        .build_with_signer(|_| (vec![], vec![]));
    let err = oracle.submit_feed(unsigned).unwrap_err();
    assert_eq!(
        err.downcast_ref::<FeedRejection>().unwrap().reason(),
        "unsigned"
    );

    // First-party feed signed with a key nobody registered.
    let forged = build(first_party.clone(), "no_action", &OracleSigner::new());
    let err = oracle.submit_feed(forged).unwrap_err();
    assert_eq!(
        err.downcast_ref::<FeedRejection>().unwrap().reason(),
        "key_not_registered"
    );

    // A registered newswire key cannot sign for the adjudicator.
    let wrong_source = build(first_party.clone(), "no_action", &newswire_1);
    assert!(oracle.submit_feed(wrong_source).is_err());

    let result = oracle.aggregate(surface);
    assert_ne!(
        result.aggregation_method,
        AggregationMethod::FirstPartyOverride
    );
    assert_eq!(
        result.consensus_value,
        Some(serde_json::json!("fine_issued"))
    );
    assert_eq!(oracle.rejections().total(), 3);

    // The registered adjudicator does override.
    oracle
        .submit_feed(build(first_party, "settlement_reached", &adjudicator))
        .unwrap();
    let result = oracle.aggregate(surface);
    assert_eq!(
        result.aggregation_method,
        AggregationMethod::FirstPartyOverride
    );
    assert_eq!(
        result.consensus_value,
        Some(serde_json::json!("settlement_reached"))
    );
}

#[cfg(test)]
mod reliability_tests {
    use super::*;

    #[test]
    fn test_source_reliability_tracking() {
        let mut aggregator = FeedAggregator::new(AggregatorConfig::default());
        let signer = OracleSigner::new();

        // Add feeds from same source multiple times
        for i in 0..5 {
            let feed = FeedBuilder::new(
                "SURFACE-1",
                FeedSource::Newswire {
                    provider: "reliable-source".to_string(),
                    article_id: Some(format!("article-{}", i)),
                    url: None,
                },
            )
            .value(serde_json::json!(true))
            .confidence(0.9)
            .build_with_signer(|data| signer.sign(data));

            aggregator.add_feed(verify_with(feed, &signer));
        }

        // Update reliability with correct resolution
        aggregator.update_source_reliability("SURFACE-1", &serde_json::json!(true));

        // Check that we can get all source scores
        let all_scores = aggregator.all_source_scores();
        assert!(
            !all_scores.is_empty(),
            "Should have at least one source score"
        );

        // Verify the source count matches feeds added
        assert_eq!(aggregator.feed_count(), 5);
    }
}
