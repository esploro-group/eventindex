//! Oracle performance benchmarks
//!
//! Benchmarks for:
//! - Feed aggregation
//! - Signature verification
//! - Dispute process operations

use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use oracle::aggregator::{AggregatorConfig, FeedAggregator};
use oracle::dispute::{DisputeProcess, DisputeWindows};
use oracle::feeds::{FeedBuilder, FeedSource};
use oracle::publishers::{PublisherRegistry, PublisherRole, VerifiedFeed};
use oracle::signing::OracleSigner;

fn create_test_feed(surface_id: &str, i: usize, signer: &OracleSigner) -> VerifiedFeed {
    let feed = FeedBuilder::new(
        surface_id,
        FeedSource::Newswire {
            provider: format!("provider-{}", i),
            article_id: Some(format!("article-{}", i)),
            url: None,
        },
    )
    .value(serde_json::json!(i.is_multiple_of(2)))
    .confidence(0.8 + (i % 20) as f64 * 0.01)
    .build_with_signer(|data| signer.sign(data));

    let mut registry = PublisherRegistry::new();
    registry
        .register(
            feed.source.primary_id(),
            signer.public_key(),
            PublisherRole::Standard,
        )
        .unwrap();
    registry.verify(feed).expect("registered publisher")
}

fn bench_feed_aggregation(c: &mut Criterion) {
    let mut group = c.benchmark_group("feed_aggregation");
    let signer = OracleSigner::new();

    for num_feeds in [3, 10, 50].iter() {
        group.throughput(Throughput::Elements(1));

        group.bench_with_input(
            BenchmarkId::new("aggregate", num_feeds),
            num_feeds,
            |b, &num_feeds| {
                let mut aggregator = FeedAggregator::new(AggregatorConfig::default());

                for i in 0..num_feeds {
                    let feed = create_test_feed("SURFACE-1", i, &signer);
                    aggregator.add_feed(feed);
                }

                b.iter(|| black_box(aggregator.aggregate("SURFACE-1")));
            },
        );
    }

    group.finish();
}

fn bench_signature_creation(c: &mut Criterion) {
    let mut group = c.benchmark_group("signature_creation");
    group.throughput(Throughput::Elements(1));

    let signer = OracleSigner::new();
    let data = b"test data for signing that represents a typical feed payload";

    group.bench_function("sign_data", |b| {
        b.iter(|| black_box(signer.sign(data)));
    });

    group.finish();
}

fn bench_signature_verification(c: &mut Criterion) {
    let mut group = c.benchmark_group("signature_verification");
    group.throughput(Throughput::Elements(1));

    let signer = OracleSigner::new();
    let data = b"test data for signing that represents a typical feed payload";
    let (signature, public_key) = signer.sign(data);

    group.bench_function("verify_signature", |b| {
        b.iter(|| {
            black_box(oracle::signing::verify_signature(
                data,
                &signature,
                &public_key,
            ))
        });
    });

    group.finish();
}

fn bench_dispute_creation(c: &mut Criterion) {
    let mut group = c.benchmark_group("dispute_creation");
    group.throughput(Throughput::Elements(1));

    group.bench_function("create_dispute", |b| {
        let mut i = 0;
        b.iter(|| {
            i += 1;
            black_box(DisputeProcess::new(
                format!("SURFACE-{}", i),
                DisputeWindows::default(),
            ))
        });
    });

    group.finish();
}

fn bench_automated_resolution(c: &mut Criterion) {
    let mut group = c.benchmark_group("automated_resolution");
    group.throughput(Throughput::Elements(1));

    let signer = OracleSigner::new();

    group.bench_function("submit_resolution", |b| {
        b.iter_batched(
            || {
                let mut aggregator = FeedAggregator::new(AggregatorConfig {
                    min_sources: 1,
                    ..Default::default()
                });
                let feed = create_test_feed("SURFACE-1", 0, &signer);
                aggregator.add_feed(feed);
                let result = aggregator.aggregate("SURFACE-1");

                let process =
                    DisputeProcess::new("SURFACE-1".to_string(), DisputeWindows::default());
                (process, result)
            },
            |(mut process, result)| {
                black_box(process.submit_automated_resolution(&result, &signer))
            },
            criterion::BatchSize::SmallInput,
        );
    });

    group.finish();
}

fn bench_feed_builder(c: &mut Criterion) {
    let mut group = c.benchmark_group("feed_builder");
    group.throughput(Throughput::Elements(1));

    let signer = OracleSigner::new();

    group.bench_function("build_feed", |b| {
        b.iter(|| {
            black_box(
                FeedBuilder::new(
                    "SURFACE-1",
                    FeedSource::Newswire {
                        provider: "test".to_string(),
                        article_id: None,
                        url: None,
                    },
                )
                .value(serde_json::json!(true))
                .confidence(0.9)
                .build_with_signer(|data| signer.sign(data)),
            )
        });
    });

    group.finish();
}

fn bench_reliability_update(c: &mut Criterion) {
    let mut group = c.benchmark_group("reliability_update");
    let signer = OracleSigner::new();

    for num_feeds in [10, 50, 100].iter() {
        group.throughput(Throughput::Elements(1));

        group.bench_with_input(
            BenchmarkId::new("update_reliability", num_feeds),
            num_feeds,
            |b, &num_feeds| {
                let mut aggregator = FeedAggregator::new(AggregatorConfig::default());

                for i in 0..num_feeds {
                    let feed = create_test_feed("SURFACE-1", i, &signer);
                    aggregator.add_feed(feed);
                }

                b.iter(|| {
                    aggregator.update_source_reliability("SURFACE-1", &serde_json::json!(true));
                    black_box(())
                });
            },
        );
    }

    group.finish();
}

criterion_group!(
    benches,
    bench_feed_aggregation,
    bench_signature_creation,
    bench_signature_verification,
    bench_dispute_creation,
    bench_automated_resolution,
    bench_feed_builder,
    bench_reliability_update,
);

criterion_main!(benches);
