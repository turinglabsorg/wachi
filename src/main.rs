mod analyzer;
mod chains;
mod config;
mod server;
mod storage;
mod types;

use rmcp::ServiceExt;

#[tokio::main]
async fn main() -> eyre::Result<()> {
    // Log to stderr so it doesn't interfere with MCP stdio
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_max_level(tracing::Level::INFO)
        .init();

    tracing::info!("Starting Wachi MCP server...");

    // Ensure wachi directory exists
    let wachi_dir = config::WachiConfig::wachi_dir();
    std::fs::create_dir_all(&wachi_dir)?;

    let server = server::WachiServer::new();
    let service = server
        .serve((tokio::io::stdin(), tokio::io::stdout()))
        .await
        .inspect_err(|e| tracing::error!("Failed to start server: {}", e))
        .expect("Failed to start MCP server");

    service.waiting().await?;
    Ok(())
}
