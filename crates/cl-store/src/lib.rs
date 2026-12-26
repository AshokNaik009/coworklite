use cl_types::{Job, Result};
use rusqlite::{Connection, params};
use rusqlite_migration::{M, Migrations};
use serde_json::Value;
use std::path::Path;

pub struct Store(Connection);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        Migrations::new(vec![M::up(include_str!("schema.sql")), M::up("
          CREATE TABLE library(kind TEXT NOT NULL, id TEXT NOT NULL, content TEXT NOT NULL, PRIMARY KEY(kind,id));
          CREATE TABLE draft(job_id TEXT PRIMARY KEY REFERENCES job(id) ON DELETE CASCADE, content TEXT NOT NULL);
          CREATE TABLE revision(id TEXT PRIMARY KEY, job_id TEXT NOT NULL REFERENCES job(id), content TEXT NOT NULL, sha256 TEXT NOT NULL);
        "),M::up("ALTER TABLE draft ADD COLUMN trashed INTEGER NOT NULL DEFAULT 0 CHECK(trashed IN (0,1))")]).to_latest(&mut db)?;
        db.execute(
            "UPDATE segment SET state='pending' WHERE state='running'",
            [],
        )?;
        Ok(Self(db))
    }
    pub fn add(&self, kind: &str, id: &str, item: Value) -> Result<()> {
        let inserted = self.0.execute(
            "INSERT INTO library(kind,id,content) VALUES(?1,?2,?3) ON CONFLICT DO NOTHING",
            params![kind, id, item.to_string()],
        )?;
        if inserted != 1 {
            return Err("That ID already exists. Use a different ID to keep both versions.".into());
        }
        Ok(())
    }
    /// Replace a built-in item with a newer version. It keeps its place in lists.
    pub fn renew(&self, kind: &str, id: &str, item: Value) -> Result<()> {
        self.0.execute(
            "UPDATE library SET content=?3 WHERE kind=?1 AND id=?2",
            params![kind, id, item.to_string()],
        )?;
        Ok(())
    }
    pub fn list(&self, kind: &str) -> Result<Vec<Value>> {
        let mut statement = self.0.prepare(if matches!(kind, "job" | "trash") {
            "SELECT content FROM draft WHERE trashed=(?1='trash') ORDER BY rowid DESC"
        } else {
            "SELECT content FROM library WHERE kind=?1 ORDER BY rowid DESC"
        })?;
        let rows = statement.query_map([kind], |row| row.get::<_, String>(0))?;
        rows.map(|s| Ok(serde_json::from_str(&s?)?)).collect()
    }
    pub fn job(&self, id: &str) -> Result<Job> {
        let raw: String = self.0.query_row(
            "SELECT content FROM draft WHERE job_id=?1 AND trashed=0",
            [id],
            |r| r.get(0),
        )?;
        Ok(serde_json::from_str(&raw)?)
    }
    pub fn trash(&mut self, id: &str, revision: &str, deleted: bool) -> Result<()> {
        let tx = self.0.transaction()?;
        let changed=tx.execute("UPDATE draft SET trashed=?1 WHERE job_id=?2 AND trashed<>?1 AND json_extract(content,'$.revision')=?3",params![deleted,id,revision])?;
        if changed != 1 {
            return Err("Job changed. Refresh the job list and try again.".into());
        }
        let action = if deleted { "job_delete" } else { "job_restore" };
        tx.execute("INSERT INTO audit(at,actor,action,entity,entity_id) VALUES(strftime('%Y-%m-%dT%H:%M:%fZ','now'),'local-user',?1,'job',?2)",params![action,id])?;
        tx.commit()?;
        Ok(())
    }
    pub fn version(&self, job: &str, id: &str) -> Result<(Job, String)> {
        let (raw, hash): (String, String) = self.0.query_row(
            "SELECT content,sha256 FROM revision WHERE job_id=?1 AND id=?2",
            [job, id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok((serde_json::from_str(&raw)?, hash))
    }
    /// Whether this job has kept a version with these exact bytes.
    pub fn holds(&self, job: &str, hash: &str) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM revision WHERE job_id=?1 AND sha256=?2)",
            [job, hash],
            |r| r.get(0),
        )?)
    }
    /// Hash of the version the job started from.
    pub fn first(&self, job: &str) -> Result<String> {
        Ok(self.0.query_row(
            "SELECT sha256 FROM revision WHERE job_id=?1 ORDER BY rowid LIMIT 1",
            [job],
            |r| r.get(0),
        )?)
    }
    pub fn save(&mut self, job: &Job, hash: &str, action: &str) -> Result<()> {
        let tx = self.0.transaction()?;
        let now: String =
            tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| {
                row.get(0)
            })?;
        tx.execute(
            "INSERT INTO job(id,title,status,created_at,updated_at) VALUES(?1,?2,?3,?4,?4)
            ON CONFLICT(id) DO UPDATE SET status=excluded.status,updated_at=excluded.updated_at",
            params![job.id, job.title, job.status, now],
        )?;
        let data = serde_json::to_string(job)?;
        tx.execute("INSERT INTO draft(job_id,content) VALUES(?1,?2) ON CONFLICT(job_id) DO UPDATE SET content=excluded.content",params![job.id,data])?;
        tx.execute("INSERT INTO revision(id,job_id,content,sha256) VALUES(?1,?2,?3,?4) ON CONFLICT(id) DO NOTHING",params![job.revision,job.id,data,hash])?;
        tx.execute("INSERT INTO audit(at,actor,action,entity,entity_id) VALUES(?1,'local-user',?2,'job',?3)",params![now,action,job.id])?;
        tx.commit()?;
        Ok(())
    }
}
