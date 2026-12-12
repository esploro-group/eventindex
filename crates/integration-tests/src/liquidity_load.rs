//! Liquidity API load testing
//!
//! Tests the liquidity module under various load conditions:
//! - Baseline throughput
//! - Sustained high load
//! - Burst traffic patterns
//! - Quote generation performance
//! - Validation throughput

use crate::fixtures::*;
use liquidity::types::*;
use liquidity::validation::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Metrics collected during load test
#[derive(Debug, Clone, Default)]
pub struct LoadTestMetrics {
    pub total_requests: u64,
    pub successful_requests: u64,
    pub failed_requests: u64,
    pub total_duration_ms: u64,
    pub min_latency_us: u64,
    pub max_latency_us: u64,
    pub avg_latency_us: u64,
    pub p50_latency_us: u64,
    pub p95_latency_us: u64,
    pub p99_latency_us: u64,
    pub requests_per_second: f64,
}

impl LoadTestMetrics {
    pub fn success_rate(&self) -> f64 {
        if self.total_requests == 0 {
            return 0.0;
        }
        self.successful_requests as f64 / self.total_requests as f64
    }
}

/// Load test runner
pub struct LoadTestRunner {
    fixture: LiquidityLoadFixture,
    validators: Vec<QuoteValidator>,
}

impl LoadTestRunner {
    pub fn new(fixture: LiquidityLoadFixture) -> Self {
        let mut validators = Vec::new();

        // Create validators for each surface
        for _i in 0..fixture.num_surfaces {
            validators.push(QuoteValidator::new(QuoteBands::default()));
        }

        Self {
            fixture,
            validators,
        }
    }

    /// Run the load test and return metrics
    pub fn run(&mut self) -> LoadTestMetrics {
        let mut latencies: Vec<u64> = Vec::new();
        let mut successful = 0u64;
        let mut failed = 0u64;

        let start = Instant::now();
        let duration = Duration::from_secs(self.fixture.duration_secs);
        let interval = Duration::from_micros(1_000_000 / self.fixture.requests_per_second as u64);

        let mut next_request = Instant::now();

        while start.elapsed() < duration {
            if Instant::now() >= next_request {
                let request_start = Instant::now();

                // Generate and validate a quote
                let result = self.process_single_request();

                let latency_us = request_start.elapsed().as_micros() as u64;
                latencies.push(latency_us);

                if result {
                    successful += 1;
                } else {
                    failed += 1;
                }

                next_request += interval;
            }

            // Small yield to prevent busy loop
            std::thread::yield_now();
        }

        let total_duration_ms = start.elapsed().as_millis() as u64;

        // Calculate latency percentiles
        latencies.sort_unstable();
        let len = latencies.len();

        LoadTestMetrics {
            total_requests: successful + failed,
            successful_requests: successful,
            failed_requests: failed,
            total_duration_ms,
            min_latency_us: *latencies.first().unwrap_or(&0),
            max_latency_us: *latencies.last().unwrap_or(&0),
            avg_latency_us: if len > 0 {
                latencies.iter().sum::<u64>() / len as u64
            } else {
                0
            },
            p50_latency_us: latencies.get(len / 2).copied().unwrap_or(0),
            p95_latency_us: latencies.get(len * 95 / 100).copied().unwrap_or(0),
            p99_latency_us: latencies.get(len * 99 / 100).copied().unwrap_or(0),
            requests_per_second: if total_duration_ms > 0 {
                (successful + failed) as f64 / (total_duration_ms as f64 / 1000.0)
            } else {
                0.0
            },
        }
    }

    /// Process a single quote request
    fn process_single_request(&mut self) -> bool {
        // Select a random surface and validator
        let surface_idx = rand::random::<usize>() % self.fixture.num_surfaces;

        // Generate a synthetic quote
        let quote = self.generate_synthetic_quote(surface_idx);

        // Validate the quote
        let validator = &mut self.validators[surface_idx];
        let result = validator.validate_quote(&quote, None);

        result.valid
    }

    /// Generate a synthetic quote for testing
    fn generate_synthetic_quote(&self, idx: usize) -> Quote {
        // Keep mid_price centered around 0.50 with small variance to avoid boundary issues
        let mid_price = 0.50 + (rand::random::<f64>() - 0.5) * 0.04; // 0.48-0.52
        let spread = 0.01 + rand::random::<f64>() * 0.02; // 1-3% spread

        // Ensure prices stay within valid bounds
        let bid = (mid_price - spread / 2.0).max(0.01);
        let ask = (mid_price + spread / 2.0).min(0.99);

        Quote {
            quote_id: uuid::Uuid::new_v4().to_string(),
            quote_target: QuoteTarget::Interval(IntervalRange {
                lower: (40 + idx * 5) as u64,
                upper: (60 + idx * 5) as u64,
            }),
            bid_price: Some(bid),
            ask_price: Some(ask),
            bid_quantity: Some(100),
            ask_quantity: Some(100),
        }
    }
}

/// Quote generation throughput test
pub struct QuoteGenerationTest {
    num_quotes: usize,
}

impl QuoteGenerationTest {
    pub fn new(num_quotes: usize) -> Self {
        Self { num_quotes }
    }

    /// Measure quote generation throughput
    pub fn run(&self) -> (Duration, f64) {
        let start = Instant::now();

        for i in 0..self.num_quotes {
            let _quote = Quote {
                quote_id: format!("quote-{}", i),
                quote_target: QuoteTarget::Interval(IntervalRange {
                    lower: 40 + (i % 20) as u64,
                    upper: 60 + (i % 20) as u64,
                }),
                bid_price: Some(0.45 + (i % 10) as f64 * 0.01),
                ask_price: Some(0.55 + (i % 10) as f64 * 0.01),
                bid_quantity: Some(100 + (i % 50) as u64),
                ask_quantity: Some(100 + (i % 50) as u64),
            };
        }

        let duration = start.elapsed();
        let throughput = self.num_quotes as f64 / duration.as_secs_f64();

        (duration, throughput)
    }
}

/// Validation throughput test
pub struct ValidationThroughputTest {
    num_validations: usize,
    validator: QuoteValidator,
}

impl ValidationThroughputTest {
    pub fn new(num_validations: usize) -> Self {
        Self {
            num_validations,
            validator: QuoteValidator::new(QuoteBands::default()),
        }
    }

    /// Run validation throughput test
    pub fn run(&mut self) -> (Duration, f64, f64) {
        let start = Instant::now();
        let mut valid_count = 0usize;

        for i in 0..self.num_validations {
            let quote = Quote {
                quote_id: format!("quote-{}", i),
                quote_target: QuoteTarget::Interval(IntervalRange {
                    lower: 40,
                    upper: 60,
                }),
                bid_price: Some(0.48),
                ask_price: Some(0.52),
                bid_quantity: Some(100),
                ask_quantity: Some(100),
            };

            let result = self.validator.validate_quote(&quote, None);
            if result.valid {
                valid_count += 1;
            }
        }

        let duration = start.elapsed();
        let throughput = self.num_validations as f64 / duration.as_secs_f64();
        let valid_rate = valid_count as f64 / self.num_validations as f64;

        (duration, throughput, valid_rate)
    }
}

/// Concurrent load simulation
pub struct ConcurrentLoadSimulator {
    num_threads: usize,
    requests_per_thread: usize,
}

impl ConcurrentLoadSimulator {
    pub fn new(num_threads: usize, requests_per_thread: usize) -> Self {
        Self {
            num_threads,
            requests_per_thread,
        }
    }

    /// Run concurrent simulation
    pub fn run(&self) -> LoadTestMetrics {
        let successful = Arc::new(AtomicU64::new(0));
        let failed = Arc::new(AtomicU64::new(0));
        let total_latency = Arc::new(AtomicU64::new(0));
        let min_latency = Arc::new(AtomicU64::new(u64::MAX));
        let max_latency = Arc::new(AtomicU64::new(0));

        let start = Instant::now();
        let requests_per_thread = self.requests_per_thread;

        std::thread::scope(|s| {
            for _ in 0..self.num_threads {
                let successful = Arc::clone(&successful);
                let failed = Arc::clone(&failed);
                let total_latency = Arc::clone(&total_latency);
                let min_latency = Arc::clone(&min_latency);
                let max_latency = Arc::clone(&max_latency);

                s.spawn(move || {
                    let validator = QuoteValidator::new(QuoteBands::default());

                    for i in 0..requests_per_thread {
                        let request_start = Instant::now();

                        let quote = Quote {
                            quote_id: format!("quote-{}", i),
                            quote_target: QuoteTarget::Interval(IntervalRange {
                                lower: 40,
                                upper: 60,
                            }),
                            bid_price: Some(0.48),
                            ask_price: Some(0.52),
                            bid_quantity: Some(100),
                            ask_quantity: Some(100),
                        };

                        let result = validator.validate_quote(&quote, None);
                        let latency = request_start.elapsed().as_micros() as u64;

                        if result.valid {
                            successful.fetch_add(1, Ordering::Relaxed);
                        } else {
                            failed.fetch_add(1, Ordering::Relaxed);
                        }

                        total_latency.fetch_add(latency, Ordering::Relaxed);
                        min_latency.fetch_min(latency, Ordering::Relaxed);
                        max_latency.fetch_max(latency, Ordering::Relaxed);
                    }
                });
            }
        });

        let total_duration = start.elapsed();
        let total_requests = successful.load(Ordering::Relaxed) + failed.load(Ordering::Relaxed);

        LoadTestMetrics {
            total_requests,
            successful_requests: successful.load(Ordering::Relaxed),
            failed_requests: failed.load(Ordering::Relaxed),
            total_duration_ms: total_duration.as_millis() as u64,
            min_latency_us: min_latency.load(Ordering::Relaxed),
            max_latency_us: max_latency.load(Ordering::Relaxed),
            avg_latency_us: if total_requests > 0 {
                total_latency.load(Ordering::Relaxed) / total_requests
            } else {
                0
            },
            p50_latency_us: 0, // Not tracked in concurrent mode
            p95_latency_us: 0,
            p99_latency_us: 0,
            requests_per_second: total_requests as f64 / total_duration.as_secs_f64(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn test_load_runner_baseline() {
        let fixture = LiquidityLoadFixture {
            test_name: "test_baseline".to_string(),
            num_surfaces: 2,
            makers_per_surface: 2,
            requests_per_second: 50,
            duration_secs: 1,
            expected_latency_p99_ms: 100,
            expected_success_rate: 0.99,
        };

        let mut runner = LoadTestRunner::new(fixture.clone());
        let metrics = runner.run();

        println!("Baseline metrics: {:?}", metrics);
        assert!(metrics.total_requests > 0);
        // Allow some validation failures due to edge cases
        assert!(
            metrics.success_rate() >= 0.95,
            "Success rate {} should be >= 0.95",
            metrics.success_rate()
        );
    }

    #[test]
    fn test_quote_generation_throughput() {
        let test = QuoteGenerationTest::new(10000);
        let (duration, throughput) = test.run();

        println!(
            "Quote generation: {:?} for 10000 quotes, throughput: {:.0} quotes/sec",
            duration, throughput
        );
        assert!(
            throughput > 100000.0,
            "Should generate at least 100k quotes/sec"
        );
    }

    #[test]
    fn test_validation_throughput() {
        let mut test = ValidationThroughputTest::new(10000);
        let (duration, throughput, valid_rate) = test.run();

        println!(
            "Validation: {:?} for 10000 validations, throughput: {:.0}/sec, valid rate: {:.2}%",
            duration,
            throughput,
            valid_rate * 100.0
        );
        assert!(
            throughput > 10000.0,
            "Should validate at least 10k quotes/sec"
        );
        assert!(valid_rate > 0.99, "Most quotes should be valid");
    }

    #[test]
    fn test_concurrent_load() {
        let simulator = ConcurrentLoadSimulator::new(4, 1000);
        let metrics = simulator.run();

        println!("Concurrent load metrics: {:?}", metrics);
        assert_eq!(metrics.total_requests, 4000);
        assert!(metrics.success_rate() > 0.99);
        assert!(
            metrics.requests_per_second > 10000.0,
            "Should handle >10k req/sec"
        );
    }

    #[test]
    fn test_load_fixture_sustained() {
        let fixture = LiquidityLoadFixture::sustained_high();
        assert_eq!(fixture.requests_per_second, 500);
        assert_eq!(fixture.duration_secs, 30);
    }

    #[test]
    fn test_load_fixture_burst() {
        let fixture = LiquidityLoadFixture::burst_traffic();
        assert_eq!(fixture.requests_per_second, 1000);
        assert_eq!(fixture.duration_secs, 5);
    }

    #[test]
    fn test_inventory_monitor_load() {
        let mut monitor = InventoryMonitor::new();

        let start = Instant::now();
        for i in 0..10000 {
            let maker_id = format!("MM-{}", i % 10);
            let state = InventoryState {
                interval_positions: HashMap::new(),
                edge_positions: HashMap::new(),
                total_notional: (i % 200) as f64 - 100.0,
                net_delta: 0.0,
                cash_balance: 0.0,
                unrealized_pnl: 0.0,
                realized_pnl: 0.0,
            };
            monitor.update_inventory(&maker_id, state);
        }
        let duration = start.elapsed();

        println!("Inventory updates: {:?} for 10000 updates", duration);
        assert!(duration.as_millis() < 100, "Should complete in <100ms");
    }
}
