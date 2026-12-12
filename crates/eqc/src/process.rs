use anyhow::{anyhow, Result};
use chrono::{Duration, Utc};
use tracing::info;
use uuid::Uuid;

use crate::types::*;

/// EQC Process managing the full lifecycle of a surface proposal
#[derive(Debug, Clone)]
pub struct EQCProcess {
    /// The proposal being evaluated
    pub proposal: SurfaceProposal,
    /// Committee handling this proposal
    pub committee: EQCCommittee,
    /// Evaluation stages completed or in progress
    pub evaluation_stages: Vec<EvaluationStage>,
    /// Votes cast by committee members
    pub votes: Vec<CommitteeVote>,
    /// Resolution standard (set upon approval)
    pub resolution_standard: Option<ResolutionStandard>,
    /// Audit trail of events
    pub audit_trail: Vec<EQCEvent>,
}

impl EQCProcess {
    /// Create a new EQC process for a proposal
    pub fn new(proposal: SurfaceProposal, committee: EQCCommittee) -> Self {
        let mut process = Self {
            proposal,
            committee,
            evaluation_stages: Vec::new(),
            votes: Vec::new(),
            resolution_standard: None,
            audit_trail: Vec::new(),
        };

        // Record submission event
        process.record_event(
            EQCEventType::ProposalSubmitted,
            &process.proposal.proposed_by.clone(),
            serde_json::json!({
                "surface_id": process.proposal.surface_definition.surface_id,
                "category": process.proposal.surface_definition.category.as_str()
            }),
        );

        process
    }

    /// Get the proposal ID
    pub fn proposal_id(&self) -> &str {
        &self.proposal.proposal_id
    }

    /// Get current status
    pub fn status(&self) -> ProposalStatus {
        self.proposal.status
    }

    /// Get the surface ID
    pub fn surface_id(&self) -> &str {
        &self.proposal.surface_definition.surface_id
    }

    /// Start the evaluation process
    pub fn start_evaluation(&mut self, reviewer: &str) -> Result<()> {
        if self.proposal.status != ProposalStatus::Submitted {
            return Err(anyhow!(
                "Cannot start evaluation: proposal not in Submitted status"
            ));
        }

        self.update_status(ProposalStatus::UnderReview, reviewer)?;
        self.start_stage(
            EvaluationStageType::InitialScreening,
            Some(reviewer.to_string()),
        )?;

        Ok(())
    }

    /// Start a new evaluation stage
    pub fn start_stage(
        &mut self,
        stage_type: EvaluationStageType,
        reviewer: Option<String>,
    ) -> Result<()> {
        // Check if this stage is already in progress
        if self
            .evaluation_stages
            .iter()
            .any(|s| s.stage_type == stage_type && s.completed_at.is_none())
        {
            return Err(anyhow!("Stage {:?} is already in progress", stage_type));
        }

        let stage = EvaluationStage {
            stage_type,
            started_at: Utc::now(),
            completed_at: None,
            outcome: None,
            notes: Vec::new(),
            reviewer,
        };

        self.evaluation_stages.push(stage);

        self.record_event(
            EQCEventType::StageStarted { stage: stage_type },
            "SYSTEM",
            serde_json::json!({ "stage": stage_type.as_str() }),
        );

        info!(
            proposal_id = %self.proposal_id(),
            stage = stage_type.as_str(),
            "Started evaluation stage"
        );

        Ok(())
    }

    /// Complete an evaluation stage
    pub fn complete_stage(
        &mut self,
        stage_type: EvaluationStageType,
        outcome: StageOutcome,
        notes: Vec<String>,
        reviewer: &str,
    ) -> Result<()> {
        // Find the in-progress stage
        let stage = self
            .evaluation_stages
            .iter_mut()
            .find(|s| s.stage_type == stage_type && s.completed_at.is_none())
            .ok_or_else(|| anyhow!("Stage {:?} not found or already completed", stage_type))?;

        stage.completed_at = Some(Utc::now());
        stage.outcome = Some(outcome);
        stage.notes = notes;

        self.record_event(
            EQCEventType::StageCompleted {
                stage: stage_type,
                outcome,
            },
            reviewer,
            serde_json::json!({
                "stage": stage_type.as_str(),
                "outcome": format!("{:?}", outcome)
            }),
        );

        // Handle stage outcome
        match outcome {
            StageOutcome::Failed => {
                self.update_status(ProposalStatus::Rejected, reviewer)?;
            }
            StageOutcome::Passed | StageOutcome::ConditionalPass => {
                // Progress to next stage if available
                if let Some(next_stage) = stage_type.next_stage() {
                    if next_stage == EvaluationStageType::FinalVote {
                        self.update_status(ProposalStatus::PendingVote, reviewer)?;
                    } else if next_stage == EvaluationStageType::CommitteeDiscussion {
                        self.update_status(ProposalStatus::InEvaluation, reviewer)?;
                    }
                    self.start_stage(next_stage, None)?;
                }
            }
            StageOutcome::Deferred => {
                // Stage will be revisited
            }
        }

        info!(
            proposal_id = %self.proposal_id(),
            stage = stage_type.as_str(),
            outcome = ?outcome,
            "Completed evaluation stage"
        );

        Ok(())
    }

    /// Cast a vote on the proposal
    pub fn cast_vote(&mut self, vote: CommitteeVote) -> Result<()> {
        // Check if voting is open
        if self.proposal.status != ProposalStatus::PendingVote {
            return Err(anyhow!("Voting is not open for this proposal"));
        }

        // Check if member is on the committee
        if !self
            .committee
            .members
            .iter()
            .any(|m| m.member_id == vote.member_id && m.active)
        {
            return Err(anyhow!(
                "Member {} is not an active committee member",
                vote.member_id
            ));
        }

        // Check if member already voted
        if self.votes.iter().any(|v| v.member_id == vote.member_id) {
            return Err(anyhow!("Member {} has already voted", vote.member_id));
        }

        self.record_event(
            EQCEventType::VoteCast {
                decision: vote.vote,
            },
            &vote.member_id,
            serde_json::json!({
                "decision": format!("{:?}", vote.vote),
                "has_conditions": !vote.conditions.is_empty()
            }),
        );

        self.votes.push(vote);

        // Check if voting is complete
        self.check_voting_complete()?;

        Ok(())
    }

    /// Check if voting is complete and tally results
    fn check_voting_complete(&mut self) -> Result<()> {
        let active_members = self.committee.members.iter().filter(|m| m.active).count();
        let votes_cast = self.votes.len();

        // Only tally when all active members have voted
        if votes_cast >= active_members {
            self.tally_votes()?;
        }

        Ok(())
    }

    /// Tally votes and determine outcome
    fn tally_votes(&mut self) -> Result<()> {
        let approve_count = self
            .votes
            .iter()
            .filter(|v| {
                matches!(
                    v.vote,
                    VoteDecision::Approve | VoteDecision::ConditionalApprove
                )
            })
            .count();

        let reject_count = self
            .votes
            .iter()
            .filter(|v| matches!(v.vote, VoteDecision::Reject))
            .count();

        let votes_cast = self.votes.len();

        // Ensure quorum is met
        if votes_cast < self.committee.quorum_count() {
            return Ok(()); // Not enough votes to decide
        }

        let required_approvals = self.committee.approval_count(votes_cast);

        // Complete the final vote stage
        let outcome = if approve_count >= required_approvals {
            StageOutcome::Passed
        } else {
            StageOutcome::Failed
        };

        if let Some(stage) = self
            .evaluation_stages
            .iter_mut()
            .find(|s| s.stage_type == EvaluationStageType::FinalVote && s.completed_at.is_none())
        {
            stage.completed_at = Some(Utc::now());
            stage.outcome = Some(outcome);
            stage.notes.push(format!(
                "Vote tally: {} approve, {} reject, {} required for approval",
                approve_count, reject_count, required_approvals
            ));
        }

        // Update proposal status
        if approve_count >= required_approvals {
            self.update_status(ProposalStatus::Approved, "SYSTEM")?;
            info!(
                proposal_id = %self.proposal_id(),
                approve = approve_count,
                reject = reject_count,
                "Proposal approved"
            );
        } else {
            self.update_status(ProposalStatus::Rejected, "SYSTEM")?;
            info!(
                proposal_id = %self.proposal_id(),
                approve = approve_count,
                reject = reject_count,
                "Proposal rejected"
            );
        }

        Ok(())
    }

    /// Set the resolution standard for an approved surface
    pub fn set_resolution_standard(&mut self, standard: ResolutionStandard) -> Result<()> {
        if self.proposal.status != ProposalStatus::Approved {
            return Err(anyhow!(
                "Can only set resolution standard for approved proposals"
            ));
        }

        self.resolution_standard = Some(standard);
        Ok(())
    }

    /// Activate the surface for trading
    pub fn activate_surface(&mut self, actor: &str) -> Result<()> {
        if self.proposal.status != ProposalStatus::Approved {
            return Err(anyhow!("Can only activate approved surfaces"));
        }

        if self.resolution_standard.is_none() {
            return Err(anyhow!("Resolution standard must be set before activation"));
        }

        self.update_status(ProposalStatus::Active, actor)?;

        self.record_event(
            EQCEventType::SurfaceActivated,
            actor,
            serde_json::json!({ "surface_id": self.surface_id() }),
        );

        info!(
            surface_id = %self.surface_id(),
            "Surface activated for trading"
        );

        Ok(())
    }

    /// Suspend an active surface
    pub fn suspend_surface(&mut self, actor: &str, reason: &str) -> Result<()> {
        if self.proposal.status != ProposalStatus::Active {
            return Err(anyhow!("Can only suspend active surfaces"));
        }

        self.update_status(ProposalStatus::Suspended, actor)?;

        self.record_event(
            EQCEventType::SurfaceSuspended,
            actor,
            serde_json::json!({ "reason": reason }),
        );

        info!(
            surface_id = %self.surface_id(),
            reason = reason,
            "Surface suspended"
        );

        Ok(())
    }

    /// Delist a surface permanently
    pub fn delist_surface(&mut self, actor: &str, reason: &str) -> Result<()> {
        if !matches!(
            self.proposal.status,
            ProposalStatus::Active | ProposalStatus::Suspended
        ) {
            return Err(anyhow!("Can only delist active or suspended surfaces"));
        }

        self.update_status(ProposalStatus::Delisted, actor)?;

        self.record_event(
            EQCEventType::SurfaceDelisted,
            actor,
            serde_json::json!({ "reason": reason }),
        );

        info!(
            surface_id = %self.surface_id(),
            reason = reason,
            "Surface delisted"
        );

        Ok(())
    }

    /// Request revisions from the proposer
    pub fn request_revision(&mut self, actor: &str, comments: Vec<String>) -> Result<()> {
        if !matches!(
            self.proposal.status,
            ProposalStatus::UnderReview | ProposalStatus::Screened | ProposalStatus::InEvaluation
        ) {
            return Err(anyhow!("Cannot request revision in current status"));
        }

        self.update_status(ProposalStatus::RevisionRequired, actor)?;

        self.record_event(
            EQCEventType::RevisionRequested,
            actor,
            serde_json::json!({ "comments": comments }),
        );

        Ok(())
    }

    /// Withdraw the proposal
    pub fn withdraw(&mut self, actor: &str, reason: &str) -> Result<()> {
        if self.proposal.status.is_terminal() {
            return Err(anyhow!("Cannot withdraw a proposal in terminal status"));
        }

        self.update_status(ProposalStatus::Withdrawn, actor)?;

        self.record_event(
            EQCEventType::StatusChanged {
                from: self.proposal.status,
                to: ProposalStatus::Withdrawn,
            },
            actor,
            serde_json::json!({ "reason": reason }),
        );

        Ok(())
    }

    /// Update proposal status
    fn update_status(&mut self, new_status: ProposalStatus, actor: &str) -> Result<()> {
        let old_status = self.proposal.status;
        self.proposal.status = new_status;

        self.record_event(
            EQCEventType::StatusChanged {
                from: old_status,
                to: new_status,
            },
            actor,
            serde_json::json!({
                "from": old_status.as_str(),
                "to": new_status.as_str()
            }),
        );

        Ok(())
    }

    /// Record an event in the audit trail
    fn record_event(&mut self, event_type: EQCEventType, actor: &str, details: serde_json::Value) {
        let event = EQCEvent {
            event_id: Uuid::new_v4().to_string(),
            proposal_id: self.proposal.proposal_id.clone(),
            event_type,
            actor: actor.to_string(),
            details,
            timestamp: Utc::now(),
        };

        self.audit_trail.push(event);
    }

    /// Get voting summary
    pub fn voting_summary(&self) -> VotingSummary {
        let approve = self
            .votes
            .iter()
            .filter(|v| matches!(v.vote, VoteDecision::Approve))
            .count();
        let conditional = self
            .votes
            .iter()
            .filter(|v| matches!(v.vote, VoteDecision::ConditionalApprove))
            .count();
        let reject = self
            .votes
            .iter()
            .filter(|v| matches!(v.vote, VoteDecision::Reject))
            .count();
        let abstain = self
            .votes
            .iter()
            .filter(|v| matches!(v.vote, VoteDecision::Abstain))
            .count();

        let active_members = self.committee.members.iter().filter(|m| m.active).count();

        VotingSummary {
            approve,
            conditional_approve: conditional,
            reject,
            abstain,
            pending: active_members.saturating_sub(self.votes.len()),
            quorum_required: self.committee.quorum_count(),
            approval_required: self.committee.approval_count(self.votes.len().max(1)),
        }
    }

    /// Check if review period has expired
    pub fn is_review_expired(&self) -> bool {
        let deadline =
            self.proposal.submitted_at + Duration::days(self.committee.review_period_days as i64);
        Utc::now() > deadline
    }

    /// Get current evaluation stage
    pub fn current_stage(&self) -> Option<&EvaluationStage> {
        self.evaluation_stages
            .iter()
            .find(|s| s.completed_at.is_none())
    }

    /// Get completed stages
    pub fn completed_stages(&self) -> Vec<&EvaluationStage> {
        self.evaluation_stages
            .iter()
            .filter(|s| s.completed_at.is_some())
            .collect()
    }
}

/// Voting summary statistics
#[derive(Debug, Clone)]
pub struct VotingSummary {
    pub approve: usize,
    pub conditional_approve: usize,
    pub reject: usize,
    pub abstain: usize,
    pub pending: usize,
    pub quorum_required: usize,
    pub approval_required: usize,
}

impl VotingSummary {
    pub fn has_quorum(&self, votes_cast: usize) -> bool {
        votes_cast >= self.quorum_required
    }

    pub fn is_approved(&self) -> bool {
        self.approve + self.conditional_approve >= self.approval_required
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_committee() -> EQCCommittee {
        EQCCommittee {
            committee_id: "TEST-EQC".to_string(),
            members: vec![
                CommitteeMember {
                    member_id: "CHAIR-1".to_string(),
                    name: "Committee Chair".to_string(),
                    role: CommitteeRole::Chair,
                    expertise: vec![SurfaceCategory::Regulatory],
                    active: true,
                },
                CommitteeMember {
                    member_id: "MEMBER-1".to_string(),
                    name: "Member One".to_string(),
                    role: CommitteeRole::Member,
                    expertise: vec![SurfaceCategory::Macro],
                    active: true,
                },
                CommitteeMember {
                    member_id: "MEMBER-2".to_string(),
                    name: "Member Two".to_string(),
                    role: CommitteeRole::Member,
                    expertise: vec![SurfaceCategory::Infrastructure],
                    active: true,
                },
            ],
            quorum_pct: 60.0,
            approval_threshold_pct: 66.7,
            review_period_days: 14,
        }
    }

    fn create_test_proposal() -> SurfaceProposal {
        let surface_def = SurfaceDefinition {
            surface_id: "TEST-SURFACE-001".to_string(),
            name: "Test Surface".to_string(),
            description: "A test surface for unit testing".to_string(),
            category: SurfaceCategory::Macro,
            event_type: EventType::Scalar {
                min: 0.0,
                max: 100.0,
                unit: "percentage".to_string(),
            },
            resolution_mechanism: ResolutionMechanism::DataFeed {
                provider: "TestProvider".to_string(),
                feed_id: "FEED-001".to_string(),
            },
            intervals: vec![
                IntervalDefinition {
                    lower_bound: 0.0,
                    upper_bound: 25.0,
                    label: Some("Low".to_string()),
                },
                IntervalDefinition {
                    lower_bound: 25.0,
                    upper_bound: 50.0,
                    label: Some("Mid-Low".to_string()),
                },
                IntervalDefinition {
                    lower_bound: 50.0,
                    upper_bound: 75.0,
                    label: Some("Mid-High".to_string()),
                },
                IntervalDefinition {
                    lower_bound: 75.0,
                    upper_bound: 100.0,
                    label: Some("High".to_string()),
                },
            ],
            edge_strikes: vec![],
            expected_resolution: None,
            contract_specs: ContractSpecifications::default(),
        };

        SurfaceProposal::new(
            "HEDGER-TEST",
            surface_def,
            "Test hedging intent".to_string(),
            "Low manipulation risk".to_string(),
            vec![DataSource {
                source_id: "TEST-SOURCE".to_string(),
                source_type: DataSourceType::DataVendor,
                endpoint: Some("https://test.example.com".to_string()),
                reliability_score: 95,
                is_primary: true,
            }],
        )
    }

    #[test]
    fn test_process_creation() {
        let proposal = create_test_proposal();
        let committee = create_test_committee();
        let process = EQCProcess::new(proposal, committee);

        assert_eq!(process.status(), ProposalStatus::Submitted);
        assert!(!process.audit_trail.is_empty());
    }

    #[test]
    fn test_start_evaluation() {
        let proposal = create_test_proposal();
        let committee = create_test_committee();
        let mut process = EQCProcess::new(proposal, committee);

        process.start_evaluation("CHAIR-1").unwrap();

        assert_eq!(process.status(), ProposalStatus::UnderReview);
        assert!(process.current_stage().is_some());
        assert_eq!(
            process.current_stage().unwrap().stage_type,
            EvaluationStageType::InitialScreening
        );
    }

    #[test]
    fn test_stage_progression() {
        let proposal = create_test_proposal();
        let committee = create_test_committee();
        let mut process = EQCProcess::new(proposal, committee);

        process.start_evaluation("CHAIR-1").unwrap();

        // Complete initial screening
        process
            .complete_stage(
                EvaluationStageType::InitialScreening,
                StageOutcome::Passed,
                vec!["All documents present".to_string()],
                "CHAIR-1",
            )
            .unwrap();

        // Should have progressed to legal review
        assert_eq!(
            process.current_stage().unwrap().stage_type,
            EvaluationStageType::LegalReview
        );
    }

    #[test]
    fn test_voting_workflow() {
        let proposal = create_test_proposal();
        let committee = create_test_committee();
        let mut process = EQCProcess::new(proposal, committee);

        // Go through complete evaluation workflow
        process.start_evaluation("CHAIR-1").unwrap();

        // Complete all stages up to voting
        let stages = [
            EvaluationStageType::InitialScreening,
            EvaluationStageType::LegalReview,
            EvaluationStageType::RiskAssessment,
            EvaluationStageType::DataSourceValidation,
            EvaluationStageType::ResolutionReview,
            EvaluationStageType::CommitteeDiscussion,
        ];

        for stage in stages {
            process
                .complete_stage(stage, StageOutcome::Passed, vec![], "CHAIR-1")
                .unwrap();
        }

        assert_eq!(process.status(), ProposalStatus::PendingVote);

        // Cast votes
        process
            .cast_vote(CommitteeVote {
                member_id: "CHAIR-1".to_string(),
                vote: VoteDecision::Approve,
                rationale: Some("Good proposal".to_string()),
                conditions: vec![],
                voted_at: Utc::now(),
            })
            .unwrap();

        process
            .cast_vote(CommitteeVote {
                member_id: "MEMBER-1".to_string(),
                vote: VoteDecision::Approve,
                rationale: None,
                conditions: vec![],
                voted_at: Utc::now(),
            })
            .unwrap();

        process
            .cast_vote(CommitteeVote {
                member_id: "MEMBER-2".to_string(),
                vote: VoteDecision::Approve,
                rationale: None,
                conditions: vec![],
                voted_at: Utc::now(),
            })
            .unwrap();

        // Should be approved (3/3 = 100% > 66.7%)
        assert_eq!(process.status(), ProposalStatus::Approved);
    }

    #[test]
    fn test_voting_rejection() {
        let proposal = create_test_proposal();
        let committee = create_test_committee();
        let mut process = EQCProcess::new(proposal, committee);

        // Go through complete evaluation workflow
        process.start_evaluation("CHAIR-1").unwrap();

        // Complete all stages up to voting
        let stages = [
            EvaluationStageType::InitialScreening,
            EvaluationStageType::LegalReview,
            EvaluationStageType::RiskAssessment,
            EvaluationStageType::DataSourceValidation,
            EvaluationStageType::ResolutionReview,
            EvaluationStageType::CommitteeDiscussion,
        ];

        for stage in stages {
            process
                .complete_stage(stage, StageOutcome::Passed, vec![], "CHAIR-1")
                .unwrap();
        }

        assert_eq!(process.status(), ProposalStatus::PendingVote);

        // Cast votes - 2 reject, 1 approve
        process
            .cast_vote(CommitteeVote {
                member_id: "CHAIR-1".to_string(),
                vote: VoteDecision::Reject,
                rationale: Some("Manipulation risk too high".to_string()),
                conditions: vec![],
                voted_at: Utc::now(),
            })
            .unwrap();

        process
            .cast_vote(CommitteeVote {
                member_id: "MEMBER-1".to_string(),
                vote: VoteDecision::Reject,
                rationale: None,
                conditions: vec![],
                voted_at: Utc::now(),
            })
            .unwrap();

        process
            .cast_vote(CommitteeVote {
                member_id: "MEMBER-2".to_string(),
                vote: VoteDecision::Approve,
                rationale: None,
                conditions: vec![],
                voted_at: Utc::now(),
            })
            .unwrap();

        // Should be rejected (1/3 = 33% < 66.7%)
        assert_eq!(process.status(), ProposalStatus::Rejected);
    }

    #[test]
    fn test_surface_activation() {
        let proposal = create_test_proposal();
        let committee = create_test_committee();
        let mut process = EQCProcess::new(proposal, committee);

        // Set to approved
        process.proposal.status = ProposalStatus::Approved;

        // Try to activate without resolution standard
        assert!(process.activate_surface("ADMIN").is_err());

        // Set resolution standard
        let standard = ResolutionStandard {
            surface_id: process.surface_id().to_string(),
            primary_source: DataSource {
                source_id: "PRIMARY".to_string(),
                source_type: DataSourceType::DataVendor,
                endpoint: None,
                reliability_score: 100,
                is_primary: true,
            },
            backup_sources: vec![],
            timing: ResolutionTiming::default(),
            dispute_window: DisputeWindowConfig::default(),
            edge_cases: vec![],
        };
        process.set_resolution_standard(standard).unwrap();

        // Now activate
        process.activate_surface("ADMIN").unwrap();
        assert_eq!(process.status(), ProposalStatus::Active);
    }

    #[test]
    fn test_voting_summary() {
        let proposal = create_test_proposal();
        let committee = create_test_committee();
        let mut process = EQCProcess::new(proposal, committee);

        process.proposal.status = ProposalStatus::PendingVote;

        process.votes.push(CommitteeVote {
            member_id: "CHAIR-1".to_string(),
            vote: VoteDecision::Approve,
            rationale: None,
            conditions: vec![],
            voted_at: Utc::now(),
        });

        process.votes.push(CommitteeVote {
            member_id: "MEMBER-1".to_string(),
            vote: VoteDecision::ConditionalApprove,
            rationale: None,
            conditions: vec!["Add more data sources".to_string()],
            voted_at: Utc::now(),
        });

        let summary = process.voting_summary();
        assert_eq!(summary.approve, 1);
        assert_eq!(summary.conditional_approve, 1);
        assert_eq!(summary.pending, 1);
    }

    #[test]
    fn test_withdraw_proposal() {
        let proposal = create_test_proposal();
        let committee = create_test_committee();
        let mut process = EQCProcess::new(proposal, committee);

        process
            .withdraw("HEDGER-TEST", "Changed business priorities")
            .unwrap();
        assert_eq!(process.status(), ProposalStatus::Withdrawn);
    }

    #[test]
    fn test_suspend_and_delist() {
        let proposal = create_test_proposal();
        let committee = create_test_committee();
        let mut process = EQCProcess::new(proposal, committee);

        process.proposal.status = ProposalStatus::Active;

        // Suspend
        process
            .suspend_surface("ADMIN", "Investigation pending")
            .unwrap();
        assert_eq!(process.status(), ProposalStatus::Suspended);

        // Delist
        process
            .delist_surface("ADMIN", "Manipulation detected")
            .unwrap();
        assert_eq!(process.status(), ProposalStatus::Delisted);
    }
}
