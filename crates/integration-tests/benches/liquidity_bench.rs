//! Liquidity API performance benchmarks
//!
//! Benchmarks for:
//! - Quote generation throughput
//! - Quote validation throughput
//! - Inventory updates

use criterion::{black_box, criterion_group, criterion_main, Criterion, BenchmarkId, Throughput};
use liquidity::types::*;
use liquidity::validation::*;
use std::collections::HashMap;

fn create_test_quote(i: usize) -> Quote {
    Quote {
        quote_id: format!("quote-{}", i),
        quote_target: QuoteTarget::Interval(IntervalRange {
            lower: 40,
            upper: 60,
        }),
        bid_price: Some(0.48),
        ask_price: Some(0.52),
        bid_quantity: Some(100),
        ask_quantity: Some(100),
    }
}

fn bench_quote_creation(c: &mut Criterion) {
    let mut group = c.benchmark_group("quote_creation");
    group.throughput(Throughput::Elements(1));

    group.bench_function("single_quote", |b| {
        let mut i = 0usize;
        b.iter(|| {
            i += 1;
            black_box(create_test_quote(i))
        });
    });

    group.finish();
}

fn bench_quote_validation(c: &mut Criterion) {
    let mut group = c.benchmark_group("quote_validation");
    group.throughput(Throughput::Elements(1));

    let mut validator = QuoteValidator::new(QuoteBands::default());

    group.bench_function("validate_valid_quote", |b| {
        let quote = create_test_quote(0);
        b.iter(|| {
            black_box(validator.validate_quote(&quote, None))
        });
    });

    // Quote with validation warnings
    group.bench_function("validate_wide_spread", |b| {
        let quote = Quote {
            quote_id: "wide-spread".to_string(),
            quote_target: QuoteTarget::Interval(IntervalRange {
                lower: 40,
                upper: 60,
            }),
            bid_price: Some(0.40),
            ask_price: Some(0.60), // 50% spread
            bid_quantity: Some(100),
            ask_quantity: Some(100),
        };
        b.iter(|| {
            black_box(validator.validate_quote(&quote, None))
        });
    });

    group.finish();
}

fn bench_inventory_monitor(c: &mut Criterion) {
    let mut group = c.benchmark_group("inventory_monitor");

    for size in [10, 100, 1000].iter() {
        group.throughput(Throughput::Elements(*size as u64));

        group.bench_with_input(
            BenchmarkId::new("update_inventory", size),
            size,
            |b, &size| {
                let mut monitor = InventoryMonitor::new();
                b.iter(|| {
                    for i in 0..size {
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
                });
            },
        );
    }

    group.finish();
}

fn bench_validation_batch(c: &mut Criterion) {
    let mut group = c.benchmark_group("validation_batch");

    for batch_size in [10, 100, 1000].iter() {
        group.throughput(Throughput::Elements(*batch_size as u64));

        let quotes: Vec<_> = (0..*batch_size).map(|i| create_test_quote(i)).collect();

        group.bench_with_input(
            BenchmarkId::new("validate_batch", batch_size),
            &quotes,
            |b, quotes| {
                let mut validator = QuoteValidator::new(QuoteBands::default());
                b.iter(|| {
                    for quote in quotes {
                        black_box(validator.validate_quote(quote, None));
                    }
                });
            },
        );
    }

    group.finish();
}

criterion_group!(
    benches,
    bench_quote_creation,
    bench_quote_validation,
    bench_inventory_monitor,
    bench_validation_batch,
);

criterion_main!(benches);
