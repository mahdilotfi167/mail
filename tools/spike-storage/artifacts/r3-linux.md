# Spike R3 — local storage evidence

Generated at Unix time `1796758139` by `spike-storage 0.1.0`.

## Scope

This run covers **linux x86_64 only**. Windows, macOS, Android and iOS are **unverified**. All data is synthetic; no real mail is used. Persian search quality, production key management and the OS keychain are outside this spike.

## Environment

| Item | Value |
|---|---|
| Rust | `rustc 1.99.1 (58cf8f9c3 2026-10-13)` |
| Cargo | `cargo 1.99.1 (5f94df478 2026-08-27)` |
| SQLCipher | `4.20.0 community` (provider `openssl`) |
| SQLite | `3.54.1` |
| Journal | `wal` |
| FTS5 compiled | `true` |
| FTS5 table | `items_fts` |

## Dataset and encryption

| Item | Value |
|---|---|
| Synthetic rows | `3200` |
| DB size | `2080768` bytes |
| Page count × size | `508 × 4096` |
| DB header (first 16 bytes) | `da0e1d869d8a7e667c462258e5e12e46` |
| SQLite header present | `false` |
| Plaintext sentinel found in any file | `false` |
| `cipher_integrity_check` | `no rows (not returned by this build)` |
| `integrity_check` | `ok` |

## Keying

| Probe | Result |
|---|---|
| Correct key reopen | `3200` rows |
| Wrong key | rejected=`true`, code=`NotADatabase`, message=`file is not a database` |
| Missing key | rejected=`true`, code=`NotADatabase`, message=`file is not a database` |

## Timings

| Phase | ms |
|---|---:|
| Open + key | 0.300 |
| Schema | 270.908 |
| Insert + FTS index | 98.458 |
| WAL checkpoint | 10.028 |
| Build total | 382.570 |
| Reopen + count | 270.700 |
| Cold first FTS query (20 rows returned) | 3.853 |


| Query | Returned | min | mean | median | p95 | max |
|---|---:|---:|---:|---:|---:|---:|
| `fa_project` | 20 | 2.132 | 2.627 | 2.568 | 2.870 | 5.790 |
| `fa_meeting_report` | 20 | 2.090 | 2.502 | 2.490 | 2.746 | 3.886 |
| `fa_arabic_variant` | 20 | 1.170 | 1.412 | 1.418 | 1.531 | 2.156 |
| `en_project` | 20 | 1.651 | 1.973 | 2.000 | 2.188 | 2.480 |
| `mixed_budget` | 20 | 1.053 | 1.222 | 1.243 | 1.378 | 1.834 |

Samples per query: `200`.

Timing note: `schema` includes SQLCipher's first-write key derivation for a new database, and `reopen + count` includes key derivation for an existing database. `open + key` is only the key call.

## Acceptance

| Check | Result |
|---|---|
| Warm p95 under 50 ms | `true` |
| Warm maximum under 50 ms | `true` |
| Wrong/missing key rejected | `true` |
| No plaintext sentinel, no SQLite header | `true` |
| **Overall** | **`true`** |

Worst warm p95 across query shapes: **2.870 ms**; worst warm maximum: **5.790 ms**.

## Limits

- This is a single-host local run, not CI evidence and not a cross-platform build result.
- The synthetic passphrase in the harness is not a key-management design. A production build still needs the OS keychain and a documented threat model.
- FTS5 uses the built-in `unicode61` tokenizer. Persian normalization is applied at index and query time in this harness, but recall/precision is Spike R5, not R3.
- The benchmark uses synthetic documents; real mail size, attachments and HTML bodies can change latency and database size.
