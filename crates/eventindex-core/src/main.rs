mod config;
mod keys;
mod modules;
mod orchestrator;

use anyhow::Result;
use clap::{Arg, ArgMatches, Command};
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
                .global(true)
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
                .global(true)
                .default_value("info"),
        )
        .subcommand(
            Command::new("keys")
                .about("Manage the signing keys in [crypto].keystore_path")
                .subcommand_required(true)
                .subcommand(
                    Command::new("rotate")
                        .about(
                            "Replace a domain's signing key; the old public key is kept, \
                             verify-only. Restart the orchestrator to sign with the new key.",
                        )
                        .arg(
                            Arg::new("domain")
                                .long("domain")
                                .value_name("DOMAIN")
                                .required(true)
                                .value_parser(eventindex_shared::KEY_DOMAINS),
                        ),
                )
                .subcommand(
                    Command::new("export-public")
                        .about(
                            "Write every current and retired public key as JSON. \
                             Reads no private key.",
                        )
                        .arg(
                            Arg::new("output")
                                .short('o')
                                .long("output")
                                .value_name("FILE")
                                .help("Write to FILE instead of standard output"),
                        ),
                ),
        )
        .get_matches();

    // Initialize tracing: RUST_LOG wins, otherwise --log-level.
    let log_level = matches
        .get_one::<String>("log-level")
        .map(String::as_str)
        .unwrap_or("info");
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(log_level));
    let subscriber = tracing_subscriber::fmt().with_env_filter(filter).json();
    if matches.subcommand_name() == Some("keys") {
        // `keys` commands print JSON on standard output; keep logs apart.
        subscriber.with_writer(std::io::stderr).init();
    } else {
        subscriber.init();
    }

    // Get configuration file path
    let config_path = matches
        .get_one::<String>("config")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("eventindex.toml"));

    if let Some(("keys", keys_matches)) = matches.subcommand() {
        let config = config::Config::load(&config_path)?;
        return run_keys_command(&config, keys_matches);
    }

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

fn run_keys_command(config: &config::Config, matches: &ArgMatches) -> Result<()> {
    if config.crypto.key_derivation_seed.is_some() || std::env::var_os(keys::SEED_ENV).is_some() {
        eprintln!(
            "note: a key derivation seed is configured, so the orchestrator does not use the keystore at {}",
            config.crypto.keystore_path
        );
    }
    match matches.subcommand() {
        Some(("rotate", args)) => {
            let domain = args
                .get_one::<String>("domain")
                .expect("--domain is required");
            let outcome = keys::rotate(&config.crypto, domain)?;
            println!("{}", serde_json::to_string_pretty(&outcome)?);
            eprintln!(
                "Rotated '{}' from key {} to {}. Restart the orchestrator to sign with the new key.",
                outcome.domain, outcome.old_key_id, outcome.new_key_id
            );
            Ok(())
        }
        Some(("export-public", args)) => {
            let export = keys::export_public(&config.crypto)?;
            let json = serde_json::to_string_pretty(&export)? + "\n";
            match args.get_one::<String>("output") {
                Some(path) => std::fs::write(path, json)?,
                None => print!("{json}"),
            }
            Ok(())
        }
        _ => unreachable!("clap requires a keys subcommand"),
    }
}
