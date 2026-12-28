//! Portfolio service for position tracking and management
//!
//! Provides:
//! - Position aggregation across surfaces
//! - Real-time P&L calculation
//! - Exposure tracking
//! - Portfolio snapshots

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use uuid::Uuid;

use crate::events::EventCalendar;
use crate::types::*;
use eventindex_shared::{ComplianceStatus, HedgerTier};

/// What one surface contract pays if its event resolves YES, in the same
/// currency unit as [`UnhedgedExposure::estimated_impact`]. Prices are quoted
/// per unit of payout, so a price of 0.63 is an implied probability of 63%.
pub const PAYOUT_PER_CONTRACT: f64 = 1.0;

/// Exposures that name one surface as their hedge (`recommended_surface`).
///
/// The surface's YES outcome is taken to be the event that causes the loss,
/// so a long position on it pays out when the loss happens.
#[derive(Debug, Clone, Copy, Default)]
struct LinkedExposure {
    /// Sum of `estimated_impact`: the loss if the event happens.
    impact: f64,
    /// Sum of `estimated_impact * probability`.
    expected_impact: f64,
}

/// Group a hedger's exposures by the surface that hedges them.
fn linked_exposures(unhedged: &[UnhedgedExposure]) -> HashMap<String, LinkedExposure> {
    let mut links: HashMap<String, LinkedExposure> = HashMap::new();
    for e in unhedged {
        if let Some(surface_id) = &e.recommended_surface {
            let link = links.entry(surface_id.clone()).or_default();
            link.impact += e.estimated_impact;
            link.expected_impact += e.estimated_impact * e.probability;
        }
    }
    links
}

/// What a position pays if its event resolves YES: contracts x payout per
/// contract, positive for a long position and negative for a short one (a
/// short position adds to the loss instead of offsetting it).
fn position_payout(net_position: i64) -> f64 {
    net_position as f64 * PAYOUT_PER_CONTRACT
}

/// Portfolio service manages all hedger portfolios
pub struct PortfolioService {
    /// In-memory portfolio cache
    portfolios: Arc<RwLock<HashMap<String, PortfolioState>>>,
    /// Market data cache for pricing
    market_data: Arc<RwLock<HashMap<String, MarketDataSnapshot>>>,
    /// Surface metadata
    surfaces: Arc<RwLock<HashMap<String, SurfaceInfo>>>,
    /// Events from `--events`, listed instead of `surfaces`
    calendar: Option<EventCalendar>,
}

/// What the compliance router needs to know about a hedger. `OrderRequest`
/// does not carry these, so pre-trade checks on the REST order endpoint take
/// them from here.
#[derive(Debug, Clone)]
pub struct HedgerProfile {
    pub tier: HedgerTier,
    /// ISO 3166-1 alpha-2 code, e.g. "US" or "GB".
    pub jurisdiction: String,
    pub is_retail: bool,
    /// Roles of the people who place orders for this hedger, lower case.
    /// Covered roles (see `MNPIConfig::covered_roles`) need an MNPI attestation.
    pub roles: Vec<String>,
    pub compliance_status: ComplianceStatus,
}

impl Default for HedgerProfile {
    /// An approved, institutional, tier 1 (bona fide) US hedger whose orders
    /// are placed by treasury: the profile of the demo hedger.
    fn default() -> Self {
        Self {
            tier: HedgerTier::Tier1,
            jurisdiction: "US".to_string(),
            is_retail: false,
            roles: vec!["treasury".to_string()],
            compliance_status: ComplianceStatus::Approved,
        }
    }
}

/// Internal portfolio state
#[derive(Debug, Clone)]
#[allow(dead_code)]
struct PortfolioState {
    hedger_id: String,
    name: String,
    profile: HedgerProfile,
    positions: HashMap<String, PositionState>,
    unhedged_exposures: Vec<UnhedgedExposure>,
    routing_controls: RoutingControls,
    last_updated: DateTime<Utc>,
}

/// Internal position state
#[derive(Debug, Clone)]
#[allow(dead_code)]
struct PositionState {
    surface_id: String,
    net_quantity: i64,
    average_price: f64,
    realized_pnl: f64,
    trades: Vec<TradeRecord>,
    created_at: DateTime<Utc>,
    last_updated: DateTime<Utc>,
}

/// Trade record for position tracking
#[derive(Debug, Clone, Serialize, Deserialize)]
struct TradeRecord {
    trade_id: Uuid,
    side: OrderSide,
    quantity: u64,
    price: f64,
    timestamp: DateTime<Utc>,
}

/// Surface information for display
#[derive(Debug, Clone)]
pub struct SurfaceInfo {
    pub surface_id: String,
    pub name: String,
    pub category: SurfaceCategory,
    pub expected_resolution: Option<DateTime<Utc>>,
    pub status: PositionStatus,
}

impl PortfolioService {
    /// Create a new portfolio service
    pub fn new() -> Self {
        Self {
            portfolios: Arc::new(RwLock::new(HashMap::new())),
            market_data: Arc::new(RwLock::new(HashMap::new())),
            surfaces: Arc::new(RwLock::new(HashMap::new())),
            calendar: None,
        }
    }

    /// Initialize with sample data for testing
    pub fn with_sample_data() -> Self {
        let service = Self::new();
        service.initialize_sample_data();
        service
    }

    pub fn with_events(calendar: EventCalendar) -> Self {
        Self {
            calendar: Some(calendar),
            ..Self::with_sample_data()
        }
    }

    pub fn event_calendar(&self) -> Option<&EventCalendar> {
        self.calendar.as_ref()
    }

    /// Initialize sample surfaces and portfolios
    fn initialize_sample_data(&self) {
        // Add sample surfaces
        let sample_surfaces = vec![
            SurfaceInfo {
                surface_id: "FDA-APPROVAL-XYZ".to_string(),
                name: "FDA Approval - Drug XYZ".to_string(),
                category: SurfaceCategory::Regulatory,
                expected_resolution: Some(Utc::now() + chrono::Duration::days(30)),
                status: PositionStatus::Active,
            },
            SurfaceInfo {
                surface_id: "FED-RATE-MAR".to_string(),
                name: "Fed Rate Decision March".to_string(),
                category: SurfaceCategory::Macro,
                expected_resolution: Some(Utc::now() + chrono::Duration::days(45)),
                status: PositionStatus::Active,
            },
            SurfaceInfo {
                surface_id: "CPI-PRINT-Q1".to_string(),
                name: "CPI Print Q1".to_string(),
                category: SurfaceCategory::Macro,
                expected_resolution: Some(Utc::now() + chrono::Duration::days(15)),
                status: PositionStatus::Active,
            },
            SurfaceInfo {
                surface_id: "EPA-CARBON-RULE".to_string(),
                name: "EPA Carbon Rule Decision".to_string(),
                category: SurfaceCategory::Regulatory,
                expected_resolution: Some(Utc::now() + chrono::Duration::days(60)),
                status: PositionStatus::Active,
            },
            SurfaceInfo {
                surface_id: "FAA-CERT-BOEING".to_string(),
                name: "FAA Certification - Boeing MAX".to_string(),
                category: SurfaceCategory::Regulatory,
                expected_resolution: Some(Utc::now() + chrono::Duration::days(90)),
                status: PositionStatus::Active,
            },
        ];

        {
            let mut surfaces = self.surfaces.write().unwrap();
            for surface in sample_surfaces {
                surfaces.insert(surface.surface_id.clone(), surface);
            }
        }

        // Add sample market data
        {
            let mut market_data = self.market_data.write().unwrap();
            market_data.insert(
                "FDA-APPROVAL-XYZ".to_string(),
                MarketDataSnapshot {
                    surface_id: "FDA-APPROVAL-XYZ".to_string(),
                    best_bid: Some(0.62),
                    best_ask: Some(0.65),
                    last_price: Some(0.63),
                    volume_24h: 150_000,
                    implied_probability: Some(0.63),
                    timestamp: Utc::now(),
                },
            );
            market_data.insert(
                "FED-RATE-MAR".to_string(),
                MarketDataSnapshot {
                    surface_id: "FED-RATE-MAR".to_string(),
                    best_bid: Some(0.45),
                    best_ask: Some(0.48),
                    last_price: Some(0.46),
                    volume_24h: 500_000,
                    implied_probability: Some(0.46),
                    timestamp: Utc::now(),
                },
            );
            market_data.insert(
                "CPI-PRINT-Q1".to_string(),
                MarketDataSnapshot {
                    surface_id: "CPI-PRINT-Q1".to_string(),
                    best_bid: Some(0.55),
                    best_ask: Some(0.58),
                    last_price: Some(0.56),
                    volume_24h: 300_000,
                    implied_probability: Some(0.56),
                    timestamp: Utc::now(),
                },
            );
        }

        // Add sample portfolio
        self.create_portfolio("HEDGE-PHARMA-001", "Pharma Treasury Portfolio");

        // Add some positions
        self.record_trade(
            "HEDGE-PHARMA-001",
            "FDA-APPROVAL-XYZ",
            OrderSide::Buy,
            10_000,
            0.55,
        );
        self.record_trade(
            "HEDGE-PHARMA-001",
            "FED-RATE-MAR",
            OrderSide::Sell,
            5_000,
            0.50,
        );
        self.record_trade(
            "HEDGE-PHARMA-001",
            "CPI-PRINT-Q1",
            OrderSide::Buy,
            3_000,
            0.52,
        );

        // Add unhedged exposures
        self.add_unhedged_exposure(
            "HEDGE-PHARMA-001",
            UnhedgedExposure {
                exposure_id: "EXP-001".to_string(),
                description: "Q2 FDA approval dependency for Drug ABC".to_string(),
                category: SurfaceCategory::Regulatory,
                estimated_impact: 5_000_000.0,
                probability: 0.4,
                risk_date: Some(Utc::now() + chrono::Duration::days(120)),
                recommended_surface: None,
                priority: ExposurePriority::High,
            },
        );
        self.add_unhedged_exposure(
            "HEDGE-PHARMA-001",
            UnhedgedExposure {
                exposure_id: "EXP-002".to_string(),
                description: "Interest rate sensitivity on floating debt".to_string(),
                category: SurfaceCategory::Macro,
                estimated_impact: 2_500_000.0,
                probability: 0.6,
                risk_date: Some(Utc::now() + chrono::Duration::days(60)),
                recommended_surface: Some("FED-RATE-MAR".to_string()),
                priority: ExposurePriority::Medium,
            },
        );
    }

    /// Create a new portfolio for a hedger
    pub fn create_portfolio(&self, hedger_id: &str, name: &str) {
        let mut portfolios = self.portfolios.write().unwrap();
        portfolios.insert(
            hedger_id.to_string(),
            PortfolioState {
                hedger_id: hedger_id.to_string(),
                name: name.to_string(),
                profile: HedgerProfile::default(),
                positions: HashMap::new(),
                unhedged_exposures: Vec::new(),
                routing_controls: RoutingControls {
                    venue_routing_enabled: true,
                    max_order_notional: 1_000_000.0,
                    max_daily_notional: 10_000_000.0,
                    daily_notional_used: 0.0,
                    auto_hedge_config: AutoHedgeConfig {
                        enabled: false,
                        trigger_threshold: 100_000.0,
                        max_auto_size: 50_000.0,
                        eligible_surfaces: Vec::new(),
                    },
                    approved_venues: vec![ApprovedVenue {
                        venue_id: "INTERNAL".to_string(),
                        venue_name: "Internal Matching".to_string(),
                        venue_type: VenueType::Internal,
                        enabled: true,
                        daily_limit: 50_000_000.0,
                        daily_used: 0.0,
                    }],
                },
                last_updated: Utc::now(),
            },
        );
    }

    /// Record a trade and update position
    pub fn record_trade(
        &self,
        hedger_id: &str,
        surface_id: &str,
        side: OrderSide,
        quantity: u64,
        price: f64,
    ) {
        let mut portfolios = self.portfolios.write().unwrap();

        if let Some(portfolio) = portfolios.get_mut(hedger_id) {
            let position = portfolio
                .positions
                .entry(surface_id.to_string())
                .or_insert_with(|| PositionState {
                    surface_id: surface_id.to_string(),
                    net_quantity: 0,
                    average_price: 0.0,
                    realized_pnl: 0.0,
                    trades: Vec::new(),
                    created_at: Utc::now(),
                    last_updated: Utc::now(),
                });

            let signed_quantity = match side {
                OrderSide::Buy => quantity as i64,
                OrderSide::Sell => -(quantity as i64),
            };

            // Update average price (simplified)
            if position.net_quantity == 0 {
                position.average_price = price;
            } else if (position.net_quantity > 0 && signed_quantity > 0)
                || (position.net_quantity < 0 && signed_quantity < 0)
            {
                // Adding to position
                let total_cost = position.average_price * position.net_quantity.abs() as f64
                    + price * quantity as f64;
                let total_quantity = position.net_quantity.abs() + quantity as i64;
                position.average_price = total_cost / total_quantity as f64;
            } else {
                // Reducing position - realize P&L
                let closing_quantity = quantity.min(position.net_quantity.unsigned_abs());
                let pnl = (price - position.average_price) * closing_quantity as f64;
                position.realized_pnl += if position.net_quantity > 0 { pnl } else { -pnl };
            }

            position.net_quantity += signed_quantity;
            position.last_updated = Utc::now();

            position.trades.push(TradeRecord {
                trade_id: Uuid::new_v4(),
                side,
                quantity,
                price,
                timestamp: Utc::now(),
            });

            portfolio.last_updated = Utc::now();
        }
    }

    /// Add an unhedged exposure
    pub fn add_unhedged_exposure(&self, hedger_id: &str, exposure: UnhedgedExposure) {
        let mut portfolios = self.portfolios.write().unwrap();
        if let Some(portfolio) = portfolios.get_mut(hedger_id) {
            portfolio.unhedged_exposures.push(exposure);
        }
    }

    /// Update market data for a surface
    pub fn update_market_data(&self, snapshot: MarketDataSnapshot) {
        let mut market_data = self.market_data.write().unwrap();
        market_data.insert(snapshot.surface_id.clone(), snapshot);
    }

    /// Get portfolio view for a hedger
    pub fn get_portfolio_view(&self, hedger_id: &str) -> Option<PortfolioView> {
        let portfolios = self.portfolios.read().unwrap();
        let market_data = self.market_data.read().unwrap();
        let surfaces = self.surfaces.read().unwrap();

        let portfolio = portfolios.get(hedger_id)?;
        let links = linked_exposures(&portfolio.unhedged_exposures);

        // Build surface positions
        let surface_positions: Vec<SurfacePosition> = portfolio
            .positions
            .values()
            .map(|pos| {
                let surface_info = surfaces.get(&pos.surface_id);
                let market = market_data.get(&pos.surface_id);
                let current_price = market
                    .and_then(|m| m.last_price)
                    .unwrap_or(pos.average_price);

                let unrealized_pnl = (current_price - pos.average_price) * pos.net_quantity as f64;

                SurfacePosition {
                    surface_id: pos.surface_id.clone(),
                    surface_name: surface_info
                        .map(|s| s.name.clone())
                        .unwrap_or_else(|| pos.surface_id.clone()),
                    category: surface_info
                        .map(|s| s.category)
                        .unwrap_or(SurfaceCategory::Regulatory),
                    net_position: pos.net_quantity,
                    notional_value: pos.net_quantity.abs() as f64 * current_price,
                    average_price: pos.average_price,
                    current_price,
                    unrealized_pnl,
                    realized_pnl: pos.realized_pnl,
                    // Payout against the impact of the exposures this surface
                    // hedges; null when no exposure names this surface.
                    hedge_ratio: links
                        .get(&pos.surface_id)
                        .filter(|link| link.impact > 0.0)
                        .map(|link| position_payout(pos.net_quantity) / link.impact),
                    status: surface_info
                        .map(|s| s.status)
                        .unwrap_or(PositionStatus::Active),
                    expected_resolution: surface_info.and_then(|s| s.expected_resolution),
                }
            })
            .collect();

        let trade_counts: HashMap<String, usize> = portfolio
            .positions
            .values()
            .map(|pos| (pos.surface_id.clone(), pos.trades.len()))
            .collect();

        // Calculate CRR metrics
        let crr_metrics = Self::calculate_crr_metrics(
            &surface_positions,
            &portfolio.unhedged_exposures,
            &trade_counts,
        );

        Some(PortfolioView {
            hedger_id: hedger_id.to_string(),
            name: portfolio.name.clone(),
            surfaces: surface_positions,
            unhedged_exposures: portfolio.unhedged_exposures.clone(),
            crr_metrics,
            routing_controls: portfolio.routing_controls.clone(),
            last_updated: portfolio.last_updated,
        })
    }

    /// Calculate CRR metrics from positions and exposures.
    ///
    /// A position protects only the exposures that name its surface in
    /// `recommended_surface`. For each such surface the loss offset if the
    /// event happens is `min(contracts x payout per contract, impact)`; the
    /// expected reduction weights that by the exposures' probability. CRR is
    /// the expected reduction as a percentage of the probability-weighted
    /// exposure, and is `None` when the hedger has no exposure to reduce.
    fn calculate_crr_metrics(
        positions: &[SurfacePosition],
        unhedged: &[UnhedgedExposure],
        trade_counts: &HashMap<String, usize>,
    ) -> CRRDashboard {
        let links = linked_exposures(unhedged);

        // Expected loss with no hedges: sum of impact x probability.
        let total_expected: f64 = unhedged
            .iter()
            .map(|e| e.estimated_impact * e.probability)
            .sum();

        let mut loss_offset = 0.0;
        let mut reduction_amount = 0.0;
        let mut hedge_cost = 0.0;
        let mut reduction_by_surface: HashMap<&str, f64> = HashMap::new();
        for p in positions {
            let Some(link) = links.get(&p.surface_id).filter(|l| l.impact > 0.0) else {
                continue;
            };
            // Payout beyond the loss does not reduce it further.
            let covered = position_payout(p.net_position).min(link.impact);
            let reduction = covered * link.expected_impact / link.impact;
            loss_offset += covered;
            reduction_amount += reduction;
            // Cost basis of the open position: positive when premium was
            // paid (long), negative when it was received (short).
            hedge_cost += p.net_position as f64 * p.average_price;
            reduction_by_surface.insert(p.surface_id.as_str(), reduction);
        }

        let crr = (total_expected > 0.0).then_some(reduction_amount / total_expected * 100.0);

        let hedged_vs_unhedged = HedgeComparison {
            unhedged_exposure: total_expected,
            hedged_exposure: total_expected - reduction_amount,
            reduction_amount,
            reduction_pct: crr,
            hedge_cost,
            net_benefit: reduction_amount - hedge_cost,
        };

        // Surface performance. Win rate and hold time need closed-trade
        // history, which the service does not keep yet (#16).
        let surface_performance: Vec<SurfaceMetrics> = positions
            .iter()
            .map(|p| SurfaceMetrics {
                surface_id: p.surface_id.clone(),
                surface_name: p.surface_name.clone(),
                total_pnl: p.unrealized_pnl + p.realized_pnl,
                win_rate: None,
                trade_count: trade_counts.get(&p.surface_id).copied().unwrap_or(0) as u32,
                avg_hold_time_hours: None,
                crr_contribution: (total_expected > 0.0).then(|| {
                    reduction_by_surface
                        .get(p.surface_id.as_str())
                        .copied()
                        .unwrap_or(0.0)
                        / total_expected
                        * 100.0
                }),
            })
            .collect();

        // Risk timeline
        let risk_timeline: Vec<TimelineEvent> = positions
            .iter()
            .filter_map(|p| {
                p.expected_resolution.map(|date| TimelineEvent {
                    event_id: Uuid::new_v4().to_string(),
                    surface_id: p.surface_id.clone(),
                    name: format!("{} Resolution", p.surface_name),
                    expected_date: date,
                    event_type: TimelineEventType::SurfaceResolution,
                    is_hedged: links
                        .get(&p.surface_id)
                        .is_some_and(|link| link.impact > 0.0),
                    estimated_impact: position_payout(p.net_position),
                })
            })
            .collect();

        CRRDashboard {
            calendar_risk_reduction: crr,
            budget_variance_protected: loss_offset,
            hedged_vs_unhedged,
            surface_performance,
            risk_timeline,
            // No CRR history is recorded yet; never generate one.
            crr_trend: Vec::new(),
        }
    }

    /// The compliance profile of a hedger, or `None` for an unknown hedger.
    pub fn hedger_profile(&self, hedger_id: &str) -> Option<HedgerProfile> {
        let portfolios = self.portfolios.read().unwrap();
        portfolios.get(hedger_id).map(|p| p.profile.clone())
    }

    /// Replace a hedger's compliance profile. Returns `false` for an unknown hedger.
    pub fn set_hedger_profile(&self, hedger_id: &str, profile: HedgerProfile) -> bool {
        let mut portfolios = self.portfolios.write().unwrap();
        match portfolios.get_mut(hedger_id) {
            Some(portfolio) => {
                portfolio.profile = profile;
                true
            }
            None => false,
        }
    }

    /// A hedger's net position (contracts, negative when short) on a surface;
    /// 0 when it holds none. `None` for an unknown hedger.
    pub fn net_position(&self, hedger_id: &str, surface_id: &str) -> Option<i64> {
        let portfolios = self.portfolios.read().unwrap();
        portfolios.get(hedger_id).map(|p| {
            p.positions
                .get(surface_id)
                .map_or(0, |position| position.net_quantity)
        })
    }

    /// The surface with this id, from the events file when one is loaded.
    pub fn get_surface(&self, surface_id: &str) -> Option<SurfaceInfo> {
        self.list_surfaces()
            .into_iter()
            .find(|s| s.surface_id == surface_id)
    }

    /// Get all hedger IDs
    pub fn list_hedgers(&self) -> Vec<String> {
        let portfolios = self.portfolios.read().unwrap();
        portfolios.keys().cloned().collect()
    }

    /// Get market data for a surface
    pub fn get_market_data(&self, surface_id: &str) -> Option<MarketDataSnapshot> {
        let market_data = self.market_data.read().unwrap();
        market_data.get(surface_id).cloned()
    }

    /// Get all available surfaces
    pub fn list_surfaces(&self) -> Vec<SurfaceInfo> {
        if let Some(calendar) = &self.calendar {
            return calendar
                .events()
                .iter()
                .map(|e| SurfaceInfo {
                    surface_id: e.event_id.clone(),
                    name: e.name.clone(),
                    category: e.category,
                    expected_resolution: Some(e.scheduled_at),
                    status: PositionStatus::Active,
                })
                .collect();
        }
        let surfaces = self.surfaces.read().unwrap();
        surfaces.values().cloned().collect()
    }
}

impl Default for PortfolioService {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_portfolio_creation() {
        let service = PortfolioService::new();
        service.create_portfolio("TEST-001", "Test Portfolio");

        let hedgers = service.list_hedgers();
        assert!(hedgers.contains(&"TEST-001".to_string()));
    }

    #[test]
    fn test_trade_recording() {
        let service = PortfolioService::new();
        service.create_portfolio("TEST-001", "Test Portfolio");

        // Add surface
        {
            let mut surfaces = service.surfaces.write().unwrap();
            surfaces.insert(
                "SURFACE-1".to_string(),
                SurfaceInfo {
                    surface_id: "SURFACE-1".to_string(),
                    name: "Test Surface".to_string(),
                    category: SurfaceCategory::Regulatory,
                    expected_resolution: None,
                    status: PositionStatus::Active,
                },
            );
        }

        // Record buy trade
        service.record_trade("TEST-001", "SURFACE-1", OrderSide::Buy, 100, 0.50);

        let view = service.get_portfolio_view("TEST-001").unwrap();
        assert_eq!(view.surfaces.len(), 1);
        assert_eq!(view.surfaces[0].net_position, 100);
        assert_eq!(view.surfaces[0].average_price, 0.50);
    }

    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected}, got {actual}"
        );
    }

    fn exposure(
        id: &str,
        impact: f64,
        probability: f64,
        surface: Option<&str>,
    ) -> UnhedgedExposure {
        UnhedgedExposure {
            exposure_id: id.to_string(),
            description: format!("{id} test exposure"),
            category: SurfaceCategory::Regulatory,
            estimated_impact: impact,
            probability,
            risk_date: None,
            recommended_surface: surface.map(str::to_string),
            priority: ExposurePriority::High,
        }
    }

    fn position<'a>(view: &'a PortfolioView, surface_id: &str) -> &'a SurfacePosition {
        view.surfaces
            .iter()
            .find(|p| p.surface_id == surface_id)
            .unwrap()
    }

    /// Hand-checked figures for the demo hedger (#31).
    ///
    /// Exposures: EXP-001 5,000,000 @ p=0.4 with no linked surface, and
    /// EXP-002 2,500,000 @ p=0.6 linked to FED-RATE-MAR. The only linked
    /// position is FED-RATE-MAR, short 5,000 at an average 0.50, which
    /// pays -5,000 if the event resolves YES: it adds to EXP-002's loss.
    #[test]
    fn test_crr_calculation() {
        let service = PortfolioService::with_sample_data();
        let view = service.get_portfolio_view("HEDGE-PHARMA-001").unwrap();
        let crr = &view.crr_metrics;

        // hedge_ratio = -5,000 / 2,500,000; unlinked positions have none.
        approx(position(&view, "FED-RATE-MAR").hedge_ratio.unwrap(), -0.002);
        assert_eq!(position(&view, "FDA-APPROVAL-XYZ").hedge_ratio, None);
        assert_eq!(position(&view, "CPI-PRINT-Q1").hedge_ratio, None);

        let h = &crr.hedged_vs_unhedged;
        // 5,000,000 x 0.4 + 2,500,000 x 0.6
        approx(h.unhedged_exposure, 3_500_000.0);
        // -5,000 x 0.6
        approx(h.reduction_amount, -3_000.0);
        // 3,500,000 - (-3,000)
        approx(h.hedged_exposure, 3_503_000.0);
        // -3,000 / 3,500,000 x 100
        approx(h.reduction_pct.unwrap(), -3_000.0 / 3_500_000.0 * 100.0);
        approx(
            crr.calendar_risk_reduction.unwrap(),
            -0.085_714_285_714_285_71,
        );
        // -5,000 contracts x 0.50 average price: premium received.
        approx(h.hedge_cost, -2_500.0);
        // -3,000 - (-2,500)
        approx(h.net_benefit, -500.0);
        approx(crr.budget_variance_protected, -5_000.0);

        for m in &crr.surface_performance {
            assert_eq!(m.trade_count, 1, "{}", m.surface_id);
            assert_eq!(m.win_rate, None);
            assert_eq!(m.avg_hold_time_hours, None);
        }
        let fed = crr
            .surface_performance
            .iter()
            .find(|m| m.surface_id == "FED-RATE-MAR")
            .unwrap();
        approx(
            fed.crr_contribution.unwrap(),
            crr.calendar_risk_reduction.unwrap(),
        );

        assert!(crr.crr_trend.is_empty());
        for event in &crr.risk_timeline {
            assert_eq!(event.is_hedged, event.surface_id == "FED-RATE-MAR");
        }
    }

    /// The dashboard follows the inputs: more contracts on the linked
    /// surface raise hedge_ratio and CRR, and payout beyond the loss is not
    /// counted as further reduction.
    #[test]
    fn test_crr_tracks_positions_and_exposures() {
        let service = PortfolioService::new();
        service.create_portfolio("T", "Test");
        service.add_unhedged_exposure("T", exposure("E1", 1_000_000.0, 0.5, Some("S1")));

        service.record_trade("T", "S1", OrderSide::Buy, 100_000, 0.40);
        let view = service.get_portfolio_view("T").unwrap();
        let h = &view.crr_metrics.hedged_vs_unhedged;
        approx(position(&view, "S1").hedge_ratio.unwrap(), 0.1);
        approx(h.unhedged_exposure, 500_000.0);
        approx(h.reduction_amount, 50_000.0);
        approx(h.hedged_exposure, 450_000.0);
        approx(view.crr_metrics.calendar_risk_reduction.unwrap(), 10.0);
        approx(h.hedge_cost, 40_000.0);
        approx(h.net_benefit, 10_000.0);
        approx(view.crr_metrics.budget_variance_protected, 100_000.0);

        service.record_trade("T", "S1", OrderSide::Buy, 100_000, 0.60);
        let view = service.get_portfolio_view("T").unwrap();
        let h = &view.crr_metrics.hedged_vs_unhedged;
        approx(position(&view, "S1").hedge_ratio.unwrap(), 0.2);
        approx(view.crr_metrics.calendar_risk_reduction.unwrap(), 20.0);
        approx(h.hedged_exposure, 400_000.0);
        // 200,000 contracts at an average 0.50
        approx(h.hedge_cost, 100_000.0);
        assert_eq!(view.crr_metrics.surface_performance[0].trade_count, 2);

        // Over-hedged: 2,200,000 contracts against a 1,000,000 loss.
        service.record_trade("T", "S1", OrderSide::Buy, 2_000_000, 0.50);
        let view = service.get_portfolio_view("T").unwrap();
        approx(position(&view, "S1").hedge_ratio.unwrap(), 2.2);
        approx(view.crr_metrics.calendar_risk_reduction.unwrap(), 100.0);
        approx(view.crr_metrics.hedged_vs_unhedged.hedged_exposure, 0.0);
        approx(view.crr_metrics.budget_variance_protected, 1_000_000.0);

        // A second, unlinked exposure dilutes CRR but not the hedge ratio.
        service.add_unhedged_exposure("T", exposure("E2", 500_000.0, 1.0, None));
        let view = service.get_portfolio_view("T").unwrap();
        approx(position(&view, "S1").hedge_ratio.unwrap(), 2.2);
        approx(view.crr_metrics.calendar_risk_reduction.unwrap(), 50.0);
        approx(
            view.crr_metrics.hedged_vs_unhedged.unhedged_exposure,
            1_000_000.0,
        );
        approx(
            view.crr_metrics.hedged_vs_unhedged.hedged_exposure,
            500_000.0,
        );
    }

    /// Without exposures there is nothing to compute CRR against: the fields
    /// are null, not a constant, and there is no generated trend.
    #[test]
    fn test_missing_inputs_are_reported_as_unavailable() {
        let service = PortfolioService::new();
        service.create_portfolio("T", "Test");
        service.record_trade("T", "S1", OrderSide::Buy, 1_000, 0.50);

        let view = service.get_portfolio_view("T").unwrap();
        let crr = &view.crr_metrics;
        assert_eq!(view.surfaces[0].hedge_ratio, None);
        assert_eq!(crr.calendar_risk_reduction, None);
        assert_eq!(crr.hedged_vs_unhedged.reduction_pct, None);
        approx(crr.hedged_vs_unhedged.unhedged_exposure, 0.0);
        approx(crr.hedged_vs_unhedged.reduction_amount, 0.0);
        approx(crr.hedged_vs_unhedged.hedge_cost, 0.0);
        assert_eq!(crr.surface_performance[0].crr_contribution, None);
        assert_eq!(crr.surface_performance[0].win_rate, None);
        assert_eq!(crr.surface_performance[0].avg_hold_time_hours, None);
        assert!(crr.crr_trend.is_empty());

        let json = serde_json::to_value(&view).unwrap();
        assert!(json["surfaces"][0]["hedge_ratio"].is_null());
        assert!(json["crr_metrics"]["calendar_risk_reduction"].is_null());
        assert!(json["crr_metrics"]["hedged_vs_unhedged"]["reduction_pct"].is_null());
        assert!(json["crr_metrics"]["surface_performance"][0]["win_rate"].is_null());

        // An exposure linked to a surface the hedger holds nothing on gives
        // a real 0% CRR, not null.
        service.add_unhedged_exposure("T", exposure("E1", 100_000.0, 0.5, Some("S2")));
        let view = service.get_portfolio_view("T").unwrap();
        approx(view.crr_metrics.calendar_risk_reduction.unwrap(), 0.0);
        assert_eq!(view.surfaces[0].hedge_ratio, None);
    }

    #[test]
    fn test_sample_data_initialization() {
        let service = PortfolioService::with_sample_data();

        // Should have surfaces
        let surfaces = service.list_surfaces();
        assert!(!surfaces.is_empty());

        // Should have portfolio
        let hedgers = service.list_hedgers();
        assert!(hedgers.contains(&"HEDGE-PHARMA-001".to_string()));

        // Should have positions
        let view = service.get_portfolio_view("HEDGE-PHARMA-001").unwrap();
        assert!(!view.surfaces.is_empty());
        assert!(!view.unhedged_exposures.is_empty());
    }
}
