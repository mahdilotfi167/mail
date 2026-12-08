# Spike R3 — keyed SQLCipher + FTS5 harness

Standalone harness for the storage question in
[`PLAN-platform.md` §10](../../PLAN-platform.md#10-spikes-before-or-alongside-phase-s):

> **R3:** Does SQLCipher (`bundled-sqlcipher`) build and run on Linux, Windows,
> macOS, Android and iOS with acceptable performance?
>
> Pass condition: it builds in CI and runs an FTS query over 3k items in under
> 50 ms on desktop.

This crate tests the **local Linux leg** with real keyed SQLCipher and real FTS5.
It does not claim the other targets or the CI matrix.

## Verified target

| Target | Status |
|---|---|
| Linux x86_64 | **Tested locally** with the run recorded in [`artifacts/r3-linux.md`](artifacts/r3-linux.md) |
| Windows | **Unverified** |
| macOS | **Unverified** |
| Android | **Unverified** |
| iOS | **Unverified** |

Only the host above was built and run. No cross-compilation, mobile build,
installer, or CI job is part of this harness.

## What the run exercises

- `rusqlite 0.43.0` with `bundled-sqlcipher-vendored-openssl`, so SQLCipher and
  OpenSSL are compiled from pinned sources instead of using a system SQLCipher.
- A database opened with `Connection::key`; a correct reopen, a wrong key, and a
  missing key are all probed.
- FTS5 (`unicode61 remove_diacritics 2`) over **3,200 synthetic rows** with
  subject, participants, body and attachment text.
- Persian normalization at index and query time (Arabic/Persian yeh and kaf,
  Arabic diacritics, ZWNJ, Persian/Arabic-Indic digits). This is only a smoke
  path for R3; search quality is **Spike R5** and is not measured here.
- Encryption-at-rest checks: the SQLite header must be absent and a unique
  plaintext sentinel must not appear in the database or its sidecar files.
- Cold first-query time and warm query latency across five query shapes, with
  200 samples per shape by default.
- `PRAGMA integrity_check`, `PRAGMA cipher_version`, compile options, page count
  and database size recorded in the JSON evidence.

All mail-like data is generated in-process. **No real mail is used.** The
database lives in a temporary directory and is deleted unless `--keep` is set.

## Run

```bash
cd tools/spike-storage

cargo test --release

cargo run --release -- \
  --json artifacts/r3-linux.json \
  --markdown artifacts/r3-linux.md
```

The first build compiles SQLCipher and OpenSSL from source. It needs a C
toolchain, `make` and `perl`; the run above used Rust 1.99.1, Cargo 1.99.1 and
GCC 14.2.0. A release build is used so timings are meaningful.

Useful options:

```text
--rows N          synthetic rows (default 3200)
--iterations N    warm samples per query shape (default 200)
--json PATH       write machine-readable evidence
--markdown PATH   write a human-readable summary
--keep            keep the temporary encrypted database
```

The harness exits non-zero if the local acceptance checks fail. It writes its
artifacts before exiting, so failed evidence is still available.

## Latest local result

The recorded run in [`artifacts/r3-linux.md`](artifacts/r3-linux.md) and
[`artifacts/r3-linux.json`](artifacts/r3-linux.json) was made on
**Linux x86_64 only**:

| Measurement | Result |
|---|---|
| SQLCipher | 4.20.0 community, OpenSSL provider, SQLite 3.54.1 |
| FTS5 compiled | yes |
| Database | 2,080,768 bytes, 508 × 4096-byte pages |
| DB header | not the SQLite header (random salt per run; see artifacts) |
| Plaintext sentinel in DB/sidecars | not found |
| Correct-key reopen | 3,200 rows |
| Wrong key | rejected, `NotADatabase` (`file is not a database`) |
| Missing key | rejected, `NotADatabase` (`file is not a database`) |
| Cold first FTS query | 3.9 ms |
| Warm FTS p95 / max | 2.9 ms / 5.8 ms (worst across five query shapes) |
| R3 local performance check | **pass** (p95 well below 50 ms) |
| R3 cross-platform/CI check | **not measured** |

Timing note: the `schema` phase includes SQLCipher's first-write key derivation
for a new database, and `reopen + count` includes key derivation for an existing
database. `open + key` is only the key call. These numbers are from one host,
not a CI runner and not a representative mailbox.

`PRAGMA cipher_integrity_check` returned no rows in this SQLCipher build, so the
report records it as not returned by this build; `PRAGMA integrity_check`
returned `ok`.

## What this does not prove

- It does not prove that SQLCipher builds or runs on Windows, macOS, Android or
  iOS. Those targets remain unverified.
- It is not CI evidence. The R3 pass condition also asks for a build in CI.
- It does not test OS keychain integration, key rotation, rekeying, or a
  production threat model. The harness uses a fixed **synthetic** passphrase
  that is not a secret.
- It does not measure Persian recall or ranking quality (Spike R5), real HTML
  bodies, attachments, 10k-item caches, or sync throughput (Spike R7).
- It does not use a real mailbox, real credentials, or real message content.

## Files

```text
tools/spike-storage/
├─ Cargo.toml                 pinned rusqlite + bundled-sqlcipher-vendored-openssl
├─ Cargo.lock                 locked dependency graph
├─ src/main.rs                harness, synthetic data, probes, timings, reports
├─ artifacts/r3-linux.json    machine-readable evidence from the local run
└─ artifacts/r3-linux.md      human-readable evidence from the local run
```

`target/` is ignored. The encrypted database is created under the system
temporary directory and is not part of the repository.
