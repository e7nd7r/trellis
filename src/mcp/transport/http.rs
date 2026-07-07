//! HTTP transport for MCP server using Server-Sent Events (SSE)
//!
//! This transport provides HTTP/SSE access for web-based integrations
//! and remote AI assistants.

use color_eyre::Result;
use rmcp::transport::streamable_http_server::{
    StreamableHttpService, session::local::LocalSessionManager,
};

use crate::mcp::server::TrelloMcpServer;

/// Configuration for HTTP transport
#[derive(Debug, Clone)]
pub struct HttpConfig {
    pub port: u16,
}

/// Create an HTTP transport for MCP server using SSE
///
/// This creates an Axum router with the MCP service mounted at `/mcp`.
/// The server uses Server-Sent Events for streaming communication.
pub async fn create_http_server(config: HttpConfig) -> Result<()> {
    // Create the streamable HTTP service
    let service = StreamableHttpService::new(
        || TrelloMcpServer::new().map_err(std::io::Error::other),
        LocalSessionManager::default().into(),
        Default::default(),
    );

    // Create Axum router with MCP service at /mcp endpoint
    let router = axum::Router::new().nest_service("/mcp", service);

    // Bind to the specified port
    let bind_addr = format!("127.0.0.1:{}", config.port);
    eprintln!("MCP server listening on http://{}/mcp", bind_addr);

    let tcp_listener = tokio::net::TcpListener::bind(&bind_addr).await?;

    // Serve with graceful shutdown
    axum::serve(tcp_listener, router)
        .with_graceful_shutdown(async {
            tokio::signal::ctrl_c()
                .await
                .expect("Failed to install CTRL+C signal handler");
            eprintln!("\nShutting down MCP server...");
        })
        .await?;

    Ok(())
}
