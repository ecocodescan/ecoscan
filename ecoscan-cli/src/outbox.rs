//! Opt-in, endpoint-bound local outbox. Never persist HTTP headers or credentials.
use crate::{
    api_client::{self, ApiIngestScanPayload},
    cache::sha256_hex,
};
use anyhow::{ensure, Result};
use rusqlite::{params, Connection};
use std::{fs, path::Path};

pub struct Outbox(Connection);

impl Outbox {
    pub fn open(dir: &Path) -> Result<Self> {
        let mut builder = fs::DirBuilder::new();
        let mut options = fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
            builder.mode(0o700);
            options.mode(0o600);
        }
        builder.recursive(true).create(dir)?;
        let path = dir.join("outbox.sqlite3");
        ensure!(
            !path.is_symlink() && !dir.is_symlink(),
            "Outbox must use a private directory"
        );
        options.create(true).append(true).open(&path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            ensure!(
                fs::metadata(&path)?.permissions().mode() & 0o077 == 0,
                "Outbox must be private"
            );
        }
        let db = Connection::open(path)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.execute_batch("PRAGMA secure_delete=ON;
    CREATE TABLE IF NOT EXISTS pending(id TEXT PRIMARY KEY, destination TEXT NOT NULL, body BLOB NOT NULL, digest TEXT NOT NULL, queued INTEGER NOT NULL);
    DELETE FROM pending WHERE queued < unixepoch()-604800;")?;
        Ok(Self(db))
    }
    pub fn enqueue(&mut self, base: &str, payload: &ApiIngestScanPayload) -> Result<()> {
        let body = serde_json::to_vec(payload)?;
        ensure!(
            body.len() <= 16 * 1024 * 1024
                && payload.findings.len() <= 10000
                && payload.files_scanned > 0,
            "Payload cannot be queued"
        );
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let digest = sha256_hex(&body);
        let destination = sha256_hex(base.as_bytes());
        tx.execute(
            "INSERT OR IGNORE INTO pending VALUES (?1,?2,?3,?4,unixepoch())",
            params![payload.scan_id, destination, body, digest],
        )?;
        let matches: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM pending WHERE id=?1 AND digest=?2 AND destination=?3)",
            params![payload.scan_id, digest, destination],
            |r| r.get(0),
        )?;
        ensure!(matches, "Delivery ID already bound to a different payload");
        let (n, size): (i64, i64) = tx.query_row(
            "SELECT COUNT(*),COALESCE(SUM(length(body)),0) FROM pending",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        ensure!(
            n <= 100 && size <= 64 * 1024 * 1024,
            "Outbox capacity exceeded"
        );
        tx.commit()?;
        Ok(())
    }
    pub fn pending(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .0
            .prepare("SELECT id FROM pending ORDER BY rowid LIMIT 100")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn retry(&self, base: &str, token: Option<&str>, ca: Option<&Path>) -> Result<usize> {
        self.replay(base, |id, body| {
            api_client::deliver(base, token, ca, id, body).map(|_| ())
        })
    }
    fn replay(
        &self,
        base: &str,
        mut send: impl FnMut(&str, Vec<u8>) -> Result<()>,
    ) -> Result<usize> {
        let destination = sha256_hex(base.as_bytes());
        let mut sent = 0;
        let mut stmt = self
            .0
            .prepare("SELECT id FROM pending WHERE destination=?1 ORDER BY rowid LIMIT 100")?;
        let ids = stmt
            .query_map([&destination], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for id in ids {
            let (body, digest): (Vec<u8>, String) = self.0.query_row(
                "SELECT body,digest FROM pending WHERE id=?1 AND destination=?2",
                params![id, destination],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            ensure!(sha256_hex(&body) == digest, "Corrupt queued metadata");
            send(&id, body)?;
            self.0.execute(
                "DELETE FROM pending WHERE id=?1 AND digest=?2",
                params![id, digest],
            )?;
            sent += 1;
        }
        Ok(sent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> ApiIngestScanPayload {
        serde_json::from_value(serde_json::json!({
          "scanId":uuid::Uuid::new_v4().to_string(),"methodologyVersion":"ecoscan-1",
          "organization":"Test","team":"Demo","repository":"app","language":"Rust",
          "repoType":"single","gitBranch":"main","gcpRegion":"onprem",
          "ecoscanVersion":"0.0.1","durationMs":5,"filesScanned":1,"linesScanned":3,
          "ecoScore":100.0,"findings":[]
        }))
        .unwrap()
    }
    #[test]
    fn replay_is_byte_identical_deduplicated_and_endpoint_bound() {
        let d = tempfile::tempdir().unwrap();
        let mut q = Outbox::open(d.path()).unwrap();
        let base = "https://host.example";
        let mut p = fixture();
        q.enqueue(base, &p).unwrap();
        q.enqueue(base, &p).unwrap();
        assert_eq!(q.pending().unwrap(), [p.scan_id.as_str()]);
        let bytes = serde_json::to_vec(&p).unwrap();
        p.git_branch = "other".into();
        assert!(q.enqueue(base, &p).is_err());
        assert_eq!(
            q.replay("https://another.example", |_, _| panic!())
                .unwrap(),
            0
        );
        assert!(q
            .replay(base, |_, _| anyhow::bail!("network unavailable"))
            .is_err());
        drop(q);
        let q = Outbox::open(d.path()).unwrap();
        assert_eq!(
            q.replay(base, |id, data| {
                assert_eq!(id, p.scan_id);
                assert_eq!(data, bytes);
                Ok(())
            })
            .unwrap(),
            1
        );
        assert!(q.pending().unwrap().is_empty());
    }
    #[test]
    fn reject_corruption_expire_and_bound_queue() {
        let d = tempfile::tempdir().unwrap();
        let mut q = Outbox::open(d.path()).unwrap();
        for _ in 0..100 {
            q.enqueue("https://host", &fixture()).unwrap();
        }
        assert!(q.enqueue("https://host", &fixture()).is_err());
        q.0.execute("UPDATE pending SET digest='broken'", [])
            .unwrap();
        assert!(q.replay("https://host", |_, _| panic!()).is_err());
        q.0.execute("UPDATE pending SET queued=0", []).unwrap();
        drop(q);
        assert!(Outbox::open(d.path())
            .unwrap()
            .pending()
            .unwrap()
            .is_empty());
    }
    #[test]
    fn invalid_transport_is_permanent() {
        for base in [
            "http://host",
            "https://host?token=bad",
            "https://user:password@host",
        ] {
            let error = api_client::publish_payload(base, None, None, &fixture()).unwrap_err();
            assert!(!error.is::<api_client::TransientDelivery>());
        }
    }
}
