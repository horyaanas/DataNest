# Test report

Environment for these runs: the original dev sandbox (Android/Termux, aarch64 Linux, Rust 1.100.1, Node 26) with `CARGO_TARGET_DIR` on internal storage. Windows-runner CI (`.github/workflows/test.yml`) repeats the same suites on ubuntu-latest per push.

## Rust workspace — `cargo test --workspace`

All green: **21 tests passed, 0 failed.**

Unit tests (8):
- `datanest-core::format` — format detection, read-only formats never write-back, Parquet not importable (3)
- `datanest-core::text` — Arabic folding (diacritics/hamza/ة), Eastern-Arabic digit normalisation, leading-zero values stay Text, date/decimal/bool classification (3)
- `datanest-storage::search` — Levenshtein basics, FTS query construction (2)

Integration tests (13, `crates/datanest-app/tests/integration.rs`) — each builds real fixture files and drives the public app services end-to-end:

1. `csv_import_duplicate_headers_search_and_writeback` — semicolon CSV, duplicate+empty headers, Arabic FTS hit, exact phone search, transactional write-back (other rows untouched, backup created), external-change **conflict** rejected then forced edit preserves the external row.
2. `csv_windows1256_without_header` — Windows-1256 encoded, headerless, Arabic partial search.
3. `json_nested_import_writeback_and_export_roundtrip` — record-path selection (`data`), flattened `address.city`, nested write-back preserving unrelated keys, JSON + JSONL export re-import.
4. `jsonl_fuzzy_search` — fuzzy match `Ahmd` → `Ahmed`.
5. `vcf_import_and_writeback_preserves_unknowns` — two cards, `TEL_2` second phone edited in place, unknown `X-CUSTOM-THING` and the second contact preserved.
6. `xlsx_multi_sheet_import_and_readonly_edit` — two worksheets with different schemas both imported; edit stays local/dirty (no fake write-back).
7. `xlsm_is_readonly_and_labeled` — macro-workbook capabilities report ReadOnly with reason; source `canWrite=false`.
8. `sqlite_import_export_roundtrip` — SQLite source import, export to a new SQLite file, leading-zero phone intact.
9. `xml_and_html_import` — XML record-node discovery (`person`), HTML table with caption import.
10. `ods_and_xlsx_export_roundtrips` — export then re-import both formats into fresh libraries; exact phone search still finds the row.
11. `backup_verify_and_restore` — create → verify → delete source → restore → integrity check passes.
12. `malformed_json_reports_error_not_fake_success` — corrupt JSON: analysis `canImport=false`, import reports 0 records (no simulated success).
13. `many_rows_and_wide_columns` — 2,000 rows × 30 cols: paging totals, exact search on the last row, add/delete local record counts.

## Frontend — `npm run build` (tsc --noEmit && vite build)

- TypeScript strict check: **passes** (0 errors).
- Production bundle: JS ≈ 314 KB (94.9 KB gzip), CSS ≈ 27.7 KB (5.7 KB gzip), plus small lazy chunks for Tauri API modules and the preview adapter.

## Windows CI execution (GitHub Actions)

- **Tests workflow: green** — frontend build + `cargo test --workspace` (21 tests) + `cargo fmt --check` on ubuntu-latest.
- **Build Windows workflow: green** on windows-latest — headless tests, then tauri-action builds the NSIS installer + MSI; the portable step zips `datanest.exe` (verified: MS PE32+ GUI x86-64, 10,697,216 bytes). Tag `v1.0.0` produced the published GitHub Release with `DataNest_1.0.0_x64-setup.exe`, `DataNest_1.0.0_x64_en-US.msi`, and `DataNest-Portable.zip`.
- Three initial failures were diagnosed from CI logs and fixed: Rust 1.82 pin vs edition2024 dependencies (now stable/≥1.85), five Tauri-shell compile errors, and missing `contents: write` permission for release creation.

## Not executed in this sandbox (honest gaps)

- Clean-VM Windows install test (no dev tools) — the installer is built and the portable exe verified as a PE binary, but a hands-on install-and-launch test on a clean Windows desktop is still pending.
- 500k/1M-row benchmarks and screenshot QA — see PERFORMANCE.md / KNOWN_LIMITATIONS.md.
- Real-world XLS (binary) and macro-enabled XLSM fixtures — XLSX/XLSM content paths are exercised via calamine; a genuine VBA workbook fixture was not available in the sandbox.
