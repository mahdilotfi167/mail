//! Phase 0 / R8: inspect a consistent, in-memory copy of a SQLCipher store.
use std::path::Path;
use std::process::ExitCode;

use mail_agent_secrets::{KeyringStore, SecretKey, SecretStore};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [help] if help == "--help" => {
            Ok(json!({"usage": "e2e-inspect-store /path/to/ACCOUNT_ID.sqlite"}))
        }
        [path] => inspect(Path::new(path)),
        _ => Err("Specify the path to one account's SQLite store"),
    };
    match result {
        Ok(report) => {
            println!("{}", json!({"ok": true, "report": report}));
            ExitCode::SUCCESS
        }
        Err(error) => {
            // Never print native keychain/SQL errors or any key material.
            println!("{}", json!({"ok": false, "error": error}));
            ExitCode::FAILURE
        }
    }
}

fn inspect(path: &Path) -> Result<Value, &'static str> {
    let account = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 100
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        .ok_or("Expected a store named ACCOUNT_ID.sqlite")?;
    if path.extension().is_none_or(|ext| ext != "sqlite") || !path.is_file() {
        return Err("The requested store does not exist");
    }
    let key_id = SecretKey::new("mailbox", format!("{account}/sqlcipher"));
    let key = KeyringStore::default()
        .get(&key_id)
        .map_err(|_| "Mailbox keychain unavailable")?
        .ok_or("Mailbox key not found")?;
    let copy = snapshot(path, key.expose_secret())
        .map_err(|_| "Could not copy the encrypted store consistently")?;
    summarize(&copy).map_err(|_| "Could not query the copied store schema")
}

fn snapshot(path: &Path, key: &[u8]) -> Result<Connection, Box<dyn std::error::Error>> {
    // SQLCipher disables the page-level backup API on encrypted stores. Its
    // export function copies one consistent view (including committed WAL data)
    // into an attached in-memory database; no plaintext DB is written to disk.
    let path = path.canonicalize()?;
    // Encode the whole path so a filename can't inject URI parameters.
    let mut uri = String::from("file:");
    for byte in path.as_os_str().as_encoded_bytes() {
        use std::fmt::Write;
        let _ = write!(uri, "%{byte:02X}");
    }
    uri.push_str("?mode=ro");
    let db = Connection::open_in_memory()?;
    db.execute_batch("PRAGMA temp_store=MEMORY; PRAGMA busy_timeout=2000;")?;
    db.execute("ATTACH DATABASE ?1 AS source KEY ?2", params![uri, key])?;
    db.execute_batch("BEGIN;")?;
    db.query_row("SELECT sqlcipher_export('main', 'source')", [], |_| Ok(()))?;
    db.execute_batch("COMMIT; DETACH DATABASE source; PRAGMA query_only=ON;")?;
    Ok(db)
}

fn summarize(db: &Connection) -> rusqlite::Result<Value> {
    let mut folder_query = db.prepare(
        "SELECT f.id, f.display_name, f.folder_class, f.total_count, f.unread_count,
                f.last_synced_at, COUNT(i.id),
                SUM(CASE WHEN i.id IS NOT NULL AND COALESCE(TRIM(i.sender_name), '') = ''
                         AND COALESCE(TRIM(i.sender_address), '') = '' THEN 1 ELSE 0 END)
         FROM folders f LEFT JOIN items i ON i.folder_id = f.id AND i.is_deleted = 0
         WHERE f.is_deleted = 0 GROUP BY f.id ORDER BY f.display_name, f.id",
    )?;
    let folders = folder_query.query_map([], |row| Ok(json!({
        "id": row.get::<_, String>(0)?, "folder": row.get::<_, String>(1)?,
        "class": row.get::<_, Option<String>>(2)?, "serverTotal": row.get::<_, i64>(3)?,
        "serverUnread": row.get::<_, i64>(4)?, "lastSyncedAt": row.get::<_, Option<i64>>(5)?,
        "cachedRows": row.get::<_, i64>(6)?, "withoutSender": row.get::<_, i64>(7)?,
    })))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let mut sync_query = db.prepare(
        "SELECT kind, COUNT(*), SUM(state != ''), MIN(updated_at), MAX(updated_at)
         FROM sync_state GROUP BY kind ORDER BY kind",
    )?;
    let sync = sync_query
        .query_map([], |row| {
            Ok(json!({
                "kind": row.get::<_, String>(0)?, "rows": row.get::<_, i64>(1)?,
                "populated": row.get::<_, i64>(2)?, "oldestUpdate": row.get::<_, i64>(3)?,
                "latestUpdate": row.get::<_, i64>(4)?,
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let orphaned: i64 = db.query_row(
        "SELECT COUNT(*) FROM items i WHERE NOT i.is_deleted AND NOT EXISTS
         (SELECT 1 FROM folders f WHERE f.id = i.folder_id AND NOT f.is_deleted)",
        [],
        |row| row.get(0),
    )?;
    let pending_writes: i64 = db.query_row(
        "SELECT COUNT(*) FROM outbox WHERE status IN ('pending', 'in_flight', 'awaiting_conflict')",
        [],
        |row| row.get(0),
    )?;
    Ok(
        json!({"folders": folders, "sync": sync, "orphanedRows": orphaned, "pendingWrites": pending_writes}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use mail_agent_store::{Store, StoreKey};
    use rusqlite::DEFAULT_NAME;

    #[test]
    fn copies_committed_encrypted_wal_without_exposing_content() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mail.sqlite");
        let bytes = b"test-only-encryption-key";
        let _store = Store::open(&path, &StoreKey::from_bytes(bytes.to_vec())).unwrap();
        let writer = Connection::open(&path).unwrap();
        writer.key(DEFAULT_NAME, bytes, false).unwrap();
        writer
            .execute_batch(
                "INSERT INTO folders (id, display_name) VALUES ('f', 'Inbox');
            INSERT INTO items (id, folder_id, subject) VALUES ('i', 'f', 'private subject');
            INSERT INTO sync_state VALUES ('folder', 'f', 'private cursor', 1);",
            )
            .unwrap();
        assert!(path.with_extension("sqlite-wal").metadata().unwrap().len() > 0);
        let copy = snapshot(&path, bytes).unwrap();
        let report = summarize(&copy).unwrap();
        assert_eq!(report["folders"][0]["cachedRows"], 1);
        assert_eq!(report["folders"][0]["withoutSender"], 1);
        assert_eq!(report["sync"][0]["populated"], 1);
        assert_eq!(report["pendingWrites"], 0);
        assert!(!report.to_string().contains("private"));
        assert!(copy.execute_batch("DELETE FROM items").is_err());
    }
}
