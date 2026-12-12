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

use crate::types::*;

/// Portfolio service manages all hedger portfolios
pub struct PortfolioService {
    /// In-memory portfolio cache
    portfolios: Arc<RwLock<HashMap<String, PortfolioState>>>,
    /// Market data cache for pricing
    market_data: Arc<RwLock<HashMap<String, MarketDataSnapshot>>>,
    /// Surface metadata
    surfaces: Arc<RwLock<HashMap<String, SurfaceInfo>>>,
}

/// Internal portfolio state
#[derive(Debug, Clone)]
#[allow(dead_code)]
struct PortfolioState {
    hedger_id: String,
    name: String,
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
        }
    }

    /// Initialize with sample data for testing
    pub fn with_sample_data() -> Self {
        let service = Self::new();
        service.initialize_sample_data();
        service
    }

    /// Initialize sample surfaces and portfolios
    fn initialize_sample_data(&self) {
        // Add sample surfaces
        let sample_surfaces = vec![
            SurfaceInfo {
                surface_id: "FDA-APPROVAL-XYZ-2025".to_string(),
                name: "FDA Approval - Drug XYZ".to_string(),
                category: SurfaceCategory::Regulatory,
                expected_resolution: Some(Utc::now() + chrono::Duration::days(30)),
                status: PositionStatus::Active,
            },
            SurfaceInfo {
                surface_id: "FED-RATE-MAR-2025".to_string(),
                name: "Fed Rate Decision March 2025".to_string(),
                category: SurfaceCategory::Macro,
                expected_resolution: Some(Utc::now() + chrono::Duration::days(45)),
                status: PositionStatus::Active,
            },
            SurfaceInfo {
                surface_id: "CPI-PRINT-Q1-2025".to_string(),
                name: "CPI Print Q1 2025".to_string(),
                category: SurfaceCategory::Macro,
                expected_resolution: Some(Utc::now() + chrono::Duration::days(15)),
                status: PositionStatus::Active,
            },
            SurfaceInfo {
                surface_id: "EPA-CARBON-RULE-2025".to_string(),
                name: "EPA Carbon Rule Decision".to_string(),
                category: SurfaceCategory::Regulatory,
                expected_resolution: Some(Utc::now() + chrono::Duration::days(60)),
                status: PositionStatus::Active,
            },
            SurfaceInfo {
                surface_id: "FAA-CERT-BOEING-2025".to_string(),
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
                "FDA-APPROVAL-XYZ-2025".to_string(),
                MarketDataSnapshot {
                    surface_id: "FDA-APPROVAL-XYZ-2025".to_string(),
                    best_bid: Some(0.62),
                    best_ask: Some(0.65),
                    last_price: Some(0.63),
                    volume_24h: 150_000,
                    implied_probability: Some(0.63),
                    timestamp: Utc::now(),
                },
            );
            market_data.insert(
                "FED-RATE-MAR-2025".to_string(),
                MarketDataSnapshot {
                    surface_id: "FED-RATE-MAR-2025".to_string(),
                    best_bid: Some(0.45),
                    best_ask: Some(0.48),
                    last_price: Some(0.46),
                    volume_24h: 500_000,
                    implied_probability: Some(0.46),
                    timestamp: Utc::now(),
                },
            );
            market_data.insert(
                "CPI-PRINT-Q1-2025".to_string(),
                MarketDataSnapshot {
                    surface_id: "CPI-PRINT-Q1-2025".to_string(),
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
            "FDA-APPROVAL-XYZ-2025",
            OrderSide::Buy,
            10_000,
            0.55,
        );
        self.record_trade(
            "HEDGE-PHARMA-001",
            "FED-RATE-MAR-2025",
            OrderSide::Sell,
            5_000,
            0.50,
        );
        self.record_trade(
            "HEDGE-PHARMA-001",
            "CPI-PRINT-Q1-2025",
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
                recommended_surface: Some("FED-RATE-MAR-2025".to_string()),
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
                    hedge_ratio: 0.75, // Simplified - would calculate from exposure
                    status: surface_info
                        .map(|s| s.status)
                        .unwrap_or(PositionStatus::Active),
                    expected_resolution: surface_info.and_then(|s| s.expected_resolution),
                }
            })
            .collect();

        // Calculate CRR metrics
        let crr_metrics =
            self.calculate_crr_metrics(&surface_positions, &portfolio.unhedged_exposures);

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

    /// Calculate CRR metrics from positions and exposures
    fn calculate_crr_metrics(
        &self,
        positions: &[SurfacePosition],
        unhedged: &[UnhedgedExposure],
    ) -> CRRDashboard {
        // Calculate total hedged value
        let total_hedged: f64 = positions.iter().map(|p| p.notional_value).sum();

        // Calculate total unhedged exposure
        let total_unhedged: f64 = unhedged
            .iter()
            .map(|e| e.estimated_impact * e.probability)
            .sum();

        let total_exposure = total_hedged + total_unhedged;
        let crr = if total_exposure > 0.0 {
            (total_hedged / total_exposure) * 100.0
        } else {
            0.0
        };

        // Hedge comparison
        let hedge_cost = total_hedged * 0.02; // Assume 2% cost
        let hedged_vs_unhedged = HedgeComparison {
            unhedged_exposure: total_exposure,
            hedged_exposure: total_unhedged,
            reduction_amount: total_hedged,
            reduction_pct: crr,
            hedge_cost,
            net_benefit: total_hedged - hedge_cost,
        };

        // Surface performance
        let surface_performance: Vec<SurfaceMetrics> = positions
            .iter()
            .map(|p| SurfaceMetrics {
                surface_id: p.surface_id.clone(),
                surface_name: p.surface_name.clone(),
                total_pnl: p.unrealized_pnl + p.realized_pnl,
                win_rate: 0.65,                  // Simplified
                trade_count: 10,                 // Simplified
                avg_hold_time_hours: 24.0 * 7.0, // Simplified
                crr_contribution: (p.notional_value / total_hedged.max(1.0)) * crr,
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
                    is_hedged: true,
                    estimated_impact: p.notional_value,
                })
            })
            .collect();

        // CRR trend (sample data)
        let crr_trend: Vec<CRRDataPoint> = (0..30)
            .rev()
            .map(|days_ago| CRRDataPoint {
                date: Utc::now() - chrono::Duration::days(days_ago),
                crr_value: crr - (days_ago as f64 * 0.5).min(20.0),
                hedged_exposure: total_hedged * (1.0 - days_ago as f64 * 0.01),
                total_exposure,
            })
            .collect();

        CRRDashboard {
            calendar_risk_reduction: crr,
            budget_variance_protected: total_hedged,
            hedged_vs_unhedged,
            surface_performance,
            risk_timeline,
            crr_trend,
        }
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

    #[test]
    fn test_crr_calculation() {
        let service = PortfolioService::with_sample_data();

        let view = service.get_portfolio_view("HEDGE-PHARMA-001").unwrap();

        // Should have CRR metrics
        assert!(view.crr_metrics.calendar_risk_reduction > 0.0);
        assert!(view.crr_metrics.budget_variance_protected > 0.0);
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
