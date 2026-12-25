//! Ecoscan Enterprise Sustainability Telemetry Backend Library.
//!
//! Designed for 1,000+ engineering teams, 10,000+ repositories, 100,000+ users on GCP
//! with PostgreSQL 19 partitioning, Strict TLS 1.3 + Post-Quantum `X25519MLKEM768`,
//! OpenAPI 3.1.0 specification, Schemathesis fuzz verification, and Pact BDCT.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod api;
pub mod application;
pub mod config;
pub mod domain;
pub mod error;
pub mod infrastructure;
