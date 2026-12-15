//! Infrastructure adapters: PostgreSQL 19 pools, Argon2/JWT/IAP auth,
//! strict Post-Quantum TLS 1.3 (`X25519MLKEM768`), GCP observability, and seed data.

pub mod auth;
pub mod db;
pub mod federation;
pub mod jobs;
pub mod observability;
pub mod postgres_repo;
pub mod seed;
pub mod tls;
