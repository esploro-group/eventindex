# Testing

Comprehensive testing guide for EventIndex.

## Test Types

| Type | Location | Purpose |
|------|----------|---------|
| Unit | Same file as code | Test individual functions |
| Integration | `crates/integration-tests/` | Test module interactions |
| Load | `crates/integration-tests/` | Performance testing |
| Property | `crates/eqc/` | Invariant verification |

## Running Tests

### All Tests

```bash
cargo test
```

### Specific Crate

```bash
cargo test -p market-engine
cargo test -p oracle
cargo test -p integration-tests
```

### Specific Test

```bash
cargo test test_order_matching
cargo test test_order_matching -- --exact
```

### With Output

```bash
cargo test -- --nocapture
```

### Ignored Tests

```bash
# Run ignored tests
cargo test -- --ignored

# Run all including ignored
cargo test -- --include-ignored
```

## Unit Tests

### Structure

```rust
// src/order_book.rs

pub struct OrderBook {
    bids: Vec<Order>,
    asks: Vec<Order>,
}

impl OrderBook {
    pub fn insert(&mut self, order: Order) -> OrderId {
        // ...
    }

    pub fn best_bid(&self) -> Option<Price> {
        self.bids.first().map(|o| o.price)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_order(side: Side, price: f64, qty: u64) -> Order {
        Order {
            id: OrderId::new(),
            side,
            price,
            quantity: qty,
            ..Default::default()
        }
    }

    #[test]
    fn test_empty_book_has_no_bids() {
        let book = OrderBook::new();
        assert!(book.best_bid().is_none());
    }

    #[test]
    fn test_insert_bid_updates_best() {
        let mut book = OrderBook::new();
        book.insert(create_test_order(Side::Buy, 0.50, 100));

        assert_eq!(book.best_bid(), Some(0.50));
    }

    #[test]
    fn test_best_bid_is_highest() {
        let mut book = OrderBook::new();
        book.insert(create_test_order(Side::Buy, 0.48, 100));
        book.insert(create_test_order(Side::Buy, 0.50, 100));
        book.insert(create_test_order(Side::Buy, 0.49, 100));

        assert_eq!(book.best_bid(), Some(0.50));
    }
}
```

### Async Tests

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use tokio;

    #[tokio::test]
    async fn test_async_operation() {
        let result = async_function().await;
        assert!(result.is_ok());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_concurrent_operations() {
        // Multi-threaded test
    }
}
```

### Test Utilities

```rust
// tests/common/mod.rs

pub fn setup_test_engine() -> MarketEngine {
    MarketEngine::new(TestConfig::default())
}

pub fn create_order_batch(count: usize) -> Vec<Order> {
    (0..count)
        .map(|i| Order {
            id: OrderId::new(),
            price: 0.50 + (i as f64 * 0.01),
            quantity: 100,
            ..Default::default()
        })
        .collect()
}

// Use in tests
#[cfg(test)]
mod tests {
    use crate::tests::common::*;

    #[test]
    fn test_with_setup() {
        let engine = setup_test_engine();
        // ...
    }
}
```

## Integration Tests

### Location

```
crates/integration-tests/
├── Cargo.toml
├── src/
│   ├── lib.rs
│   ├── fixtures.rs         # Test fixtures
│   ├── market_engine.rs    # Market engine tests
│   ├── oracle_dispute.rs   # Oracle tests
│   ├── liquidity_load.rs   # Load tests
│   └── mm_simulation.rs    # Market maker simulation
```

### Fixtures

```rust
// crates/integration-tests/src/fixtures.rs

pub struct TestFixture {
    pub engine: MarketEngine,
    pub oracle: Oracle,
    pub hedger_id: String,
}

impl TestFixture {
    pub async fn new() -> Self {
        let config = Config::test();
        let engine = MarketEngine::new(config.clone());
        let oracle = Oracle::new(config);

        Self {
            engine,
            oracle,
            hedger_id: "test-hedger".to_string(),
        }
    }

    pub async fn with_surface(&mut self, surface_id: &str) -> &mut Self {
        self.engine.create_surface(surface_id).await.unwrap();
        self
    }

    pub async fn with_orders(&mut self, orders: Vec<Order>) -> &mut Self {
        for order in orders {
            self.engine.submit_order(order).await.unwrap();
        }
        self
    }
}
```

### Test Cases

```rust
// crates/integration-tests/src/market_engine.rs

use crate::fixtures::TestFixture;

#[tokio::test]
async fn test_full_order_lifecycle() {
    let mut fixture = TestFixture::new().await;
    fixture.with_surface("test-surface").await;

    // Submit buy order
    let buy_order = Order::limit(Side::Buy, 0.50, 100);
    let buy_id = fixture.engine.submit_order(buy_order).await.unwrap();

    // Verify resting
    let status = fixture.engine.get_order_status(buy_id).await.unwrap();
    assert_eq!(status, OrderStatus::Open);

    // Submit matching sell
    let sell_order = Order::limit(Side::Sell, 0.50, 100);
    let _sell_id = fixture.engine.submit_order(sell_order).await.unwrap();

    // Verify trade
    let trades = fixture.engine.get_trades().await.unwrap();
    assert_eq!(trades.len(), 1);
    assert_eq!(trades[0].price, 0.50);
    assert_eq!(trades[0].quantity, 100);

    // Verify orders filled
    let status = fixture.engine.get_order_status(buy_id).await.unwrap();
    assert_eq!(status, OrderStatus::Filled);
}
```

## Load Tests

### Configuration

```rust
// crates/integration-tests/src/fixtures.rs

pub struct LoadTestConfig {
    pub duration_secs: u64,
    pub requests_per_second: usize,
    pub num_surfaces: usize,
    pub concurrent_makers: usize,
}

impl Default for LoadTestConfig {
    fn default() -> Self {
        Self {
            duration_secs: 10,
            requests_per_second: 1000,
            num_surfaces: 5,
            concurrent_makers: 10,
        }
    }
}
```

### Load Test Implementation

```rust
// crates/integration-tests/src/liquidity_load.rs

pub struct LoadTestRunner {
    config: LoadTestConfig,
    metrics: LoadTestMetrics,
}

impl LoadTestRunner {
    pub fn run(&mut self) -> LoadTestMetrics {
        let start = Instant::now();
        let mut latencies = Vec::new();

        while start.elapsed() < Duration::from_secs(self.config.duration_secs) {
            let request_start = Instant::now();

            // Execute request
            let result = self.process_request();

            let latency = request_start.elapsed();
            latencies.push(latency);

            if result.is_ok() {
                self.metrics.successful += 1;
            } else {
                self.metrics.failed += 1;
            }
        }

        self.calculate_percentiles(&latencies);
        self.metrics.clone()
    }
}

#[test]
fn test_load_baseline() {
    let config = LoadTestConfig::default();
    let mut runner = LoadTestRunner::new(config);

    let metrics = runner.run();

    assert!(metrics.requests_per_second > 10000.0);
    assert!(metrics.p99_latency_us < 1000);
    assert!(metrics.success_rate() > 0.99);
}
```

### Running Load Tests

```bash
# Run load tests
cargo test -p integration-tests -- --ignored --test-threads=1

# With specific duration
LOAD_TEST_DURATION=60 cargo test test_load_baseline
```

## Property-Based Testing

### Using proptest

```rust
use proptest::prelude::*;

proptest! {
    #[test]
    fn test_order_book_invariants(
        prices in prop::collection::vec(0.01f64..0.99, 1..100),
        quantities in prop::collection::vec(1u64..1000, 1..100)
    ) {
        let mut book = OrderBook::new();

        for (price, qty) in prices.iter().zip(quantities.iter()) {
            book.insert(Order::limit(Side::Buy, *price, *qty));
        }

        // Invariant: bids are sorted descending
        let bids = book.get_bids();
        for window in bids.windows(2) {
            prop_assert!(window[0].price >= window[1].price);
        }
    }
}
```

### State Machine Testing

```rust
// crates/eqc/src/state_machine.rs

#[derive(Debug, Clone)]
enum Action {
    SubmitOrder(Order),
    CancelOrder(OrderId),
    MatchOrders,
}

#[derive(Debug)]
struct OrderBookModel {
    orders: HashMap<OrderId, Order>,
    trades: Vec<Trade>,
}

impl OrderBookModel {
    fn apply(&mut self, action: Action) {
        match action {
            Action::SubmitOrder(order) => {
                self.orders.insert(order.id, order);
            }
            Action::CancelOrder(id) => {
                self.orders.remove(&id);
            }
            Action::MatchOrders => {
                // Model matching logic
            }
        }
    }
}

proptest! {
    #[test]
    fn test_model_matches_implementation(
        actions in prop::collection::vec(any::<Action>(), 1..50)
    ) {
        let mut model = OrderBookModel::new();
        let mut impl_book = OrderBook::new();

        for action in actions {
            model.apply(action.clone());
            impl_book.apply(action);

            // Model and implementation should match
            prop_assert_eq!(
                model.orders.len(),
                impl_book.order_count()
            );
        }
    }
}
```

## Mocking

### Using mockall

```rust
use mockall::*;
use mockall::predicate::*;

#[automock]
trait DataSource {
    fn get_price(&self, surface_id: &str) -> Result<f64>;
}

#[test]
fn test_with_mock_source() {
    let mut mock = MockDataSource::new();

    mock.expect_get_price()
        .with(eq("test-surface"))
        .times(1)
        .returning(|_| Ok(0.50));

    let result = mock.get_price("test-surface");
    assert_eq!(result.unwrap(), 0.50);
}
```

## Test Coverage

### Generate Report

```bash
# Install tarpaulin
cargo install cargo-tarpaulin

# Generate HTML report
cargo tarpaulin --out Html --output-dir coverage

# Generate LCOV for CI
cargo tarpaulin --out Lcov --output-dir coverage
```

### Coverage Thresholds

```yaml
# .github/workflows/ci.yml
- name: Check coverage
  run: |
    cargo tarpaulin --out Xml
    coverage=$(cargo tarpaulin --out Json | jq '.coverage_percentage')
    if (( $(echo "$coverage < 80" | bc -l) )); then
      echo "Coverage $coverage% is below 80%"
      exit 1
    fi
```

## CI Integration

### GitHub Actions

```yaml
# .github/workflows/test.yml
name: Tests

on: [push, pull_request]

jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4

      - name: Install Rust
        uses: dtolnay/rust-action@stable

      - name: Run tests
        run: cargo test --all-features

      - name: Run clippy
        run: cargo clippy -- -D warnings

      - name: Check formatting
        run: cargo fmt -- --check
```

## Best Practices

1. **Test behavior, not implementation** - Focus on what, not how
2. **One assertion per test** - When practical
3. **Descriptive test names** - `test_order_rejected_when_price_invalid`
4. **Use fixtures** - Reduce setup duplication
5. **Test edge cases** - Empty inputs, boundaries, errors
6. **Keep tests fast** - Use mocks for slow dependencies
7. **Run tests before commit** - `cargo test` should pass locally
