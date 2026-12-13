# Troubleshooting

Common issues and their solutions.

## Diagnostic Commands

### Quick Health Check

```bash
# Basic health
curl http://localhost:8080/health

# Detailed health
curl http://localhost:8080/health/detailed

# Metrics
curl http://localhost:9090/metrics | grep eventindex_
```

### Log Analysis

```bash
# Recent errors
journalctl -u eventindex --since "1 hour ago" | grep -i error

# Docker logs
docker logs --tail 100 eventindex

# Kubernetes logs
kubectl logs -f deployment/eventindex -n eventindex
```

### Resource Check

```bash
# CPU/Memory
top -p $(pgrep eventindex)

# Disk usage
df -h /var/lib/eventindex

# Open files
lsof -p $(pgrep eventindex) | wc -l

# Network connections
ss -tuln | grep 8080
```

## Common Issues

### Service Won't Start

#### Symptoms
- Service exits immediately after start
- Health check returns 503

#### Causes & Solutions

**Configuration Error**

```bash
# Check config validity
eventindex validate-config --config /path/to/config.toml

# Common issues:
# - Invalid TOML syntax
# - Missing required fields
# - Invalid port numbers
```

**Port Already in Use**

```bash
# Find process using port
sudo lsof -i :8080

# Kill or change port
API_PORT=8081 eventindex --config config.toml
```

**Insufficient Permissions**

```bash
# Check data directory permissions
ls -la /var/lib/eventindex

# Fix permissions
sudo chown -R eventindex:eventindex /var/lib/eventindex
```

**Missing Dependencies**

```bash
# Check for missing libraries
ldd /usr/local/bin/eventindex

# Install missing libraries
sudo apt-get install libssl1.1
```

---

### Orders Rejected

#### Symptoms
- Orders fail with rejection status
- Compliance errors in response

#### Causes & Solutions

**Position Limit Exceeded**

```json
{
  "error": {
    "code": "COMPLIANCE_REJECTED",
    "message": "Position limit exceeded",
    "details": {
      "current": 95000,
      "limit": 100000,
      "requested": 10000
    }
  }
}
```

Solution:
```bash
# Check current position
curl http://localhost:8080/api/v1/portfolio/hedger-001/positions

# Close some positions or request limit increase
```

**Invalid Price**

```json
{
  "error": {
    "code": "VALIDATION_ERROR",
    "message": "Price out of valid range",
    "details": {
      "price": 1.05,
      "min": 0.01,
      "max": 0.99
    }
  }
}
```

Solution: Ensure price is between 0.01 and 0.99.

**Surface Closed**

```json
{
  "error": {
    "code": "SURFACE_CLOSED",
    "message": "Trading halted for this surface"
  }
}
```

Solution: Check surface status, wait for trading to resume.

---

### High Latency

#### Symptoms
- API response times > 100ms
- Order processing delays
- Timeouts in client applications

#### Diagnostic Steps

```bash
# Check system resources
top
iostat -x 1
vmstat 1

# Check order latency metrics
curl http://localhost:9090/metrics | grep latency

# Check for lock contention
perf record -p $(pgrep eventindex) -g -- sleep 10
perf report
```

#### Solutions

**High CPU Usage**

```bash
# Profile CPU
perf top -p $(pgrep eventindex)

# Scale horizontally
kubectl scale deployment eventindex --replicas=5
```

**High Memory Pressure**

```bash
# Check memory usage
free -h

# Review memory settings
DUCKDB_MEMORY_LIMIT_GB=4
```

**Disk I/O Bottleneck**

```bash
# Check I/O wait
iostat -x 1

# Move to faster storage
SLED_PATH=/fast-nvme/eventindex/sled
```

**Network Issues**

```bash
# Check network latency
ping -c 10 external-service

# Check connection pool
curl http://localhost:9090/metrics | grep connections
```

---

### Data Corruption

#### Symptoms
- Invalid data returned from API
- Inconsistent positions
- Storage errors in logs

#### Diagnostic Steps

```bash
# Check storage health
curl http://localhost:8080/health/detailed | jq .components.storage

# Check for disk errors
dmesg | grep -i error

# Verify data integrity
eventindex verify-storage --path /var/lib/eventindex/data
```

#### Solutions

**Restore from Backup**

```bash
# Stop service
sudo systemctl stop eventindex

# Restore backup
tar -xzf backup-20240701.tar.gz -C /var/lib/eventindex/

# Start service
sudo systemctl start eventindex
```

**Rebuild Indices**

```bash
eventindex rebuild-indices --path /var/lib/eventindex/data
```

---

### WebSocket Disconnections

#### Symptoms
- Frequent WebSocket reconnections
- Missing real-time updates
- Connection timeout errors

#### Causes & Solutions

**Idle Timeout**

Client not responding to heartbeats:

```javascript
// Ensure pong responses
ws.onmessage = (event) => {
  const msg = JSON.parse(event.data);
  if (msg.type === 'heartbeat') {
    ws.send(JSON.stringify({ type: 'pong' }));
  }
};
```

**Connection Limit**

```bash
# Check connection count
curl http://localhost:9090/metrics | grep websocket_connections

# Increase limit
ulimit -n 65535
```

**Proxy Timeout**

Configure nginx/ingress:

```nginx
proxy_read_timeout 3600s;
proxy_send_timeout 3600s;
proxy_connect_timeout 60s;
```

---

### Oracle Resolution Failures

#### Symptoms
- Surfaces stuck in "pending resolution" state
- Dispute window not progressing
- Settlement delays

#### Diagnostic Steps

```bash
# Check oracle status
curl http://localhost:8080/api/v1/oracle/status

# Check source connectivity
curl http://localhost:8080/api/v1/oracle/sources

# Check resolution queue
curl http://localhost:8080/api/v1/oracle/pending
```

#### Solutions

**Source Unavailable**

```bash
# Check source health
curl http://localhost:9090/metrics | grep oracle_source

# Add backup sources
# ... in configuration
```

**Confidence Threshold Not Met**

```bash
# Check aggregation status
curl http://localhost:8080/api/v1/oracle/resolutions/res-123

# Lower threshold (temporarily) or wait for more sources
```

---

### Memory Leak

#### Symptoms
- Memory usage increases over time
- Eventually OOM killed
- Performance degradation

#### Diagnostic Steps

```bash
# Monitor memory over time
watch -n 60 'ps aux | grep eventindex'

# Check heap allocations
curl http://localhost:9090/metrics | grep memory

# Generate heap dump (if enabled)
kill -USR1 $(pgrep eventindex)
```

#### Solutions

**Restart Periodically**

```bash
# Kubernetes
kubectl rollout restart deployment/eventindex

# Systemd
sudo systemctl restart eventindex
```

**Update Version**

Check release notes for memory leak fixes.

---

## Error Codes

| Code | HTTP | Description | Solution |
|------|------|-------------|----------|
| `VALIDATION_ERROR` | 400 | Invalid request | Check request format |
| `UNAUTHORIZED` | 401 | Authentication failed | Check credentials |
| `FORBIDDEN` | 403 | Access denied | Check permissions |
| `NOT_FOUND` | 404 | Resource not found | Verify resource ID |
| `COMPLIANCE_REJECTED` | 403 | Limit exceeded | Reduce position |
| `SURFACE_CLOSED` | 409 | Trading halted | Wait for resume |
| `RATE_LIMITED` | 429 | Too many requests | Back off |
| `INTERNAL_ERROR` | 500 | Server error | Check logs |

## Getting Help

### Information to Collect

Before reporting issues, gather:

1. **Version**: `eventindex --version`
2. **Configuration**: Sanitized config file
3. **Logs**: Last 1000 lines with error
4. **Metrics**: Relevant Prometheus metrics
5. **Steps to reproduce**: Exact sequence

### Support Channels

- **GitHub Issues**: [github.com/esploro-group/eventindex/issues](https://github.com/esploro-group/eventindex/issues)
- **Documentation**: [docs.esploro.group/eventindex](https://docs.esploro.group/eventindex/)

### Debug Mode

Enable debug logging temporarily:

```bash
RUST_LOG=debug eventindex --config config.toml
```

Warning: Debug logging is verbose and may impact performance.
