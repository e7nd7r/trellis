//! STDIO transport for MCP server
//!
//! This transport is used for local desktop AI assistants like Claude Desktop.
//! The AI assistant spawns `trellis mcp` and communicates via stdin/stdout.
//!
//! Note: The STDIO transport is created directly via rmcp::transport::stdio()
//! and used with ServiceExt::serve() in the CLI.
