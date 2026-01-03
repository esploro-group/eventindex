# Monitoring

Comprehensive observability for EventIndex deployments.

## Overview

EventIndex exposes:

- **Prometheus metrics** on `:9090/metrics`
- **Health endpoints** on `:8080/health`
- **Structured logs** in JSON format
- **OpenTelemetry traces** (optional)

## Prometheus Metrics

### Endpoint

```
http://localhost:9090/metrics
```

### Key Metrics

#### System Metrics

| Metric | Type | Description |
|--------|------|-------------|
| `eventindex_uptime_seconds` | gauge | Time since start |
| `eventindex_cpu_usage` | gauge | CPU utilization |
| `eventindex_memory_bytes` | gauge | Memory usage |
| `eventindex_goroutines` | gauge | Active goroutines |

#### Trading Metrics

| Metric | Type | Description |
|--------|------|-------------|
| `eventindex_orders_total` | counter | Total orders submitted |
| `eventindex_orders_filled` | counter | Orders fully filled |
| `eventindex_orders_rejected` | counter | Orders rejected |
| `eventindex_trades_total` | counter | Total trades executed |
| `eventindex_trade_volume` | counter | Total trading volume |
| `eventindex_order_latency_ms` | histogram | Order processing latency |

#### Order Book Metrics

| Metric | Type | Description |
|--------|------|-------------|
| `eventindex_orderbook_depth` | gauge | Orders in book (per side) |
| `eventindex_orderbook_spread` | gauge | Bid-ask spread |
| `eventindex_orderbook_updates_total` | counter | Book update count |

#### Oracle Metrics

| Metric | Type | Description |
|--------|------|-------------|
| `eventindex_resolutions_total` | counter | Total resolutions |
| `eventindex_disputes_total` | counter | Disputes filed |
| `eventindex_resolution_latency_ms` | histogram | Resolution time |

#### Compliance Metrics

| Metric | Type | Description |
|--------|------|-------------|
| `eventindex_compliance_checks_total` | counter | Total checks |
| `eventindex_compliance_rejections_total` | counter | Rejections |
| `eventindex_position_utilization` | gauge | Position limit usage % |

### Prometheus Configuration

```yaml
# prometheus.yml
global:
  scrape_interval: 15s
  evaluation_interval: 15s

scrape_configs:
  - job_name: 'eventindex'
    static_configs:
      - targets: ['eventindex:9090']
    metrics_path: /metrics
```

## Grafana Dashboards

### Overview Dashboard

```json
{
  "title": "EventIndex Overview",
  "panels": [
    {
      "title": "Orders per Second",
      "type": "graph",
      "targets": [
        {
          "expr": "rate(eventindex_orders_total[5m])",
          "legendFormat": "Orders/s"
        }
      ]
    },
    {
      "title": "Order Latency (p99)",
      "type": "graph",
      "targets": [
        {
          "expr": "histogram_quantile(0.99, rate(eventindex_order_latency_ms_bucket[5m]))",
          "legendFormat": "p99"
        }
      ]
    },
    {
      "title": "Active Positions",
      "type": "stat",
      "targets": [
        {
          "expr": "sum(eventindex_positions_open)"
        }
      ]
    }
  ]
}
```

### Trading Dashboard

Key panels:

- Order volume by surface
- Fill rate
- Rejection reasons breakdown
- Spread over time
- Volume profile

### System Dashboard

Key panels:

- CPU and memory usage
- Network I/O
- Disk usage and I/O
- Error rates
- Response times

## Health Checks

### Endpoints

| Endpoint | Description |
|----------|-------------|
| `/health` | Basic health (200/503) |
| `/health/live` | Liveness probe |
| `/health/ready` | Readiness probe |
| `/health/detailed` | Component-level health |

### Basic Health

```bash
curl http://localhost:8080/health
```

Response:

```json
{
  "status": "healthy",
  "version": "1.0.0",
  "uptime_secs": 86400
}
```

### Detailed Health

```bash
curl http://localhost:8080/health/detailed
```

Response:

```json
{
  "status": "healthy",
  "version": "1.0.0",
  "uptime_secs": 86400,
  "components": {
    "market_engine": {"status": "healthy", "latency_ms": 2},
    "oracle": {"status": "healthy", "sources_active": 3},
    "storage": {"status": "healthy", "disk_usage_pct": 45},
    "messaging": {"status": "healthy", "queue_depth": 12}
  }
}
```

## Logging

### Configuration

```bash
# Log level
RUST_LOG=info  # trace, debug, info, warn, error

# Log format
LOG_FORMAT=json  # json or pretty
```

### Log Format (JSON)

```json
{
  "timestamp": "2024-07-01T12:00:00.123Z",
  "level": "INFO",
  "target": "eventindex::market_engine",
  "message": "Order filled",
  "order_id": "ord-123",
  "quantity": 50,
  "price": 0.46,
  "span": {
    "request_id": "req-abc",
    "hedger_id": "hedger-001"
  }
}
```

### Log Aggregation

#### Loki (with Promtail)

```yaml
# promtail.yaml
server:
  http_listen_port: 9080

positions:
  filename: /tmp/positions.yaml

clients:
  - url: http://loki:3100/loki/api/v1/push

scrape_configs:
  - job_name: eventindex
    static_configs:
      - targets:
          - localhost
        labels:
          job: eventindex
          __path__: /var/log/eventindex/*.log
```

#### Elasticsearch (with Filebeat)

```yaml
# filebeat.yml
filebeat.inputs:
  - type: log
    paths:
      - /var/log/eventindex/*.log
    json.keys_under_root: true
    json.add_error_key: true

output.elasticsearch:
  hosts: ["elasticsearch:9200"]
  index: "eventindex-%{+yyyy.MM.dd}"
```

## Alerting

### Prometheus Alerting Rules

```yaml
# alerts.yml
groups:
  - name: eventindex
    rules:
      - alert: HighErrorRate
        expr: rate(eventindex_errors_total[5m]) > 0.1
        for: 5m
        labels:
          severity: warning
        annotations:
          summary: "High error rate detected"
          description: "Error rate is {{ $value }} errors/sec"

      - alert: HighLatency
        expr: histogram_quantile(0.99, rate(eventindex_order_latency_ms_bucket[5m])) > 100
        for: 5m
        labels:
          severity: warning
        annotations:
          summary: "High order latency"
          description: "p99 latency is {{ $value }}ms"

      - alert: LowDiskSpace
        expr: eventindex_disk_free_bytes / eventindex_disk_total_bytes < 0.1
        for: 10m
        labels:
          severity: critical
        annotations:
          summary: "Low disk space"
          description: "Only {{ $value | humanizePercentage }} disk free"

      - alert: ServiceDown
        expr: up{job="eventindex"} == 0
        for: 1m
        labels:
          severity: critical
        annotations:
          summary: "EventIndex is down"
```

### Alertmanager Configuration

```yaml
# alertmanager.yml
global:
  slack_api_url: 'https://hooks.slack.com/services/...'

route:
  group_by: ['alertname']
  group_wait: 30s
  group_interval: 5m
  repeat_interval: 4h
  receiver: 'slack'

receivers:
  - name: 'slack'
    slack_configs:
      - channel: '#alerts'
        send_resolved: true
        title: '{{ .Status | toUpper }}: {{ .CommonAnnotations.summary }}'
        text: '{{ .CommonAnnotations.description }}'
```

## OpenTelemetry

### Configuration

```bash
# Enable tracing
OTEL_EXPORTER_OTLP_ENDPOINT=http://jaeger:4317
OTEL_SERVICE_NAME=eventindex
OTEL_TRACES_SAMPLER=parentbased_traceidratio
OTEL_TRACES_SAMPLER_ARG=0.1  # 10% sampling
```

### Trace Context

Traces include:

- Request ID propagation
- Span hierarchy (API → Engine → Storage)
- Timing breakdowns
- Error context

### Jaeger UI

Access traces at `http://jaeger:16686`:

- Search by service, operation, tags
- View trace timelines
- Compare traces
- Analyze latency distributions

## Runbooks

### High Latency

1. Check Prometheus: `eventindex_order_latency_ms`
2. Identify slow component from traces
3. Check resource usage (CPU, memory, disk I/O)
4. Review recent deployments/changes
5. Scale horizontally if resource-bound

### High Error Rate

1. Check logs for error patterns
2. Review `eventindex_errors_total` by error type
3. Check downstream dependencies (DB, external services)
4. Verify configuration hasn't changed
5. Consider rollback if recent deployment

### Service Unhealthy

1. Check `/health/detailed` for failing component
2. Review component-specific logs
3. Check resource availability
4. Restart affected component
5. Escalate if restart doesn't help

## Metrics Retention

| Data Type | Retention | Storage |
|-----------|-----------|---------|
| Raw metrics | 15 days | Prometheus |
| Downsampled | 1 year | Thanos/Cortex |
| Logs | 30 days | Loki/Elasticsearch |
| Traces | 7 days | Jaeger |
