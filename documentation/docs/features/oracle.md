# Oracle System

The `oracle` crate resolves the outcome of an event-risk surface from signed
data feeds and runs a three-stage dispute process over the result. Every feed
and every resolution carries an Ed25519 signature.

!!! note "Current status"
    The oracle is a library. It does not fetch data from external sources
    itself: callers build `OracleFeed`s and submit them, and a feed is only
    accepted if it is signed by a registered publisher key. There are no REST
    endpoints for resolutions or disputes, and settlement of positions is not
    implemented.

## Resolution flow

```mermaid
graph LR
    F[Signed feeds] --> A[FeedAggregator::aggregate]
    A -->|has_consensus| R[Automated resolution<br/>signed, dispute window opens]
    R -->|no dispute before expiry| FIN[Finalized]
    R -->|file_dispute + escalate| P[Panel resolution]
    P -->|no dispute before expiry| FIN
    P -->|file_dispute + escalate| ARB[Arbitrator resolution]
    ARB --> FIN
```

## Feeds

An `OracleFeed` carries a `surface_id`, a JSON `value`, a `confidence`
(0.0–1.0), a timestamp, optional metadata, and the Ed25519 `signature` and
`signer_key`. Build one with `FeedBuilder`:

```rust
use oracle::{FeedBuilder, FeedSource, OracleSigner, ResolutionValue};

let signer = OracleSigner::new();
let feed = FeedBuilder::new(
        "FDA-APPROVAL-XYZ",
        FeedSource::GovAPI { endpoint: "https://example.gov/decisions".into(), agency: "FDA".into() },
    )
    .resolution(ResolutionValue::Boolean(true))
    .confidence(0.95)
    .build_with_signer(signer.as_signer());
```

`FeedSource` variants and their base reliability (`FeedSource::base_reliability`):

| Variant | Base reliability |
|---------|------------------|
| `FirstParty { adjudicator_id, adjudicator_name }` | 0.95 |
| `GovAPI { endpoint, agency }` | 0.90 |
| `Newswire { provider, article_id, url }` | 0.75 |
| `AutomatedFeed { provider, feed_type }` | 0.70 |
| `Aggregated { source_count, source_ids }` | 0.7 + 0.05 per source, capped at 0.95 |

A feed's effective confidence is `base_reliability × confidence`.
`ResolutionValue` covers `Boolean`, `Numeric`, `Categorical`, `Range { lower, upper }`,
`Void { reason }` and `Pending`.

Signature helpers: `verify_feed_signature`, `verify_feed` (optionally against
a list of allowed keys), `verify_signature`, and `SignerRegistry` for
per-source and global trusted keys. `verify_feed_signature` and
`verify_feed(feed, None)` only check that the signature matches the key
carried in the feed. That proves the feed was not altered, not who sent it:
anyone can generate a key pair. Use `PublisherRegistry::verify` to decide
whether a feed is trusted.

## Publisher keys

A feed counts only if it is signed by a public key registered for its source.
`OracleConfig::publishers` is a `PublisherRegistry` that maps a source id
(`FeedSource::primary_id()`: the provider, agency or adjudicator id) to its
allowed Ed25519 public keys, each with a `PublisherRole`:

| Role | May sign |
|------|----------|
| `Standard` | Feeds for that source id; they are aggregated with the others |
| `FirstPartyAdjudicator` | Also `FeedSource::FirstParty` feeds, which settle a surface on their own (`FirstPartyOverride`) |

`Oracle::submit_feed` calls `PublisherRegistry::verify` before a feed is
stored or aggregated, and returns an error wrapping a `FeedRejection` when:

| Reason (`FeedRejection::reason`) | Cause |
|---|---|
| `unsigned` | No signature or no signer key |
| `malformed_signature` | Signature or key has the wrong length |
| `unknown_source` | No keys are registered for the source id |
| `key_not_registered` | The signer key is not registered for this source (including a key registered for a different source) |
| `first_party_not_authorized` | A `FirstParty` feed signed by a key without the `FirstPartyAdjudicator` role |
| `invalid_signature` | The signature does not match the feed's contents |
| `invalid_feed` | Timestamp in the future or confidence outside 0.0–1.0 |

The registry is empty by default, so an oracle with no configured keys
rejects every feed. `Oracle::rejections()` returns the total number of
rejected feeds, counts by reason and the last 100 rejections, and the
module's health message includes the rejected count.
`FeedAggregator::add_feed` takes a `VerifiedFeed`, which only
`PublisherRegistry::verify` can create, so feeds cannot be added around the
check.

Register keys in code:

```rust
use oracle::{Oracle, OracleConfig, PublisherRegistry, PublisherRole};

let mut publishers = PublisherRegistry::new();
publishers.register_hex("FDA", "<64 hex chars>", PublisherRole::Standard)?;
publishers.register_hex("eventindex-adjudicator", "<64 hex chars>", PublisherRole::FirstPartyAdjudicator)?;
let mut oracle = Oracle::with_config(OracleConfig { publishers, ..Default::default() });
```

or in `eventindex.toml`, where the table key is the source id:

```toml
[modules.oracle.feed_sources.FDA]
source_type = "http"
refresh_interval_secs = 300
reliability_weight = 0.9
publisher_keys = ["<hex-encoded Ed25519 public key>"]

[modules.oracle.feed_sources.eventindex-adjudicator]
source_type = "manual"
refresh_interval_secs = 0
reliability_weight = 1.0
publisher_keys = ["<hex-encoded Ed25519 public key>"]
first_party_adjudicator = true
```

`OracleSigner::public_key_hex()` gives the hex form of a signer's public key.

## Aggregation

`FeedAggregator::aggregate(surface_id)` returns an `AggregationResult`
(`consensus_value`, `consensus_confidence`, `agreeing_sources`,
`dissenting_sources`, `has_consensus`, `aggregation_method`, ...):

1. Feeds below `min_confidence` or older than `max_feed_age_seconds` are dropped.
2. If a first-party feed signed by a registered first-party adjudicator key is
   present, its value wins (`FirstPartyOverride`).
3. A single remaining feed is used as is (`SingleSource`); consensus requires
   at least `min_sources` feeds.
4. Numeric values are combined by weighted average (`WeightedAverage`); a
   source agrees if it is within 5% of the average.
5. Anything else is decided by weighted majority vote (`MajorityVote`).

Each feed's weight is its effective confidence times its source's
historical reliability (`ReliabilityScore::reliability_ratio`), with first-party
feeds multiplied by `first_party_weight`. Consensus requires the agreeing
share to reach `consensus_threshold`.

`AggregatorConfig` defaults:

| Field | Default |
|-------|---------|
| `min_sources` | 2 |
| `min_confidence` | 0.5 |
| `max_feed_age_seconds` | 3600 |
| `consensus_threshold` | 0.66 |
| `first_party_weight` | 1.5 |

## Disputes

`DisputeProcess` (one per surface, usually created through `DisputeManager`)
moves through three `DisputeStage`s: `Automated` → `Panel` → `Arbitrator`.

| Call | Effect |
|------|--------|
| `submit_automated_resolution(&aggregation, &signer)` | Requires `has_consensus`; records a signed `ResolutionResult` and opens the automated dispute window |
| `file_dispute(actor, reason)` | Allowed only while a resolution is open and its window has not expired |
| `escalate()` | Moves a disputed process to the next stage |
| `submit_panel_resolution(value, panel_id, &signer, reasoning, &votes)` | Requires panel quorum (`PanelVotes::has_quorum`); opens the panel dispute window |
| `submit_arbitrator_resolution(value, arbitrator_id, &signer, reasoning)` | Final and binding |
| `check_expiry()` | Finalizes a resolution whose window expired without a dispute |
| `withdraw(actor)` | Withdraws a filed dispute |

`DisputeWindows` defaults: 24 hours after the automated resolution, 48 hours
after the panel resolution; the arbitrator decision has no window. Panel votes
(`PanelVote`, `VoteChoice::{For, Against, Abstain}`) are individually signed.
Every step is recorded as a `DisputeEvent` on the process.

`ResolutionResult::verify()` checks the resolver's signature.

## Storage

`OracleStorage` persists feeds, resolutions, disputes and source scores in
Sled (`OracleStorageConfig` defaults: `./data/oracle`, 100 feeds kept per
surface). `Oracle` wraps a `FeedAggregator` and optional storage behind
`submit_feed`, `aggregate`, `store_resolution`, `get_resolution` and
`is_resolved`.

## Configuration

`eventindex.toml` has a `[modules.oracle]` section (`aggregation_window_secs`,
`min_confidence_threshold`, `dispute_window_hours`, `feed_sources`). The
orchestrator reads the publisher keys under `feed_sources` (see
[Publisher keys](#publisher-keys)); the other keys are not read yet and the
module uses its built-in defaults for them. See
[Configuration](../getting-started/configuration.md).

## Tests

`crates/integration-tests/src/oracle_dispute.rs` exercises the full
feed → aggregation → dispute → escalation flow with deterministic fixtures.
