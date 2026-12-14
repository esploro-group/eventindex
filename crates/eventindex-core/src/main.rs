mod config;
mod modules;
mod orchestrator;

use anyhow::Result;
use clap::{Arg, Command};
use std::path::PathBuf;
use tracing::{error, info};

#[tokio::main]
async fn main() -> Result<()> {
    // Parse command line arguments
    let matches = Command::new("eventindex")
        .version("0.1.0")
        .about("EventIndex enterprise hedging platform")
        .arg(
            Arg::new("config")
                .short('c')
                .long("config")
                .value_name("FILE")
                .help("Configuration file path")
                .default_value("eventindex.toml"),
        )
        .arg(
            Arg::new("features")
                .short('f')
                .long("features")
                .value_name("FEATURES")
                .help("Comma-separated list of features to enable")
                .default_value("orchestrator"),
        )
        .arg(
            Arg::new("log-level")
                .short('l')
                .long("log-level")
                .value_name("LEVEL")
                .help("Log level (trace, debug, info, warn, error)")
                .default_value("info"),
        )
        .get_matches();

    // Initialize tracing: RUST_LOG wins, otherwise --log-level.
    let log_level = matches
        .get_one::<String>("log-level")
        .map(String::as_str)
        .unwrap_or("info");
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(log_level)),
        )
        .json()
        .init();

    // Get configuration file path
    let config_path = matches
        .get_one::<String>("config")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("eventindex.toml"));

    // Parse features
    let features: Vec<String> = matches
        .get_one::<String>("features")
        .unwrap()
        .split(',')
        .map(|s| s.trim().to_string())
        .collect();

    info!("Starting EventIndex with features: {:?}", features);

    // Load configuration
    let config = config::Config::load(&config_path)?;
    info!("Configuration loaded from: {}", config_path.display());

    // Create and start orchestrator
    let orchestrator = orchestrator::Orchestrator::new(config, features).await?;

    info!("EventIndex orchestrator initialized");

    // Run the orchestrator
    match orchestrator.run().await {
        Ok(_) => {
            info!("EventIndex shut down gracefully");
            Ok(())
        }
        Err(e) => {
            error!("EventIndex encountered an error: {}", e);
            Err(e)
        }
    }
}
