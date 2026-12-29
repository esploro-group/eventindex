use crate::types::{DataSourceType, EventType, ResolutionMechanism, SurfaceProposal};
use serde::{Deserialize, Serialize};

/// Default minimum reliability score (0–100) expected of a primary data source.
pub const DEFAULT_MIN_PRIMARY_RELIABILITY: u8 = 80;

/// Overall resolution-risk rating derived from a report's findings.
///
/// Rule:
/// - [`ResolutionRiskLevel::High`] if any finding has [`RiskSeverity::High`].
/// - [`ResolutionRiskLevel::Medium`] if there are no `High` findings and at least one
///   [`RiskSeverity::Medium`] finding.
/// - [`ResolutionRiskLevel::Low`] otherwise (no findings, or only `Low` findings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ResolutionRiskLevel {
    Low,
    Medium,
    High,
}

/// Severity of one resolution-risk finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RiskSeverity {
    Low,
    Medium,
    High,
}

/// One resolution-source risk finding for an EQC surface proposal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolutionRiskFinding {
    pub code: String,
    pub severity: RiskSeverity,
    pub message: String,
    pub field: String,
}

/// Configurable thresholds for [`assess_resolution_risk_with_config`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolutionRiskConfig {
    /// Minimum acceptable `reliability_score` (0–100) for a primary data source.
    pub min_primary_reliability: u8,
}

impl Default for ResolutionRiskConfig {
    fn default() -> Self {
        Self {
            min_primary_reliability: DEFAULT_MIN_PRIMARY_RELIABILITY,
        }
    }
}

/// Assessment of resolution-source risks on an EQC [`SurfaceProposal`].
///
/// `level` is computed from `findings`:
/// - `High` when any finding is `High`.
/// - `Medium` when no finding is `High` and at least one finding is `Medium`.
/// - `Low` when `findings` is empty or contains only `Low` findings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolutionRiskReport {
    pub level: ResolutionRiskLevel,
    pub findings: Vec<ResolutionRiskFinding>,
}

/// Assess resolution-source risks using [`ResolutionRiskConfig::default`].
pub fn assess_resolution_risk(p: &SurfaceProposal) -> ResolutionRiskReport {
    assess_resolution_risk_with_config(p, &ResolutionRiskConfig::default())
}

/// Assess resolution-source risks using caller-supplied thresholds.
pub fn assess_resolution_risk_with_config(
    p: &SurfaceProposal,
    config: &ResolutionRiskConfig,
) -> ResolutionRiskReport {
    let mut findings = Vec::new();

    let primary_indices: Vec<usize> = p
        .data_sources
        .iter()
        .enumerate()
        .filter_map(|(idx, src)| src.is_primary.then_some(idx))
        .collect();

    if primary_indices.is_empty() {
        findings.push(ResolutionRiskFinding {
            code: "NO_PRIMARY_SOURCE".to_string(),
            severity: RiskSeverity::High,
            message: "Proposal defines no primary resolution data source.".to_string(),
            field: "data_sources".to_string(),
        });
    } else if primary_indices.len() > 1 {
        findings.push(ResolutionRiskFinding {
            code: "MULTIPLE_PRIMARY_SOURCES".to_string(),
            severity: RiskSeverity::Medium,
            message: format!(
                "Proposal defines {} primary data sources; designate exactly one authoritative primary source.",
                primary_indices.len()
            ),
            field: "data_sources".to_string(),
        });
    }

    if p.data_sources.len() == 1 {
        findings.push(ResolutionRiskFinding {
            code: "SINGLE_SOURCE".to_string(),
            severity: RiskSeverity::Medium,
            message: "Proposal has only one data source and no backup source.".to_string(),
            field: "data_sources".to_string(),
        });
    }

    let has_non_manual_source = p
        .data_sources
        .iter()
        .any(|src| !matches!(src.source_type, DataSourceType::Manual));
    if matches!(
        p.surface_definition.resolution_mechanism,
        ResolutionMechanism::Manual { .. }
    ) && !has_non_manual_source
    {
        findings.push(ResolutionRiskFinding {
            code: "MANUAL_ONLY".to_string(),
            severity: RiskSeverity::High,
            message: "Resolution mechanism is Manual with no independent non-manual data source."
                .to_string(),
            field: "surface_definition.resolution_mechanism".to_string(),
        });
    }

    for (idx, src) in p.data_sources.iter().enumerate() {
        if !matches!(src.source_type, DataSourceType::Manual)
            && src.endpoint.as_deref().is_none_or(|e| e.trim().is_empty())
        {
            findings.push(ResolutionRiskFinding {
                code: "NO_ENDPOINT".to_string(),
                severity: RiskSeverity::Medium,
                message: format!(
                    "Non-manual data source '{}' has no endpoint configured.",
                    src.source_id
                ),
                field: format!("data_sources[{idx}].endpoint"),
            });
        }
    }

    for idx in primary_indices {
        let src = &p.data_sources[idx];
        if src.reliability_score < config.min_primary_reliability {
            findings.push(ResolutionRiskFinding {
                code: "LOW_RELIABILITY".to_string(),
                severity: RiskSeverity::Medium,
                message: format!(
                    "Primary data source '{}' has reliability_score {} below minimum {}.",
                    src.source_id, src.reliability_score, config.min_primary_reliability
                ),
                field: format!("data_sources[{idx}].reliability_score"),
            });
        }
    }

    if p.surface_definition.expected_resolution.is_none() {
        findings.push(ResolutionRiskFinding {
            code: "NO_EXPECTED_RESOLUTION".to_string(),
            severity: RiskSeverity::High,
            message: "Proposal does not specify an expected_resolution timestamp.".to_string(),
            field: "surface_definition.expected_resolution".to_string(),
        });
    }

    if needs_cutoff_basis(&p.surface_definition.event_type) && p.cutoff_basis.is_none() {
        findings.push(ResolutionRiskFinding {
            code: "EVENT_VS_CONFIRMATION".to_string(),
            severity: RiskSeverity::High,
            message: "Deadline-based contract does not specify whether event occurrence or publication/confirmation time governs (set cutoff_basis).".to_string(),
            field: "cutoff_basis".to_string(),
        });
    }

    let level = if findings.iter().any(|f| f.severity == RiskSeverity::High) {
        ResolutionRiskLevel::High
    } else if findings.iter().any(|f| f.severity == RiskSeverity::Medium) {
        ResolutionRiskLevel::Medium
    } else {
        ResolutionRiskLevel::Low
    };

    ResolutionRiskReport { level, findings }
}

fn needs_cutoff_basis(event_type: &EventType) -> bool {
    match event_type {
        EventType::DateBased { .. } => true,
        EventType::Binary { description } => contains_by_deadline(description),
        EventType::Scalar { .. } | EventType::Categorical { .. } => false,
    }
}

fn is_month_name(word: &str) -> bool {
    matches!(
        word,
        "jan"
            | "january"
            | "feb"
            | "february"
            | "mar"
            | "march"
            | "apr"
            | "april"
            | "may"
            | "jun"
            | "june"
            | "jul"
            | "july"
            | "aug"
            | "august"
            | "sep"
            | "sept"
            | "september"
            | "oct"
            | "october"
            | "nov"
            | "november"
            | "dec"
            | "december"
    )
}

fn is_deadline_token(word: &str, next: Option<&str>) -> bool {
    if is_month_name(word) || matches!(word, "end" | "close" | "q1" | "q2" | "q3" | "q4") {
        return true;
    }
    if word.len() == 4 && word.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    if (1..=2).contains(&word.len())
        && word.bytes().all(|b| b.is_ascii_digit())
        && next.is_some_and(is_month_name)
    {
        return true;
    }
    false
}

fn contains_by_deadline(text: &str) -> bool {
    let words: Vec<String> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    words.iter().enumerate().any(|(i, w)| {
        if w != "by" {
            return false;
        }
        let Some(first) = words.get(i + 1) else {
            return false;
        };
        let second = words.get(i + 2).map(String::as_str);
        is_deadline_token(first, second)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{
        ContractSpecifications, CutoffBasis, DataSource, DataSourceType, EventType,
        ResolutionMechanism, SurfaceCategory, SurfaceDefinition, SurfaceProposal,
    };
    use chrono::Utc;

    fn source(id: &str, kind: DataSourceType, is_primary: bool, score: u8) -> DataSource {
        let endpoint = if matches!(kind, DataSourceType::Manual) {
            None
        } else {
            Some(format!("https://example.com/{id}"))
        };
        DataSource {
            source_id: id.to_string(),
            source_type: kind,
            endpoint,
            reliability_score: score,
            is_primary,
        }
    }

    fn clean_proposal() -> SurfaceProposal {
        let def = SurfaceDefinition {
            surface_id: "FDA-CLEAN".to_string(),
            name: "FDA Clean Test".to_string(),
            description: "Clean binary proposal".to_string(),
            category: SurfaceCategory::Regulatory,
            event_type: EventType::Binary {
                description: "Approved or rejected".to_string(),
            },
            resolution_mechanism: ResolutionMechanism::OfficialAnnouncement {
                source: "FDA.gov".to_string(),
                expected_format: "Press release".to_string(),
            },
            intervals: vec![],
            edge_strikes: vec![],
            expected_resolution: Some(Utc::now() + chrono::Duration::days(30)),
            contract_specs: ContractSpecifications::default(),
        };
        SurfaceProposal::new(
            "hedger-1",
            def,
            "Hedge revenue".to_string(),
            "Low risk".to_string(),
            vec![
                source("primary", DataSourceType::GovernmentAPI, true, 95),
                source("backup", DataSourceType::NewsWire, false, 85),
            ],
        )
    }

    fn codes(report: &ResolutionRiskReport) -> Vec<&str> {
        report.findings.iter().map(|f| f.code.as_str()).collect()
    }

    #[test]
    fn clean_proposal_yields_no_findings_and_low_risk() {
        let report = assess_resolution_risk(&clean_proposal());
        assert_eq!(report.level, ResolutionRiskLevel::Low);
        assert!(report.findings.is_empty());
    }

    #[test]
    fn flags_no_primary_source() {
        let mut p = clean_proposal();
        p.data_sources[0].is_primary = false;
        let report = assess_resolution_risk(&p);
        assert_eq!(report.level, ResolutionRiskLevel::High);
        assert_eq!(codes(&report), vec!["NO_PRIMARY_SOURCE"]);
    }

    #[test]
    fn flags_multiple_primary_sources() {
        let mut p = clean_proposal();
        p.data_sources[1].is_primary = true;
        let report = assess_resolution_risk(&p);
        assert_eq!(report.level, ResolutionRiskLevel::Medium);
        assert_eq!(codes(&report), vec!["MULTIPLE_PRIMARY_SOURCES"]);
    }

    #[test]
    fn flags_single_source() {
        let mut p = clean_proposal();
        p.data_sources.truncate(1);
        let report = assess_resolution_risk(&p);
        assert_eq!(report.level, ResolutionRiskLevel::Medium);
        assert_eq!(codes(&report), vec!["SINGLE_SOURCE"]);
    }

    #[test]
    fn flags_manual_only_mechanism() {
        let mut p = clean_proposal();
        p.surface_definition.resolution_mechanism = ResolutionMechanism::Manual {
            adjudicator: "desk".to_string(),
        };
        p.data_sources = vec![
            source("m1", DataSourceType::Manual, true, 90),
            source("m2", DataSourceType::Manual, false, 90),
        ];
        let report = assess_resolution_risk(&p);
        assert_eq!(report.level, ResolutionRiskLevel::High);
        assert_eq!(codes(&report), vec!["MANUAL_ONLY"]);
    }

    #[test]
    fn flags_missing_endpoint_on_non_manual_source() {
        let mut p = clean_proposal();
        p.data_sources[1].endpoint = None;
        let report = assess_resolution_risk(&p);
        assert_eq!(report.level, ResolutionRiskLevel::Medium);
        assert_eq!(codes(&report), vec!["NO_ENDPOINT"]);
        assert_eq!(report.findings[0].field, "data_sources[1].endpoint");
    }

    #[test]
    fn flags_low_reliability_with_configurable_floor() {
        let mut p = clean_proposal();
        p.data_sources[0].reliability_score = 75;
        let default_report = assess_resolution_risk(&p);
        assert_eq!(default_report.level, ResolutionRiskLevel::Medium);
        assert_eq!(codes(&default_report), vec!["LOW_RELIABILITY"]);

        let lenient = assess_resolution_risk_with_config(
            &p,
            &ResolutionRiskConfig {
                min_primary_reliability: 70,
            },
        );
        assert_eq!(lenient.level, ResolutionRiskLevel::Low);
        assert!(lenient.findings.is_empty());
    }

    #[test]
    fn flags_missing_expected_resolution() {
        let mut p = clean_proposal();
        p.surface_definition.expected_resolution = None;
        let report = assess_resolution_risk(&p);
        assert_eq!(report.level, ResolutionRiskLevel::High);
        assert_eq!(codes(&report), vec!["NO_EXPECTED_RESOLUTION"]);
    }

    #[test]
    fn flags_event_vs_confirmation_on_date_based_and_by_deadline_binary() {
        let mut date_based = clean_proposal();
        date_based.surface_definition.event_type = EventType::DateBased {
            earliest: Utc::now(),
            latest: Utc::now() + chrono::Duration::days(10),
        };
        let report = assess_resolution_risk(&date_based);
        assert_eq!(report.level, ResolutionRiskLevel::High);
        assert_eq!(codes(&report), vec!["EVENT_VS_CONFIRMATION"]);

        let cleared = date_based.with_cutoff_basis(CutoffBasis::EventOccurrence);
        assert!(assess_resolution_risk(&cleared).findings.is_empty());

        let mut binary_by = clean_proposal();
        binary_by.surface_definition.event_type = EventType::Binary {
            description: "Company sells BTC by 31 May".to_string(),
        };
        assert_eq!(
            codes(&assess_resolution_risk(&binary_by)),
            vec!["EVENT_VS_CONFIRMATION"]
        );

        let binary_by_resolved = binary_by.with_cutoff_basis(CutoffBasis::PublicationTime);
        assert!(assess_resolution_risk(&binary_by_resolved)
            .findings
            .is_empty());

        // Word containing "by" as a substring (e.g. "nearby") must not trigger.
        let mut nearby = clean_proposal();
        nearby.surface_definition.event_type = EventType::Binary {
            description: "Approved at a nearby facility".to_string(),
        };
        assert!(assess_resolution_risk(&nearby).findings.is_empty());

        for flagged in [
            "Deal closes by June 30",
            "Target reached by 2026-12-31",
            "Launch completed by Q3 2027",
            "Rule finalized by end of year",
        ] {
            let mut p = clean_proposal();
            p.surface_definition.event_type = EventType::Binary {
                description: flagged.to_string(),
            };
            assert_eq!(
                codes(&assess_resolution_risk(&p)),
                vec!["EVENT_VS_CONFIRMATION"],
                "expected deadline flag for: {flagged}"
            );
        }

        for not_flagged in [
            "Approved by the FDA",
            "rated by Moody's",
            "published by BLS",
        ] {
            let mut p = clean_proposal();
            p.surface_definition.event_type = EventType::Binary {
                description: not_flagged.to_string(),
            };
            assert!(
                assess_resolution_risk(&p).findings.is_empty(),
                "did not expect deadline flag for: {not_flagged}"
            );
        }
    }
}
