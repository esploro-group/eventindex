//! Rebate Calculation Engine
//!
//! Calculates rebates for market makers based on volume, performance,
//! and spread credits.

use crate::types::*;
use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{debug, info};

/// Rebate calculation engine
pub struct RebateEngine {
    /// Rebate schedules by MM
    schedules: Arc<RwLock<HashMap<MMId, RebateSchedule>>>,
    /// Daily fill tracking
    #[allow(clippy::type_complexity)]
    daily_fills: Arc<RwLock<HashMap<(MMId, NaiveDate), Vec<MMFill>>>>,
    /// Daily performance tracking
    daily_performance: Arc<RwLock<HashMap<(MMId, NaiveDate), DailyMetrics>>>,
    /// Pending rebates
    pending_rebates: Arc<RwLock<Vec<RebatePayout>>>,
}

/// Daily metrics for rebate calculation
#[derive(Debug, Clone, Default)]
pub struct DailyMetrics {
    /// Total volume
    pub total_volume: u64,
    /// Total notional
    pub total_notional: f64,
    /// Total fills
    pub fill_count: u32,
    /// Total quote time (seconds)
    pub quote_time_secs: u64,
    /// Session time (seconds)
    pub session_time_secs: u64,
    /// Sum of spreads for averaging
    pub spread_sum: f64,
    /// Count for averaging
    pub spread_count: u32,
    /// Base rebates earned
    pub base_rebates: f64,
    /// Volume tier rebates
    pub volume_rebates: f64,
    /// Performance bonuses
    pub performance_bonuses: f64,
    /// Spread credits
    pub spread_credits: f64,
}

impl DailyMetrics {
    /// Calculate quote time percentage
    pub fn quote_time_pct(&self) -> f64 {
        if self.session_time_secs > 0 {
            (self.quote_time_secs as f64 / self.session_time_secs as f64) * 100.0
        } else {
            0.0
        }
    }

    /// Calculate average spread
    pub fn avg_spread(&self) -> f64 {
        if self.spread_count > 0 {
            self.spread_sum / self.spread_count as f64
        } else {
            0.0
        }
    }

    /// Calculate total rebates
    pub fn total_rebates(&self) -> f64 {
        self.base_rebates + self.volume_rebates + self.performance_bonuses + self.spread_credits
    }
}

/// Rebate payout record
#[derive(Debug, Clone)]
pub struct RebatePayout {
    /// Payout ID
    pub payout_id: uuid::Uuid,
    /// Market maker ID
    pub mm_id: MMId,
    /// Period start
    pub period_start: NaiveDate,
    /// Period end
    pub period_end: NaiveDate,
    /// Base rebate amount
    pub base_amount: f64,
    /// Volume tier bonus
    pub volume_bonus: f64,
    /// Performance bonus
    pub performance_bonus: f64,
    /// Spread credits
    pub spread_credits: f64,
    /// Total payout
    pub total_amount: f64,
    /// Payout status
    pub status: PayoutStatus,
    /// Calculated at
    pub calculated_at: DateTime<Utc>,
    /// Paid at
    pub paid_at: Option<DateTime<Utc>>,
}

/// Payout status
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayoutStatus {
    Pending,
    Approved,
    Paid,
    Cancelled,
}

impl RebateEngine {
    /// Create a new rebate engine
    pub fn new() -> Self {
        Self {
            schedules: Arc::new(RwLock::new(HashMap::new())),
            daily_fills: Arc::new(RwLock::new(HashMap::new())),
            daily_performance: Arc::new(RwLock::new(HashMap::new())),
            pending_rebates: Arc::new(RwLock::new(Vec::new())),
        }
    }

    /// Register a rebate schedule for an MM
    pub async fn register_schedule(&self, mm_id: &str, schedule: RebateSchedule) {
        let mut schedules = self.schedules.write().await;
        schedules.insert(mm_id.to_string(), schedule);
        info!(mm_id = %mm_id, "Registered rebate schedule");
    }

    /// Get rebate schedule for an MM
    pub async fn get_schedule(&self, mm_id: &str) -> Option<RebateSchedule> {
        let schedules = self.schedules.read().await;
        schedules.get(mm_id).cloned()
    }

    /// Process a fill and calculate rebates
    pub async fn process_fill(&self, fill: MMFill) -> Result<FillRebate> {
        let schedule = {
            let schedules = self.schedules.read().await;
            schedules.get(&fill.mm_id).cloned()
        };

        let schedule = schedule.unwrap_or_default();

        // Calculate base rebate
        let base_rebate = fill.notional * (schedule.base_rebate_bps / 10_000.0);

        // Calculate spread credit
        let spread_credit = self.calculate_spread_credit(&fill, &schedule.spread_credits);

        // Store fill
        let date = fill.timestamp.date_naive();
        {
            let mut fills = self.daily_fills.write().await;
            fills
                .entry((fill.mm_id.clone(), date))
                .or_insert_with(Vec::new)
                .push(fill.clone());
        }

        // Update daily metrics
        {
            let mut metrics = self.daily_performance.write().await;
            let entry = metrics
                .entry((fill.mm_id.clone(), date))
                .or_insert_with(DailyMetrics::default);

            entry.total_volume += fill.quantity;
            entry.total_notional += fill.notional;
            entry.fill_count += 1;
            entry.spread_sum += fill.spread_at_fill_bps;
            entry.spread_count += 1;
            entry.base_rebates += base_rebate;
            entry.spread_credits += spread_credit;
        }

        debug!(
            mm_id = %fill.mm_id,
            notional = fill.notional,
            base_rebate = base_rebate,
            spread_credit = spread_credit,
            "Processed fill rebate"
        );

        Ok(FillRebate {
            fill_id: fill.fill_id,
            mm_id: fill.mm_id,
            base_rebate,
            spread_credit,
            total: base_rebate + spread_credit,
        })
    }

    /// Calculate spread credit for a fill
    fn calculate_spread_credit(&self, fill: &MMFill, config: &SpreadCreditConfig) -> f64 {
        if !config.enabled {
            return 0.0;
        }

        // Credit for spreads tighter than base
        if fill.spread_at_fill_bps < config.base_spread_bps {
            let improvement = config.base_spread_bps - fill.spread_at_fill_bps;
            let credit = (improvement * config.credit_per_bps).min(config.max_credit_bps);
            fill.notional * (credit / 10_000.0)
        } else {
            0.0
        }
    }

    /// Update quote time for a session
    pub async fn update_quote_time(
        &self,
        mm_id: &str,
        date: NaiveDate,
        quote_secs: u64,
        session_secs: u64,
    ) {
        let mut metrics = self.daily_performance.write().await;
        let entry = metrics
            .entry((mm_id.to_string(), date))
            .or_insert_with(DailyMetrics::default);

        entry.quote_time_secs = quote_secs;
        entry.session_time_secs = session_secs;
    }

    /// Calculate end-of-day rebates
    pub async fn calculate_daily_rebates(
        &self,
        mm_id: &str,
        date: NaiveDate,
    ) -> Result<DailyRebateSummary> {
        let schedule = {
            let schedules = self.schedules.read().await;
            schedules.get(mm_id).cloned()
        };

        let schedule = schedule.unwrap_or_default();

        let metrics = {
            let metrics = self.daily_performance.read().await;
            metrics.get(&(mm_id.to_string(), date)).cloned()
        };

        let mut metrics = metrics.unwrap_or_default();

        // Calculate volume tier bonus
        metrics.volume_rebates =
            self.calculate_volume_tier_bonus(metrics.total_notional, &schedule.volume_tiers);

        // Calculate performance bonuses
        metrics.performance_bonuses =
            self.calculate_performance_bonus(&metrics, &schedule.performance_bonuses);

        // Update stored metrics
        {
            let mut perf = self.daily_performance.write().await;
            perf.insert((mm_id.to_string(), date), metrics.clone());
        }

        info!(
            mm_id = %mm_id,
            date = %date,
            total_rebates = metrics.total_rebates(),
            "Calculated daily rebates"
        );

        Ok(DailyRebateSummary {
            mm_id: mm_id.to_string(),
            date,
            base_rebates: metrics.base_rebates,
            volume_bonus: metrics.volume_rebates,
            performance_bonus: metrics.performance_bonuses,
            spread_credits: metrics.spread_credits,
            total_rebates: metrics.total_rebates(),
            total_volume: metrics.total_volume,
            total_notional: metrics.total_notional,
            quote_time_pct: metrics.quote_time_pct(),
            avg_spread_bps: metrics.avg_spread(),
        })
    }

    /// Calculate volume tier bonus
    fn calculate_volume_tier_bonus(&self, notional: f64, tiers: &[VolumeTier]) -> f64 {
        let mut bonus = 0.0;

        for tier in tiers {
            if notional >= tier.min_volume as f64 {
                let tier_max = tier.max_volume.map(|v| v as f64).unwrap_or(f64::MAX);
                let applicable =
                    (notional - tier.min_volume as f64).min(tier_max - tier.min_volume as f64);
                if applicable > 0.0 {
                    bonus += applicable * (tier.rebate_bps / 10_000.0);
                }
            }
        }

        bonus
    }

    /// Calculate performance bonus
    fn calculate_performance_bonus(
        &self,
        metrics: &DailyMetrics,
        bonuses: &[PerformanceBonus],
    ) -> f64 {
        let mut total_bonus = 0.0;

        for bonus in bonuses {
            let earned = match bonus.metric {
                PerformanceMetric::QuoteTimeAbove95 => metrics.quote_time_pct() >= 95.0,
                PerformanceMetric::QuoteTimeAbove98 => metrics.quote_time_pct() >= 98.0,
                PerformanceMetric::SpreadBelow100Bps => {
                    metrics.avg_spread() < 100.0 && metrics.avg_spread() > 0.0
                }
                PerformanceMetric::SpreadBelow50Bps => {
                    metrics.avg_spread() < 50.0 && metrics.avg_spread() > 0.0
                }
                PerformanceMetric::FillRatioAbove80 => {
                    // Would need quote data to calculate fill ratio
                    false
                }
                PerformanceMetric::FillRatioAbove90 => false,
                PerformanceMetric::NoViolations => {
                    // Assumed no violations for now
                    true
                }
            };

            if earned {
                total_bonus += metrics.total_notional * (bonus.bonus_bps / 10_000.0);
            }
        }

        total_bonus
    }

    /// Generate payout for a period
    pub async fn generate_payout(
        &self,
        mm_id: &str,
        period_start: NaiveDate,
        period_end: NaiveDate,
    ) -> Result<RebatePayout> {
        let metrics = self.daily_performance.read().await;

        let mut total_base = 0.0;
        let mut total_volume = 0.0;
        let mut total_performance = 0.0;
        let mut total_spread = 0.0;

        let mut current = period_start;
        while current <= period_end {
            if let Some(m) = metrics.get(&(mm_id.to_string(), current)) {
                total_base += m.base_rebates;
                total_volume += m.volume_rebates;
                total_performance += m.performance_bonuses;
                total_spread += m.spread_credits;
            }
            current = current.succ_opt().unwrap_or(current);
        }

        let payout = RebatePayout {
            payout_id: uuid::Uuid::new_v4(),
            mm_id: mm_id.to_string(),
            period_start,
            period_end,
            base_amount: total_base,
            volume_bonus: total_volume,
            performance_bonus: total_performance,
            spread_credits: total_spread,
            total_amount: total_base + total_volume + total_performance + total_spread,
            status: PayoutStatus::Pending,
            calculated_at: Utc::now(),
            paid_at: None,
        };

        // Store pending payout
        let mut pending = self.pending_rebates.write().await;
        pending.push(payout.clone());

        info!(
            mm_id = %mm_id,
            period = %format!("{} to {}", period_start, period_end),
            total = payout.total_amount,
            "Generated rebate payout"
        );

        Ok(payout)
    }

    /// Get pending payouts
    pub async fn get_pending_payouts(&self) -> Vec<RebatePayout> {
        let pending = self.pending_rebates.read().await;
        pending
            .iter()
            .filter(|p| p.status == PayoutStatus::Pending)
            .cloned()
            .collect()
    }

    /// Get daily metrics
    pub async fn get_daily_metrics(&self, mm_id: &str, date: NaiveDate) -> Option<DailyMetrics> {
        let metrics = self.daily_performance.read().await;
        metrics.get(&(mm_id.to_string(), date)).cloned()
    }
}

impl Default for RebateEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// Result of processing a single fill
#[derive(Debug, Clone)]
pub struct FillRebate {
    pub fill_id: uuid::Uuid,
    pub mm_id: MMId,
    pub base_rebate: f64,
    pub spread_credit: f64,
    pub total: f64,
}

/// Daily rebate summary
#[derive(Debug, Clone)]
pub struct DailyRebateSummary {
    pub mm_id: MMId,
    pub date: NaiveDate,
    pub base_rebates: f64,
    pub volume_bonus: f64,
    pub performance_bonus: f64,
    pub spread_credits: f64,
    pub total_rebates: f64,
    pub total_volume: u64,
    pub total_notional: f64,
    pub quote_time_pct: f64,
    pub avg_spread_bps: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_fill(mm_id: &str, notional: f64, spread_bps: f64) -> MMFill {
        MMFill {
            fill_id: uuid::Uuid::new_v4(),
            mm_id: mm_id.to_string(),
            surface_id: "TEST".to_string(),
            side: FillSide::Bought,
            price: 0.65,
            quantity: 1000,
            notional,
            spread_at_fill_bps: spread_bps,
            rebate_earned: 0.0,
            spread_credit: 0.0,
            timestamp: Utc::now(),
        }
    }

    #[tokio::test]
    async fn test_rebate_engine_creation() {
        let engine = RebateEngine::new();
        let pending = engine.get_pending_payouts().await;
        assert!(pending.is_empty());
    }

    #[tokio::test]
    async fn test_register_schedule() {
        let engine = RebateEngine::new();
        let schedule = RebateSchedule::default();

        engine.register_schedule("MM-001", schedule).await;

        let retrieved = engine.get_schedule("MM-001").await;
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().base_rebate_bps, 20.0);
    }

    #[tokio::test]
    async fn test_process_fill_basic_rebate() {
        let engine = RebateEngine::new();
        let schedule = RebateSchedule {
            base_rebate_bps: 20.0,
            spread_credits: SpreadCreditConfig {
                enabled: false,
                ..Default::default()
            },
            ..Default::default()
        };

        engine.register_schedule("MM-001", schedule).await;

        let fill = create_test_fill("MM-001", 10000.0, 150.0);
        let result = engine.process_fill(fill).await.unwrap();

        // Base rebate: 10000 * 0.002 = 20.0
        assert!((result.base_rebate - 20.0).abs() < 0.01);
        assert_eq!(result.spread_credit, 0.0);
    }

    #[tokio::test]
    async fn test_spread_credit_calculation() {
        let engine = RebateEngine::new();
        let schedule = RebateSchedule {
            base_rebate_bps: 20.0,
            spread_credits: SpreadCreditConfig {
                enabled: true,
                base_spread_bps: 200.0,
                credit_per_bps: 0.1,
                max_credit_bps: 10.0,
            },
            ..Default::default()
        };

        engine.register_schedule("MM-001", schedule).await;

        // Spread of 100 bps is 100 bps tighter than base 200 bps
        // Credit = 100 * 0.1 = 10 bps (at max)
        let fill = create_test_fill("MM-001", 10000.0, 100.0);
        let result = engine.process_fill(fill).await.unwrap();

        // Spread credit: 10000 * 0.001 = 10.0
        assert!((result.spread_credit - 10.0).abs() < 0.01);
    }

    #[tokio::test]
    async fn test_volume_tier_bonus() {
        let engine = RebateEngine::new();

        // Test with tiered structure
        let tiers = vec![
            VolumeTier {
                min_volume: 100_000,
                max_volume: Some(500_000),
                rebate_bps: 2.0,
            },
            VolumeTier {
                min_volume: 500_000,
                max_volume: None,
                rebate_bps: 5.0,
            },
        ];

        // 300k notional: 200k in first tier
        let bonus = engine.calculate_volume_tier_bonus(300_000.0, &tiers);
        // 200000 * 0.0002 = 40.0
        assert!((bonus - 40.0).abs() < 0.01);
    }

    #[tokio::test]
    async fn test_daily_metrics() {
        let engine = RebateEngine::new();
        let schedule = RebateSchedule::default();
        engine.register_schedule("MM-001", schedule).await;

        // Process multiple fills
        for i in 0..5 {
            let fill = create_test_fill("MM-001", 10000.0 + i as f64 * 1000.0, 150.0);
            engine.process_fill(fill).await.unwrap();
        }

        let today = Utc::now().date_naive();
        let metrics = engine.get_daily_metrics("MM-001", today).await.unwrap();

        assert_eq!(metrics.fill_count, 5);
        assert!(metrics.total_notional > 0.0);
    }

    #[tokio::test]
    async fn test_calculate_daily_rebates() {
        let engine = RebateEngine::new();
        let schedule = RebateSchedule::default();
        engine.register_schedule("MM-001", schedule).await;

        // Process fills
        let fill = create_test_fill("MM-001", 100000.0, 80.0);
        engine.process_fill(fill).await.unwrap();

        // Update quote time
        let today = Utc::now().date_naive();
        engine
            .update_quote_time("MM-001", today, 28800, 30000)
            .await; // 96%

        let summary = engine
            .calculate_daily_rebates("MM-001", today)
            .await
            .unwrap();

        assert!(summary.total_rebates > 0.0);
        assert!(summary.quote_time_pct > 95.0);
    }

    #[test]
    fn test_daily_metrics_calculations() {
        let metrics = DailyMetrics {
            quote_time_secs: 8640,
            session_time_secs: 9000,
            spread_sum: 750.0,
            spread_count: 5,
            ..Default::default()
        };

        assert!((metrics.quote_time_pct() - 96.0).abs() < 0.1);
        assert!((metrics.avg_spread() - 150.0).abs() < 0.1);
    }
}
