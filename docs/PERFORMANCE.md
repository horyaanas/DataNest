# Performance report (measured, not invented)

Benchmark harness: `cargo run --release -p datanest-app --example bench -- <rows> <cols>` (generates a CSV, times import/search/export, prints DB size + integrity).

Device: the original dev sandbox — Android phone under Termux (aarch64), release build (`opt-level 3`, thin LTO). Desktop Windows hardware will differ (generally faster storage/CPU); treat these as lower-bound reference numbers for the same code paths, not marketing figures.

## Results: 100,000 rows × 8 columns CSV (11.1 MB source)

| Operation | Time | Notes |
|---|---|---|
| Import (streaming, batched 500-row txns, FTS indexed) | **29.4 s** after prepared-statement caching (31.2 s before) | 100,000 records imported, 0 skipped |
| Global FTS search (`value-99999-3`, first query incl. connection) | **930 ms** | 1 hit, total=1 |
| Export to CSV | **48.5 s** | 100,000 rows / 11.1 MB written; table materialized in memory (see limitations) |
| Database size after import | **340,086,784 bytes (~324 MiB)** | Includes original values, normalised values, `raw_json`, and FTS documents (original + Arabic-normalised) — the index duplication is the main cost |
| `PRAGMA integrity_check` | ✅ ok | |

## Smaller scale (integration suite)

- 2,000 rows × 30 columns CSV imports and pages correctly within the integration test (~seconds incl. process startup); exact search finds the final row.
- Full workspace test suite (21 tests incl. multi-format round-trips) completes in ~6 s of test time on this device (excluding compile).

## Design choices affecting performance

- Import: streaming readers (UTF-8 delimited streams from disk), 500-row transactions, `prepare_cached` inserts, incremental FTS.
- Grid: server-side paging (200-row chunks) + TanStack virtualization — the DOM only ever holds the visible window.
- Search: FTS5 for full-text; value modes generate candidates in SQL then verify in Rust (fuzzy uses a 2-char fragment pre-filter).
- Export: correctness-first (whole table in memory). Streaming export is future work (see KNOWN_LIMITATIONS.md).

## Not measured

500k / 1M-row runs, XLSX import timing on desktop hardware, and UI frame rates under WebView2 — pending a Windows machine/CI run. No numbers are claimed for them here.
