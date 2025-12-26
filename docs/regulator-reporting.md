# Regulator Reporting

## Overview

The EventIndex reporting module generates CFTC-compliant regulatory reports for position monitoring, large trader identification, and compliance activity tracking. This document describes the three report types, database schemas, export formats, and retention requirements.

## Report Types

### 1. Compliance Activity Reports (CA)

**Purpose**: Record and track compliance-related events and violations

**Generated**: Real-time (event-driven)

**Retention**: 7 years (per CFTC requirements)

#### Activity Types

| Type | Code | Description |
|------|------|-------------|
| MNPI Violation | `MNPI_VIOLATION` | Material non-public information violation detected |
| Geofence Block | `GEOFENCE_BLOCK` | Trade blocked due to geographic restriction |
| Position Limit Breach | `POSITION_LIMIT_BREACH` | Position exceeded configured limits |
| Taxonomy Block | `TAXONOMY_BLOCK` | Trade blocked due to hedger category restriction |
| Manipulation Suspect | `MANIPULATION_SUSPECT` | Potential market manipulation flagged |
| Wash Trade Detected | `WASH_TRADE_DETECTED` | Self-dealing or wash trading detected |
| Spoofing Detected | `SPOOFING_DETECTED` | Quote stuffing or spoofing pattern detected |
| Order Rejected | `ORDER_REJECTED` | Order failed compliance validation |
| Surface Not Approved | `SURFACE_NOT_APPROVED` | Attempt to trade unapproved surface |
| Attestation Expired | `ATTESTATION_EXPIRED` | Required attestation expired or missing |

#### Database Schema

```sql
CREATE TABLE compliance_activities (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    timestamp TIMESTAMPTZ NOT NULL,
    surface_id VARCHAR(64) NOT NULL,
    hedger_id VARCHAR(64) NOT NULL,
    activity_type VARCHAR(32) NOT NULL,
    details JSONB,
    resolved_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ DEFAULT NOW()
);

-- Indexes for efficient querying
CREATE INDEX idx_ca_timestamp ON compliance_activities(timestamp);
CREATE INDEX idx_ca_surface ON compliance_activities(surface_id);
CREATE INDEX idx_ca_hedger ON compliance_activities(hedger_id);
CREATE INDEX idx_ca_type ON compliance_activities(activity_type);
```

#### Example Record

```rust
ComplianceActivity::new(
    "FDA-APPROVAL-2025",
    "HEDGE-PHARMA-001",
    ComplianceActivityType::MnpiViolation,
    Some(serde_json::json!({
        "violation_details": "Trading during blackout period",
        "trade_id": "TRD-12345",
        "blocked_at": "2025-01-15T10:30:00Z"
    })),
);
```

### 2. Position Concentration Reports (PCR)

**Purpose**: Monitor position concentrations that could indicate manipulation or systemic risk

**Generated**: Daily (end-of-day)

**Threshold**: Positions >= 10% of surface open interest

#### Database Schema

```sql
CREATE TABLE position_concentrations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    report_date DATE NOT NULL,
    surface_id VARCHAR(64) NOT NULL,
    hedger_id VARCHAR(64) NOT NULL,
    position_size BIGINT NOT NULL,
    notional_value DECIMAL(18,8),
    percentage_of_surface DECIMAL(5,2),
    created_at TIMESTAMPTZ DEFAULT NOW()
);

-- Unique constraint prevents duplicates
CREATE UNIQUE INDEX idx_pcr_unique
ON position_concentrations(report_date, surface_id, hedger_id);
```

#### Example Record

```rust
PositionConcentration::new(
    NaiveDate::from_ymd_opt(2025, 1, 15).unwrap(),
    "EPA-CARBON-2025",
    "HEDGE-ENERGY-001",
    10_000,     // position_size
    500_000.0,  // notional_value
    25.5,       // percentage_of_surface
);
```

### 3. Large Trader Reports (LTR)

**Purpose**: Identify traders with significant positions for regulatory oversight

**Generated**: Daily (end-of-day)

**Threshold**: Total notional >= $100,000 (configurable)

#### Database Schema

```sql
CREATE TABLE large_trader_reports (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    report_date DATE NOT NULL,
    trader_id VARCHAR(64) NOT NULL,
    surfaces_traded JSONB,
    total_notional DECIMAL(18,8),
    largest_position DECIMAL(18,8),
    trade_count INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ DEFAULT NOW()
);

-- Unique constraint per trader per day
CREATE UNIQUE INDEX idx_ltr_unique
ON large_trader_reports(report_date, trader_id);
```

#### Example Record

```rust
let surfaces = vec![
    SurfaceTraded {
        surface_id: "FDA-APPROVAL-2025".to_string(),
        position_size: 5000,
        notional_value: 250_000.0,
        trade_count: 45,
    },
    SurfaceTraded {
        surface_id: "EPA-CARBON-2025".to_string(),
        position_size: 3000,
        notional_value: 150_000.0,
        trade_count: 30,
    },
];

LargeTraderReport::new(
    NaiveDate::from_ymd_opt(2025, 1, 15).unwrap(),
    "HEDGE-MEGACORP-001",
    surfaces,
    400_000.0,  // total_notional
    250_000.0,  // largest_position
    75,         // trade_count
);
```

## Configuration

### Reporting Thresholds

```rust
ReportingThresholds {
    // Minimum notional to be classified as large trader
    large_trader_notional_threshold: 100_000.0,

    // Minimum position percentage to flag concentration
    concentration_threshold_pct: 10.0,

    // Days to retain reports (CFTC requires 7 years)
    retention_days: 365 * 7,
}
```

### Module Configuration

```rust
ReportingConfig {
    database_url: "postgres://user:pass@localhost/eventindex",
    thresholds: ReportingThresholds::default(),
    export_dir: "./reports",
}
```

## Export Formats

The reporting module supports three export formats:

### CSV Format

Best for spreadsheet analysis and simple integrations.

```
eventindex_ca_20250115.csv
eventindex_pcr_20250115.csv
eventindex_ltr_20250115.csv
```

Example CSV content:
```csv
id,timestamp,surface_id,hedger_id,activity_type,details,resolved_at
abc-123,2025-01-15T10:30:00Z,FDA-APPROVAL-2025,HEDGE-PHARMA-001,MNPI_VIOLATION,"{...}",
```

### JSON Format

Best for API integrations and programmatic processing.

```json
{
  "report_type": "Position Concentration Report (PCR)",
  "report_date": "2025-01-15",
  "generated_at": "2025-01-15T23:59:59Z",
  "record_count": 42,
  "records": [
    {
      "surface_id": "EPA-CARBON-2025",
      "hedger_id": "HEDGE-ENERGY-001",
      "position_size": 10000,
      "notional_value": 500000.0,
      "percentage_of_surface": 25.5
    }
  ]
}
```

### XML Format

Best for legacy system integrations and regulatory submissions.

```xml
<?xml version="1.0" encoding="UTF-8"?>
<LargeTraderReports>
  <ReportDate>2025-01-15</ReportDate>
  <GeneratedAt>2025-01-15T23:59:59Z</GeneratedAt>
  <LargeTraderReport>
    <TraderId>HEDGE-MEGACORP-001</TraderId>
    <TotalNotional>400000.00</TotalNotional>
    <LargestPosition>250000.00</LargestPosition>
    <TradeCount>75</TradeCount>
    <SurfacesTraded>
      <Surface id="FDA-APPROVAL-2025">
        <PositionSize>5000</PositionSize>
        <NotionalValue>250000.00</NotionalValue>
        <TradeCount>45</TradeCount>
      </Surface>
    </SurfacesTraded>
  </LargeTraderReport>
</LargeTraderReports>
```

## Report Metadata

Track generation status and export history:

```sql
CREATE TABLE report_metadata (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    report_type VARCHAR(32) NOT NULL,  -- CA, PCR, LTR
    report_date DATE NOT NULL,
    status VARCHAR(16) NOT NULL DEFAULT 'pending',
    records_count INTEGER NOT NULL DEFAULT 0,
    generated_at TIMESTAMPTZ,
    exported_at TIMESTAMPTZ,
    export_format VARCHAR(16),
    export_path VARCHAR(256),
    error_message TEXT,
    created_at TIMESTAMPTZ DEFAULT NOW()
);
```

### Status Values

| Status | Description |
|--------|-------------|
| `pending` | Report scheduled but not yet generated |
| `generated` | Data collected and stored |
| `exported` | Written to file in specified format |
| `failed` | Generation or export failed |

## API Reference

### Recording Compliance Activities

```rust
// Record a new activity
let activity = ComplianceActivity::new(
    "SURFACE-ID",
    "HEDGER-ID",
    ComplianceActivityType::GeofenceBlock,
    Some(serde_json::json!({
        "country": "UK",
        "reason": "Retail not permitted"
    })),
);
generator.record_activity(&activity).await?;

// Resolve an activity
generator.resolve_activity(activity_id).await?;
```

### Querying Activities

```rust
// Get activities for date range
let activities = generator.get_activities(
    start_date,
    end_date,
    Some(ComplianceActivityType::MnpiViolation),
    Some("FDA-APPROVAL-2025"),
).await?;

// Get unresolved activities
let unresolved = generator.get_unresolved_activities().await?;

// Get activity summary by type
let summary = generator.get_activity_summary(start_date, end_date).await?;
```

### Recording Position Concentrations

```rust
let pcr = PositionConcentration::new(
    report_date,
    "SURFACE-ID",
    "HEDGER-ID",
    position_size,
    notional_value,
    percentage_of_surface,
);
generator.record_position_concentration(&pcr).await?;

// Get concentrated positions above threshold
let concentrated = generator.get_concentrated_positions(report_date).await?;
```

### Recording Large Trader Reports

```rust
let ltr = LargeTraderReport::new(
    report_date,
    "TRADER-ID",
    surfaces_traded,
    total_notional,
    largest_position,
    trade_count,
);
generator.record_large_trader(&ltr).await?;

// Get traders above threshold
let large_traders = generator.get_traders_above_threshold(report_date).await?;
```

### Exporting Reports

```rust
// Export to CSV
let csv = ReportExporter::activities_to_csv(&activities)?;
std::fs::write("reports/ca_20250115.csv", csv)?;

// Export to JSON
let json = ReportExporter::concentrations_to_json(&concentrations)?;
std::fs::write("reports/pcr_20250115.json", json)?;

// Export to XML
let xml = ReportExporter::traders_to_xml(&traders)?;
std::fs::write("reports/ltr_20250115.xml", xml)?;

// Generate filename
let filename = generate_report_filename(
    ReportType::ComplianceActivity,
    report_date,
    ExportFormat::Csv,
);
// Returns: "eventindex_ca_20250115.csv"
```

## Regulatory Requirements

### CFTC Part 17 Compliance

The reporting module supports CFTC Part 17 large trader reporting:

1. **Reportable Positions**: Positions exceeding reporting thresholds
2. **Large Trader IDs**: Unique identifier assignment and tracking
3. **Position Data**: Long/short positions, spreads, delivery month
4. **Timing**: Daily reports filed before 9:00 AM following trade date

### Recordkeeping (CFTC Rule 1.31)

- All records retained for 7 years (2555 days)
- First 2 years: readily accessible
- Full audit trail of all activities
- Immutable storage with timestamp verification

### Data Integrity

1. **Timestamps**: All records include UTC timestamps
2. **UUIDs**: Unique identifiers for every record
3. **Audit Trail**: Creation and modification timestamps
4. **Deduplication**: Unique constraints prevent duplicate records

## Health Monitoring

The reporting module provides health status:

```rust
let status = module.health_check().await?;
// Returns:
// "Reporting running: 1523 CA, 8942 PCR, 156 LTR records, 12 unresolved"
```

### Statistics

```rust
let stats = generator.get_stats().await?;
// ReportingStats {
//     total_compliance_activities: 1523,
//     total_position_reports: 8942,
//     total_large_trader_reports: 156,
//     unresolved_activities: 12,
// }
```

## Daily Reporting Workflow

### End-of-Day Process

1. **Market Close**: All trading halted
2. **Position Snapshot**: Capture all hedger positions
3. **PCR Generation**: Calculate concentrations per surface
4. **LTR Generation**: Aggregate positions per trader
5. **Export**: Generate files in required formats
6. **Transmission**: Submit to regulatory systems
7. **Archival**: Store copies per retention policy

### Automated Generation

```rust
// Daily report generation
async fn generate_daily_reports(generator: &ReportGenerator, date: NaiveDate) {
    // Create metadata entries
    let pcr_id = generator.create_report_metadata(
        ReportType::PositionConcentration,
        date
    ).await?;

    let ltr_id = generator.create_report_metadata(
        ReportType::LargeTrader,
        date
    ).await?;

    // Generate PCR
    let concentrations = calculate_concentrations(date).await?;
    for pcr in &concentrations {
        generator.record_position_concentration(pcr).await?;
    }
    generator.update_report_generated(pcr_id, concentrations.len() as i32).await?;

    // Generate LTR
    let traders = calculate_large_traders(date).await?;
    for ltr in &traders {
        generator.record_large_trader(ltr).await?;
    }
    generator.update_report_generated(ltr_id, traders.len() as i32).await?;

    // Export
    let pcr_csv = ReportExporter::concentrations_to_csv(&concentrations)?;
    let ltr_xml = ReportExporter::traders_to_xml(&traders)?;

    generator.update_report_exported(
        pcr_id,
        "csv",
        &format!("reports/pcr_{}.csv", date)
    ).await?;
}
```

## Best Practices

### Activity Recording

1. **Record Immediately**: Log activities as they occur, not in batches
2. **Include Context**: Provide detailed JSON in the `details` field
3. **Resolve Promptly**: Update `resolved_at` when issues are addressed
4. **Categorize Correctly**: Use appropriate `ComplianceActivityType`

### Report Generation

1. **Consistent Timing**: Generate reports at the same time daily
2. **Validate Data**: Check for anomalies before export
3. **Multiple Formats**: Export in formats required by each regulator
4. **Verify Delivery**: Confirm successful transmission

### Data Retention

1. **Never Delete**: Archive rather than delete old records
2. **Backup Regularly**: Maintain off-site backups
3. **Test Retrieval**: Periodically verify data can be retrieved
4. **Document Policies**: Maintain written retention procedures
