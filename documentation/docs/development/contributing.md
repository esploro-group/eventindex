# Contributing

Thank you for your interest in contributing to EventIndex!

## Getting Started

### Prerequisites

- Rust 1.88 or later
- Git
- Docker (for integration tests)

### Setup

```bash
# Clone the repository
git clone https://github.com/esploro-group/eventindex.git
cd eventindex

# Install Rust (if needed)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Install development tools
rustup component add rustfmt clippy

# Build the project
cargo build

# Run tests
cargo test
```

## Development Workflow

### Branch Strategy

```
main          # Production-ready code
├── develop   # Integration branch
│   ├── feature/xxx   # New features
│   ├── fix/xxx       # Bug fixes
│   └── refactor/xxx  # Code improvements
```

### Creating a Branch

```bash
# Update develop
git checkout develop
git pull origin develop

# Create feature branch
git checkout -b feature/my-feature
```

### Making Changes

1. **Write code** following the style guide
2. **Add tests** for new functionality
3. **Run tests** locally
4. **Update documentation** if needed

### Commit Messages

Follow conventional commits:

```
type(scope): description

[optional body]

[optional footer]
```

Types:
- `feat`: New feature
- `fix`: Bug fix
- `docs`: Documentation
- `refactor`: Code refactoring
- `test`: Adding tests
- `chore`: Maintenance

Examples:
```
feat(market-engine): add FOK order type

Implements Fill-or-Kill order semantics where orders must be
completely filled or rejected entirely.

Closes #123
```

```
fix(oracle): prevent duplicate resolution proposals

The oracle was allowing multiple resolutions for the same
surface. Added uniqueness check before proposal.
```

### Pull Requests

1. Push your branch:
   ```bash
   git push origin feature/my-feature
   ```

2. Open PR against `develop` branch

3. Fill out the PR template:
   ```markdown
   ## Summary
   Brief description of changes

   ## Changes
   - List of specific changes

   ## Testing
   - How was this tested?

   ## Checklist
   - [ ] Tests pass
   - [ ] Documentation updated
   - [ ] No new warnings
   ```

4. Request review from maintainers

5. Address feedback

6. Merge after approval

## Code Style

### Rust Style

We use `rustfmt` for formatting:

```bash
# Format all code
cargo fmt

# Check formatting
cargo fmt -- --check
```

Configuration (`.rustfmt.toml`):
```toml
edition = "2021"
max_width = 100
use_small_heuristics = "Default"
```

### Linting

We use `clippy` for linting:

```bash
# Run clippy
cargo clippy --all-targets --all-features -- -D warnings

# Common fixes
cargo clippy --fix
```

### Code Guidelines

**Naming Conventions**

```rust
// Modules: snake_case
mod market_engine;

// Types: PascalCase
struct OrderBook;
enum OrderType;
trait Module;

// Functions/methods: snake_case
fn submit_order();
impl OrderBook {
    fn best_bid(&self) -> Option<Price>;
}

// Constants: SCREAMING_SNAKE_CASE
const MAX_ORDER_SIZE: u64 = 1_000_000;

// Variables: snake_case
let order_id = OrderId::new();
```

**Error Handling**

```rust
// Use Result for fallible operations
fn process_order(order: Order) -> Result<TradeId, OrderError> {
    // ...
}

// Use anyhow for application errors
use anyhow::{Context, Result};

fn load_config(path: &Path) -> Result<Config> {
    let content = std::fs::read_to_string(path)
        .context("Failed to read config file")?;
    // ...
}

// Use thiserror for library errors
use thiserror::Error;

#[derive(Error, Debug)]
pub enum OrderError {
    #[error("Invalid price: {0}")]
    InvalidPrice(f64),
    #[error("Insufficient margin")]
    InsufficientMargin,
}
```

**Documentation**

```rust
/// Submits an order to the matching engine.
///
/// # Arguments
///
/// * `order` - The order to submit
///
/// # Returns
///
/// The order ID if accepted, or an error if rejected.
///
/// # Example
///
/// ```
/// let order = Order::limit(Side::Buy, 0.50, 100);
/// let id = engine.submit_order(order)?;
/// ```
pub fn submit_order(&mut self, order: Order) -> Result<OrderId, OrderError> {
    // ...
}
```

## Testing

### Unit Tests

Place unit tests in the same file:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_order_validation() {
        let order = Order::limit(Side::Buy, 0.50, 100);
        assert!(order.is_valid());
    }

    #[test]
    fn test_invalid_price() {
        let order = Order::limit(Side::Buy, 1.50, 100);
        assert!(!order.is_valid());
    }
}
```

### Integration Tests

Place in `crates/integration-tests/`:

```rust
// crates/integration-tests/src/market_engine_tests.rs

#[tokio::test]
async fn test_order_matching() {
    let engine = setup_engine().await;

    let buy = engine.submit_order(Order::limit(Side::Buy, 0.50, 100)).await?;
    let sell = engine.submit_order(Order::limit(Side::Sell, 0.50, 100)).await?;

    let trades = engine.get_trades().await?;
    assert_eq!(trades.len(), 1);
    assert_eq!(trades[0].quantity, 100);
}
```

### Running Tests

```bash
# All tests
cargo test

# Specific crate
cargo test -p market-engine

# Specific test
cargo test test_order_matching

# With output
cargo test -- --nocapture

# Integration tests only
cargo test --package integration-tests
```

### Coverage

```bash
# Install coverage tool
cargo install cargo-tarpaulin

# Generate coverage report
cargo tarpaulin --out Html

# Open report
open tarpaulin-report.html
```

## Architecture Decisions

### ADR Process

For significant changes, write an Architecture Decision Record:

```markdown
# ADR-001: Use NNG for messaging

## Status
Accepted

## Context
We need an internal messaging system for module communication.

## Decision
Use NNG (nanomsg-next-gen) for internal messaging.

## Consequences
- Good: Zero-copy message passing, multiple patterns
- Good: Mature library, active maintenance
- Bad: Learning curve for team
```

### Review Criteria

Architectural changes are evaluated on:

1. **Performance impact** - Benchmarks required
2. **Backwards compatibility** - Migration path needed
3. **Maintainability** - Code complexity
4. **Security implications** - Threat model review

## Release Process

### Versioning

We use semantic versioning (SemVer):

- **MAJOR**: Breaking API changes
- **MINOR**: New features (backwards compatible)
- **PATCH**: Bug fixes

### Release Checklist

1. [ ] All tests pass on CI
2. [ ] CHANGELOG updated
3. [ ] Version bumped in Cargo.toml
4. [ ] Documentation updated
5. [ ] Release notes drafted
6. [ ] Tag created
7. [ ] Binaries built and published
8. [ ] Docker images pushed

## Getting Help

- **Questions**: Open a GitHub Discussion
- **Bugs**: Open a GitHub Issue
- **Security**: Email hello@esploro.group (see SECURITY.md)

## Code of Conduct

We follow the [Contributor Covenant](https://www.contributor-covenant.org/). Be respectful, inclusive, and constructive.
