use anyhow::Result;
use async_trait::async_trait;
use eventindex_shared::{HealthStatus, Module};
use tracing::info;

pub mod process;
pub mod resolution_risk;
pub mod storage;
pub mod types;

pub use process::*;
pub use resolution_risk::*;
pub use storage::*;
pub use types::*;

/// Configuration for the EQC module
#[derive(Debug, Clone)]
pub struct EQCConfig {
    /// Storage path for the EQC database
    pub storage_path: String,
    /// Default committee configuration
    pub default_committee: EQCCommittee,
}

impl Default for EQCConfig {
    fn default() -> Self {
        Self {
            storage_path: "./data/eqc".to_string(),
            default_committee: EQCCommittee::default(),
        }
    }
}

/// Event Qualification Committee module
pub struct EQCModule {
    name: String,
    running: bool,
    config: EQCConfig,
    storage: Option<EQCStorage>,
}

impl EQCModule {
    pub fn new() -> Self {
        Self {
            name: "eqc".to_string(),
            running: false,
            config: EQCConfig::default(),
            storage: None,
        }
    }

    pub fn with_config(config: EQCConfig) -> Self {
        Self {
            name: "eqc".to_string(),
            running: false,
            config,
            storage: None,
        }
    }

    /// Get the storage instance
    pub fn storage(&self) -> Option<&EQCStorage> {
        self.storage.as_ref()
    }

    /// Submit a new surface proposal
    pub fn submit_proposal(&self, proposal: SurfaceProposal) -> Result<EQCProcess> {
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("EQC module not started"))?;

        let committee = storage.get_default_committee()?;
        let process = EQCProcess::new(proposal, committee);

        storage.store_process(&process)?;

        info!(
            proposal_id = %process.proposal_id(),
            surface_id = %process.surface_id(),
            "Surface proposal submitted"
        );

        Ok(process)
    }

    /// Get a process by proposal ID
    pub fn get_process(&self, proposal_id: &str) -> Result<Option<EQCProcess>> {
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("EQC module not started"))?;
        storage.get_process(proposal_id)
    }

    /// Update a process
    pub fn update_process(&self, process: &EQCProcess) -> Result<()> {
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("EQC module not started"))?;
        storage.store_process(process)
    }

    /// Get all pending proposals
    pub fn get_pending_proposals(&self) -> Result<Vec<EQCProcess>> {
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("EQC module not started"))?;
        storage.get_pending_processes()
    }

    /// Check if a surface is approved and active
    pub fn is_surface_approved(&self, surface_id: &str) -> Result<bool> {
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("EQC module not started"))?;
        storage.is_surface_active(surface_id)
    }

    /// Get all active surfaces
    pub fn get_active_surfaces(&self) -> Result<Vec<ApprovedSurface>> {
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("EQC module not started"))?;
        storage.get_active_surfaces()
    }

    /// Get surfaces by category
    pub fn get_surfaces_by_category(
        &self,
        category: SurfaceCategory,
    ) -> Result<Vec<ApprovedSurface>> {
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("EQC module not started"))?;
        storage.get_surfaces_by_category(category)
    }

    /// Get an approved surface by ID
    pub fn get_surface(&self, surface_id: &str) -> Result<Option<ApprovedSurface>> {
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("EQC module not started"))?;
        storage.get_surface(surface_id)
    }

    /// Get the default committee
    pub fn get_committee(&self) -> Result<EQCCommittee> {
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("EQC module not started"))?;
        storage.get_default_committee()
    }

    /// Update the committee configuration
    pub fn update_committee(&self, committee: &EQCCommittee) -> Result<()> {
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("EQC module not started"))?;
        storage.store_committee(committee)
    }

    /// Get storage statistics
    pub fn get_stats(&self) -> Result<EQCStorageStats> {
        let storage = self
            .storage
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("EQC module not started"))?;
        storage.get_stats()
    }
}

impl Default for EQCModule {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Module for EQCModule {
    fn name(&self) -> &str {
        &self.name
    }

    async fn start(&mut self) -> Result<()> {
        info!("Starting EQC module");

        // Create storage directory if needed
        std::fs::create_dir_all(&self.config.storage_path)?;

        // Initialize storage
        let storage = EQCStorage::new(&self.config.storage_path)?;

        // Store default committee if not exists
        if storage
            .get_committee(&self.config.default_committee.committee_id)?
            .is_none()
        {
            storage.store_committee(&self.config.default_committee)?;
        }

        self.storage = Some(storage);
        self.running = true;

        info!("EQC module started");
        Ok(())
    }

    async fn stop(&mut self) -> Result<()> {
        info!("Stopping EQC module");

        if let Some(storage) = &self.storage {
            storage.flush()?;
        }
        self.storage = None;
        self.running = false;

        info!("EQC module stopped");
        Ok(())
    }

    async fn health_check(&self) -> Result<HealthStatus> {
        if !self.running {
            return Ok(HealthStatus {
                is_healthy: false,
                message: "EQC module is stopped".to_string(),
            });
        }

        match self.get_stats() {
            Ok(stats) => Ok(HealthStatus {
                is_healthy: true,
                message: format!(
                    "EQC running: {} total proposals, {} pending, {} active surfaces",
                    stats.total_proposals, stats.pending_proposals, stats.active_surfaces
                ),
            }),
            Err(e) => Ok(HealthStatus {
                is_healthy: false,
                message: format!("Storage error: {}", e),
            }),
        }
    }

    fn is_running(&self) -> bool {
        self.running
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn create_test_module() -> EQCModule {
        let mut module = EQCModule::new();
        module.storage = Some(EQCStorage::in_memory().unwrap());
        module.running = true;
        module
    }

    fn create_fda_proposal() -> SurfaceProposal {
        let surface_def = SurfaceDefinition {
            surface_id: "FDA-APPROVAL-DRUGX-2025".to_string(),
            name: "FDA Approval - DrugX (XYZ Pharma)".to_string(),
            description: "Binary outcome on FDA approval of DrugX for indication Y".to_string(),
            category: SurfaceCategory::Regulatory,
            event_type: EventType::Binary {
                description: "Approved or Not Approved".to_string(),
            },
            resolution_mechanism: ResolutionMechanism::OfficialAnnouncement {
                source: "FDA.gov Press Release".to_string(),
                expected_format: "Official FDA Press Release".to_string(),
            },
            intervals: vec![],
            edge_strikes: vec![
                EdgeStrikeDefinition {
                    strike_value: "APPROVED".to_string(),
                    description: "FDA grants approval".to_string(),
                    payout_condition: "Official FDA approval announcement".to_string(),
                },
                EdgeStrikeDefinition {
                    strike_value: "NOT_APPROVED".to_string(),
                    description: "FDA issues CRL or rejection".to_string(),
                    payout_condition: "Complete Response Letter or Rejection".to_string(),
                },
            ],
            expected_resolution: Some(Utc::now() + chrono::Duration::days(90)),
            contract_specs: ContractSpecifications {
                tick_size: 0.01,
                min_order_size: 1,
                max_order_size: 5000,
                position_limit: 50000,
                daily_volume_limit: Some(100000),
                trading_hours: None,
            },
        };

        SurfaceProposal::new(
            "HEDGE-PHARMA-XYZ",
            surface_def,
            "Hedge pipeline revenue exposure from FDA approval uncertainty for our lead drug candidate".to_string(),
            "Low manipulation risk: FDA decisions are binary, deterministic, and publicly announced. No material non-public information concerns as approval decision is made by FDA independently.".to_string(),
            vec![
                DataSource {
                    source_id: "FDA-OFFICIAL".to_string(),
                    source_type: DataSourceType::GovernmentAPI,
                    endpoint: Some("https://www.fda.gov/drugs/drug-approvals-and-databases".to_string()),
                    reliability_score: 100,
                    is_primary: true,
                },
                DataSource {
                    source_id: "SEC-FILINGS".to_string(),
                    source_type: DataSourceType::GovernmentAPI,
                    endpoint: Some("https://www.sec.gov/cgi-bin/browse-edgar".to_string()),
                    reliability_score: 95,
                    is_primary: false,
                },
            ],
        ).with_documentation(vec![
            "https://example.com/drugx-phase3-results.pdf".to_string(),
            "https://example.com/fda-timeline-analysis.pdf".to_string(),
        ])
    }

    #[test]
    fn test_module_creation() {
        let module = EQCModule::new();
        assert_eq!(module.name(), "eqc");
        assert!(!module.is_running());
    }

    #[test]
    fn test_submit_proposal() {
        let module = create_test_module();
        let proposal = create_fda_proposal();

        let process = module.submit_proposal(proposal).unwrap();

        assert_eq!(process.status(), ProposalStatus::Submitted);
        assert_eq!(process.surface_id(), "FDA-APPROVAL-DRUGX-2025");
    }

    #[test]
    fn test_full_approval_workflow() {
        let module = create_test_module();

        // Set up committee with members
        let committee = EQCCommittee {
            committee_id: "EQC-DEFAULT".to_string(),
            members: vec![
                CommitteeMember {
                    member_id: "CHAIR".to_string(),
                    name: "EQC Chair".to_string(),
                    role: CommitteeRole::Chair,
                    expertise: vec![SurfaceCategory::Regulatory],
                    active: true,
                },
                CommitteeMember {
                    member_id: "LEGAL".to_string(),
                    name: "Legal Counsel".to_string(),
                    role: CommitteeRole::Member,
                    expertise: vec![SurfaceCategory::Regulatory],
                    active: true,
                },
                CommitteeMember {
                    member_id: "RISK".to_string(),
                    name: "Risk Officer".to_string(),
                    role: CommitteeRole::Member,
                    expertise: vec![SurfaceCategory::Macro, SurfaceCategory::Regulatory],
                    active: true,
                },
            ],
            quorum_pct: 60.0,
            approval_threshold_pct: 66.7,
            review_period_days: 14,
        };
        module.update_committee(&committee).unwrap();

        // Submit proposal
        let proposal = create_fda_proposal();
        let mut process = module.submit_proposal(proposal).unwrap();

        // Update committee in process
        process.committee = committee;

        // Start evaluation
        process.start_evaluation("CHAIR").unwrap();
        assert_eq!(process.status(), ProposalStatus::UnderReview);

        // Complete stages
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
                .complete_stage(
                    stage,
                    StageOutcome::Passed,
                    vec![format!("{:?} passed", stage)],
                    "CHAIR",
                )
                .unwrap();
        }

        // Should be at voting stage
        assert_eq!(process.status(), ProposalStatus::PendingVote);

        // Cast votes
        process
            .cast_vote(CommitteeVote {
                member_id: "CHAIR".to_string(),
                vote: VoteDecision::Approve,
                rationale: Some(
                    "Well-structured proposal with clear resolution mechanism".to_string(),
                ),
                conditions: vec![],
                voted_at: Utc::now(),
            })
            .unwrap();

        process
            .cast_vote(CommitteeVote {
                member_id: "LEGAL".to_string(),
                vote: VoteDecision::Approve,
                rationale: Some("No legal concerns, FDA decisions are public".to_string()),
                conditions: vec![],
                voted_at: Utc::now(),
            })
            .unwrap();

        process
            .cast_vote(CommitteeVote {
                member_id: "RISK".to_string(),
                vote: VoteDecision::Approve,
                rationale: Some("Manipulation risk acceptable".to_string()),
                conditions: vec![],
                voted_at: Utc::now(),
            })
            .unwrap();

        // Should be approved
        assert_eq!(process.status(), ProposalStatus::Approved);

        // Set resolution standard
        let standard = ResolutionStandard {
            surface_id: process.surface_id().to_string(),
            primary_source: DataSource {
                source_id: "FDA-OFFICIAL".to_string(),
                source_type: DataSourceType::GovernmentAPI,
                endpoint: Some("https://www.fda.gov".to_string()),
                reliability_score: 100,
                is_primary: true,
            },
            backup_sources: vec![],
            timing: ResolutionTiming {
                expected_resolution_hours: 1,
                max_wait_hours: 24,
                grace_period_hours: 2,
            },
            dispute_window: DisputeWindowConfig::default(),
            edge_cases: vec![EdgeCaseRule {
                scenario: "FDA requests additional data (Refuse to File)".to_string(),
                handling: "Surface remains open until final decision".to_string(),
                precedent: None,
            }],
        };
        process.set_resolution_standard(standard).unwrap();

        // Activate surface
        process.activate_surface("ADMIN").unwrap();
        assert_eq!(process.status(), ProposalStatus::Active);

        // Store updated process
        module.update_process(&process).unwrap();

        // Verify surface is in catalog
        let surfaces = module.get_active_surfaces().unwrap();
        assert_eq!(surfaces.len(), 1);
        assert_eq!(surfaces[0].surface_id, "FDA-APPROVAL-DRUGX-2025");

        // Verify surface is approved
        assert!(module
            .is_surface_approved("FDA-APPROVAL-DRUGX-2025")
            .unwrap());
    }

    #[test]
    fn test_category_query() {
        let module = create_test_module();

        // Submit and approve a regulatory surface
        let proposal = create_fda_proposal();
        let mut process = module.submit_proposal(proposal).unwrap();
        process.proposal.status = ProposalStatus::Active;
        module.update_process(&process).unwrap();

        // Query by category
        let regulatory = module
            .get_surfaces_by_category(SurfaceCategory::Regulatory)
            .unwrap();
        assert_eq!(regulatory.len(), 1);

        let macro_surfaces = module
            .get_surfaces_by_category(SurfaceCategory::Macro)
            .unwrap();
        assert_eq!(macro_surfaces.len(), 0);
    }

    #[test]
    fn test_proposal_rejection() {
        let module = create_test_module();

        let committee = EQCCommittee {
            committee_id: "EQC-DEFAULT".to_string(),
            members: vec![
                CommitteeMember {
                    member_id: "M1".to_string(),
                    name: "Member 1".to_string(),
                    role: CommitteeRole::Chair,
                    expertise: vec![],
                    active: true,
                },
                CommitteeMember {
                    member_id: "M2".to_string(),
                    name: "Member 2".to_string(),
                    role: CommitteeRole::Member,
                    expertise: vec![],
                    active: true,
                },
            ],
            quorum_pct: 50.0,
            approval_threshold_pct: 100.0, // Require unanimous
            review_period_days: 7,
        };
        module.update_committee(&committee).unwrap();

        let proposal = create_fda_proposal();
        let mut process = module.submit_proposal(proposal).unwrap();
        process.committee = committee;

        // Go through evaluation workflow
        process.start_evaluation("M1").unwrap();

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
                .complete_stage(stage, StageOutcome::Passed, vec![], "M1")
                .unwrap();
        }

        assert_eq!(process.status(), ProposalStatus::PendingVote);

        // One approve, one reject
        process
            .cast_vote(CommitteeVote {
                member_id: "M1".to_string(),
                vote: VoteDecision::Approve,
                rationale: None,
                conditions: vec![],
                voted_at: Utc::now(),
            })
            .unwrap();

        process
            .cast_vote(CommitteeVote {
                member_id: "M2".to_string(),
                vote: VoteDecision::Reject,
                rationale: Some("Insufficient data sources".to_string()),
                conditions: vec![],
                voted_at: Utc::now(),
            })
            .unwrap();

        // Should be rejected (1/2 = 50% < 100%)
        assert_eq!(process.status(), ProposalStatus::Rejected);
    }

    #[test]
    fn test_stats() {
        let module = create_test_module();

        // Submit multiple proposals
        for i in 0..3 {
            let mut proposal = create_fda_proposal();
            proposal.surface_definition.surface_id = format!("SURFACE-{}", i);
            module.submit_proposal(proposal).unwrap();
        }

        let stats = module.get_stats().unwrap();
        assert_eq!(stats.total_proposals, 3);
        assert_eq!(stats.pending_proposals, 3);
    }

    #[test]
    fn test_mnpi_category_check() {
        // Regulatory surfaces require MNPI attestation
        assert!(SurfaceCategory::Regulatory.requires_mnpi_attestation());
        assert!(SurfaceCategory::Corporate.requires_mnpi_attestation());
        assert!(!SurfaceCategory::Macro.requires_mnpi_attestation());
        assert!(!SurfaceCategory::Infrastructure.requires_mnpi_attestation());
    }
}
