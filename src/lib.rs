//! Web analytics ("traffic") and error tracking ("errors") for one owner, in one process on one
//! SQLite file. See docs/architecture.md.

pub mod app;
pub mod assets;
pub mod auth;
pub mod backup;
pub mod cli;
pub mod config;
pub mod db;
pub mod errors;
pub mod http;
pub mod import;
pub mod limits;
pub mod mail;
pub mod mcp;
pub mod server;
pub mod traffic;
pub mod uptime;
