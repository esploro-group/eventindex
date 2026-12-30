//! `eventindex-api`: serve the CFO/CRO terminal REST API (portfolio, surfaces,
//! orders, analytics) over HTTP using the bundled demo dataset.
//!
//! ```text
//! cargo run -p api-gateway --bin eventindex-api -- --port 8080
//! curl -s localhost:8080/api/v1/portfolio/HEDGE-PHARMA-001/summary
//!
//! export EVENTINDEX_API_TOKEN=$(openssl rand -hex 32)
//! cargo run -p api-gateway --bin eventindex-api -- --auth static-token
//! curl -s -H "Authorization: Bearer $EVENTINDEX_API_TOKEN" \
//!     localhost:8080/api/v1/portfolio/HEDGE-PHARMA-001/summary
//! ```
//!
//! Without authentication the server only binds loopback addresses, unless
//! `--insecure-allow-no-auth` is passed. Browsers may call it only from the
//! origins given with `--cors-origin`.
//!
//! Order endpoints run the compliance router's pre-trade check and acknowledge
//! orders that pass, but do not route anything to a venue.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{bail, Context};
use api_gateway::{
    check_bind, create_combined_router_with, AnalyticsState, ApiSecurity, AppState, EventCalendar,
    PortfolioService, Session, SessionStore, StaticTokens, UserRole,
};
use clap::{Parser, ValueEnum};

/// Environment variable holding a single API key with full access.
const TOKEN_ENV: &str = "EVENTINDEX_API_TOKEN";

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum AuthMode {
    /// No authentication; loopback addresses only unless --insecure-allow-no-auth.
    None,
    /// API keys from EVENTINDEX_API_TOKEN and/or --token-file.
    StaticToken,
    /// The well-known demo tokens (demo-cfo-token, ...). Local demos only.
    Demo,
}

#[derive(Debug, Parser)]
#[command(
    name = "eventindex-api",
    version,
    about = "EventIndex terminal REST API (demo dataset)"
)]
struct Args {
    /// Interface to bind.
    #[arg(long, env = "API_HOST", default_value = "127.0.0.1")]
    host: String,
    /// Port to bind.
    #[arg(long, env = "API_PORT", default_value_t = 8080)]
    port: u16,
    /// JSON or CSV file of scheduled events to list instead of the demo surfaces.
    #[arg(long, env = "EVENTINDEX_EVENTS")]
    events: Option<PathBuf>,
    /// How callers authenticate. Default: static-token if EVENTINDEX_API_TOKEN
    /// or --token-file is set, otherwise none.
    #[arg(long, env = "EVENTINDEX_API_AUTH", value_enum)]
    auth: Option<AuthMode>,
    /// TOML file of API keys with roles and hedgers (`[[token]]` entries).
    #[arg(long, env = "EVENTINDEX_API_TOKEN_FILE")]
    token_file: Option<PathBuf>,
    /// Browser origin allowed to call the API, such as
    /// https://terminal.example.com. Repeat for more (comma-separated in the
    /// environment variable). Default: none.
    #[arg(
        long = "cors-origin",
        env = "EVENTINDEX_API_CORS_ORIGINS",
        value_delimiter = ','
    )]
    cors_origins: Vec<String>,
    /// Serve without authentication on a non-loopback address. Only for a
    /// server behind another layer that authenticates every request.
    #[arg(long, env = "EVENTINDEX_API_INSECURE_ALLOW_NO_AUTH")]
    insecure_allow_no_auth: bool,
}

/// The security policy from the arguments, and whether it really
/// authenticates callers (demo tokens do not count).
fn security(args: &Args) -> anyhow::Result<(ApiSecurity, bool)> {
    let env_token = std::env::var(TOKEN_ENV).ok().filter(|t| !t.is_empty());
    let has_keys = env_token.is_some() || args.token_file.is_some();
    let mode = args.auth.unwrap_or(if has_keys {
        AuthMode::StaticToken
    } else {
        AuthMode::None
    });

    let (security, authenticated) = match mode {
        AuthMode::None | AuthMode::Demo if has_keys => {
            let name = mode.to_possible_value().expect("not skipped");
            bail!(
                "--auth {} ignores {TOKEN_ENV} and --token-file; unset them or use --auth static-token",
                name.get_name()
            )
        }
        AuthMode::None => {
            tracing::warn!("authentication is off (--auth none): every route is open");
            (ApiSecurity::default(), false)
        }
        AuthMode::StaticToken => {
            let mut tokens = match &args.token_file {
                Some(path) => StaticTokens::from_toml_file(path)?,
                None => StaticTokens::new(),
            };
            if let Some(token) = env_token {
                let session = Session::non_expiring(TOKEN_ENV, UserRole::CFO, None);
                tokens
                    .insert(&token, session)
                    .with_context(|| format!("{TOKEN_ENV} rejected"))?;
            }
            if tokens.is_empty() {
                bail!("--auth static-token needs {TOKEN_ENV} or --token-file");
            }
            tracing::info!(
                "authentication: static-token, {} key(s), roles {}",
                tokens.len(),
                tokens.roles().join(", ")
            );
            (ApiSecurity::authenticated(Arc::new(tokens)), true)
        }
        AuthMode::Demo => {
            tracing::warn!(
                "authentication: demo. The published tokens demo-cfo-token, \
                 demo-treasury-token, demo-cro-token and demo-observer-token are accepted"
            );
            let store = SessionStore::with_demo_sessions();
            (ApiSecurity::authenticated(Arc::new(store)), false)
        }
    };
    let security = security
        .with_cors_origins(&args.cors_origins)
        .map_err(anyhow::Error::msg)?;
    Ok((security, authenticated))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let args = Args::parse();
    let state = match &args.events {
        Some(path) => {
            let calendar = EventCalendar::load(path)?;
            tracing::info!(
                "listing {} events from {} (sha256 {})",
                calendar.events().len(),
                path.display(),
                calendar.sha256()
            );
            AppState::with_portfolio(PortfolioService::with_events(calendar))
        }
        None => AppState::new(),
    };
    let (security, authenticated) = security(&args)?;
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((args.host.as_str(), args.port))
        .await
        .with_context(|| format!("cannot resolve --host {}", args.host))?
        .collect();
    check_bind(&addrs, authenticated, args.insecure_allow_no_auth).map_err(anyhow::Error::msg)?;
    if !authenticated && addrs.iter().any(|a| !a.ip().is_loopback()) {
        tracing::warn!(
            "--insecure-allow-no-auth: serving without authentication on a network address"
        );
    }
    if !security.cors_allowed_origins.is_empty() {
        tracing::info!("CORS origins: {:?}", security.cors_allowed_origins);
    }

    let app = create_combined_router_with(
        Arc::new(state),
        Arc::new(AnalyticsState::with_sample_data()),
        &security,
    );
    let listener = tokio::net::TcpListener::bind(&addrs[..]).await?;
    tracing::info!(
        "eventindex-api listening on http://{}",
        listener.local_addr()?
    );
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
