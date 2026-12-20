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
    #[arg(long, conflicts_with = "self_check")]
    list_tools: bool,

    /// Run the doctor checks (tool catalogue, `list_hedgers`, a blocked `sports`
    /// order) with the same policy as a normal start, print one `ok` or `FAIL`
    /// line per check and exit non-zero if any fails.
    #[arg(long)]
    self_check: bool,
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

    if args.self_check {
        let checks = server.self_check().await;
        for check in &checks {
            println!("{check}");
        }
        if checks.iter().any(|c| !c.ok) {
            std::process::exit(1);
        }
        return Ok(());
    }

    if args.list_tools {
        let tools = server.list_tool_definitions();
        println!("{}", serde_json::to_string_pretty(&tools)?);
        return Ok(());
    }

    let service = server.serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}
