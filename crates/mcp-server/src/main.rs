use std::path::PathBuf;

use clap::Parser;
use eventindex_mcp::{blocked_taxonomies_from_config, policy_with_extra_blocks, EventIndexMcp};
use rmcp::{transport::stdio, ServiceExt};

/// EventIndex MCP server (stdio transport).
#[derive(Debug, Parser)]
#[command(name = "eventindex-mcp", version, about)]
struct Args {
    /// Optional eventindex.toml; `[modules.compliance_router].blocked_taxonomies`
    /// is added to the default compliance policy.
    #[arg(short, long, env = "EVENTINDEX_CONFIG")]
    config: Option<PathBuf>,

    /// Print the tool catalogue as JSON and exit.
    #[arg(long)]
    list_tools: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // stdout carries the MCP protocol; logs must go to stderr.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()),
        )
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    let args = Args::parse();
    let extra = match &args.config {
        Some(path) => blocked_taxonomies_from_config(path)?,
        None => Vec::new(),
    };
    let server = EventIndexMcp::new(policy_with_extra_blocks(extra));

    if args.list_tools {
        let tools = server.list_tool_definitions();
        println!("{}", serde_json::to_string_pretty(&tools)?);
        return Ok(());
    }

    let service = server.serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}
