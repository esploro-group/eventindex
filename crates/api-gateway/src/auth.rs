//! Authentication and authorisation for the terminal API.
//!
//! Callers send `Authorization: Bearer <token>`. An [`Authenticator`] turns
//! the token into a [`Session`]: who is calling, with which [`UserRole`], and
//! which hedger they may act for. Two authenticators exist:
//!
//! - [`StaticTokens`]: API keys loaded at start-up from an environment
//!   variable or a token file ([`StaticTokens::from_toml_file`]). Only the
//!   SHA-256 digest of each key is kept, and digests are compared in constant
//!   time.
//! - [`SessionStore`]: opaque, expiring session tokens held in memory. It
//!   starts empty; [`SessionStore::with_demo_sessions`] adds four fixed demo
//!   tokens and must be turned on explicitly.
//!
//! Tokens are opaque strings, not JWTs. Another identity source (for example
//! OIDC access tokens) plugs in by implementing [`Authenticator`].
//!
//! [`auth_middleware`] rejects requests without a valid token with `401`;
//! [`require_permission`] rejects an authenticated caller whose role or
//! hedger does not satisfy a [`PermissionRequirement`] with `403`.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::Path;
use std::str::FromStr;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use axum::{
    extract::{Path as PathParams, Request, State},
    http::{header, HeaderValue, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::types::UserRole;

/// Shortest API key [`StaticTokens::insert`] accepts.
pub const MIN_TOKEN_LEN: usize = 32;

/// Authentication or authorisation failure, sent as the API's error envelope.
#[derive(Debug, Clone, Serialize)]
pub struct AuthError {
    #[serde(skip)]
    pub status: StatusCode,
    pub success: bool,
    pub code: String,
    pub error: String,
    pub timestamp: DateTime<Utc>,
}

impl AuthError {
    pub fn unauthorized(message: &str) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", message)
    }

    pub fn forbidden(message: &str) -> Self {
        Self::new(StatusCode::FORBIDDEN, "FORBIDDEN", message)
    }

    fn new(status: StatusCode, code: &str, message: &str) -> Self {
        Self {
            status,
            success: false,
            code: code.to_string(),
            error: message.to_string(),
            timestamp: Utc::now(),
        }
    }
}

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        let status = self.status;
        let mut response = (status, Json(self)).into_response();
        if status == StatusCode::UNAUTHORIZED {
            response
                .headers_mut()
                .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        response
    }
}

/// An authenticated caller.
#[derive(Debug, Clone)]
pub struct Session {
    pub session_id: Uuid,
    pub user_id: String,
    /// The hedger this caller may act for; `None` means every hedger.
    pub hedger_id: Option<String>,
    pub role: UserRole,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub last_activity: DateTime<Utc>,
}

impl Session {
    /// A session that does not expire, for API keys.
    pub fn non_expiring(user_id: &str, role: UserRole, hedger_id: Option<&str>) -> Self {
        let now = Utc::now();
        Self {
            session_id: Uuid::new_v4(),
            user_id: user_id.to_string(),
            hedger_id: hedger_id.map(str::to_string),
            role,
            created_at: now,
            expires_at: DateTime::<Utc>::MAX_UTC,
            last_activity: now,
        }
    }
}

/// Turns a bearer token into a [`Session`].
///
/// Implementations must not log the token, and should not leak through
/// timing which part of a token matched.
#[async_trait]
pub trait Authenticator: Send + Sync {
    /// The session for `token`, or `None` if it is unknown or expired.
    async fn authenticate(&self, token: &str) -> Option<Session>;
}

fn digest(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

/// Compare two digests without an early exit on the first differing byte.
fn digests_equal(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let diff = a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y));
    std::hint::black_box(diff) == 0
}

/// Error loading API keys.
#[derive(Debug, thiserror::Error)]
pub enum AuthConfigError {
    #[error("cannot read token file {path}: {source}")]
    Read {
        path: String,
        source: std::io::Error,
    },
    #[error("token file {path}: {message}")]
    Parse { path: String, message: String },
    #[error("API keys must be at least {MIN_TOKEN_LEN} characters (try `openssl rand -hex 32`)")]
    TooShort,
    #[error("the same API key is configured twice")]
    Duplicate,
}

/// Fixed API keys, held as SHA-256 digests.
#[derive(Default)]
pub struct StaticTokens {
    entries: Vec<([u8; 32], Session)>,
}

impl fmt::Debug for StaticTokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StaticTokens")
            .field("keys", &self.entries.len())
            .finish()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TokenFile {
    #[serde(default)]
    token: Vec<TokenEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TokenEntry {
    user_id: String,
    role: String,
    hedger_id: Option<String>,
    token: Option<String>,
    token_sha256: Option<String>,
}

impl StaticTokens {
    pub fn new() -> Self {
        Self::default()
    }

    /// Accept `token` for `session`.
    pub fn insert(&mut self, token: &str, session: Session) -> Result<(), AuthConfigError> {
        if token.len() < MIN_TOKEN_LEN {
            return Err(AuthConfigError::TooShort);
        }
        self.insert_sha256(digest(token), session)
    }

    /// Accept any token whose SHA-256 digest is `sha256`.
    pub fn insert_sha256(
        &mut self,
        sha256: [u8; 32],
        session: Session,
    ) -> Result<(), AuthConfigError> {
        if self.entries.iter().any(|(d, _)| digests_equal(d, &sha256)) {
            return Err(AuthConfigError::Duplicate);
        }
        self.entries.push((sha256, session));
        Ok(())
    }

    /// Load `[[token]]` entries from a TOML file. See
    /// `documentation/docs/api/authentication.md` for the format.
    pub fn from_toml_file(path: &Path) -> Result<Self, AuthConfigError> {
        let text = std::fs::read_to_string(path).map_err(|source| AuthConfigError::Read {
            path: path.to_string_lossy().into_owned(),
            source,
        })?;
        let mut tokens = Self::new();
        tokens.add_toml(&text, &path.to_string_lossy())?;
        Ok(tokens)
    }

    /// Add the `[[token]]` entries in `text`; `origin` names it in errors.
    pub fn add_toml(&mut self, text: &str, origin: &str) -> Result<(), AuthConfigError> {
        let parse = |message: String| AuthConfigError::Parse {
            path: origin.to_string(),
            message,
        };
        // The TOML error would quote the offending line, which may hold a key.
        let file: TokenFile =
            toml::from_str(text).map_err(|e| parse(format!("invalid TOML ({})", e.message())))?;
        if file.token.is_empty() {
            return Err(parse("no [[token]] entries".to_string()));
        }
        for (i, entry) in file.token.into_iter().enumerate() {
            let n = i + 1;
            let role = entry
                .role
                .parse::<UserRole>()
                .map_err(|e| parse(format!("token {n}: {e}")))?;
            let session = Session::non_expiring(&entry.user_id, role, entry.hedger_id.as_deref());
            let added = match (entry.token, entry.token_sha256) {
                (Some(token), None) => self.insert(&token, session),
                (None, Some(hex_digest)) => {
                    let bytes = hex::decode(hex_digest.trim())
                        .ok()
                        .and_then(|b| <[u8; 32]>::try_from(b).ok())
                        .ok_or_else(|| {
                            parse(format!("token {n}: token_sha256 must be 64 hex digits"))
                        })?;
                    self.insert_sha256(bytes, session)
                }
                _ => {
                    return Err(parse(format!(
                        "token {n}: set exactly one of `token` and `token_sha256`"
                    )))
                }
            };
            added.map_err(|e| parse(format!("token {n}: {e}")))?;
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The distinct roles the keys carry, sorted, for start-up logging.
    pub fn roles(&self) -> Vec<String> {
        let roles: HashSet<String> = self
            .entries
            .iter()
            .map(|(_, s)| format!("{:?}", s.role))
            .collect();
        let mut roles: Vec<_> = roles.into_iter().collect();
        roles.sort();
        roles
    }
}

#[async_trait]
impl Authenticator for StaticTokens {
    async fn authenticate(&self, token: &str) -> Option<Session> {
        let presented = digest(token);
        // Check every entry so the time taken does not depend on which matched.
        let mut found = None;
        for (d, session) in &self.entries {
            if digests_equal(d, &presented) {
                found = Some(session);
            }
        }
        found.cloned()
    }
}

/// In-memory store of expiring session tokens, keyed by token digest.
#[derive(Default)]
pub struct SessionStore {
    sessions: RwLock<HashMap<[u8; 32], Session>>,
}

impl fmt::Debug for SessionStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionStore").finish_non_exhaustive()
    }
}

/// The fixed tokens [`SessionStore::with_demo_sessions`] accepts, with roles.
pub const DEMO_TOKENS: [(&str, &str, UserRole); 4] = [
    ("demo-cfo-token", "cfo@pharma.com", UserRole::CFO),
    (
        "demo-treasury-token",
        "treasury@pharma.com",
        UserRole::Treasury,
    ),
    ("demo-cro-token", "cro@pharma.com", UserRole::CRO),
    (
        "demo-observer-token",
        "observer@pharma.com",
        UserRole::Observer,
    ),
];

impl SessionStore {
    /// An empty store: no token is accepted until a session is created.
    pub fn new() -> Self {
        Self::default()
    }

    /// A store that also accepts the well-known [`DEMO_TOKENS`] for
    /// `HEDGE-PHARMA-001`, valid for eight hours. For local demos only:
    /// anyone who has read this source can use them.
    pub fn with_demo_sessions() -> Self {
        let store = Self::new();
        {
            let mut sessions = store.sessions.write().unwrap();
            for (token, user_id, role) in DEMO_TOKENS {
                let now = Utc::now();
                sessions.insert(
                    digest(token),
                    Session {
                        session_id: Uuid::new_v4(),
                        user_id: user_id.to_string(),
                        hedger_id: Some("HEDGE-PHARMA-001".to_string()),
                        role,
                        created_at: now,
                        expires_at: now + Duration::hours(8),
                        last_activity: now,
                    },
                );
            }
        }
        store
    }

    /// Validate a token and return the session
    pub fn validate_token(&self, token: &str) -> Option<Session> {
        let sessions = self.sessions.read().unwrap();
        sessions
            .get(&digest(token))
            .cloned()
            .filter(|s| s.expires_at > Utc::now())
    }

    /// Create a new session
    pub fn create_session(
        &self,
        user_id: &str,
        hedger_id: &str,
        role: UserRole,
        ttl_hours: i64,
    ) -> (String, Session) {
        let now = Utc::now();
        let session = Session {
            session_id: Uuid::new_v4(),
            user_id: user_id.to_string(),
            hedger_id: Some(hedger_id.to_string()),
            role,
            created_at: now,
            expires_at: now + Duration::hours(ttl_hours),
            last_activity: now,
        };

        let token = format!("session-{}", Uuid::new_v4());
        let mut sessions = self.sessions.write().unwrap();
        sessions.insert(digest(&token), session.clone());

        (token, session)
    }

    /// Invalidate a session
    pub fn invalidate(&self, token: &str) {
        let mut sessions = self.sessions.write().unwrap();
        sessions.remove(&digest(token));
    }

    /// Update last activity timestamp
    pub fn touch(&self, token: &str) {
        let mut sessions = self.sessions.write().unwrap();
        if let Some(session) = sessions.get_mut(&digest(token)) {
            session.last_activity = Utc::now();
        }
    }

    /// Clean up expired sessions
    pub fn cleanup_expired(&self) {
        let mut sessions = self.sessions.write().unwrap();
        let now = Utc::now();
        sessions.retain(|_, s| s.expires_at > now);
    }
}

#[async_trait]
impl Authenticator for SessionStore {
    async fn authenticate(&self, token: &str) -> Option<Session> {
        let session = self.validate_token(token)?;
        self.touch(token);
        Some(session)
    }
}

/// The authenticated caller, added to request extensions by [`auth_middleware`].
#[derive(Debug, Clone)]
pub struct AuthInfo {
    pub session: Session,
}

fn bearer_token(request: &Request) -> Option<&str> {
    let value = request
        .headers()
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?;
    let (scheme, token) = value.split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then_some(token)
}

/// Require a valid bearer token; `401` otherwise.
pub async fn auth_middleware(
    State(authenticator): State<Arc<dyn Authenticator>>,
    mut request: Request,
    next: Next,
) -> Result<Response, AuthError> {
    let Some(token) = bearer_token(&request) else {
        return Err(AuthError::unauthorized(
            "missing `Authorization: Bearer <token>` header",
        ));
    };
    let Some(session) = authenticator.authenticate(token).await else {
        return Err(AuthError::unauthorized("invalid or expired token"));
    };
    request.extensions_mut().insert(AuthInfo { session });
    Ok(next.run(request).await)
}

/// Require the caller from [`auth_middleware`] to satisfy `requirement`,
/// checked against the route's `hedger_id` path parameter if it has one.
/// `401` if there is no authenticated caller, `403` if the check fails.
pub async fn require_permission(
    State(requirement): State<PermissionRequirement>,
    params: Option<PathParams<HashMap<String, String>>>,
    request: Request,
    next: Next,
) -> Result<Response, AuthError> {
    let Some(auth) = request.extensions().get::<AuthInfo>() else {
        return Err(AuthError::unauthorized("authentication required"));
    };
    let hedger = params.as_ref().and_then(|p| p.0.get("hedger_id"));
    if !requirement.check(auth, hedger.map(String::as_str)) {
        return Err(AuthError::forbidden(
            "this token's role or hedger does not allow this request",
        ));
    }
    Ok(next.run(request).await)
}

/// Permission requirements for endpoints
#[derive(Debug, Clone)]
pub struct PermissionRequirement {
    pub allowed_roles: Vec<UserRole>,
    pub require_same_hedger: bool,
}

const ALL_ROLES: [UserRole; 6] = [
    UserRole::CFO,
    UserRole::CRO,
    UserRole::Treasury,
    UserRole::FPAnalyst,
    UserRole::Compliance,
    UserRole::Observer,
];

impl PermissionRequirement {
    pub fn any_authenticated() -> Self {
        Self {
            allowed_roles: ALL_ROLES.to_vec(),
            require_same_hedger: false,
        }
    }

    /// Any role, but only for the caller's own hedger.
    pub fn portfolio_view() -> Self {
        Self {
            allowed_roles: ALL_ROLES.to_vec(),
            require_same_hedger: true,
        }
    }

    pub fn trading() -> Self {
        Self {
            allowed_roles: vec![UserRole::CFO, UserRole::Treasury],
            require_same_hedger: true,
        }
    }

    pub fn routing_control() -> Self {
        Self {
            allowed_roles: vec![UserRole::CFO, UserRole::CRO],
            require_same_hedger: true,
        }
    }

    pub fn compliance_view() -> Self {
        Self {
            allowed_roles: vec![UserRole::CFO, UserRole::CRO, UserRole::Compliance],
            require_same_hedger: false,
        }
    }

    /// Check if the auth info satisfies the requirement
    pub fn check(&self, auth: &AuthInfo, target_hedger: Option<&str>) -> bool {
        if !self.allowed_roles.contains(&auth.session.role) {
            return false;
        }
        if self.require_same_hedger {
            if let (Some(own), Some(target)) = (&auth.session.hedger_id, target_hedger) {
                if own != target {
                    return false;
                }
            }
        }
        true
    }
}

impl FromStr for UserRole {
    type Err = String;

    /// Case-insensitive: `cfo`, `cro`, `treasury`, `fp_analyst` (or
    /// `fpanalyst`), `compliance`, `observer`.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let normalised: String = s
            .chars()
            .filter(|c| !matches!(c, '_' | '-' | ' '))
            .flat_map(char::to_lowercase)
            .collect();
        match normalised.as_str() {
            "cfo" => Ok(UserRole::CFO),
            "cro" => Ok(UserRole::CRO),
            "treasury" => Ok(UserRole::Treasury),
            "fpanalyst" => Ok(UserRole::FPAnalyst),
            "compliance" => Ok(UserRole::Compliance),
            "observer" => Ok(UserRole::Observer),
            _ => Err(format!(
                "unknown role `{s}` (expected cfo, cro, treasury, fp_analyst, compliance or observer)"
            )),
        }
    }
}

/// Login request
#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

/// Login response
#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub user_id: String,
    pub hedger_id: String,
    pub role: String,
    pub expires_at: DateTime<Utc>,
}

/// Logout response
#[derive(Debug, Serialize)]
pub struct LogoutResponse {
    pub success: bool,
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    fn auth_for(store: &SessionStore, token: &str) -> AuthInfo {
        AuthInfo {
            session: store.validate_token(token).unwrap(),
        }
    }

    #[test]
    fn a_new_store_accepts_no_demo_token() {
        let store = SessionStore::new();
        for (token, _, _) in DEMO_TOKENS {
            assert!(store.validate_token(token).is_none(), "{token}");
        }
        assert!(SessionStore::default()
            .validate_token("demo-cfo-token")
            .is_none());
    }

    #[test]
    fn demo_sessions_are_opt_in() {
        let store = SessionStore::with_demo_sessions();
        let session = store.validate_token("demo-cfo-token").unwrap();
        assert_eq!(session.role, UserRole::CFO);
        assert_eq!(session.hedger_id.as_deref(), Some("HEDGE-PHARMA-001"));
        assert!(store.validate_token("demo-treasury-token").is_some());
        assert!(store.validate_token("demo-cro-token").is_some());
        assert!(store.validate_token("invalid-token").is_none());
    }

    #[test]
    fn test_session_creation_and_invalidation() {
        let store = SessionStore::new();
        let (token, session) =
            store.create_session("test@example.com", "TEST-HEDGER", UserRole::Treasury, 8);
        assert!(!token.is_empty());
        assert_eq!(session.user_id, "test@example.com");
        assert_eq!(session.hedger_id.as_deref(), Some("TEST-HEDGER"));
        assert_eq!(session.role, UserRole::Treasury);
        assert!(store.validate_token(&token).is_some());

        store.invalidate(&token);
        assert!(store.validate_token(&token).is_none());
    }

    #[test]
    fn expired_sessions_are_rejected() {
        let store = SessionStore::new();
        let (token, _) = store.create_session("u", "H", UserRole::CFO, -1);
        assert!(store.validate_token(&token).is_none());
    }

    #[test]
    fn test_permission_requirements() {
        let store = SessionStore::with_demo_sessions();
        let auth = auth_for(&store, "demo-cfo-token");

        let trading_req = PermissionRequirement::trading();
        assert!(trading_req.check(&auth, Some("HEDGE-PHARMA-001")));
        assert!(PermissionRequirement::routing_control().check(&auth, Some("HEDGE-PHARMA-001")));
        assert!(!trading_req.check(&auth, Some("OTHER-HEDGER")));
        assert!(!PermissionRequirement::portfolio_view().check(&auth, Some("OTHER-HEDGER")));
    }

    #[test]
    fn test_observer_permissions() {
        let store = SessionStore::with_demo_sessions();
        let auth = auth_for(&store, "demo-observer-token");
        assert!(!PermissionRequirement::trading().check(&auth, Some("HEDGE-PHARMA-001")));
        assert!(PermissionRequirement::any_authenticated().check(&auth, None));
    }

    #[test]
    fn a_token_without_a_hedger_may_act_for_any_hedger() {
        let auth = AuthInfo {
            session: Session::non_expiring("ops", UserRole::Treasury, None),
        };
        assert!(PermissionRequirement::trading().check(&auth, Some("ANY")));
    }

    #[tokio::test]
    async fn static_tokens_match_only_the_exact_key() {
        let mut tokens = StaticTokens::new();
        tokens
            .insert(KEY, Session::non_expiring("ops", UserRole::CFO, None))
            .unwrap();
        assert_eq!(tokens.authenticate(KEY).await.unwrap().user_id, "ops");
        assert!(tokens.authenticate(&KEY[..31]).await.is_none());
        assert!(tokens.authenticate(&format!("{KEY}x")).await.is_none());
        assert!(tokens.authenticate("").await.is_none());
        assert!(!format!("{tokens:?}").contains(KEY));
    }

    #[test]
    fn short_and_duplicate_keys_are_rejected() {
        let mut tokens = StaticTokens::new();
        let s = || Session::non_expiring("ops", UserRole::CFO, None);
        assert!(matches!(
            tokens.insert("short", s()),
            Err(AuthConfigError::TooShort)
        ));
        tokens.insert(KEY, s()).unwrap();
        assert!(matches!(
            tokens.insert(KEY, s()),
            Err(AuthConfigError::Duplicate)
        ));
    }

    #[tokio::test]
    async fn token_file_entries_carry_role_and_hedger() {
        let observer_key = "observer-key-observer-key-observer-key";
        let text = format!(
            r#"
[[token]]
user_id = "treasury@example.com"
role = "treasury"
hedger_id = "HEDGE-PHARMA-001"
token = "{KEY}"

[[token]]
user_id = "observer@example.com"
role = "Observer"
token_sha256 = "{}"
"#,
            hex::encode(digest(observer_key))
        );
        let mut tokens = StaticTokens::new();
        tokens.add_toml(&text, "tokens.toml").unwrap();
        assert_eq!(tokens.len(), 2);

        let t = tokens.authenticate(KEY).await.unwrap();
        assert_eq!(t.role, UserRole::Treasury);
        assert_eq!(t.hedger_id.as_deref(), Some("HEDGE-PHARMA-001"));
        let o = tokens.authenticate(observer_key).await.unwrap();
        assert_eq!(o.role, UserRole::Observer);
        assert_eq!(o.hedger_id, None);
        assert_eq!(tokens.roles(), ["Observer", "Treasury"]);
    }

    #[test]
    fn token_file_errors_do_not_echo_the_key() {
        let mut tokens = StaticTokens::new();
        let bad_role = format!("[[token]]\nuser_id = \"u\"\nrole = \"admin\"\ntoken = \"{KEY}\"\n");
        let err = tokens.add_toml(&bad_role, "f").unwrap_err().to_string();
        assert!(err.contains("unknown role `admin`"), "{err}");
        assert!(!err.contains(KEY));

        let broken = format!("[[token]]\nuser_id = \"u\"\ntoken = {KEY}\n");
        let err = tokens.add_toml(&broken, "f").unwrap_err().to_string();
        assert!(!err.contains(KEY), "{err}");

        let both = format!(
            "[[token]]\nuser_id = \"u\"\nrole = \"cfo\"\ntoken = \"{KEY}\"\ntoken_sha256 = \"00\"\n"
        );
        let err = tokens.add_toml(&both, "f").unwrap_err().to_string();
        assert!(err.contains("exactly one"), "{err}");

        assert!(tokens.add_toml("", "f").is_err());
    }

    #[test]
    fn roles_parse_case_insensitively() {
        assert_eq!("CFO".parse::<UserRole>().unwrap(), UserRole::CFO);
        assert_eq!(
            "fp_analyst".parse::<UserRole>().unwrap(),
            UserRole::FPAnalyst
        );
        assert_eq!(
            "FPAnalyst".parse::<UserRole>().unwrap(),
            UserRole::FPAnalyst
        );
        assert!("root".parse::<UserRole>().is_err());
    }
}
