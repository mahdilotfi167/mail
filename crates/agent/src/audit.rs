//! Hash-chained audit sinks.
//!
//! Every entry hashes the previous entry, so deleting or editing an earlier
//! entry breaks verification. Records are redacted before they get here.

use std::{
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use agent_api::{
    AuditEntry, AuditError, AuditKind, AuditRecord, AuditSink, Clock, canonical_json, sha256_hex,
};

const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn entry_hash(seq: u64, at_ms: i64, record: &AuditRecord, prev_hash: &str) -> String {
    let value = serde_json::json!({
        "seq": seq,
        "at_ms": at_ms,
        "record": record,
        "prev": prev_hash,
    });
    sha256_hex(canonical_json(&value).to_string().as_bytes())
}

/// An in-memory, hash-chained audit log for tests and short-lived processes.
pub struct MemoryAudit {
    clock: Arc<dyn Clock>,
    inner: Mutex<AuditInner>,
}

#[derive(Default)]
struct AuditInner {
    entries: Vec<AuditEntry>,
    last_hash: String,
}

impl MemoryAudit {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            inner: Mutex::new(AuditInner {
                entries: Vec::new(),
                last_hash: GENESIS.to_owned(),
            }),
        }
    }

    pub fn entries(&self) -> Vec<AuditEntry> {
        self.inner.lock().expect("audit lock").entries.clone()
    }

    pub fn len(&self) -> usize {
        self.inner.lock().expect("audit lock").entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn kinds(&self) -> Vec<AuditKind> {
        self.entries()
            .into_iter()
            .map(|entry| entry.record.kind)
            .collect()
    }

    pub fn verify_chain(&self) -> Result<(), AuditError> {
        let entries = self.entries();
        let mut prev = GENESIS.to_owned();
        for entry in entries {
            if entry.prev_hash != prev {
                return Err(AuditError::BrokenChain(entry.seq));
            }
            let expected = entry_hash(entry.seq, entry.at_ms, &entry.record, &prev);
            if entry.hash != expected {
                return Err(AuditError::BrokenChain(entry.seq));
            }
            prev = entry.hash;
        }
        Ok(())
    }
}

impl AuditSink for MemoryAudit {
    fn record(&self, record: AuditRecord) -> Result<(), AuditError> {
        let at_ms = self.clock.now_ms();
        let mut inner = self.inner.lock().expect("audit lock");
        let seq = inner.entries.len() as u64 + 1;
        let prev_hash = inner.last_hash.clone();
        let hash = entry_hash(seq, at_ms, &record, &prev_hash);
        inner.entries.push(AuditEntry {
            seq,
            at_ms,
            record,
            prev_hash: prev_hash.clone(),
            hash: hash.clone(),
        });
        inner.last_hash = hash;
        Ok(())
    }
}

/// An append-only JSONL audit log that survives restarts.
///
/// Open it before the first write; the existing tail is read to recover the
/// last hash and sequence number.
pub struct JsonlAudit {
    path: PathBuf,
    clock: Arc<dyn Clock>,
    inner: Mutex<JsonlInner>,
}

struct JsonlInner {
    writer: BufWriter<File>,
    entries: Vec<AuditEntry>,
    last_hash: String,
}

impl JsonlAudit {
    pub fn open(path: impl AsRef<Path>, clock: Arc<dyn Clock>) -> Result<Self, AuditError> {
        let path = path.as_ref().to_path_buf();
        let mut entries = Vec::new();
        if path.exists() {
            let file =
                File::open(&path).map_err(|error| AuditError::Unavailable(error.to_string()))?;
            for line in BufReader::new(file).lines() {
                let line = line.map_err(|error| AuditError::Unavailable(error.to_string()))?;
                if line.trim().is_empty() {
                    continue;
                }
                let entry: AuditEntry = serde_json::from_str(&line)
                    .map_err(|error| AuditError::Unavailable(error.to_string()))?;
                entries.push(entry);
            }
        }
        let last_hash = entries
            .last()
            .map(|entry| entry.hash.clone())
            .unwrap_or_else(|| GENESIS.to_owned());
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|error| AuditError::Unavailable(error.to_string()))?;
        let audit = Self {
            path,
            clock,
            inner: Mutex::new(JsonlInner {
                writer: BufWriter::new(file),
                entries,
                last_hash,
            }),
        };
        audit.verify_chain()?;
        Ok(audit)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn entries(&self) -> Vec<AuditEntry> {
        self.inner.lock().expect("audit lock").entries.clone()
    }

    pub fn verify_chain(&self) -> Result<(), AuditError> {
        let inner = self.inner.lock().expect("audit lock");
        let mut prev = GENESIS.to_owned();
        for entry in &inner.entries {
            if entry.prev_hash != prev {
                return Err(AuditError::BrokenChain(entry.seq));
            }
            let expected = entry_hash(entry.seq, entry.at_ms, &entry.record, &prev);
            if entry.hash != expected {
                return Err(AuditError::BrokenChain(entry.seq));
            }
            prev = entry.hash.clone();
        }
        Ok(())
    }
}

impl AuditSink for JsonlAudit {
    fn record(&self, record: AuditRecord) -> Result<(), AuditError> {
        let at_ms = self.clock.now_ms();
        let mut inner = self.inner.lock().expect("audit lock");
        let seq = inner.entries.len() as u64 + 1;
        let prev_hash = inner.last_hash.clone();
        let hash = entry_hash(seq, at_ms, &record, &prev_hash);
        let entry = AuditEntry {
            seq,
            at_ms,
            record,
            prev_hash,
            hash: hash.clone(),
        };
        let line = serde_json::to_string(&entry)
            .map_err(|error| AuditError::Unavailable(error.to_string()))?;
        writeln!(inner.writer, "{line}")
            .and_then(|_| inner.writer.flush())
            .map_err(|error| AuditError::Unavailable(error.to_string()))?;
        inner.entries.push(entry);
        inner.last_hash = hash;
        Ok(())
    }
}
