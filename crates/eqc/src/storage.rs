use anyhow::{anyhow, Result};
use sled::Db;

use crate::process::EQCProcess;
use crate::types::*;

/// Storage for EQC proposals and approved surfaces
pub struct EQCStorage {
    db: Db,
    proposals_tree: sled::Tree,
    surfaces_tree: sled::Tree,
    committees_tree: sled::Tree,
    audit_tree: sled::Tree,
}

impl EQCStorage {
    /// Create a new EQC storage instance
    pub fn new(path: &str) -> Result<Self> {
        let db = sled::open(path)?;
        let proposals_tree = db.open_tree("eqc_proposals")?;
        let surfaces_tree = db.open_tree("eqc_surfaces")?;
        let committees_tree = db.open_tree("eqc_committees")?;
        let audit_tree = db.open_tree("eqc_audit")?;

        Ok(Self {
            db,
            proposals_tree,
            surfaces_tree,
            committees_tree,
            audit_tree,
        })
    }

    /// Create an in-memory storage for testing
    pub fn in_memory() -> Result<Self> {
        let config = sled::Config::new().temporary(true);
        let db = config.open()?;
        let proposals_tree = db.open_tree("eqc_proposals")?;
        let surfaces_tree = db.open_tree("eqc_surfaces")?;
        let committees_tree = db.open_tree("eqc_committees")?;
        let audit_tree = db.open_tree("eqc_audit")?;

        Ok(Self {
            db,
            proposals_tree,
            surfaces_tree,
            committees_tree,
            audit_tree,
        })
    }

    // ========== Proposal Operations ==========

    /// Store an EQC process
    pub fn store_process(&self, process: &EQCProcess) -> Result<()> {
        let key = process.proposal_id().as_bytes();
        let value = serde_json::to_vec(&StoredProcess::from(process))
            .map_err(|e| anyhow!("Failed to serialize process: {}", e))?;

        self.proposals_tree.insert(key, value)?;

        // Also update the surface index if approved/active
        if matches!(
            process.status(),
            ProposalStatus::Approved | ProposalStatus::Active
        ) {
            self.index_surface(process)?;
        }

        Ok(())
    }

    /// Get an EQC process by proposal ID
    pub fn get_process(&self, proposal_id: &str) -> Result<Option<EQCProcess>> {
        match self.proposals_tree.get(proposal_id.as_bytes())? {
            Some(data) => {
                let stored: StoredProcess = serde_json::from_slice(&data)
                    .map_err(|e| anyhow!("Failed to deserialize process: {}", e))?;
                Ok(Some(stored.into()))
            }
            None => Ok(None),
        }
    }

    /// Get all processes by status
    pub fn get_processes_by_status(&self, status: ProposalStatus) -> Result<Vec<EQCProcess>> {
        let mut processes = Vec::new();

        for result in self.proposals_tree.iter() {
            let (_, value) = result?;
            let stored: StoredProcess = serde_json::from_slice(&value)
                .map_err(|e| anyhow!("Failed to deserialize process: {}", e))?;
            let process: EQCProcess = stored.into();
            if process.status() == status {
                processes.push(process);
            }
        }

        Ok(processes)
    }

    /// Get all pending processes (awaiting action)
    pub fn get_pending_processes(&self) -> Result<Vec<EQCProcess>> {
        let mut processes = Vec::new();

        for result in self.proposals_tree.iter() {
            let (_, value) = result?;
            let stored: StoredProcess = serde_json::from_slice(&value)
                .map_err(|e| anyhow!("Failed to deserialize process: {}", e))?;
            let process: EQCProcess = stored.into();

            if matches!(
                process.status(),
                ProposalStatus::Submitted
                    | ProposalStatus::UnderReview
                    | ProposalStatus::Screened
                    | ProposalStatus::InEvaluation
                    | ProposalStatus::PendingVote
                    | ProposalStatus::RevisionRequired
            ) {
                processes.push(process);
            }
        }

        Ok(processes)
    }

    /// Delete a process
    pub fn delete_process(&self, proposal_id: &str) -> Result<bool> {
        let removed = self.proposals_tree.remove(proposal_id.as_bytes())?;
        Ok(removed.is_some())
    }

    // ========== Surface Catalog Operations ==========

    /// Index an approved surface
    fn index_surface(&self, process: &EQCProcess) -> Result<()> {
        let surface_entry = ApprovedSurface {
            surface_id: process.surface_id().to_string(),
            proposal_id: process.proposal_id().to_string(),
            name: process.proposal.surface_definition.name.clone(),
            category: process.proposal.surface_definition.category,
            status: process.status(),
            approved_at: process
                .audit_trail
                .iter()
                .filter_map(|e| {
                    if matches!(
                        e.event_type,
                        EQCEventType::StatusChanged {
                            to: ProposalStatus::Approved,
                            ..
                        }
                    ) {
                        Some(e.timestamp)
                    } else {
                        None
                    }
                })
                .next(),
            resolution_standard: process.resolution_standard.clone(),
        };

        let key = process.surface_id().as_bytes();
        let value = serde_json::to_vec(&surface_entry)
            .map_err(|e| anyhow!("Failed to serialize surface entry: {}", e))?;

        self.surfaces_tree.insert(key, value)?;
        Ok(())
    }

    /// Get an approved surface by ID
    pub fn get_surface(&self, surface_id: &str) -> Result<Option<ApprovedSurface>> {
        match self.surfaces_tree.get(surface_id.as_bytes())? {
            Some(data) => {
                let surface: ApprovedSurface = serde_json::from_slice(&data)
                    .map_err(|e| anyhow!("Failed to deserialize surface: {}", e))?;
                Ok(Some(surface))
            }
            None => Ok(None),
        }
    }

    /// Get all active surfaces
    pub fn get_active_surfaces(&self) -> Result<Vec<ApprovedSurface>> {
        let mut surfaces = Vec::new();

        for result in self.surfaces_tree.iter() {
            let (_, value) = result?;
            let surface: ApprovedSurface = serde_json::from_slice(&value)
                .map_err(|e| anyhow!("Failed to deserialize surface: {}", e))?;
            if surface.status == ProposalStatus::Active {
                surfaces.push(surface);
            }
        }

        Ok(surfaces)
    }

    /// Get surfaces by category
    pub fn get_surfaces_by_category(
        &self,
        category: SurfaceCategory,
    ) -> Result<Vec<ApprovedSurface>> {
        let mut surfaces = Vec::new();

        for result in self.surfaces_tree.iter() {
            let (_, value) = result?;
            let surface: ApprovedSurface = serde_json::from_slice(&value)
                .map_err(|e| anyhow!("Failed to deserialize surface: {}", e))?;
            if surface.category == category {
                surfaces.push(surface);
            }
        }

        Ok(surfaces)
    }

    /// Check if a surface is approved and active
    pub fn is_surface_active(&self, surface_id: &str) -> Result<bool> {
        match self.get_surface(surface_id)? {
            Some(surface) => Ok(surface.status == ProposalStatus::Active),
            None => Ok(false),
        }
    }

    /// Update surface status
    pub fn update_surface_status(&self, surface_id: &str, status: ProposalStatus) -> Result<()> {
        match self.surfaces_tree.get(surface_id.as_bytes())? {
            Some(data) => {
                let mut surface: ApprovedSurface = serde_json::from_slice(&data)
                    .map_err(|e| anyhow!("Failed to deserialize surface: {}", e))?;
                surface.status = status;

                let value = serde_json::to_vec(&surface)
                    .map_err(|e| anyhow!("Failed to serialize surface: {}", e))?;
                self.surfaces_tree.insert(surface_id.as_bytes(), value)?;
                Ok(())
            }
            None => Err(anyhow!("Surface not found: {}", surface_id)),
        }
    }

    // ========== Committee Operations ==========

    /// Store a committee
    pub fn store_committee(&self, committee: &EQCCommittee) -> Result<()> {
        let key = committee.committee_id.as_bytes();
        let value = serde_json::to_vec(committee)
            .map_err(|e| anyhow!("Failed to serialize committee: {}", e))?;

        self.committees_tree.insert(key, value)?;
        Ok(())
    }

    /// Get a committee by ID
    pub fn get_committee(&self, committee_id: &str) -> Result<Option<EQCCommittee>> {
        match self.committees_tree.get(committee_id.as_bytes())? {
            Some(data) => {
                let committee: EQCCommittee = serde_json::from_slice(&data)
                    .map_err(|e| anyhow!("Failed to deserialize committee: {}", e))?;
                Ok(Some(committee))
            }
            None => Ok(None),
        }
    }

    /// Get the default committee
    pub fn get_default_committee(&self) -> Result<EQCCommittee> {
        match self.get_committee("EQC-DEFAULT")? {
            Some(committee) => Ok(committee),
            None => {
                let default = EQCCommittee::default();
                self.store_committee(&default)?;
                Ok(default)
            }
        }
    }

    // ========== Audit Operations ==========

    /// Store an audit event
    pub fn store_audit_event(&self, event: &EQCEvent) -> Result<()> {
        let key = format!("{}:{}", event.proposal_id, event.event_id);
        let value = serde_json::to_vec(event)
            .map_err(|e| anyhow!("Failed to serialize audit event: {}", e))?;

        self.audit_tree.insert(key.as_bytes(), value)?;
        Ok(())
    }

    /// Get audit events for a proposal
    pub fn get_audit_events(&self, proposal_id: &str) -> Result<Vec<EQCEvent>> {
        let prefix = format!("{}:", proposal_id);
        let mut events = Vec::new();

        for result in self.audit_tree.scan_prefix(prefix.as_bytes()) {
            let (_, value) = result?;
            let event: EQCEvent = serde_json::from_slice(&value)
                .map_err(|e| anyhow!("Failed to deserialize audit event: {}", e))?;
            events.push(event);
        }

        // Sort by timestamp
        events.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));

        Ok(events)
    }

    // ========== Statistics ==========

    /// Get storage statistics
    pub fn get_stats(&self) -> Result<EQCStorageStats> {
        let mut stats = EQCStorageStats::default();

        // Count proposals by status
        for result in self.proposals_tree.iter() {
            let (_, value) = result?;
            let stored: StoredProcess = serde_json::from_slice(&value)?;
            stats.total_proposals += 1;

            match stored.status {
                ProposalStatus::Submitted
                | ProposalStatus::UnderReview
                | ProposalStatus::Screened
                | ProposalStatus::InEvaluation
                | ProposalStatus::PendingVote
                | ProposalStatus::RevisionRequired => {
                    stats.pending_proposals += 1;
                }
                ProposalStatus::Approved | ProposalStatus::Active => {
                    stats.approved_proposals += 1;
                }
                ProposalStatus::Rejected => {
                    stats.rejected_proposals += 1;
                }
                _ => {}
            }
        }

        // Count active surfaces
        for result in self.surfaces_tree.iter() {
            let (_, value) = result?;
            let surface: ApprovedSurface = serde_json::from_slice(&value)?;
            if surface.status == ProposalStatus::Active {
                stats.active_surfaces += 1;
            }
        }

        Ok(stats)
    }

    /// Flush to disk
    pub fn flush(&self) -> Result<()> {
        self.db.flush()?;
        Ok(())
    }
}

/// Approved surface entry in the catalog
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ApprovedSurface {
    pub surface_id: SurfaceId,
    pub proposal_id: ProposalId,
    pub name: String,
    pub category: SurfaceCategory,
    pub status: ProposalStatus,
    pub approved_at: Option<chrono::DateTime<chrono::Utc>>,
    pub resolution_standard: Option<ResolutionStandard>,
}

/// Storage statistics
#[derive(Debug, Clone, Default)]
pub struct EQCStorageStats {
    pub total_proposals: usize,
    pub pending_proposals: usize,
    pub approved_proposals: usize,
    pub rejected_proposals: usize,
    pub active_surfaces: usize,
}

/// Serializable version of EQCProcess
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct StoredProcess {
    proposal: SurfaceProposal,
    committee_id: String,
    evaluation_stages: Vec<EvaluationStage>,
    votes: Vec<CommitteeVote>,
    resolution_standard: Option<ResolutionStandard>,
    audit_trail: Vec<EQCEvent>,
    status: ProposalStatus,
}

impl From<&EQCProcess> for StoredProcess {
    fn from(process: &EQCProcess) -> Self {
        Self {
            proposal: process.proposal.clone(),
            committee_id: process.committee.committee_id.clone(),
            evaluation_stages: process.evaluation_stages.clone(),
            votes: process.votes.clone(),
            resolution_standard: process.resolution_standard.clone(),
            audit_trail: process.audit_trail.clone(),
            status: process.status(),
        }
    }
}

impl From<StoredProcess> for EQCProcess {
    fn from(stored: StoredProcess) -> Self {
        let mut proposal = stored.proposal;
        proposal.status = stored.status;

        EQCProcess {
            proposal,
            committee: EQCCommittee {
                committee_id: stored.committee_id,
                ..Default::default()
            },
            evaluation_stages: stored.evaluation_stages,
            votes: stored.votes,
            resolution_standard: stored.resolution_standard,
            audit_trail: stored.audit_trail,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::EQCProcess;

    fn create_test_process() -> EQCProcess {
        let surface_def = SurfaceDefinition {
            surface_id: "TEST-SURFACE".to_string(),
            name: "Test Surface".to_string(),
            description: "Test".to_string(),
            category: SurfaceCategory::Regulatory,
            event_type: EventType::Binary {
                description: "Yes/No".to_string(),
            },
            resolution_mechanism: ResolutionMechanism::Manual {
                adjudicator: "Admin".to_string(),
            },
            intervals: vec![],
            edge_strikes: vec![],
            expected_resolution: None,
            contract_specs: ContractSpecifications::default(),
        };

        let proposal = SurfaceProposal::new(
            "HEDGER-1",
            surface_def,
            "Hedging intent".to_string(),
            "Low risk".to_string(),
            vec![],
        );

        EQCProcess::new(proposal, EQCCommittee::default())
    }

    #[test]
    fn test_store_and_retrieve_process() {
        let storage = EQCStorage::in_memory().unwrap();
        let process = create_test_process();
        let proposal_id = process.proposal_id().to_string();

        storage.store_process(&process).unwrap();

        let retrieved = storage.get_process(&proposal_id).unwrap();
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().proposal_id(), proposal_id);
    }

    #[test]
    fn test_get_processes_by_status() {
        let storage = EQCStorage::in_memory().unwrap();

        // Store multiple processes
        let process1 = create_test_process();
        storage.store_process(&process1).unwrap();

        let mut process2 = create_test_process();
        process2.proposal.status = ProposalStatus::Approved;
        storage.store_process(&process2).unwrap();

        let submitted = storage
            .get_processes_by_status(ProposalStatus::Submitted)
            .unwrap();
        assert_eq!(submitted.len(), 1);

        let approved = storage
            .get_processes_by_status(ProposalStatus::Approved)
            .unwrap();
        assert_eq!(approved.len(), 1);
    }

    #[test]
    fn test_surface_catalog() {
        let storage = EQCStorage::in_memory().unwrap();

        let mut process = create_test_process();
        process.proposal.status = ProposalStatus::Active;
        process.resolution_standard = Some(ResolutionStandard {
            surface_id: "TEST-SURFACE".to_string(),
            primary_source: DataSource {
                source_id: "SRC".to_string(),
                source_type: DataSourceType::Manual,
                endpoint: None,
                reliability_score: 100,
                is_primary: true,
            },
            backup_sources: vec![],
            timing: ResolutionTiming::default(),
            dispute_window: DisputeWindowConfig::default(),
            edge_cases: vec![],
        });

        storage.store_process(&process).unwrap();

        // Check surface is indexed
        let surface = storage.get_surface("TEST-SURFACE").unwrap();
        assert!(surface.is_some());
        assert_eq!(surface.unwrap().status, ProposalStatus::Active);

        // Check active surfaces
        let active = storage.get_active_surfaces().unwrap();
        assert_eq!(active.len(), 1);
    }

    #[test]
    fn test_is_surface_active() {
        let storage = EQCStorage::in_memory().unwrap();

        // No surface yet
        assert!(!storage.is_surface_active("NONEXISTENT").unwrap());

        // Add active surface
        let mut process = create_test_process();
        process.proposal.status = ProposalStatus::Active;
        storage.store_process(&process).unwrap();

        assert!(storage.is_surface_active("TEST-SURFACE").unwrap());
    }

    #[test]
    fn test_committee_storage() {
        let storage = EQCStorage::in_memory().unwrap();

        let committee = EQCCommittee {
            committee_id: "TEST-COMMITTEE".to_string(),
            members: vec![CommitteeMember {
                member_id: "M1".to_string(),
                name: "Member 1".to_string(),
                role: CommitteeRole::Chair,
                expertise: vec![SurfaceCategory::Regulatory],
                active: true,
            }],
            quorum_pct: 50.0,
            approval_threshold_pct: 60.0,
            review_period_days: 7,
        };

        storage.store_committee(&committee).unwrap();

        let retrieved = storage.get_committee("TEST-COMMITTEE").unwrap();
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().members.len(), 1);
    }

    #[test]
    fn test_audit_events() {
        let storage = EQCStorage::in_memory().unwrap();

        let event1 = EQCEvent {
            event_id: "E1".to_string(),
            proposal_id: "PROP-1".to_string(),
            event_type: EQCEventType::ProposalSubmitted,
            actor: "USER".to_string(),
            details: serde_json::json!({}),
            timestamp: chrono::Utc::now(),
        };

        let event2 = EQCEvent {
            event_id: "E2".to_string(),
            proposal_id: "PROP-1".to_string(),
            event_type: EQCEventType::StatusChanged {
                from: ProposalStatus::Submitted,
                to: ProposalStatus::UnderReview,
            },
            actor: "ADMIN".to_string(),
            details: serde_json::json!({}),
            timestamp: chrono::Utc::now(),
        };

        storage.store_audit_event(&event1).unwrap();
        storage.store_audit_event(&event2).unwrap();

        let events = storage.get_audit_events("PROP-1").unwrap();
        assert_eq!(events.len(), 2);
    }

    #[test]
    fn test_storage_stats() {
        let storage = EQCStorage::in_memory().unwrap();

        let process1 = create_test_process();
        storage.store_process(&process1).unwrap();

        let mut process2 = create_test_process();
        process2.proposal.status = ProposalStatus::Rejected;
        storage.store_process(&process2).unwrap();

        let stats = storage.get_stats().unwrap();
        assert_eq!(stats.total_proposals, 2);
        assert_eq!(stats.pending_proposals, 1);
        assert_eq!(stats.rejected_proposals, 1);
    }
}
