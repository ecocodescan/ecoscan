//! Infrastructure adapters: PostgreSQL 19 pools, Argon2/JWT/IAP auth,
//! strict Post-Quantum TLS 1.3 (`X25519MLKEM768`) and GCP observability.

pub mod auth;
pub mod db;
pub mod federation;
pub mod jobs;
pub mod observability;
pub mod postgres_repo;
pub mod tls;
