use crate::aggregator::AggregationResult;
use crate::feeds::{FeedId, ResolutionValue};
use crate::signing::{verify_signature, OracleSigner};
use anyhow::{anyhow, Result};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tracing::info;

/// Unique identifier for a dispute
pub type DisputeId = String;

/// Unique identifier for a resolver (panel member or arbitrator)
pub type ResolverId = String;

/// Dispute resolution stages
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisputeStage {
    /// T+0: Automated resolution from oracle feeds
    Automated,
    /// T+X: Human panel review
    Panel,
    /// T+∞: Final arbitrator decision
    Arbitrator,
}

impl DisputeStage {
    /// Get the next escalation stage
    pub fn next(&self) -> Option<Self> {
        match self {
            DisputeStage::Automated => Some(DisputeStage::Panel),
            DisputeStage::Panel => Some(DisputeStage::Arbitrator),
            DisputeStage::Arbitrator => None, // Final stage
        }
    }

    /// Check if this is the final stage
    pub fn is_final(&self) -> bool {
        matches!(self, DisputeStage::Arbitrator)
    }
}

/// Status of a dispute process
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisputeStatus {
    /// Awaiting initial resolution
    Pending,
    /// Resolved at current stage
    Resolved,
    /// Dispute filed, under review
    Disputed,
    /// Escalated to next tier
    Escalated,
    /// Resolution is final and binding
    Finalized,
    /// Dispute was withdrawn
    Withdrawn,
    /// Resolution expired without dispute
    Expired,
}

/// Resolution result from any tier
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolutionResult {
    /// The resolved value
    pub value: serde_json::Value,
    /// Parsed resolution value
    pub resolution: Option<ResolutionValue>,
    /// ID of the resolver (system, panel member, or arbitrator)
    pub resolver_id: ResolverId,
    /// Timestamp of resolution
    pub resolved_at: DateTime<Utc>,
    /// Ed25519 signature of the resolution
    pub signature: Vec<u8>,
    /// Public key of the signer
    pub signer_key: Vec<u8>,
    /// Optional reasoning for the resolution
    pub reasoning: Option<String>,
    /// Confidence score (0.0 - 1.0)
    pub confidence: f64,
    /// Contributing feed IDs (for automated resolution)
    pub contributing_feeds: Vec<FeedId>,
}

impl ResolutionResult {
    /// Create a new resolution result with signing
    pub fn new(
        value: serde_json::Value,
        resolver_id: ResolverId,
        signer: &OracleSigner,
        reasoning: Option<String>,
        confidence: f64,
        contributing_feeds: Vec<FeedId>,
    ) -> Self {
        let resolved_at = Utc::now();
        let resolution = ResolutionValue::from_json(&value);

        // Create signable data
        let signable = SignableResolution {
            value: value.clone(),
            resolver_id: resolver_id.clone(),
            resolved_at,
        };
        let signable_bytes = serde_json::to_vec(&signable).unwrap_or_default();
        let (signature, signer_key) = signer.sign(&signable_bytes);

        Self {
            value,
            resolution,
            resolver_id,
            resolved_at,
            signature,
            signer_key,
            reasoning,
            confidence,
            contributing_feeds,
        }
    }

    /// Verify the resolution signature
    pub fn verify(&self) -> Result<bool> {
        let signable = SignableResolution {
            value: self.value.clone(),
            resolver_id: self.resolver_id.clone(),
            resolved_at: self.resolved_at,
        };
        let signable_bytes = serde_json::to_vec(&signable)?;
        verify_signature(&signable_bytes, &self.signature, &self.signer_key)
    }
}

/// Data that gets signed for a resolution
#[derive(Serialize, Deserialize)]
struct SignableResolution {
    value: serde_json::Value,
    resolver_id: ResolverId,
    resolved_at: DateTime<Utc>,
}

/// Event in the dispute lifecycle
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisputeEvent {
    /// Event timestamp
    pub timestamp: DateTime<Utc>,
    /// Type of event
    pub event_type: DisputeEventType,
    /// Actor who triggered the event
    pub actor: String,
    /// Additional details
    pub details: Option<serde_json::Value>,
}

/// Types of dispute events
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum DisputeEventType {
    /// Initial resolution submitted
    ResolutionSubmitted,
    /// Dispute window opened
    DisputeWindowOpened,
    /// Dispute filed by a party
    DisputeFiled,
    /// Evidence submitted
    EvidenceSubmitted,
    /// Panel review started
    PanelReviewStarted,
    /// Panel vote cast
    PanelVoteCast,
    /// Panel resolution reached
    PanelResolved,
    /// Escalated to arbitrator
    EscalatedToArbitrator,
    /// Arbitrator assigned
    ArbitratorAssigned,
    /// Arbitrator resolution
    ArbitratorResolved,
    /// Resolution finalized
    Finalized,
    /// Dispute withdrawn
    Withdrawn,
    /// Dispute window expired
    WindowExpired,
}

/// Complete dispute process for a surface
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisputeProcess {
    /// Unique dispute ID
    pub dispute_id: DisputeId,
    /// Surface ID being resolved
    pub surface_id: String,
    /// Current stage
    pub current_stage: DisputeStage,
    /// Current status
    pub status: DisputeStatus,
    /// T+0 automated result
    pub primary_result: Option<ResolutionResult>,
    /// T+X panel result
    pub panel_result: Option<ResolutionResult>,
    /// T+∞ arbitrator result
    pub arbitrator_result: Option<ResolutionResult>,
    /// Event history
    pub events: Vec<DisputeEvent>,
    /// Dispute window duration for each stage
    pub dispute_windows: DisputeWindows,
    /// When the current dispute window expires
    pub window_expires_at: Option<DateTime<Utc>>,
    /// Created timestamp
    pub created_at: DateTime<Utc>,
    /// Last updated timestamp
    pub updated_at: DateTime<Utc>,
}

/// Dispute window configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisputeWindows {
    /// Hours to dispute automated resolution
    pub automated_hours: i64,
    /// Hours to dispute panel resolution
    pub panel_hours: i64,
    /// Arbitrator decision is final (no window)
    pub arbitrator_final: bool,
}

impl Default for DisputeWindows {
    fn default() -> Self {
        Self {
            automated_hours: 24, // 24 hours to dispute T+0
            panel_hours: 48,     // 48 hours to dispute T+X
            arbitrator_final: true,
        }
    }
}

impl DisputeProcess {
    /// Create a new dispute process
    pub fn new(surface_id: String, windows: DisputeWindows) -> Self {
        let now = Utc::now();
        Self {
            dispute_id: uuid::Uuid::new_v4().to_string(),
            surface_id,
            current_stage: DisputeStage::Automated,
            status: DisputeStatus::Pending,
            primary_result: None,
            panel_result: None,
            arbitrator_result: None,
            events: Vec::new(),
            dispute_windows: windows,
            window_expires_at: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// Submit automated (T+0) resolution from oracle aggregation
    pub fn submit_automated_resolution(
        &mut self,
        aggregation: &AggregationResult,
        signer: &OracleSigner,
    ) -> Result<()> {
        if self.status != DisputeStatus::Pending {
            return Err(anyhow!("Cannot submit resolution: dispute is not pending"));
        }

        if !aggregation.has_consensus {
            return Err(anyhow!("Cannot submit resolution: no consensus reached"));
        }

        let value = aggregation
            .consensus_value
            .clone()
            .ok_or_else(|| anyhow!("No consensus value available"))?;

        let result = ResolutionResult::new(
            value,
            "system:oracle".to_string(),
            signer,
            Some(format!(
                "Automated resolution via {} with {}/{} sources agreeing",
                format!("{:?}", aggregation.aggregation_method),
                aggregation.agreeing_sources,
                aggregation.source_count
            )),
            aggregation.consensus_confidence,
            aggregation.feeds_considered.clone(),
        );

        self.primary_result = Some(result);
        self.status = DisputeStatus::Resolved;
        self.window_expires_at =
            Some(Utc::now() + Duration::hours(self.dispute_windows.automated_hours));

        self.add_event(DisputeEventType::ResolutionSubmitted, "system", None);
        self.add_event(
            DisputeEventType::DisputeWindowOpened,
            "system",
            Some(serde_json::json!({
                "expires_at": self.window_expires_at,
                "hours": self.dispute_windows.automated_hours
            })),
        );

        info!(
            surface_id = %self.surface_id,
            dispute_id = %self.dispute_id,
            "Automated resolution submitted"
        );

        Ok(())
    }

    /// File a dispute against the current resolution
    pub fn file_dispute(&mut self, actor: &str, reason: &str) -> Result<()> {
        if self.status != DisputeStatus::Resolved {
            return Err(anyhow!("Cannot file dispute: no resolution to dispute"));
        }

        // Check if window has expired
        if let Some(expires) = self.window_expires_at {
            if Utc::now() > expires {
                self.status = DisputeStatus::Finalized;
                self.add_event(DisputeEventType::WindowExpired, "system", None);
                return Err(anyhow!("Dispute window has expired"));
            }
        }

        self.status = DisputeStatus::Disputed;
        self.add_event(
            DisputeEventType::DisputeFiled,
            actor,
            Some(serde_json::json!({ "reason": reason })),
        );

        info!(
            surface_id = %self.surface_id,
            dispute_id = %self.dispute_id,
            actor = %actor,
            "Dispute filed"
        );

        Ok(())
    }

    /// Escalate to the next tier
    pub fn escalate(&mut self) -> Result<()> {
        if self.status != DisputeStatus::Disputed {
            return Err(anyhow!("Cannot escalate: dispute not in disputed status"));
        }

        let next_stage = self
            .current_stage
            .next()
            .ok_or_else(|| anyhow!("Already at final stage, cannot escalate"))?;

        self.current_stage = next_stage;
        self.status = DisputeStatus::Escalated;
        self.window_expires_at = None;

        let event_type = match next_stage {
            DisputeStage::Panel => DisputeEventType::PanelReviewStarted,
            DisputeStage::Arbitrator => DisputeEventType::EscalatedToArbitrator,
            _ => DisputeEventType::EscalatedToArbitrator,
        };

        self.add_event(event_type, "system", None);

        info!(
            surface_id = %self.surface_id,
            dispute_id = %self.dispute_id,
            stage = ?next_stage,
            "Dispute escalated"
        );

        Ok(())
    }

    /// Submit panel (T+X) resolution
    pub fn submit_panel_resolution(
        &mut self,
        value: serde_json::Value,
        panel_id: &str,
        signer: &OracleSigner,
        reasoning: String,
        votes: &PanelVotes,
    ) -> Result<()> {
        if self.current_stage != DisputeStage::Panel {
            return Err(anyhow!("Not in panel stage"));
        }

        if !votes.has_quorum() {
            return Err(anyhow!("Panel quorum not reached"));
        }

        let result = ResolutionResult::new(
            value,
            format!("panel:{}", panel_id),
            signer,
            Some(reasoning),
            votes.confidence(),
            vec![],
        );

        self.panel_result = Some(result);
        self.status = DisputeStatus::Resolved;
        self.window_expires_at =
            Some(Utc::now() + Duration::hours(self.dispute_windows.panel_hours));

        self.add_event(
            DisputeEventType::PanelResolved,
            panel_id,
            Some(serde_json::json!({
                "votes_for": votes.votes_for,
                "votes_against": votes.votes_against,
                "abstentions": votes.abstentions
            })),
        );
        self.add_event(
            DisputeEventType::DisputeWindowOpened,
            "system",
            Some(serde_json::json!({
                "expires_at": self.window_expires_at,
                "hours": self.dispute_windows.panel_hours
            })),
        );

        info!(
            surface_id = %self.surface_id,
            dispute_id = %self.dispute_id,
            panel_id = %panel_id,
            "Panel resolution submitted"
        );

        Ok(())
    }

    /// Submit arbitrator (T+∞) resolution (final)
    pub fn submit_arbitrator_resolution(
        &mut self,
        value: serde_json::Value,
        arbitrator_id: &str,
        signer: &OracleSigner,
        reasoning: String,
    ) -> Result<()> {
        if self.current_stage != DisputeStage::Arbitrator {
            return Err(anyhow!("Not in arbitrator stage"));
        }

        let result = ResolutionResult::new(
            value,
            format!("arbitrator:{}", arbitrator_id),
            signer,
            Some(reasoning),
            1.0, // Arbitrator resolution is definitive
            vec![],
        );

        self.arbitrator_result = Some(result);
        self.status = DisputeStatus::Finalized; // Arbitrator is final
        self.window_expires_at = None;

        self.add_event(DisputeEventType::ArbitratorResolved, arbitrator_id, None);
        self.add_event(DisputeEventType::Finalized, "system", None);

        info!(
            surface_id = %self.surface_id,
            dispute_id = %self.dispute_id,
            arbitrator_id = %arbitrator_id,
            "Arbitrator resolution submitted (final)"
        );

        Ok(())
    }

    /// Check if dispute window has expired and finalize if so
    pub fn check_expiry(&mut self) -> bool {
        if self.status == DisputeStatus::Resolved {
            if let Some(expires) = self.window_expires_at {
                if Utc::now() > expires {
                    self.status = DisputeStatus::Finalized;
                    self.add_event(DisputeEventType::WindowExpired, "system", None);
                    self.add_event(DisputeEventType::Finalized, "system", None);

                    info!(
                        surface_id = %self.surface_id,
                        dispute_id = %self.dispute_id,
                        "Dispute window expired, resolution finalized"
                    );

                    return true;
                }
            }
        }
        false
    }

    /// Get the final resolution (if finalized)
    pub fn final_resolution(&self) -> Option<&ResolutionResult> {
        if self.status != DisputeStatus::Finalized {
            return None;
        }

        // Return the most recent valid resolution
        self.arbitrator_result
            .as_ref()
            .or(self.panel_result.as_ref())
            .or(self.primary_result.as_ref())
    }

    /// Withdraw a dispute
    pub fn withdraw(&mut self, actor: &str) -> Result<()> {
        if self.status != DisputeStatus::Disputed {
            return Err(anyhow!("Cannot withdraw: no active dispute"));
        }

        self.status = DisputeStatus::Withdrawn;
        self.add_event(DisputeEventType::Withdrawn, actor, None);

        // If withdrawn, the previous resolution stands
        // Re-open dispute window from where it was
        if self.current_stage == DisputeStage::Panel {
            // Fall back to automated result
            self.current_stage = DisputeStage::Automated;
            self.status = DisputeStatus::Finalized;
            self.add_event(DisputeEventType::Finalized, "system", None);
        }

        Ok(())
    }

    /// Add an event to the history
    fn add_event(
        &mut self,
        event_type: DisputeEventType,
        actor: &str,
        details: Option<serde_json::Value>,
    ) {
        self.events.push(DisputeEvent {
            timestamp: Utc::now(),
            event_type,
            actor: actor.to_string(),
            details,
        });
        self.updated_at = Utc::now();
    }

    /// Check if resolution is final
    pub fn is_final(&self) -> bool {
        self.status == DisputeStatus::Finalized
    }

    /// Get time remaining in dispute window
    pub fn time_remaining(&self) -> Option<Duration> {
        self.window_expires_at.map(|expires| {
            let remaining = expires - Utc::now();
            if remaining < Duration::zero() {
                Duration::zero()
            } else {
                remaining
            }
        })
    }
}

/// Panel voting record
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PanelVotes {
    /// Votes in favor of the proposed resolution
    pub votes_for: u32,
    /// Votes against
    pub votes_against: u32,
    /// Abstentions
    pub abstentions: u32,
    /// Total panel size
    pub panel_size: u32,
    /// Required quorum (fraction)
    pub quorum_threshold: f64,
    /// Individual votes
    pub individual_votes: HashMap<ResolverId, PanelVote>,
}

/// Individual panel vote
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PanelVote {
    pub voter_id: ResolverId,
    pub vote: VoteChoice,
    pub reasoning: Option<String>,
    pub timestamp: DateTime<Utc>,
    pub signature: Vec<u8>,
    pub signer_key: Vec<u8>,
}

/// Vote choice
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoteChoice {
    For,
    Against,
    Abstain,
}

impl PanelVotes {
    pub fn new(panel_size: u32, quorum_threshold: f64) -> Self {
        Self {
            panel_size,
            quorum_threshold,
            ..Default::default()
        }
    }

    /// Add a vote
    pub fn add_vote(&mut self, vote: PanelVote) {
        match vote.vote {
            VoteChoice::For => self.votes_for += 1,
            VoteChoice::Against => self.votes_against += 1,
            VoteChoice::Abstain => self.abstentions += 1,
        }
        self.individual_votes.insert(vote.voter_id.clone(), vote);
    }

    /// Check if quorum is reached
    pub fn has_quorum(&self) -> bool {
        let total_votes = self.votes_for + self.votes_against + self.abstentions;
        (total_votes as f64 / self.panel_size as f64) >= self.quorum_threshold
    }

    /// Check if resolution passes
    pub fn passes(&self) -> bool {
        self.has_quorum() && self.votes_for > self.votes_against
    }

    /// Calculate confidence based on voting margin
    pub fn confidence(&self) -> f64 {
        let total = self.votes_for + self.votes_against;
        if total == 0 {
            return 0.0;
        }
        (self.votes_for as f64 / total as f64).max(0.5)
    }
}

/// Dispute manager for handling multiple disputes
#[derive(Debug)]
pub struct DisputeManager {
    /// Active disputes by surface ID
    disputes: HashMap<String, DisputeProcess>,
    /// Default dispute windows
    default_windows: DisputeWindows,
    /// System signer for automated resolutions
    system_signer: OracleSigner,
}

impl DisputeManager {
    pub fn new(system_signer: OracleSigner) -> Self {
        Self {
            disputes: HashMap::new(),
            default_windows: DisputeWindows::default(),
            system_signer,
        }
    }

    /// Create a new dispute process for a surface
    pub fn create_dispute(&mut self, surface_id: &str) -> &mut DisputeProcess {
        let process = DisputeProcess::new(surface_id.to_string(), self.default_windows.clone());
        self.disputes.insert(surface_id.to_string(), process);
        self.disputes.get_mut(surface_id).unwrap()
    }

    /// Get a dispute process
    pub fn get_dispute(&self, surface_id: &str) -> Option<&DisputeProcess> {
        self.disputes.get(surface_id)
    }

    /// Get a mutable dispute process
    pub fn get_dispute_mut(&mut self, surface_id: &str) -> Option<&mut DisputeProcess> {
        self.disputes.get_mut(surface_id)
    }

    /// Submit automated resolution from oracle aggregation
    pub fn submit_automated_resolution(
        &mut self,
        surface_id: &str,
        aggregation: &AggregationResult,
    ) -> Result<()> {
        let dispute = self
            .disputes
            .get_mut(surface_id)
            .ok_or_else(|| anyhow!("No dispute process for surface: {}", surface_id))?;

        dispute.submit_automated_resolution(aggregation, &self.system_signer)
    }

    /// Check all disputes for expired windows
    pub fn check_all_expiry(&mut self) -> Vec<String> {
        let mut finalized = Vec::new();
        for (surface_id, dispute) in self.disputes.iter_mut() {
            if dispute.check_expiry() {
                finalized.push(surface_id.clone());
            }
        }
        finalized
    }

    /// Get all active disputes
    pub fn active_disputes(&self) -> Vec<&DisputeProcess> {
        self.disputes.values().filter(|d| !d.is_final()).collect()
    }

    /// Get all finalized disputes
    pub fn finalized_disputes(&self) -> Vec<&DisputeProcess> {
        self.disputes.values().filter(|d| d.is_final()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aggregator::AggregationMethod;

    fn create_test_aggregation(consensus: bool) -> AggregationResult {
        AggregationResult {
            surface_id: "SURFACE-1".to_string(),
            consensus_value: if consensus {
                Some(serde_json::json!(true))
            } else {
                None
            },
            consensus_confidence: 0.85,
            source_count: 3,
            agreeing_sources: 2,
            dissenting_sources: 1,
            has_consensus: consensus,
            feeds_considered: vec!["feed-1".to_string(), "feed-2".to_string()],
            aggregation_method: AggregationMethod::MajorityVote,
        }
    }

    #[test]
    fn test_dispute_process_creation() {
        let process = DisputeProcess::new("SURFACE-1".to_string(), DisputeWindows::default());

        assert_eq!(process.surface_id, "SURFACE-1");
        assert_eq!(process.current_stage, DisputeStage::Automated);
        assert_eq!(process.status, DisputeStatus::Pending);
        assert!(process.primary_result.is_none());
    }

    #[test]
    fn test_automated_resolution() {
        let signer = OracleSigner::new();
        let mut process = DisputeProcess::new("SURFACE-1".to_string(), DisputeWindows::default());

        let aggregation = create_test_aggregation(true);
        process
            .submit_automated_resolution(&aggregation, &signer)
            .unwrap();

        assert_eq!(process.status, DisputeStatus::Resolved);
        assert!(process.primary_result.is_some());
        assert!(process.window_expires_at.is_some());

        // Verify signature
        let result = process.primary_result.as_ref().unwrap();
        assert!(result.verify().unwrap());
    }

    #[test]
    fn test_file_dispute() {
        let signer = OracleSigner::new();
        let mut process = DisputeProcess::new("SURFACE-1".to_string(), DisputeWindows::default());

        let aggregation = create_test_aggregation(true);
        process
            .submit_automated_resolution(&aggregation, &signer)
            .unwrap();

        process
            .file_dispute("user-123", "I disagree with this resolution")
            .unwrap();

        assert_eq!(process.status, DisputeStatus::Disputed);
        assert!(process
            .events
            .iter()
            .any(|e| e.event_type == DisputeEventType::DisputeFiled));
    }

    #[test]
    fn test_escalation_to_panel() {
        let signer = OracleSigner::new();
        let mut process = DisputeProcess::new("SURFACE-1".to_string(), DisputeWindows::default());

        let aggregation = create_test_aggregation(true);
        process
            .submit_automated_resolution(&aggregation, &signer)
            .unwrap();
        process.file_dispute("user-123", "Dispute reason").unwrap();
        process.escalate().unwrap();

        assert_eq!(process.current_stage, DisputeStage::Panel);
        assert_eq!(process.status, DisputeStatus::Escalated);
    }

    #[test]
    fn test_panel_resolution() {
        let signer = OracleSigner::new();
        let mut process = DisputeProcess::new("SURFACE-1".to_string(), DisputeWindows::default());

        // Go through stages
        let aggregation = create_test_aggregation(true);
        process
            .submit_automated_resolution(&aggregation, &signer)
            .unwrap();
        process.file_dispute("user-123", "Dispute").unwrap();
        process.escalate().unwrap();

        // Panel votes
        let mut votes = PanelVotes::new(5, 0.6);
        votes.votes_for = 4;
        votes.votes_against = 1;
        votes.panel_size = 5;

        process
            .submit_panel_resolution(
                serde_json::json!(false),
                "panel-1",
                &signer,
                "Panel determined the resolution should be false".to_string(),
                &votes,
            )
            .unwrap();

        assert_eq!(process.status, DisputeStatus::Resolved);
        assert!(process.panel_result.is_some());
        assert_eq!(
            process.panel_result.as_ref().unwrap().value,
            serde_json::json!(false)
        );
    }

    #[test]
    fn test_arbitrator_final() {
        let signer = OracleSigner::new();
        let mut process = DisputeProcess::new("SURFACE-1".to_string(), DisputeWindows::default());

        // Fast-track to arbitrator stage
        process.current_stage = DisputeStage::Arbitrator;
        process.status = DisputeStatus::Escalated;

        process
            .submit_arbitrator_resolution(
                serde_json::json!(true),
                "arb-1",
                &signer,
                "Final arbitration decision".to_string(),
            )
            .unwrap();

        assert_eq!(process.status, DisputeStatus::Finalized);
        assert!(process.arbitrator_result.is_some());
        assert!(process.is_final());
    }

    #[test]
    fn test_window_expiry() {
        let signer = OracleSigner::new();
        let mut process = DisputeProcess::new(
            "SURFACE-1".to_string(),
            DisputeWindows {
                automated_hours: 0, // Immediate expiry for testing
                panel_hours: 0,
                arbitrator_final: true,
            },
        );

        let aggregation = create_test_aggregation(true);
        process
            .submit_automated_resolution(&aggregation, &signer)
            .unwrap();

        // Wait a moment and check expiry
        std::thread::sleep(std::time::Duration::from_millis(10));
        assert!(process.check_expiry());
        assert_eq!(process.status, DisputeStatus::Finalized);
    }

    #[test]
    fn test_panel_votes() {
        let mut votes = PanelVotes::new(5, 0.6);

        assert!(!votes.has_quorum());

        votes.votes_for = 2;
        votes.votes_against = 1;
        assert!(votes.has_quorum()); // 3/5 = 0.6

        assert!(votes.passes()); // 2 > 1
    }

    #[test]
    fn test_dispute_manager() {
        let signer = OracleSigner::new();
        let mut manager = DisputeManager::new(signer);

        manager.create_dispute("SURFACE-1");
        assert!(manager.get_dispute("SURFACE-1").is_some());

        let aggregation = create_test_aggregation(true);
        manager
            .submit_automated_resolution("SURFACE-1", &aggregation)
            .unwrap();

        let dispute = manager.get_dispute("SURFACE-1").unwrap();
        assert_eq!(dispute.status, DisputeStatus::Resolved);
    }

    #[test]
    fn test_final_resolution() {
        let signer = OracleSigner::new();
        let mut process = DisputeProcess::new(
            "SURFACE-1".to_string(),
            DisputeWindows {
                automated_hours: 0,
                panel_hours: 0,
                arbitrator_final: true,
            },
        );

        let aggregation = create_test_aggregation(true);
        process
            .submit_automated_resolution(&aggregation, &signer)
            .unwrap();

        // Before finalization
        assert!(process.final_resolution().is_none());

        // Finalize
        process.check_expiry();

        // After finalization
        let final_res = process.final_resolution().unwrap();
        assert_eq!(final_res.value, serde_json::json!(true));
    }

    #[test]
    fn test_dispute_stages() {
        assert_eq!(DisputeStage::Automated.next(), Some(DisputeStage::Panel));
        assert_eq!(DisputeStage::Panel.next(), Some(DisputeStage::Arbitrator));
        assert_eq!(DisputeStage::Arbitrator.next(), None);
        assert!(DisputeStage::Arbitrator.is_final());
    }

    #[test]
    fn test_cannot_dispute_without_resolution() {
        let mut process = DisputeProcess::new("SURFACE-1".to_string(), DisputeWindows::default());

        let result = process.file_dispute("user-1", "reason");
        assert!(result.is_err());
    }

    #[test]
    fn test_cannot_escalate_without_dispute() {
        let signer = OracleSigner::new();
        let mut process = DisputeProcess::new("SURFACE-1".to_string(), DisputeWindows::default());

        let aggregation = create_test_aggregation(true);
        process
            .submit_automated_resolution(&aggregation, &signer)
            .unwrap();

        // Try to escalate without filing dispute
        let result = process.escalate();
        assert!(result.is_err());
    }
}
