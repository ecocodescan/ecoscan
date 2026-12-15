//! Pure-Rust SHA-256 hashing and incremental content-addressed file scan cache.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// Standard SHA-256 for cache keys, binary verification and finding identities.
pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write;
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(data) {
        write!(hex, "{byte:02x}").expect("writing to String cannot fail");
    }
    hex
}

/// Returns a file's modification timestamp in integer nanoseconds since UNIX epoch, if available.
pub fn system_time_to_nanos(ts: Option<SystemTime>) -> i64 {
    ts.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

/// Content-addressed cached analysis artifact for a single scanned file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedFileEntry {
    pub rel_path: String,
    pub file_size: u64,
    pub mtime_nanos: i64,
    pub content_sha256: String,
    pub lines_scanned: usize,
    pub issues_json: String,
    pub call_summary_json: String,
    pub dead_code_summary_json: String,
}

/// Cache telemetry counters surfaced per scan / watch iteration.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScanCacheMetrics {
    pub cache_hits: usize,
    pub cache_misses: usize,
    pub cache_entries_written: usize,
}

/// Storage abstraction supporting SQLite-backed or in-memory incremental scan caches.
pub trait ScanCacheBackend {
    fn load_project_cache(
        &self,
        canonical_root: &str,
        filter_hash: &str,
    ) -> Result<HashMap<String, CachedFileEntry>>;

    fn upsert_project_cache(
        &mut self,
        canonical_root: &str,
        filter_hash: &str,
        entries: &[CachedFileEntry],
    ) -> Result<()>;
}

/// Fast in-memory incremental cache (ideal for `--watch` or `--no-history` runs).
#[derive(Debug, Default)]
pub struct InMemoryScanCache {
    buckets: HashMap<(String, String), HashMap<String, CachedFileEntry>>,
}

impl ScanCacheBackend for InMemoryScanCache {
    fn load_project_cache(
        &self,
        canonical_root: &str,
        filter_hash: &str,
    ) -> Result<HashMap<String, CachedFileEntry>> {
        Ok(self
            .buckets
            .get(&(canonical_root.to_string(), filter_hash.to_string()))
            .cloned()
            .unwrap_or_default())
    }

    fn upsert_project_cache(
        &mut self,
        canonical_root: &str,
        filter_hash: &str,
        entries: &[CachedFileEntry],
    ) -> Result<()> {
        let bucket = self
            .buckets
            .entry((canonical_root.to_string(), filter_hash.to_string()))
            .or_default();
        for e in entries {
            bucket.insert(e.rel_path.clone(), e.clone());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_standard_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn in_memory_cache_stores_and_reloads_entries() {
        let mut cache = InMemoryScanCache::default();
        let entry = CachedFileEntry {
            rel_path: "src/app.py".to_string(),
            file_size: 42,
            mtime_nanos: 1000,
            content_sha256: sha256_hex(b"x = 1"),
            lines_scanned: 1,
            issues_json: "[]".to_string(),
            call_summary_json: "{}".to_string(),
            dead_code_summary_json: "{}".to_string(),
        };
        cache
            .upsert_project_cache("/repo", "flt1", &[entry])
            .unwrap();
        let loaded = cache.load_project_cache("/repo", "flt1").unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded["src/app.py"].lines_scanned, 1);
    }
}
