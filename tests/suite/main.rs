//! All integration tests in one program, because linking one for each file took longer than the tests.

mod auth;
mod common;
mod errors_admin;
mod errors_common;
mod errors_emails;
mod errors_ingest;
mod errors_maps;
mod mcp;
mod schedule;
mod traffic_collect;
mod traffic_emails;
mod traffic_reports;
mod traffic_seed;
mod uptime;
