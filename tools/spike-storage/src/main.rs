//! PLAN-platform Spike R3 harness.
//!
//! This binary answers one narrow question with local evidence:
//! can `rusqlite` with `bundled-sqlcipher-vendored-openssl` open a keyed
//! database, build an FTS5 index over 3.2k synthetic rows, reject a wrong or
//! missing key, and answer a warm FTS query in under 50 ms on this desktop?
//!
//! It does not test Windows, macOS, Android, iOS, production key management,
//! Persian search quality (Spike R5), or a real mailbox. All mail-like data is
//! synthetic and generated in-process. The database lives in a temporary
//! directory and is deleted after the run unless `--keep` is given.

use rusqlite::{Connection, DEFAULT_NAME};
use std::env;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SPIKE: &str = "R3";
const SEED: u64 = 0x9E37_79B9_7F4A_7C15;
const DEFAULT_ROWS: usize = 3_200;
const DEFAULT_ITERATIONS: usize = 200;
const THRESHOLD_MS: f64 = 50.0;

/// Synthetic passphrase. It is deliberately not a secret and is not printed.
/// A production build would obtain a key from the OS keychain; that is outside
/// this spike.
const SYNTHETIC_KEY: &[u8] = b"spike-r3-synthetic-key-not-a-real-secret";
const WRONG_KEY: &[u8] = b"spike-r3-wrong-key";

/// The encrypted database must never contain this byte sequence in plaintext.
const SENTINEL: &str = "R3PLAINTEXTSENTINEL7f3c9b1e-must-not-appear";

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;
PRAGMA temp_store = MEMORY;

CREATE TABLE items (
    id              INTEGER PRIMARY KEY,
    subject         TEXT NOT NULL,
    sender          TEXT NOT NULL,
    recipients      TEXT NOT NULL,
    body_text       TEXT NOT NULL,
    attachment_text TEXT NOT NULL
);

-- Contentless FTS5 keeps raw display text out of the index and only stores the
-- normalized terms. One FTS row per item, keyed by the item rowid.
CREATE VIRTUAL TABLE items_fts USING fts5(
    subject,
    participants,
    body_text,
    attachment_text,
    content = '',
    tokenize = 'unicode61 remove_diacritics 2'
);
"#;

const FA_SUBJECTS: &[&str] = &[
    "گزارش جلسه پروژه آلفا",
    "به‌روزرسانی برنامه پروژه بتا",
    "صورت‌جلسه همکاری تیم",
    "گزارش هفتگی و بودجه",
    "دعوت به جلسه پروژه",
];

const EN_SUBJECTS: &[&str] = &[
    "Project status for Alpha",
    "Budget review for the project",
    "Meeting notes and project plan",
    "Weekly report",
];

const FA_SENTENCES: &[&str] = &[
    "گزارش پروژه برای جلسه فردا آماده شد.",
    "همکاری تیم در برنامه پروژه ادامه دارد.",
    "صورت‌جلسه جلسه با بودجه و برنامه به‌روز شد.",
    "یادآوری: گزارش هفتگی پروژه را ارسال کنید.",
    "کاربران درباره برنامه و بودجه پروژه پرسیدند.",
    "پیوست گزارش جلسه را ببینید.",
];

const EN_SENTENCES: &[&str] = &[
    "The project report for the meeting is ready.",
    "Budget review and project planning continue this week.",
    "Meeting notes include the report and the project plan.",
    "Please send the weekly report before the project meeting.",
];

const ATTACHMENTS: &[&str] = &[
    "گزارش-پروژه-نمونه.pdf",
    "صورت‌جلسه-نمونه.txt",
    "project-plan-example.pdf",
    "budget-example.csv",
];

struct Args {
    rows: usize,
    iterations: usize,
    json: Option<PathBuf>,
    markdown: Option<PathBuf>,
    keep: bool,
    help: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            rows: DEFAULT_ROWS,
            iterations: DEFAULT_ITERATIONS,
            json: None,
            markdown: None,
            keep: false,
            help: false,
        }
    }
}

struct TempDir {
    path: PathBuf,
    keep: bool,
}

impl Drop for TempDir {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

#[derive(Clone, Debug)]
struct KeyProbe {
    rejected: bool,
    rows: Option<i64>,
    error_code: String,
    message: String,
}

#[derive(Debug)]
struct Percentiles {
    samples: usize,
    min_ms: f64,
    mean_ms: f64,
    median_ms: f64,
    p95_ms: f64,
    max_ms: f64,
}

#[derive(Debug)]
struct QueryTiming {
    name: String,
    expression: String,
    hits: usize,
    warm: Percentiles,
}

#[derive(Debug)]
struct Sidecar {
    suffix: String,
    bytes: u64,
    header_hex: String,
    sqlite_header: bool,
    sentinel_found: bool,
}

#[derive(Debug)]
struct BuildTimings {
    open_and_key_ms: f64,
    schema_ms: f64,
    insert_and_index_ms: f64,
    checkpoint_ms: f64,
    total_ms: f64,
}

#[derive(Debug)]
struct Report {
    generated_unix_s: u64,
    package_version: String,
    rustc: String,
    cargo: String,
    os: String,
    arch: String,
    rows: usize,
    seed: u64,
    key_source: String,
    key_bytes: usize,
    cipher_version: String,
    cipher_provider: String,
    sqlite_version: String,
    journal_mode: String,
    fts5_compile_option: bool,
    fts5_table: String,
    compile_options: Vec<String>,
    db_path_kept: bool,
    db_size_bytes: u64,
    page_count: i64,
    page_size: i64,
    db_header_hex: String,
    db_header_is_sqlite: bool,
    sentinel: String,
    sentinel_found_in_any_file: bool,
    sidecars: Vec<Sidecar>,
    cipher_integrity: String,
    integrity_check: String,
    correct_reopen: KeyProbe,
    wrong_key: KeyProbe,
    no_key: KeyProbe,
    build: BuildTimings,
    reopen_and_count_ms: f64,
    first_query_ms: f64,
    first_query_hits: usize,
    queries: Vec<QueryTiming>,
    threshold_ms: f64,
    encryption_ok: bool,
    keying_ok: bool,
    p95_ok: bool,
    max_ok: bool,
    pass: bool,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("spike-storage: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args = parse_args()?;
    if args.help {
        print_help();
        return Ok(());
    }
    if args.rows < 1 {
        return Err("--rows must be at least 1".into());
    }
    if args.iterations < 1 {
        return Err("--iterations must be at least 1".into());
    }

    let temp = TempDir {
        path: env::temp_dir().join(format!(
            "spike-storage-r3-{}-{}",
            std::process::id(),
            now_unix_s()
        )),
        keep: args.keep,
    };
    fs::create_dir_all(&temp.path)?;
    let db_path = temp.path.join("r3.sqlcipher");

    eprintln!(
        "spike-storage: building {} synthetic rows in {}",
        args.rows,
        db_path.display()
    );

    let start = Instant::now();

    let mut conn = Connection::open(&db_path)?;
    let t = Instant::now();
    conn.key(DEFAULT_NAME, SYNTHETIC_KEY, false)?;
    // Check that the keyed connection is readable before timing the schema.
    // On a brand-new database SQLCipher performs its first key derivation on
    // the first write, so that cost lands in the schema timing below, not here.
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |row| {
        row.get::<_, i64>(0)
    })?;
    let open_and_key_ms = millis(t.elapsed());

    let t = Instant::now();
    conn.execute_batch(SCHEMA)?;
    let schema_ms = millis(t.elapsed());

    let t = Instant::now();
    insert_rows(&mut conn, args.rows)?;
    let insert_and_index_ms = millis(t.elapsed());

    let t = Instant::now();
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
    let checkpoint_ms = millis(t.elapsed());

    let total_ms = millis(start.elapsed());

    let cipher_version = scalar_text(&conn, "PRAGMA cipher_version");
    let cipher_provider = scalar_text(&conn, "PRAGMA cipher_provider");
    let sqlite_version: String =
        conn.query_row("SELECT sqlite_version()", [], |row| row.get(0))?;
    let journal_mode = scalar_text(&conn, "PRAGMA journal_mode");
    let fts5_compile_option: bool = conn.query_row(
        "SELECT sqlite_compileoption_used('ENABLE_FTS5')",
        [],
        |row| row.get::<_, i64>(0),
    )? != 0;
    let fts5_table: String = conn.query_row(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'items_fts'",
        [],
        |row| row.get(0),
    )?;
    let compile_options = {
        let mut statement = conn.prepare("PRAGMA compile_options")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        let mut options = Vec::new();
        for row in rows {
            options.push(row?);
        }
        options
    };

    let row_count: i64 =
        conn.query_row("SELECT count(*) FROM items", [], |row| row.get(0))?;
    if row_count != args.rows as i64 {
        return Err(format!(
            "row count mismatch: inserted {}, found {}",
            args.rows, row_count
        )
        .into());
    }

    let page_count: i64 = conn.query_row("PRAGMA page_count", [], |row| row.get(0))?;
    let page_size: i64 = scalar_text(&conn, "PRAGMA page_size")
        .trim()
        .parse()
        .unwrap_or(0);
    let cipher_integrity = scalar_text(&conn, "PRAGMA cipher_integrity_check");
    let integrity_check = scalar_text(&conn, "PRAGMA integrity_check");

    drop(conn);

    let sidecars = inspect_sidecars(&db_path)?;
    let main_sidecar = sidecars
        .iter()
        .find(|sidecar| sidecar.suffix.is_empty())
        .ok_or("database file was not created")?;
    let db_size_bytes = main_sidecar.bytes;
    let db_header_hex = main_sidecar.header_hex.clone();
    let db_header_is_sqlite = main_sidecar.sqlite_header;
    let sentinel_found_in_any_file = sidecars.iter().any(|sidecar| sidecar.sentinel_found);

    let correct_reopen = probe_key(&db_path, Some(SYNTHETIC_KEY));
    let wrong_key = probe_key(&db_path, Some(WRONG_KEY));
    let no_key = probe_key(&db_path, None);

    // Reopen with the correct key and measure a cold first query, then warm
    // query latency with prepared statements across several query shapes.
    let reopen_start = Instant::now();
    let conn = Connection::open(&db_path)?;
    conn.key(DEFAULT_NAME, SYNTHETIC_KEY, false)?;
    let reopened_count: i64 =
        conn.query_row("SELECT count(*) FROM items", [], |row| row.get(0))?;
    if reopened_count != args.rows as i64 {
        return Err(format!(
            "reopen count mismatch: expected {}, found {}",
            args.rows, reopened_count
        )
        .into());
    }
    let reopen_and_count_ms = millis(reopen_start.elapsed());

    let query_defs: Vec<(&str, Vec<&str>)> = vec![
        ("fa_project", vec!["پروژه"]),
        ("fa_meeting_report", vec!["جلسه", "گزارش"]),
        ("fa_arabic_variant", vec!["همكاري"]),
        ("en_project", vec!["project"]),
        ("mixed_budget", vec!["budget", "پروژه"]),
    ];

    let first_expression = fts_expression(&query_defs[0].1);
    let first_start = Instant::now();
    let first_query_hits = run_fts_query(&conn, &first_expression)?;
    let first_query_ms = millis(first_start.elapsed());

    let mut queries = Vec::new();
    for (name, terms) in &query_defs {
        let expression = fts_expression(terms);
        // Warm the page cache and statement cache before recording samples.
        for _ in 0..5 {
            run_fts_query(&conn, &expression)?;
        }
        let mut samples = Vec::with_capacity(args.iterations);
        let mut hits = 0;
        for _ in 0..args.iterations {
            let t = Instant::now();
            hits = run_fts_query(&conn, &expression)?;
            samples.push(millis(t.elapsed()));
        }
        queries.push(QueryTiming {
            name: (*name).to_string(),
            expression,
            hits,
            warm: percentiles(&mut samples),
        });
    }

    drop(conn);

    let encryption_ok = !sentinel_found_in_any_file && !db_header_is_sqlite;
    let keying_ok = correct_reopen.rows == Some(args.rows as i64)
        && wrong_key.rejected
        && no_key.rejected;
    let p95_ok = queries.iter().all(|query| query.warm.p95_ms < THRESHOLD_MS);
    let max_ok = queries.iter().all(|query| query.warm.max_ms < THRESHOLD_MS);
    let pass = encryption_ok && keying_ok && p95_ok;

    let report = Report {
        generated_unix_s: now_unix_s(),
        package_version: env!("CARGO_PKG_VERSION").to_string(),
        rustc: command_version("rustc", &["--version"]),
        cargo: command_version("cargo", &["--version"]),
        os: env::consts::OS.to_string(),
        arch: env::consts::ARCH.to_string(),
        rows: args.rows,
        seed: SEED,
        key_source:
            "fixed synthetic passphrase in the harness; production keychain is not tested"
                .to_string(),
        key_bytes: SYNTHETIC_KEY.len(),
        cipher_version,
        cipher_provider,
        sqlite_version,
        journal_mode,
        fts5_compile_option,
        fts5_table,
        compile_options,
        db_path_kept: args.keep,
        db_size_bytes,
        page_count,
        page_size,
        db_header_hex,
        db_header_is_sqlite,
        sentinel: SENTINEL.to_string(),
        sentinel_found_in_any_file,
        sidecars,
        cipher_integrity,
        integrity_check,
        correct_reopen,
        wrong_key,
        no_key,
        build: BuildTimings {
            open_and_key_ms,
            schema_ms,
            insert_and_index_ms,
            checkpoint_ms,
            total_ms,
        },
        reopen_and_count_ms,
        first_query_ms,
        first_query_hits,
        queries,
        threshold_ms: THRESHOLD_MS,
        encryption_ok,
        keying_ok,
        p95_ok,
        max_ok,
        pass,
    };

    if let Some(path) = &args.json {
        write_file(path, &report_json(&report))?;
        eprintln!("spike-storage: wrote {}", path.display());
    }
    if let Some(path) = &args.markdown {
        write_file(path, &report_markdown(&report))?;
        eprintln!("spike-storage: wrote {}", path.display());
    }

    print_summary(&report);
    if args.keep {
        eprintln!("spike-storage: kept database at {}", db_path.display());
    }

    if report.pass {
        Ok(())
    } else {
        Err("R3 acceptance failed; see the report above".into())
    }
}

fn parse_args() -> Result<Args, Box<dyn Error>> {
    let mut args = Args::default();
    let mut iter = env::args().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--rows" => {
                let value = iter.next().ok_or("--rows needs a value")?;
                args.rows = value.parse()?;
            }
            "--iterations" => {
                let value = iter.next().ok_or("--iterations needs a value")?;
                args.iterations = value.parse()?;
            }
            "--json" => {
                let value = iter.next().ok_or("--json needs a path")?;
                args.json = Some(PathBuf::from(value));
            }
            "--markdown" => {
                let value = iter.next().ok_or("--markdown needs a path")?;
                args.markdown = Some(PathBuf::from(value));
            }
            "--keep" => args.keep = true,
            "-h" | "--help" => args.help = true,
            other => return Err(format!("unknown argument: {other}").into()),
        }
    }
    Ok(args)
}

fn print_help() {
    println!(
        "spike-storage {} (PLAN-platform Spike R3)\n\n\
         Usage: cargo run --release -- [options]\n\n\
         Options:\n\
         \x20 --rows N          synthetic rows to insert (default {DEFAULT_ROWS})\n\
         \x20 --iterations N    warm query samples per query shape (default {DEFAULT_ITERATIONS})\n\
         \x20 --json PATH       write machine-readable evidence\n\
         \x20 --markdown PATH   write a human-readable summary\n\
         \x20 --keep            keep the temporary encrypted database\n\
         \x20 -h, --help        show this help",
        env!("CARGO_PKG_VERSION")
    );
}

fn insert_rows(conn: &mut Connection, rows: usize) -> Result<(), Box<dyn Error>> {
    let mut rng = XorShift64::new(SEED);
    let tx = conn.transaction()?;
    {
        let mut item_statement = tx.prepare(
            "INSERT INTO items
             (id, subject, sender, recipients, body_text, attachment_text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        let mut fts_statement = tx.prepare(
            "INSERT INTO items_fts
             (rowid, subject, participants, body_text, attachment_text)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;

        for id in 1..=rows {
            let persian = rng.below(10) < 6;
            let subject = if persian {
                pick(&mut rng, FA_SUBJECTS)
            } else {
                pick(&mut rng, EN_SUBJECTS)
            };
            let sender = format!("person{}@example.test", rng.below(500));
            let recipients = format!(
                "team{}@example.test; person{}@example.test",
                rng.below(40),
                rng.below(500)
            );

            let mut body = String::new();
            let sentences = if persian {
                FA_SENTENCES
            } else {
                EN_SENTENCES
            };
            for _ in 0..(3 + rng.below(4)) {
                body.push_str(pick(&mut rng, sentences));
                body.push(' ');
            }
            // Every fifth row is deliberately mixed-language so the mixed
            // query below has a stable, non-zero result set.
            if id % 5 == 0 {
                body.push_str("Project budget review, with پروژه in the same document. ");
            }
            if id == 1 {
                body.push_str(SENTINEL);
                body.push(' ');
            }

            let attachment_text = if rng.below(4) == 0 {
                format!("attachment {}", pick(&mut rng, ATTACHMENTS))
            } else {
                String::new()
            };

            let participants = format!("{sender} {recipients}");
            item_statement.execute((
                id as i64,
                subject,
                &sender,
                &recipients,
                &body,
                &attachment_text,
            ))?;
            fts_statement.execute((
                id as i64,
                normalize(subject),
                normalize(&participants),
                normalize(&body),
                normalize(&attachment_text),
            ))?;
        }
    }
    tx.commit()?;
    Ok(())
}

fn probe_key(path: &Path, key: Option<&[u8]>) -> KeyProbe {
    let result = (|| -> rusqlite::Result<i64> {
        let conn = Connection::open(path)?;
        if let Some(key) = key {
            conn.key(DEFAULT_NAME, key, false)?;
        }
        conn.query_row("SELECT count(*) FROM items", [], |row| row.get(0))
    })();

    match result {
        Ok(rows) => KeyProbe {
            rejected: false,
            rows: Some(rows),
            error_code: String::new(),
            message: String::new(),
        },
        Err(error) => KeyProbe {
            rejected: true,
            rows: None,
            error_code: error
                .sqlite_error_code()
                .map(|code| format!("{code:?}"))
                .unwrap_or_else(|| "none".to_string()),
            message: error.to_string(),
        },
    }
}

fn run_fts_query(conn: &Connection, expression: &str) -> rusqlite::Result<usize> {
    let mut statement = conn.prepare_cached(
        "SELECT rowid FROM items_fts
         WHERE items_fts MATCH ?1
         ORDER BY bm25(items_fts)
         LIMIT 20",
    )?;
    let rows = statement.query_map([expression], |row| row.get::<_, i64>(0))?;
    let mut hits = 0;
    for row in rows {
        row?;
        hits += 1;
    }
    Ok(hits)
}

fn fts_expression(terms: &[&str]) -> String {
    terms
        .iter()
        .map(|term| {
            let normalized = normalize(term);
            format!("\"{}\"", normalized.replace('"', "\"\""))
        })
        .collect::<Vec<_>>()
        .join(" AND ")
}

fn normalize(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut previous_space = false;
    for character in input.chars() {
        let mapped = match character {
            // Arabic yeh and kaf to Persian forms.
            '\u{064A}' => Some('\u{06CC}'),
            '\u{0643}' => Some('\u{06A9}'),
            // Joiners and Arabic diacritics are not searchable.
            '\u{200C}' | '\u{200D}' => None,
            '\u{064B}'..='\u{065F}' | '\u{0670}' => None,
            // Persian and Arabic-Indic digits to ASCII digits.
            '\u{06F0}'..='\u{06F9}' => {
                char::from_u32('0' as u32 + (character as u32 - 0x06F0))
            }
            '\u{0660}'..='\u{0669}' => {
                char::from_u32('0' as u32 + (character as u32 - 0x0660))
            }
            other => Some(other),
        };

        if let Some(character) = mapped {
            if character.is_whitespace() {
                if !previous_space {
                    output.push(' ');
                    previous_space = true;
                }
            } else {
                output.push(character.to_ascii_lowercase());
                previous_space = false;
            }
        }
    }
    output.trim().to_string()
}

fn inspect_sidecars(path: &Path) -> Result<Vec<Sidecar>, Box<dyn Error>> {
    let mut result = Vec::new();
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut name = path.as_os_str().to_os_string();
        name.push(suffix);
        let sidecar_path = PathBuf::from(name);
        if !sidecar_path.exists() {
            continue;
        }
        let bytes = fs::read(&sidecar_path)?;
        result.push(Sidecar {
            suffix: suffix.to_string(),
            bytes: bytes.len() as u64,
            header_hex: hex_prefix(&bytes, 16),
            sqlite_header: bytes.starts_with(b"SQLite format 3\0"),
            sentinel_found: contains(&bytes, SENTINEL.as_bytes()),
        });
    }
    Ok(result)
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|window| window == needle)
}

fn hex_prefix(bytes: &[u8], count: usize) -> String {
    let mut result = String::with_capacity(count * 2);
    for byte in bytes.iter().take(count) {
        let _ = write!(result, "{byte:02x}");
    }
    result
}

fn percentiles(samples: &mut [f64]) -> Percentiles {
    samples.sort_by(|a, b| a.total_cmp(b));
    let count = samples.len();
    let mean = if count == 0 {
        0.0
    } else {
        samples.iter().sum::<f64>() / count as f64
    };
    Percentiles {
        samples: count,
        min_ms: samples.first().copied().unwrap_or(0.0),
        mean_ms: mean,
        median_ms: percentile(samples, 50.0),
        p95_ms: percentile(samples, 95.0),
        max_ms: samples.last().copied().unwrap_or(0.0),
    }
}

fn percentile(sorted: &[f64], percent: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = ((percent / 100.0) * (sorted.len() as f64 - 1.0)).round() as usize;
    sorted[rank.min(sorted.len() - 1)]
}

fn scalar_text(conn: &Connection, sql: &str) -> String {
    match conn.query_row(sql, [], |row| row.get::<_, String>(0)) {
        Ok(value) => value,
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            "no rows (not returned by this build)".to_string()
        }
        Err(error) => format!("error: {error}"),
    }
}

fn command_version(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .unwrap_or_else(|| "unavailable".to_string())
}

fn now_unix_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn write_file(path: &Path, contents: &str) -> Result<(), Box<dyn Error>> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, contents)?;
    Ok(())
}

fn print_summary(report: &Report) {
    let worst_p95 = report
        .queries
        .iter()
        .map(|query| query.warm.p95_ms)
        .fold(0.0_f64, f64::max);
    let worst_max = report
        .queries
        .iter()
        .map(|query| query.warm.max_ms)
        .fold(0.0_f64, f64::max);

    println!("PLAN-platform Spike R3 — local storage evidence");
    println!("  platform: {} {} ({} only)", report.os, report.arch, report.os);
    println!(
        "  SQLCipher {} via {}; SQLite {}",
        report.cipher_version, report.cipher_provider, report.sqlite_version
    );
    println!(
        "  FTS5 compiled: {}; table: {}; rows: {}; db: {} bytes",
        report.fts5_compile_option, report.fts5_table, report.rows, report.db_size_bytes
    );
    println!(
        "  build: open+key {:.2} ms, schema {:.2} ms, insert+index {:.2} ms, total {:.2} ms",
        report.build.open_and_key_ms,
        report.build.schema_ms,
        report.build.insert_and_index_ms,
        report.build.total_ms
    );
    println!(
        "  cold first FTS query: {:.2} ms ({} rows returned, limit 20)",
        report.first_query_ms, report.first_query_hits
    );
    println!(
        "  warm FTS p95 / max: {:.2} / {:.2} ms (threshold {:.0} ms)",
        worst_p95, worst_max, report.threshold_ms
    );
    println!(
        "  correct reopen: {}; wrong key rejected: {} ({}); missing key rejected: {} ({})",
        report
            .correct_reopen
            .rows
            .map(|rows| format!("{rows} rows"))
            .unwrap_or_else(|| "failed".to_string()),
        report.wrong_key.rejected,
        report.wrong_key.error_code,
        report.no_key.rejected,
        report.no_key.error_code
    );
    println!(
        "  plaintext sentinel present: {}; SQLite header present: {}",
        report.sentinel_found_in_any_file, report.db_header_is_sqlite
    );
    println!(
        "  acceptance (p95 < {:.0} ms, keying, encryption): {}",
        report.threshold_ms,
        if report.pass { "PASS" } else { "FAIL" }
    );
    println!("  scope: Linux local run only; other targets unverified; no real mail");
}

fn report_json(report: &Report) -> String {
    let queries = report
        .queries
        .iter()
        .map(|query| {
            format!(
                "{{\"name\":{},\"expression\":{},\"returned_rows\":{},\"limit\":20,\"warm\":{}}}",
                json_string(&query.name),
                json_string(&query.expression),
                query.hits,
                percentiles_json(&query.warm)
            )
        })
        .collect::<Vec<_>>()
        .join(",\n      ");

    let sidecars = report
        .sidecars
        .iter()
        .map(|sidecar| {
            format!(
                "{{\"suffix\":{},\"bytes\":{},\"header_hex\":{},\"sqlite_header\":{},\"sentinel_found\":{}}}",
                json_string(&sidecar.suffix),
                sidecar.bytes,
                json_string(&sidecar.header_hex),
                sidecar.sqlite_header,
                sidecar.sentinel_found
            )
        })
        .collect::<Vec<_>>()
        .join(",\n      ");

    let compile_options = report
        .compile_options
        .iter()
        .map(|option| json_string(option))
        .collect::<Vec<_>>()
        .join(", ");

    format!(
        r#"{{
  "spike": "{SPIKE}",
  "generated_unix_s": {},
  "harness_version": {},
  "platform": {{
    "os": {},
    "arch": {},
    "rustc": {},
    "cargo": {}
  }},
  "scope": {{
    "tested_here": "only the platform above",
    "unverified": ["Windows", "macOS", "Android", "iOS"],
    "real_mail": false,
    "persian_search_quality": "not measured; Spike R5",
    "key_management": "not tested; fixed synthetic passphrase",
    "timing_note": "schema includes SQLCipher first-write key derivation for a new database; reopen+count includes key derivation for an existing database"
  }},
  "dataset": {{
    "rows": {},
    "seed": "0x{:016x}",
    "synthetic": true
  }},
  "sqlcipher": {{
    "cipher_version": {},
    "cipher_provider": {},
    "sqlite_version": {},
    "journal_mode": {},
    "fts5_compile_option": {},
    "fts5_table": {},
    "compile_options": [{}]
  }},
  "encryption_at_rest": {{
    "db_kept_after_run": {},
    "db_size_bytes": {},
    "page_count": {},
    "page_size": {},
    "db_header_hex": {},
    "db_header_is_sqlite": {},
    "sentinel": {},
    "sentinel_found_in_any_file": {},
    "sidecars": [
      {}
    ],
    "cipher_integrity_check": {},
    "integrity_check": {}
  }},
  "keying": {{
    "key_source": {},
    "key_bytes": {},
    "correct_reopen": {},
    "wrong_key": {},
    "missing_key": {}
  }},
  "timings_ms": {{
    "open_and_key": {:.3},
    "schema": {:.3},
    "insert_and_index": {:.3},
    "checkpoint": {:.3},
    "build_total": {:.3},
    "reopen_and_count": {:.3},
    "cold_first_query": {:.3},
    "cold_first_query_returned_rows": {},
    "warm_queries": [
      {}
    ]
  }},
  "acceptance": {{
    "threshold_ms": {:.1},
    "encryption_ok": {},
    "keying_ok": {},
    "warm_p95_under_threshold": {},
    "warm_max_under_threshold": {},
    "pass": {}
  }}
}}"#,
        report.generated_unix_s,
        json_string(&report.package_version),
        json_string(&report.os),
        json_string(&report.arch),
        json_string(&report.rustc),
        json_string(&report.cargo),
        report.rows,
        report.seed,
        json_string(&report.cipher_version),
        json_string(&report.cipher_provider),
        json_string(&report.sqlite_version),
        json_string(&report.journal_mode),
        report.fts5_compile_option,
        json_string(&report.fts5_table),
        compile_options,
        report.db_path_kept,
        report.db_size_bytes,
        report.page_count,
        report.page_size,
        json_string(&report.db_header_hex),
        report.db_header_is_sqlite,
        json_string(&report.sentinel),
        report.sentinel_found_in_any_file,
        sidecars,
        json_string(&report.cipher_integrity),
        json_string(&report.integrity_check),
        json_string(&report.key_source),
        report.key_bytes,
        probe_json(&report.correct_reopen),
        probe_json(&report.wrong_key),
        probe_json(&report.no_key),
        report.build.open_and_key_ms,
        report.build.schema_ms,
        report.build.insert_and_index_ms,
        report.build.checkpoint_ms,
        report.build.total_ms,
        report.reopen_and_count_ms,
        report.first_query_ms,
        report.first_query_hits,
        queries,
        report.threshold_ms,
        report.encryption_ok,
        report.keying_ok,
        report.p95_ok,
        report.max_ok,
        report.pass
    )
}

fn report_markdown(report: &Report) -> String {
    let worst_p95 = report
        .queries
        .iter()
        .map(|query| query.warm.p95_ms)
        .fold(0.0_f64, f64::max);
    let worst_max = report
        .queries
        .iter()
        .map(|query| query.warm.max_ms)
        .fold(0.0_f64, f64::max);

    let mut output = String::new();
    let _ = writeln!(output, "# Spike R3 — local storage evidence");
    let _ = writeln!(output);
    let _ = writeln!(
        output,
        "Generated at Unix time `{}` by `spike-storage {}`.",
        report.generated_unix_s, report.package_version
    );
    let _ = writeln!(output);
    let _ = writeln!(output, "## Scope");
    let _ = writeln!(output);
    let _ = writeln!(
        output,
        "This run covers **{} {} only**. Windows, macOS, Android and iOS are **unverified**. \
         All data is synthetic; no real mail is used. Persian search quality, production key \
         management and the OS keychain are outside this spike.",
        report.os, report.arch
    );
    let _ = writeln!(output);
    let _ = writeln!(output, "## Environment");
    let _ = writeln!(output);
    let _ = writeln!(output, "| Item | Value |");
    let _ = writeln!(output, "|---|---|");
    let _ = writeln!(output, "| Rust | `{}` |", md(&report.rustc));
    let _ = writeln!(output, "| Cargo | `{}` |", md(&report.cargo));
    let _ = writeln!(
        output,
        "| SQLCipher | `{}` (provider `{}`) |",
        md(&report.cipher_version),
        md(&report.cipher_provider)
    );
    let _ = writeln!(output, "| SQLite | `{}` |", md(&report.sqlite_version));
    let _ = writeln!(output, "| Journal | `{}` |", md(&report.journal_mode));
    let _ = writeln!(
        output,
        "| FTS5 compiled | `{}` |",
        report.fts5_compile_option
    );
    let _ = writeln!(output, "| FTS5 table | `{}` |", md(&report.fts5_table));
    let _ = writeln!(output);
    let _ = writeln!(output, "## Dataset and encryption");
    let _ = writeln!(output);
    let _ = writeln!(output, "| Item | Value |");
    let _ = writeln!(output, "|---|---|");
    let _ = writeln!(output, "| Synthetic rows | `{}` |", report.rows);
    let _ = writeln!(output, "| DB size | `{}` bytes |", report.db_size_bytes);
    let _ = writeln!(
        output,
        "| Page count × size | `{} × {}` |",
        report.page_count, report.page_size
    );
    let _ = writeln!(
        output,
        "| DB header (first 16 bytes) | `{}` |",
        md(&report.db_header_hex)
    );
    let _ = writeln!(
        output,
        "| SQLite header present | `{}` |",
        report.db_header_is_sqlite
    );
    let _ = writeln!(
        output,
        "| Plaintext sentinel found in any file | `{}` |",
        report.sentinel_found_in_any_file
    );
    let _ = writeln!(
        output,
        "| `cipher_integrity_check` | `{}` |",
        md(&report.cipher_integrity)
    );
    let _ = writeln!(
        output,
        "| `integrity_check` | `{}` |",
        md(&report.integrity_check)
    );
    let _ = writeln!(output);
    let _ = writeln!(output, "## Keying");
    let _ = writeln!(output);
    let _ = writeln!(output, "| Probe | Result |");
    let _ = writeln!(output, "|---|---|");
    let _ = writeln!(
        output,
        "| Correct key reopen | `{}` rows |",
        report
            .correct_reopen
            .rows
            .map(|rows| rows.to_string())
            .unwrap_or_else(|| "failed".to_string())
    );
    let _ = writeln!(
        output,
        "| Wrong key | rejected=`{}`, code=`{}`, message=`{}` |",
        report.wrong_key.rejected,
        md(&report.wrong_key.error_code),
        md(&report.wrong_key.message)
    );
    let _ = writeln!(
        output,
        "| Missing key | rejected=`{}`, code=`{}`, message=`{}` |",
        report.no_key.rejected,
        md(&report.no_key.error_code),
        md(&report.no_key.message)
    );
    let _ = writeln!(output);
    let _ = writeln!(output, "## Timings");
    let _ = writeln!(output);
    let _ = writeln!(output, "| Phase | ms |");
    let _ = writeln!(output, "|---|---:|");
    let _ = writeln!(output, "| Open + key | {:.3} |", report.build.open_and_key_ms);
    let _ = writeln!(output, "| Schema | {:.3} |", report.build.schema_ms);
    let _ = writeln!(
        output,
        "| Insert + FTS index | {:.3} |",
        report.build.insert_and_index_ms
    );
    let _ = writeln!(
        output,
        "| WAL checkpoint | {:.3} |",
        report.build.checkpoint_ms
    );
    let _ = writeln!(output, "| Build total | {:.3} |", report.build.total_ms);
    let _ = writeln!(
        output,
        "| Reopen + count | {:.3} |",
        report.reopen_and_count_ms
    );
    let _ = writeln!(
        output,
        "| Cold first FTS query ({} rows returned) | {:.3} |",
        report.first_query_hits, report.first_query_ms
    );
    let _ = writeln!(output);
    let _ = writeln!(output);
    let _ = writeln!(output, "| Query | Returned | min | mean | median | p95 | max |");
    let _ = writeln!(output, "|---|---:|---:|---:|---:|---:|---:|");
    for query in &report.queries {
        let _ = writeln!(
            output,
            "| `{}` | {} | {:.3} | {:.3} | {:.3} | {:.3} | {:.3} |",
            md(&query.name),
            query.hits,
            query.warm.min_ms,
            query.warm.mean_ms,
            query.warm.median_ms,
            query.warm.p95_ms,
            query.warm.max_ms
        );
    }
    let _ = writeln!(output);
    let _ = writeln!(output, "Samples per query: `{}`.", report.queries.first().map(|q| q.warm.samples).unwrap_or(0));
    let _ = writeln!(output);
    let _ = writeln!(
        output,
        "Timing note: `schema` includes SQLCipher's first-write key derivation for a new \
         database, and `reopen + count` includes key derivation for an existing database. \
         `open + key` is only the key call."
    );
    let _ = writeln!(output);
    let _ = writeln!(output, "## Acceptance");
    let _ = writeln!(output);
    let _ = writeln!(output, "| Check | Result |");
    let _ = writeln!(output, "|---|---|");
    let _ = writeln!(output, "| Warm p95 under {:.0} ms | `{}` |", report.threshold_ms, report.p95_ok);
    let _ = writeln!(
        output,
        "| Warm maximum under {:.0} ms | `{}` |",
        report.threshold_ms, report.max_ok
    );
    let _ = writeln!(output, "| Wrong/missing key rejected | `{}` |", report.keying_ok);
    let _ = writeln!(output, "| No plaintext sentinel, no SQLite header | `{}` |", report.encryption_ok);
    let _ = writeln!(output, "| **Overall** | **`{}`** |", report.pass);
    let _ = writeln!(output);
    let _ = writeln!(
        output,
        "Worst warm p95 across query shapes: **{:.3} ms**; worst warm maximum: **{:.3} ms**.",
        worst_p95, worst_max
    );
    let _ = writeln!(output);
    let _ = writeln!(output, "## Limits");
    let _ = writeln!(output);
    let _ = writeln!(
        output,
        "- This is a single-host local run, not CI evidence and not a cross-platform build result."
    );
    let _ = writeln!(
        output,
        "- The synthetic passphrase in the harness is not a key-management design. A production \
         build still needs the OS keychain and a documented threat model."
    );
    let _ = writeln!(
        output,
        "- FTS5 uses the built-in `unicode61` tokenizer. Persian normalization is applied at index \
         and query time in this harness, but recall/precision is Spike R5, not R3."
    );
    let _ = writeln!(
        output,
        "- The benchmark uses synthetic documents; real mail size, attachments and HTML bodies can \
         change latency and database size."
    );

    output
}

fn percentiles_json(percentiles: &Percentiles) -> String {
    format!(
        "{{\"samples\":{},\"min_ms\":{:.3},\"mean_ms\":{:.3},\"median_ms\":{:.3},\"p95_ms\":{:.3},\"max_ms\":{:.3}}}",
        percentiles.samples,
        percentiles.min_ms,
        percentiles.mean_ms,
        percentiles.median_ms,
        percentiles.p95_ms,
        percentiles.max_ms
    )
}

fn probe_json(probe: &KeyProbe) -> String {
    format!(
        "{{\"rejected\":{},\"rows\":{},\"error_code\":{},\"message\":{}}}",
        probe.rejected,
        probe
            .rows
            .map(|rows| rows.to_string())
            .unwrap_or_else(|| "null".to_string()),
        json_string(&probe.error_code),
        json_string(&probe.message)
    )
}

fn json_string(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            character if character <= '\u{1F}' => {
                let _ = write!(output, "\\u{:04x}", character as u32);
            }
            character => output.push(character),
        }
    }
    output.push('"');
    output
}

fn md(value: &str) -> String {
    value.replace('|', "\\|").replace('\n', " ")
}

fn pick<'a>(rng: &mut XorShift64, values: &'a [&'a str]) -> &'a str {
    values[rng.below(values.len())]
}

struct XorShift64 {
    state: u64,
}

impl XorShift64 {
    fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 { 1 } else { seed },
        }
    }

    fn next(&mut self) -> u64 {
        let mut value = self.state;
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.state = value;
        value
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() as usize) % bound
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_handles_persian_variants() {
        assert_eq!(normalize("همكاري"), "همکاری");
        assert_eq!(normalize("۱۲۳ ٤٥٦"), "123 456");
        assert_eq!(normalize("می\u{200C}خواهم"), "میخواهم");
        assert_eq!(normalize("كَتَبَ"), "کتب");
        assert_eq!(normalize("  a\n\t b  "), "a b");
    }

    #[test]
    fn fts_expression_quotes_terms() {
        assert_eq!(fts_expression(&["جلسه", "a\"b"]), "\"جلسه\" AND \"a\"\"b\"");
    }

    #[test]
    fn percentile_uses_nearest_rank() {
        assert_eq!(percentile(&[1.0, 2.0, 3.0, 4.0, 5.0], 50.0), 3.0);
        assert_eq!(percentile(&[1.0, 2.0, 3.0, 4.0, 5.0], 95.0), 5.0);
    }
}
