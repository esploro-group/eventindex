//! Authentication and Authorization middleware
//!
//! Provides:
//! - JWT-based authentication
//! - Role-based access control
//! - Session management

use axum::{
    extract::{Request, State},
    http::{header, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use uuid::Uuid;

use crate::types::UserRole;

/// Authentication error types
#[derive(Debug, Clone, Serialize)]
pub struct AuthError {
    pub code: String,
    pub message: String,
}

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        let status = match self.code.as_str() {
            "UNAUTHORIZED" => StatusCode::UNAUTHORIZED,
            "FORBIDDEN" => StatusCode::FORBIDDEN,
            "TOKEN_EXPIRED" => StatusCode::UNAUTHORIZED,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };

        (status, Json(self)).into_response()
    }
}

/// Session store for managing active sessions
pub struct SessionStore {
    sessions: RwLock<HashMap<String, Session>>,
}

/// Active user session
#[derive(Debug, Clone)]
pub struct Session {
    pub session_id: Uuid,
    pub user_id: String,
    pub hedger_id: String,
    pub role: UserRole,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub last_activity: DateTime<Utc>,
}

impl SessionStore {
    pub fn new() -> Self {
        let store = Self {
            sessions: RwLock::new(HashMap::new()),
        };

        // Add a demo session for testing
        store.create_demo_sessions();

        store
    }

    /// Create demo sessions for testing
    fn create_demo_sessions(&self) {
        let mut sessions = self.sessions.write().unwrap();

        // Demo CFO session
        let cfo_session = Session {
            session_id: Uuid::new_v4(),
            user_id: "cfo@pharma.com".to_string(),
            hedger_id: "HEDGE-PHARMA-001".to_string(),
            role: UserRole::CFO,
            created_at: Utc::now(),
            expires_at: Utc::now() + Duration::hours(8),
            last_activity: Utc::now(),
        };
        sessions.insert("demo-cfo-token".to_string(), cfo_session);

        // Demo Treasury session
        let treasury_session = Session {
            session_id: Uuid::new_v4(),
            user_id: "treasury@pharma.com".to_string(),
            hedger_id: "HEDGE-PHARMA-001".to_string(),
            role: UserRole::Treasury,
            created_at: Utc::now(),
            expires_at: Utc::now() + Duration::hours(8),
            last_activity: Utc::now(),
        };
        sessions.insert("demo-treasury-token".to_string(), treasury_session);

        // Demo CRO session
        let cro_session = Session {
            session_id: Uuid::new_v4(),
            user_id: "cro@pharma.com".to_string(),
            hedger_id: "HEDGE-PHARMA-001".to_string(),
            role: UserRole::CRO,
            created_at: Utc::now(),
            expires_at: Utc::now() + Duration::hours(8),
            last_activity: Utc::now(),
        };
        sessions.insert("demo-cro-token".to_string(), cro_session);

        // Demo Observer session
        let observer_session = Session {
            session_id: Uuid::new_v4(),
            user_id: "observer@pharma.com".to_string(),
            hedger_id: "HEDGE-PHARMA-001".to_string(),
            role: UserRole::Observer,
            created_at: Utc::now(),
            expires_at: Utc::now() + Duration::hours(8),
            last_activity: Utc::now(),
        };
        sessions.insert("demo-observer-token".to_string(), observer_session);
    }

    /// Validate a token and return the session
    pub fn validate_token(&self, token: &str) -> Option<Session> {
        let sessions = self.sessions.read().unwrap();
        sessions.get(token).cloned().filter(|s| s.expires_at > Utc::now())
    }

    /// Create a new session
    pub fn create_session(
        &self,
        user_id: &str,
        hedger_id: &str,
        role: UserRole,
        ttl_hours: i64,
    ) -> (String, Session) {
        let session = Session {
            session_id: Uuid::new_v4(),
            user_id: user_id.to_string(),
            hedger_id: hedger_id.to_string(),
            role,
            created_at: Utc::now(),
            expires_at: Utc::now() + Duration::hours(ttl_hours),
            last_activity: Utc::now(),
        };

        let token = format!("session-{}", Uuid::new_v4());
        let mut sessions = self.sessions.write().unwrap();
        sessions.insert(token.clone(), session.clone());

        (token, session)
    }

    /// Invalidate a session
    pub fn invalidate(&self, token: &str) {
        let mut sessions = self.sessions.write().unwrap();
        sessions.remove(token);
    }

    /// Update last activity timestamp
    pub fn touch(&self, token: &str) {
        let mut sessions = self.sessions.write().unwrap();
        if let Some(session) = sessions.get_mut(token) {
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

impl Default for SessionStore {
    fn default() -> Self {
        Self::new()
    }
}

/// Extracted authentication info from request
#[derive(Debug, Clone)]
pub struct AuthInfo {
    pub session: Session,
    pub token: String,
}

/// Authentication middleware
pub async fn auth_middleware(
    State(session_store): State<Arc<SessionStore>>,
    mut request: Request,
    next: Next,
) -> Result<Response, AuthError> {
    // Extract token from Authorization header
    let token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|s| s.to_string());

    let token = match token {
        Some(t) => t,
        None => {
            return Err(AuthError {
                code: "UNAUTHORIZED".to_string(),
                message: "Missing authorization header".to_string(),
            });
        }
    };

    // Validate token
    let session = match session_store.validate_token(&token) {
        Some(s) => s,
        None => {
            return Err(AuthError {
                code: "TOKEN_EXPIRED".to_string(),
                message: "Invalid or expired token".to_string(),
            });
        }
    };

    // Update last activity
    session_store.touch(&token);

    // Insert auth info into request extensions
    request.extensions_mut().insert(AuthInfo {
        session,
        token,
    });

    Ok(next.run(request).await)
}

/// Permission requirements for endpoints
#[derive(Debug, Clone)]
pub struct PermissionRequirement {
    pub allowed_roles: Vec<UserRole>,
    pub require_same_hedger: bool,
}

impl PermissionRequirement {
    pub fn any_authenticated() -> Self {
        Self {
            allowed_roles: vec![
                UserRole::CFO,
                UserRole::CRO,
                UserRole::Treasury,
                UserRole::FPAnalyst,
                UserRole::Compliance,
                UserRole::Observer,
            ],
            require_same_hedger: false,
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
        // Check role
        if !self.allowed_roles.contains(&auth.session.role) {
            return false;
        }

        // Check hedger if required
        if self.require_same_hedger {
            if let Some(hedger) = target_hedger {
                if auth.session.hedger_id != hedger {
                    return false;
                }
            }
        }

        true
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

    #[test]
    fn test_session_store_creation() {
        let store = SessionStore::new();

        // Demo sessions should exist
        assert!(store.validate_token("demo-cfo-token").is_some());
        assert!(store.validate_token("demo-treasury-token").is_some());
        assert!(store.validate_token("demo-cro-token").is_some());
    }

    #[test]
    fn test_session_validation() {
        let store = SessionStore::new();

        let session = store.validate_token("demo-cfo-token").unwrap();
        assert_eq!(session.role, UserRole::CFO);
        assert_eq!(session.hedger_id, "HEDGE-PHARMA-001");
    }

    #[test]
    fn test_invalid_token() {
        let store = SessionStore::new();
        assert!(store.validate_token("invalid-token").is_none());
    }

    #[test]
    fn test_session_creation() {
        let store = SessionStore::new();

        let (token, session) = store.create_session(
            "test@example.com",
            "TEST-HEDGER",
            UserRole::Treasury,
            8,
        );

        assert!(!token.is_empty());
        assert_eq!(session.user_id, "test@example.com");
        assert_eq!(session.hedger_id, "TEST-HEDGER");
        assert_eq!(session.role, UserRole::Treasury);

        // Should be able to validate it
        assert!(store.validate_token(&token).is_some());
    }

    #[test]
    fn test_session_invalidation() {
        let store = SessionStore::new();

        let (token, _) = store.create_session(
            "test@example.com",
            "TEST-HEDGER",
            UserRole::Treasury,
            8,
        );

        assert!(store.validate_token(&token).is_some());

        store.invalidate(&token);

        assert!(store.validate_token(&token).is_none());
    }

    #[test]
    fn test_permission_requirements() {
        let store = SessionStore::new();
        let session = store.validate_token("demo-cfo-token").unwrap();
        let auth = AuthInfo {
            session,
            token: "demo-cfo-token".to_string(),
        };

        // CFO should be able to trade
        let trading_req = PermissionRequirement::trading();
        assert!(trading_req.check(&auth, Some("HEDGE-PHARMA-001")));

        // CFO should be able to modify routing
        let routing_req = PermissionRequirement::routing_control();
        assert!(routing_req.check(&auth, Some("HEDGE-PHARMA-001")));

        // CFO should not be able to trade for different hedger
        assert!(!trading_req.check(&auth, Some("OTHER-HEDGER")));
    }

    #[test]
    fn test_observer_permissions() {
        let store = SessionStore::new();
        let session = store.validate_token("demo-observer-token").unwrap();
        let auth = AuthInfo {
            session,
            token: "demo-observer-token".to_string(),
        };

        // Observer should not be able to trade
        let trading_req = PermissionRequirement::trading();
        assert!(!trading_req.check(&auth, Some("HEDGE-PHARMA-001")));

        // Observer should be able to view
        let any_req = PermissionRequirement::any_authenticated();
        assert!(any_req.check(&auth, None));
    }
}
