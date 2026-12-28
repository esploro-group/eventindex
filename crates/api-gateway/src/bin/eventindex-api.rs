//! `eventindex-api`: serve the CFO/CRO terminal REST API (portfolio, surfaces,
//! orders, analytics) over HTTP using the bundled demo dataset.
//!
//! ```text
//! cargo run -p api-gateway --bin eventindex-api -- --port 8080
//! curl -s localhost:8080/api/v1/portfolio/HEDGE-PHARMA-001/summary
//! ```
//!
//! Order endpoints run the compliance router's pre-trade check and acknowledge
//! orders that pass, but do not route anything to a venue.

use std::path::PathBuf;
use std::sync::Arc;

use api_gateway::{
    create_combined_router, AnalyticsState, AppState, EventCalendar, PortfolioService,
};
use clap::Parser;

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
    let app = create_combined_router(
        Arc::new(state),
        Arc::new(AnalyticsState::with_sample_data()),
    );
    let listener = tokio::net::TcpListener::bind((args.host.as_str(), args.port)).await?;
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
