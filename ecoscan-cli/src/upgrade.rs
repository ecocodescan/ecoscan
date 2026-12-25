//! Safe self-upgrade and air-gapped binary replacement for `ecoscan`.
//!
//! Fetches matching release archives from GitHub Releases (or verifies a local archive via
//! `--archive`), validates `.sha256` digests with `crate::cache::sha256_hex`, extracts the
//! platform binary, and performs an atomic on-filesystem replacement.

use crate::cache::sha256_hex;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const DEFAULT_RELEASE_REPO: &str = "gnanendra-bogireddy/ecoscan";

#[derive(Debug, Clone)]
pub struct UpgradeOptions {
    /// Target version tag (e.g. `0.1.0` or `v0.1.0`); `None` queries latest GitHub release.
    pub target_version: Option<String>,
    /// GitHub `owner/repo` slug used when downloading releases.
    pub repo: String,
    /// Optional base release download URL (skips GitHub Releases API discovery).
    pub release_url: Option<String>,
    /// Optional local release archive (`.tar.gz`, `.zip`, or raw binary) for offline upgrades.
    pub archive: Option<PathBuf>,
    /// Optional local `.sha256` checksum file matching `--archive`.
    pub checksum: Option<PathBuf>,
    /// Override destination binary path (defaults to current running executable).
    pub install_path: Option<PathBuf>,
    /// Override target triple detection (defaults to host platform).
    pub target_triple: Option<String>,
    /// Check available version without replacing the installed executable.
    pub check_only: bool,
    /// Force reinstall even when target version matches the running binary.
    pub force: bool,
}

impl Default for UpgradeOptions {
    fn default() -> Self {
        let repo = std::env::var("ECOSCAN_REPO_SLUG")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_RELEASE_REPO.to_string());
        let release_url = std::env::var("ECOSCAN_RELEASE_URL")
            .ok()
            .filter(|v| !v.trim().is_empty());
        Self {
            target_version: None,
            repo,
            release_url,
            archive: None,
            checksum: None,
            install_path: None,
            target_triple: None,
            check_only: false,
            force: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpgradeReport {
    pub current_version: String,
    pub target_version: String,
    pub target_triple: String,
    pub source: String,
    pub install_path: String,
    pub sha256: Option<String>,
    pub checksum_verified: bool,
    pub updated: bool,
    pub already_up_to_date: bool,
    pub check_only: bool,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
}

/// Maps the current OS and CPU architecture to Ecoscan's release target triple.
pub fn detect_target_triple() -> Result<&'static str> {
    if let Ok(over) = std::env::var("ECOSCAN_TARGET") {
        let trimmed = over.trim();
        if let Some(known) = normalize_known_target(trimmed) {
            return Ok(known);
        }
    }
    target_triple_for(std::env::consts::OS, std::env::consts::ARCH)
}

pub fn target_triple_for(os: &str, arch: &str) -> Result<&'static str> {
    match (os, arch) {
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        ("macos", "x86_64") => Ok("x86_64-apple-darwin"),
        ("linux", "x86_64") => Ok("x86_64-unknown-linux-musl"),
        ("linux", "aarch64") => Ok("aarch64-unknown-linux-gnu"),
        ("windows", "x86_64") => Ok("x86_64-pc-windows-msvc"),
        _ => bail!(
            "Unsupported platform {os}/{arch} for prebuilt binary upgrades; install from source with `cargo install --path .`."
        ),
    }
}

fn normalize_known_target(raw: &str) -> Option<&'static str> {
    match raw {
        "aarch64-apple-darwin" => Some("aarch64-apple-darwin"),
        "x86_64-apple-darwin" => Some("x86_64-apple-darwin"),
        "x86_64-unknown-linux-musl" => Some("x86_64-unknown-linux-musl"),
        "aarch64-unknown-linux-gnu" => Some("aarch64-unknown-linux-gnu"),
        "x86_64-pc-windows-msvc" => Some("x86_64-pc-windows-msvc"),
        _ => None,
    }
}

/// Normalizes a version tag so release tags consistently begin with `v`.
pub fn normalize_tag(version: &str) -> String {
    let trimmed = version.trim();
    if trimmed.starts_with('v') || trimmed.starts_with('V') {
        format!("v{}", &trimmed[1..])
    } else {
        format!("v{trimmed}")
    }
}

/// Strips a leading `v`/`V` prefix from a release tag.
pub fn strip_version_prefix(version: &str) -> &str {
    version.trim().trim_start_matches(['v', 'V'])
}

/// Parses a `major.minor.patch` semver triple (ignoring pre-release suffixes for comparison base).
pub fn parse_semver_triple(version: &str) -> Option<(u64, u64, u64)> {
    let clean = strip_version_prefix(version);
    let base = clean.split(['-', '+']).next()?;
    let mut parts = base.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Returns `true` if `candidate` is strictly newer than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver_triple(current), parse_semver_triple(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => strip_version_prefix(current) != strip_version_prefix(candidate),
    }
}

/// Builds the GitHub release asset filename matching `../.github/workflows/cli-release.yml`.
pub fn release_asset_filename(tag: &str, target_triple: &str) -> String {
    let norm_tag = normalize_tag(tag);
    let ext = if target_triple.contains("windows") {
        "zip"
    } else {
        "tar.gz"
    };
    format!("ecoscan-{norm_tag}-{target_triple}.{ext}")
}

/// Parses a standard `.sha256` checksum line (`<hex>  <filename>` or `<hex>`).
pub fn parse_sha256_file(contents: &str, expected_filename: Option<&str>) -> Option<String> {
    let mut first_valid: Option<String> = None;
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut tokens = line.split_whitespace();
        let Some(hash_tok) = tokens.next() else {
            continue;
        };
        if hash_tok.len() != 64 || !hash_tok.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let normalized_hex = hash_tok.to_ascii_lowercase();
        let file_tok = tokens.next().map(|s| s.trim_start_matches('*'));
        if let (Some(expected), Some(actual)) = (expected_filename, file_tok) {
            let actual_base = Path::new(actual)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(actual);
            if actual == expected || actual_base == expected {
                return Some(normalized_hex);
            }
        }
        if first_valid.is_none() {
            first_valid = Some(normalized_hex);
        }
    }
    first_valid
}

/// Verifies `payload` bytes against `expected_hex`, returning the computed SHA-256 digest.
pub fn verify_sha256(payload: &[u8], expected_hex: &str) -> Result<String> {
    let actual = sha256_hex(payload);
    let expected = expected_hex.trim().to_ascii_lowercase();
    if actual != expected {
        bail!("SHA-256 checksum mismatch: expected {expected}, computed {actual}");
    }
    Ok(actual)
}

/// Executes an `ecoscan` binary check/upgrade flow and returns structured status details.
pub fn run_upgrade(opts: &UpgradeOptions) -> Result<UpgradeReport> {
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    let triple = opts
        .target_triple
        .clone()
        .unwrap_or_else(|| detect_target_triple().unwrap_or("unknown").to_string());
    if triple == "unknown" {
        // Trigger contextual unsupported-platform error
        let _ = detect_target_triple()?;
    }

    let dest_path = resolve_install_destination(opts.install_path.as_deref())?;

    if let Some(ref archive_path) = opts.archive {
        return upgrade_from_local_archive(
            opts,
            archive_path,
            &dest_path,
            &current_version,
            &triple,
        );
    }

    let target_tag = match opts.target_version {
        Some(ref v) => normalize_tag(v),
        None => resolve_latest_release_tag(&opts.repo)?,
    };
    let clean_target = strip_version_prefix(&target_tag).to_string();
    let same_or_older = !is_newer_version(&current_version, &clean_target);

    let asset_name = release_asset_filename(&target_tag, &triple);
    let base_url = opts.release_url.clone().unwrap_or_else(|| {
        format!(
            "https://github.com/{}/releases/download/{target_tag}",
            opts.repo
        )
    });
    let asset_url = format!("{}/{}", base_url.trim_end_matches('/'), asset_name);

    if opts.check_only || (same_or_older && !opts.force) {
        return Ok(UpgradeReport {
            current_version,
            target_version: clean_target,
            target_triple: triple,
            source: asset_url,
            install_path: dest_path.display().to_string(),
            sha256: None,
            checksum_verified: false,
            updated: false,
            already_up_to_date: same_or_older,
            check_only: opts.check_only,
        });
    }

    let stage_dir = create_staging_dir()?;
    let result = download_verify_and_install(
        &asset_url,
        &asset_name,
        &stage_dir,
        &dest_path,
        &current_version,
        &clean_target,
        &triple,
    );
    let _ = fs::remove_dir_all(&stage_dir);
    result
}

fn upgrade_from_local_archive(
    opts: &UpgradeOptions,
    archive_path: &Path,
    dest_path: &Path,
    current_version: &str,
    triple: &str,
) -> Result<UpgradeReport> {
    if !archive_path.is_file() {
        bail!("Local archive `{}` does not exist", archive_path.display());
    }
    let archive_bytes = fs::read(archive_path)
        .with_context(|| format!("Failed to read upgrade archive {}", archive_path.display()))?;
    let actual_sha = sha256_hex(&archive_bytes);
    let archive_name = archive_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("ecoscan");

    let explicit_checksum = opts.checksum.clone().or_else(|| {
        let sidecar = PathBuf::from(format!("{}.sha256", archive_path.display()));
        sidecar.is_file().then_some(sidecar)
    });

    let checksum_verified = if let Some(ref csum_path) = explicit_checksum {
        let csum_raw = fs::read_to_string(csum_path)
            .with_context(|| format!("Failed to read checksum file {}", csum_path.display()))?;
        let expected_hex = parse_sha256_file(&csum_raw, Some(archive_name)).with_context(|| {
            format!(
                "Could not find a valid 64-character SHA-256 digest in {}",
                csum_path.display()
            )
        })?;
        verify_sha256(&archive_bytes, &expected_hex)?;
        true
    } else {
        bail!("An offline upgrade requires a SHA-256 sidecar or --checksum")
    };

    let target_ver = opts
        .target_version
        .as_deref()
        .map(|v| strip_version_prefix(v).to_string())
        .unwrap_or_else(|| "local-archive".to_string());
    let already_same = opts
        .target_version
        .as_deref()
        .map(|v| !is_newer_version(current_version, v))
        .unwrap_or(false);

    if opts.check_only || (already_same && !opts.force) {
        return Ok(UpgradeReport {
            current_version: current_version.to_string(),
            target_version: target_ver,
            target_triple: triple.to_string(),
            source: archive_path.display().to_string(),
            install_path: dest_path.display().to_string(),
            sha256: Some(actual_sha),
            checksum_verified,
            updated: false,
            already_up_to_date: already_same,
            check_only: opts.check_only,
        });
    }

    let stage_dir = create_staging_dir()?;
    let outcome = extract_and_install_archive(
        archive_path,
        &stage_dir,
        dest_path,
        current_version,
        &target_ver,
        triple,
        &archive_path.display().to_string(),
        Some(actual_sha),
        checksum_verified,
    );
    let _ = fs::remove_dir_all(&stage_dir);
    outcome
}

fn download_verify_and_install(
    asset_url: &str,
    asset_name: &str,
    stage_dir: &Path,
    dest_path: &Path,
    current_version: &str,
    target_ver: &str,
    triple: &str,
) -> Result<UpgradeReport> {
    let archive_dest = stage_dir.join(asset_name);
    download_to_file(asset_url, &archive_dest)?;
    let bytes = fs::read(&archive_dest)?;
    let actual_sha = sha256_hex(&bytes);

    let sha_url = format!("{asset_url}.sha256");
    let sha_dest = stage_dir.join(format!("{asset_name}.sha256"));
    let checksum_verified = {
        download_to_file(&sha_url, &sha_dest).context("Release checksum required")?;
        let raw = fs::read_to_string(&sha_dest)?;
        let expected =
            parse_sha256_file(&raw, Some(asset_name)).context("Invalid release checksum")?;
        verify_sha256(&bytes, &expected)?;
        true
    };

    extract_and_install_archive(
        &archive_dest,
        stage_dir,
        dest_path,
        current_version,
        target_ver,
        triple,
        asset_url,
        Some(actual_sha),
        checksum_verified,
    )
}

#[allow(clippy::too_many_arguments)]
fn extract_and_install_archive(
    archive_path: &Path,
    stage_dir: &Path,
    dest_path: &Path,
    current_version: &str,
    target_ver: &str,
    triple: &str,
    source_label: &str,
    sha256: Option<String>,
    checksum_verified: bool,
) -> Result<UpgradeReport> {
    let lower = archive_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    let extracted_bin = if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        let extract_dir = stage_dir.join("extracted");
        fs::create_dir_all(&extract_dir)?;
        let out = Command::new("tar")
            .args([
                "-xzf",
                &archive_path.display().to_string(),
                "-C",
                &extract_dir.display().to_string(),
            ])
            .output()
            .context("Failed to execute `tar` to extract release archive")?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            bail!("tar extraction failed: {}", err.trim());
        }
        locate_extracted_binary(&extract_dir)?
    } else if lower.ends_with(".zip") {
        let extract_dir = stage_dir.join("extracted");
        fs::create_dir_all(&extract_dir)?;
        let out = Command::new("unzip")
            .args([
                "-q",
                "-o",
                &archive_path.display().to_string(),
                "-d",
                &extract_dir.display().to_string(),
            ])
            .output()
            .context("Failed to execute `unzip` to extract Windows archive")?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            bail!("unzip extraction failed: {}", err.trim());
        }
        locate_extracted_binary(&extract_dir)?
    } else {
        archive_path.to_path_buf()
    };

    install_binary_atomic(&extracted_bin, dest_path)?;

    Ok(UpgradeReport {
        current_version: current_version.to_string(),
        target_version: target_ver.to_string(),
        target_triple: triple.to_string(),
        source: source_label.to_string(),
        install_path: dest_path.display().to_string(),
        sha256,
        checksum_verified,
        updated: true,
        already_up_to_date: false,
        check_only: false,
    })
}

fn locate_extracted_binary(extract_dir: &Path) -> Result<PathBuf> {
    let candidates = [
        extract_dir.join("ecoscan"),
        extract_dir.join("ecoscan.exe"),
        extract_dir.join("bin").join("ecoscan"),
        extract_dir.join("bin").join("ecoscan.exe"),
    ];
    for cand in candidates {
        if cand.is_file() {
            return Ok(cand);
        }
    }
    bail!(
        "Release archive extracted to {} did not contain an `ecoscan` binary",
        extract_dir.display()
    )
}

/// Replaces `dest` atomically from `src_bin` by writing a sibling temp file in the destination directory.
pub fn install_binary_atomic(src_bin: &Path, dest: &Path) -> Result<()> {
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).with_context(|| {
                format!(
                    "Failed to create destination directory {}",
                    parent.display()
                )
            })?;
        }
    }
    let tmp_name = format!(
        ".{}.tmp.{}",
        dest.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("ecoscan"),
        std::process::id()
    );
    let sibling_tmp = dest.with_file_name(tmp_name);
    let payload = fs::read(src_bin)
        .with_context(|| format!("Failed to read source binary {}", src_bin.display()))?;
    if payload.is_empty() {
        bail!(
            "Refusing to install empty binary from {}",
            src_bin.display()
        );
    }
    fs::write(&sibling_tmp, payload)
        .with_context(|| format!("Failed to stage binary at {}", sibling_tmp.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&sibling_tmp)?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&sibling_tmp, perms)?;
    }

    #[cfg(windows)]
    if dest.exists() {
        let backup = dest.with_extension("old.exe");
        let _ = fs::remove_file(&backup);
        fs::rename(dest, &backup)?;
    }

    if let Err(err) = fs::rename(&sibling_tmp, dest) {
        let _ = fs::remove_file(&sibling_tmp);
        return Err(err).with_context(|| {
            format!(
                "Failed to replace executable at {} (check write permissions)",
                dest.display()
            )
        });
    }
    Ok(())
}

fn resolve_install_destination(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(p) = explicit {
        return Ok(p.to_path_buf());
    }
    std::env::current_exe().context("Could not resolve current ecoscan executable path")
}

fn create_staging_dir() -> Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("ecoscan-upgrade-{}", std::process::id()));
    if dir.exists() {
        let _ = fs::remove_dir_all(&dir);
    }
    fs::create_dir_all(&dir)
        .with_context(|| format!("Failed to create upgrade staging dir {}", dir.display()))?;
    Ok(dir)
}

fn resolve_latest_release_tag(repo: &str) -> Result<String> {
    let api_url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let response = crate::api_client::release_client()?
        .get(api_url)
        .header("User-Agent", "ecoscan-cli")
        .send()?
        .error_for_status()?;
    let rel: GitHubRelease = serde_json::from_reader(response)?;
    Ok(normalize_tag(&rel.tag_name))
}

fn download_to_file(url: &str, dest: &Path) -> Result<()> {
    let mut response = crate::api_client::release_client()?
        .get(url)
        .header("User-Agent", "ecoscan-cli")
        .timeout(std::time::Duration::from_secs(120))
        .send()?
        .error_for_status()?;
    let mut output = fs::File::create(dest)?;
    response.copy_to(&mut output)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn target_triple_and_asset_naming_match_release_workflow() {
        assert_eq!(
            target_triple_for("macos", "aarch64").unwrap(),
            "aarch64-apple-darwin"
        );
        assert_eq!(
            target_triple_for("linux", "x86_64").unwrap(),
            "x86_64-unknown-linux-musl"
        );
        assert_eq!(
            target_triple_for("windows", "x86_64").unwrap(),
            "x86_64-pc-windows-msvc"
        );
        assert_eq!(
            release_asset_filename("0.2.0", "aarch64-apple-darwin"),
            "ecoscan-v0.2.0-aarch64-apple-darwin.tar.gz"
        );
        assert_eq!(
            release_asset_filename("v0.2.0", "x86_64-pc-windows-msvc"),
            "ecoscan-v0.2.0-x86_64-pc-windows-msvc.zip"
        );
    }

    #[test]
    fn semver_comparison_and_sha256_parsing_work() {
        assert!(is_newer_version("0.0.1", "0.0.2"));
        assert!(is_newer_version("0.0.9", "v0.1.0"));
        assert!(!is_newer_version("0.1.0", "v0.1.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));

        let csum = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  other.tar.gz\n\
                    aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  ecoscan.tar.gz\n";
        assert_eq!(
            parse_sha256_file(csum, Some("ecoscan.tar.gz")).as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        assert!(verify_sha256(
            b"",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        )
        .is_ok());
        assert!(verify_sha256(b"tampered", &"0".repeat(64)).is_err());
    }

    #[test]
    fn offline_tar_archive_upgrade_verifies_checksum_and_replaces_binary() {
        let dir = TempDir::new().unwrap();
        let stage_src = dir.path().join("pkg");
        fs::create_dir_all(&stage_src).unwrap();
        let new_bin_src = stage_src.join("ecoscan");
        fs::write(&new_bin_src, b"#!/bin/sh\necho upgraded-binary\n").unwrap();

        let archive_path = dir.path().join("ecoscan-v9.9.9.tar.gz");
        let tar_status = Command::new("tar")
            .args([
                "-czf",
                &archive_path.display().to_string(),
                "-C",
                &stage_src.display().to_string(),
                "ecoscan",
            ])
            .status()
            .unwrap();
        assert!(tar_status.success());

        let archive_bytes = fs::read(&archive_path).unwrap();
        let digest = sha256_hex(&archive_bytes);
        let csum_path = dir.path().join("ecoscan-v9.9.9.tar.gz.sha256");
        fs::write(&csum_path, format!("{digest}  ecoscan-v9.9.9.tar.gz\n")).unwrap();

        let target_bin = dir.path().join("bin").join("ecoscan");
        fs::create_dir_all(target_bin.parent().unwrap()).unwrap();
        fs::write(&target_bin, b"old-binary").unwrap();

        let opts = UpgradeOptions {
            target_version: Some("9.9.9".to_string()),
            archive: Some(archive_path.clone()),
            checksum: None, // auto-detects .sha256 sidecar
            install_path: Some(target_bin.clone()),
            force: true,
            ..Default::default()
        };
        let report = run_upgrade(&opts).unwrap();
        assert!(report.updated);
        assert!(report.checksum_verified);
        assert_eq!(report.target_version, "9.9.9");
        assert!(fs::read(&target_bin)
            .unwrap()
            .starts_with(b"#!/bin/sh\necho upgraded-binary"));

        // Corrupt checksum fails before modifying target binary
        fs::write(
            &csum_path,
            format!("{}  ecoscan-v9.9.9.tar.gz\n", "f".repeat(64)),
        )
        .unwrap();
        assert!(run_upgrade(&opts).is_err());
    }
}
