use crate::types::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// Control plane messages for async-nng Req/Rep
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ControlMessage {
    // Order management
    OrderRequest(OrderRequest),
    OrderResponse(OrderResponse),
    OrderCancel(OrderCancel),
    OrderCancelResponse(OrderCancelResponse),

    // Compliance checks
    ComplianceCheck(ComplianceCheckRequest),
    ComplianceResult(ComplianceCheckResult),

    // Policy updates
    PolicyUpdate(PolicyUpdate),
    PolicyUpdateResponse(PolicyUpdateResponse),

    // Surface management
    SurfaceRequest(SurfaceRequest),
    SurfaceResponse(SurfaceResponse),

    // Health checks
    HealthCheck,
    HealthStatus(ComponentHealthStatus),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderRequest {
    pub order: Order,
    pub requester_id: String,
    pub request_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderResponse {
    pub request_id: Uuid,
    pub result: OrderResult,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum OrderResult {
    Accepted { order_id: OrderId },
    Rejected { reason: String },
    Error { error: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderCancel {
    pub order_id: OrderId,
    pub hedger_id: HedgerId,
    pub request_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderCancelResponse {
    pub request_id: Uuid,
    pub result: CancelResult,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CancelResult {
    Success,
    NotFound,
    AlreadyFilled,
    Error { error: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComplianceCheckRequest {
    pub hedger_id: HedgerId,
    pub surface_id: SurfaceId,
    pub order_details: Order,
    pub request_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComplianceCheckResult {
    pub request_id: Uuid,
    pub approved: bool,
    pub reason: Option<String>,
    pub policy_violations: Vec<PolicyViolation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyViolation {
    pub violation_type: ViolationType,
    pub description: String,
    pub severity: ViolationSeverity,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ViolationType {
    TaxonomyBlock,
    JurisdictionBlock,
    MNPIViolation,
    PositionLimit,
    RoleRestriction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ViolationSeverity {
    Warning,
    Error,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyUpdate {
    pub policy_type: PolicyType,
    pub content: PolicyContent,
    pub version: u32,
    pub effective_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PolicyType {
    TaxonomyRules,
    JurisdictionRules,
    PositionLimits,
    WasmModule,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PolicyContent {
    Json(serde_json::Value),
    WasmModule(Vec<u8>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyUpdateResponse {
    pub success: bool,
    pub version: u32,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SurfaceRequest {
    List,
    Get { surface_id: SurfaceId },
    Create { surface: Surface },
    Update { surface: Surface },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum SurfaceResponse {
    List { surfaces: Vec<Surface> },
    Get { surface: Option<Surface> },
    Created { surface_id: SurfaceId },
    Updated { surface_id: SurfaceId },
    Error { error: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentHealthStatus {
    pub component: String,
    pub status: ComponentStatus,
    pub last_checked: chrono::DateTime<chrono::Utc>,
    pub details: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ComponentStatus {
    Healthy,
    Degraded,
    Unhealthy,
}

// Market data messages for async-nng Pub/Sub
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MarketDataMessage {
    Trade(Trade),
    Quote(Quote),
    OrderBookUpdate(OrderBookUpdate),
    Settlement(Settlement),
    SurfaceStatus(SurfaceStatusUpdate),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderBookUpdate {
    pub surface_id: SurfaceId,
    pub bids: Vec<Quote>,
    pub asks: Vec<Quote>,
    pub timestamp: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settlement {
    pub surface_id: SurfaceId,
    pub resolution_value: serde_json::Value,
    pub settlement_price: f64,
    pub settlement_time: chrono::DateTime<chrono::Utc>,
    pub oracle_signature: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceStatusUpdate {
    pub surface_id: SurfaceId,
    pub status: SurfaceStatus,
    pub reason: Option<String>,
    pub timestamp: chrono::DateTime<chrono::Utc>,
}

// Audit and compliance messages
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AuditMessage {
    Event(AuditEvent),
    Query(AuditQuery),
    Response(AuditResponse),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEvent {
    pub event_id: Uuid,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub event_type: AuditEventType,
    pub payload: serde_json::Value,
    pub signature: Vec<u8>,  // Ed25519 signature
    pub signer_key: Vec<u8>, // Ed25519 public key
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AuditEventType {
    OrderPlaced,
    OrderCancelled,
    Trade,
    PolicyUpdate,
    ComplianceViolation,
    ResolutionUpdate,
    SystemStart,
    SystemStop,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditQuery {
    pub query_id: Uuid,
    pub hedger_id: Option<HedgerId>,
    pub surface_id: Option<SurfaceId>,
    pub event_types: Option<Vec<AuditEventType>>,
    pub start_time: Option<chrono::DateTime<chrono::Utc>>,
    pub end_time: Option<chrono::DateTime<chrono::Utc>>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditResponse {
    pub query_id: Uuid,
    pub events: Vec<AuditEvent>,
    pub total_count: u32,
    pub has_more: bool,
}

// Oracle and resolution messages
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum OracleMessage {
    FeedUpdate(OracleFeedUpdate),
    ResolutionRequest(ResolutionRequest),
    ResolutionResult(ResolutionResult),
    DisputeEscalation(DisputeEscalation),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OracleFeedUpdate {
    pub feed_id: FeedId,
    pub surface_id: SurfaceId,
    pub value: serde_json::Value,
    pub confidence: f64,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub signature: Vec<u8>,
    pub source: FeedSource,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FeedSource {
    FirstParty { adjudicator: String },
    Newswire { provider: String },
    GovAPI { endpoint: String },
    Manual { operator: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolutionRequest {
    pub surface_id: SurfaceId,
    pub request_id: Uuid,
    pub requester: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolutionResult {
    pub surface_id: SurfaceId,
    pub request_id: Uuid,
    pub resolution_value: serde_json::Value,
    pub resolver_id: String,
    pub resolution_stage: ResolutionStage,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub signature: Vec<u8>,
    pub reasoning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ResolutionStage {
    Automated,  // T+0
    Panel,      // T+X
    Arbitrator, // T+∞
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisputeEscalation {
    pub surface_id: SurfaceId,
    pub dispute_id: Uuid,
    pub disputer: String,
    pub current_resolution: ResolutionResult,
    pub dispute_reason: String,
    pub evidence: Vec<DisputeEvidence>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisputeEvidence {
    pub evidence_type: EvidenceType,
    pub content: String,
    pub source: String,
    pub timestamp: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EvidenceType {
    DataSource,
    NewsArticle,
    OfficialStatement,
    ExpertTestimony,
    Other,
}
