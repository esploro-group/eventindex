# Configuration

EventIndex is configured through environment variables. Copy `.env.example` to `.env` and customize for your environment.

## Environment Variables

### System Configuration

| Variable | Default | Description |
|----------|---------|-------------|
| `EVENTINDEX_NODE_ID` | `00000000-...` | Unique node identifier (UUID format) |
| `RUST_LOG` | `info` | Logging level: `trace`, `debug`, `info`, `warn`, `error` |
| `LOG_FORMAT` | `pretty` | Log format: `json` or `pretty` |

### Network Configuration

| Variable | Default | Description |
|----------|---------|-------------|
| `API_HOST` | `0.0.0.0` | API Gateway bind address |
| `API_PORT` | `8080` | API Gateway port |
| `METRICS_HOST` | `0.0.0.0` | Metrics endpoint bind address |
| `METRICS_PORT` | `9090` | Metrics (Prometheus) port |
| `METRICS_ENABLED` | `true` | Enable metrics collection |
| `MESSAGING_BASE_PORT` | `16000` | Base port for internal messaging |

### Storage Configuration

| Variable | Default | Description |
|----------|---------|-------------|
| `SLED_PATH` | `./data/sled` | Sled embedded database path |
| `PARQUET_EXPORT_PATH` | `./data/parquet` | Parquet export directory |
| `SNAPSHOT_PATH` | `./data/snapshots` | Snapshot storage path |
| `DATABASE_URL` | - | PostgreSQL connection string (optional) |

### Cryptography Configuration

| Variable | Default | Description |
|----------|---------|-------------|
| `KEYSTORE_PATH` | `./data/keys` | Ed25519 keystore directory |
| `KEY_ROTATION_INTERVAL_SECS` | `0` | Key rotation interval (0 = disabled) |
| `KEY_DERIVATION_SEED` | - | Hex-encoded 32-byte seed for key derivation |

!!! warning "Security"
    Generate your own `KEY_DERIVATION_SEED` using: `openssl rand -hex 32`

### Module Configuration

| Variable | Default | Description |
|----------|---------|-------------|
| `ENABLED_MODULES` | `orchestrator,market-engine,compliance-router` | Comma-separated list of enabled modules |

#### Market Engine

| Variable | Default | Description |
|----------|---------|-------------|
| `MARKET_ENGINE_TICK_SIZE` | `0.01` | Minimum price increment |
| `MARKET_ENGINE_MIN_ORDER_QTY` | `1` | Minimum order quantity |
| `MARKET_ENGINE_MAX_ORDER_QTY` | `1000000` | Maximum order quantity |
| `MARKET_ENGINE_ORDER_TIMEOUT_SECS` | `86400` | Order expiry (24 hours) |
| `MARKET_ENGINE_MATCHING_INTERVAL_MS` | `100` | Matching cycle interval |

#### Oracle

| Variable | Default | Description |
|----------|---------|-------------|
| `ORACLE_AGGREGATION_MIN_SOURCES` | `2` | Minimum sources for aggregation |
| `ORACLE_AGGREGATION_CONFIDENCE_THRESHOLD` | `0.85` | Required confidence level |
| `ORACLE_DISPUTE_WINDOW_HOURS` | `24` | Initial dispute window |
| `ORACLE_PANEL_DISPUTE_WINDOW_HOURS` | `48` | Panel review dispute window |

#### Compliance Router

| Variable | Default | Description |
|----------|---------|-------------|
| `COMPLIANCE_POSITION_LIMIT` | `100000` | Maximum position size |
| `COMPLIANCE_CONCENTRATION_LIMIT_PCT` | `0.10` | Max concentration (10%) |
| `COMPLIANCE_DAILY_VOLUME_LIMIT` | `1000000` | Daily trading volume limit |

### Venue Gateway (Optional)

For external venue integration:

| Variable | Description |
|----------|-------------|
| `KALSHI_API_URL` | Kalshi API endpoint |
| `KALSHI_API_KEY` | Kalshi API key |
| `KALSHI_API_SECRET` | Kalshi API secret |
| `POLYMARKET_API_URL` | Polymarket API endpoint |
| `POLYMARKET_API_KEY` | Polymarket API key |

### Observability (Optional)

| Variable | Description |
|----------|-------------|
| `OTEL_EXPORTER_OTLP_ENDPOINT` | OpenTelemetry collector endpoint |
| `SENTRY_DSN` | Sentry error tracking DSN |

### Development

| Variable | Default | Description |
|----------|---------|-------------|
| `DEV_MODE` | `false` | Enable development mode (relaxed validation) |
| `HEALTH_CHECK_INTERVAL_SECS` | `30` | Health check frequency |

## Configuration File

For advanced configuration, use a TOML config file:

```toml
# config.toml

[node]
id = "00000000-0000-0000-0000-000000000001"
log_level = "info"

[network]
api_host = "0.0.0.0"
api_port = 8080
metrics_port = 9090

[storage]
sled_path = "./data/sled"
parquet_export_path = "./data/parquet"

[market_engine]
tick_size = 0.01
min_order_qty = 1
max_order_qty = 1000000

[oracle]
min_sources = 2
confidence_threshold = 0.85
dispute_window_hours = 24

[compliance]
position_limit = 100000
concentration_limit_pct = 0.10
daily_volume_limit = 1000000
```

Run with:

```bash
eventindex --config config.toml
```

## Docker Environment

When running in Docker, pass environment variables:

```bash
docker run -d \
  -e RUST_LOG=debug \
  -e MARKET_ENGINE_TICK_SIZE=0.001 \
  -e COMPLIANCE_POSITION_LIMIT=500000 \
  ghcr.io/skelf-research/eventindex:latest
```

Or use an env file:

```bash
docker run -d --env-file .env ghcr.io/skelf-research/eventindex:latest
```

## Configuration Precedence

Configuration is loaded in this order (later overrides earlier):

1. Default values (hardcoded)
2. Configuration file (`--config`)
3. Environment variables
4. Command-line arguments

## Validating Configuration

Check your configuration is valid:

```bash
eventindex validate-config --config config.toml
```

This validates:

- All required fields are present
- Port numbers are valid
- Paths are writable
- UUID formats are correct
