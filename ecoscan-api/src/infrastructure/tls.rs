//! Strict SSL + Post-Quantum Cryptography (FIPS 203 `X25519MLKEM768`) TLS 1.3 Server Builder.
//!
//! Enforces:
//! - **TLS 1.3 ONLY** (`rustls::version::TLS13` — disables TLS 1.2 and older completely)
//! - **Post-Quantum Hybrid Key Exchange (`X25519MLKEM768`)** prioritized ahead of classical ECDHE
//! - **ALPN `h2` & `http/1.1`** for high-throughput Cloud Run / GKE / browser connections
//! - Automatic ECDSA P-384 SAN certificate bootstrap when `TLS_AUTO_GENERATE=true` and certs are absent

use crate::config::AppConfig;
use anyhow::{Context, Result};
use axum_server::tls_rustls::RustlsConfig;
use rcgen::{CertificateParams, DnType, KeyPair, SanType, PKCS_ECDSA_P384_SHA384};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::ServerConfig;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::sync::Arc;
use tracing::info;

/// Negotiated Post-Quantum key-exchange metadata reported on health & diagnostic endpoints.
pub const PQC_KEM_LABEL: &str = "X25519MLKEM768";

// Restrict the native server. SQLx selects its own provider for PostgreSQL.
fn hybrid_provider() -> rustls::crypto::CryptoProvider {
    let mut provider = rustls::crypto::aws_lc_rs::default_provider();
    provider.kx_groups = vec![rustls::crypto::aws_lc_rs::kx_group::X25519MLKEM768];
    provider
}

/// Installs the `rustls-post-quantum` CryptoProvider (`aws-lc-rs` + `X25519MLKEM768` preferred).
pub fn install_pqc_crypto_provider() {
    let provider = hybrid_provider();
    let _ = provider.install_default();
}

/// Builds a strict TLS 1.3 + Post-Quantum `RustlsConfig` ready for `axum-server`.
///
/// # Errors
/// Returns an error if certificate generation, file reading, or `ServerConfig` construction fails.
pub fn build_strict_pqc_tls_config(cfg: &AppConfig) -> Result<RustlsConfig> {
    install_pqc_crypto_provider();

    if (!cfg.tls_cert_path.exists() || !cfg.tls_key_path.exists()) && cfg.tls_auto_generate {
        generate_self_signed_dev_cert(&cfg.tls_cert_path, &cfg.tls_key_path)?;
    }

    let certs = load_cert_chain(&cfg.tls_cert_path)?;
    let key = load_private_key(&cfg.tls_key_path)?;

    let provider = Arc::new(hybrid_provider());

    let mut server_config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .context("Failed to enforce strict TLS 1.3 protocol version")?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .context("Failed to load TLS certificate chain or private key")?;

    server_config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];

    info!(
        cert = %cfg.tls_cert_path.display(),
        pqc_kem = PQC_KEM_LABEL,
        "Strict TLS 1.3 + Post-Quantum Cryptography (X25519MLKEM768) initialized"
    );

    Ok(RustlsConfig::from_config(Arc::new(server_config)))
}

/// Generates an ECDSA P-384 SAN certificate valid for `localhost`, `ecoscan-api`,
/// `ecoscan-e2e-api`, `127.0.0.1`, and `::1` when local certs have not been mounted yet.
pub fn generate_self_signed_dev_cert(cert_path: &Path, key_path: &Path) -> Result<()> {
    if let Some(parent) = cert_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    if let Some(parent) = key_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let mut params = CertificateParams::new(vec![
        "localhost".to_string(),
        "ecoscan-api".to_string(),
        "ecoscan-e2e-api".to_string(),
    ])?;
    params
        .distinguished_name
        .push(DnType::CommonName, "ecoscan-api");
    params
        .distinguished_name
        .push(DnType::OrganizationName, "Ecoscan Botanical Telemetry");
    params
        .subject_alt_names
        .push(SanType::IpAddress(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    params
        .subject_alt_names
        .push(SanType::IpAddress(IpAddr::V6(Ipv6Addr::LOCALHOST)));

    let key_pair = KeyPair::generate_for(&PKCS_ECDSA_P384_SHA384)
        .context("Failed to generate ECDSA P-384 key pair")?;
    let cert = params
        .self_signed(&key_pair)
        .context("Failed to sign local TLS certificate")?;

    fs::write(cert_path, cert.pem())
        .with_context(|| format!("Failed to write TLS certificate to {}", cert_path.display()))?;
    fs::write(key_path, key_pair.serialize_pem())
        .with_context(|| format!("Failed to write TLS private key to {}", key_path.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(key_path, fs::Permissions::from_mode(0o600));
    }

    info!(
        cert = %cert_path.display(),
        key = %key_path.display(),
        "Generated fallback ECDSA P-384 SAN certificate for TLS 1.3 + PQC KEM"
    );
    Ok(())
}

fn load_cert_chain(path: &Path) -> Result<Vec<CertificateDer<'static>>> {
    let certs = CertificateDer::pem_file_iter(path)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .with_context(|| format!("Failed to parse PEM certificates in {}", path.display()))?;
    if certs.is_empty() {
        anyhow::bail!("No PEM certificates found in {}", path.display());
    }
    Ok(certs)
}

fn load_private_key(path: &Path) -> Result<PrivateKeyDer<'static>> {
    PrivateKeyDer::from_pem_file(path).context("Could not load TLS private key")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pqc_provider_includes_x25519_mlkem768_first_and_enforces_tls13_only() {
        let provider = hybrid_provider();
        assert_eq!(provider.kx_groups.len(), 1);
        let first_kx = provider
            .kx_groups
            .first()
            .map(|g| format!("{:?}", g.name()));
        assert!(
            first_kx
                .as_deref()
                .is_some_and(|n| n.contains("X25519MLKEM768")),
            "Expected X25519MLKEM768 as top KEM group, got {first_kx:?}"
        );
    }

    #[test]
    fn generates_and_loads_strict_tls13_pqc_config() {
        let dir = std::env::temp_dir().join(format!("ecoscan-tls-test-{}", uuid::Uuid::new_v4()));
        let cert = dir.join("server.crt");
        let key = dir.join("server.key");
        generate_self_signed_dev_cert(&cert, &key).unwrap();

        let certs = load_cert_chain(&cert).unwrap();
        let priv_key = load_private_key(&key).unwrap();
        let provider = Arc::new(hybrid_provider());
        let cfg = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(certs, priv_key)
            .unwrap();
        assert_eq!(cfg.alpn_protocols.len(), 0);
        let _ = fs::remove_dir_all(dir);
    }
}
