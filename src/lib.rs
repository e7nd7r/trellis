//! Trellis - A Rust-based CLI and MCP server for Trello with semantic search.
//!
//! This library provides:
//! - Document discovery and indexing
//! - Vector embeddings via multiple providers
//! - SQLite-backed vector database
//! - Project configuration management

pub mod auth;
pub mod cli;
pub mod config;
pub mod datetime;
pub mod documentation;
pub mod dto;
pub mod embeddings;
pub mod mcp;
pub mod models;
pub mod project_config;
pub mod roadmap;
pub mod trello;
pub mod tui;
pub mod vectordb;
pub mod version;
