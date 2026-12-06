# Development status

Updated: 2026-12-06 · Version 1.0.0

## Phase summary

| Phase | Scope | Status |
|---|---|---|
| 0 | Environment inspection (Rust/Node), workspace skeleton, architecture docs | ✅ Done — Rust 1.100 + Node 26 in the dev environment; pinned `zip =2.2.0` for calamine 0.26 compatibility |
| 1 | Core domain (model, ports, capabilities, Arabic text) + storage (schema v1→v2, FTS5, backups) | ✅ Done, unit-tested |
| 2 | Import engine (CSV/TSV/TXT, JSON/JSONL/NDJSON, XML, VCF, XLSX/XLS/XLSM/ODS via calamine, HTML, SQLite) + analyze/wizard backend | ✅ Done, integration-tested |
| 3 | Search (FTS5 + exact/partial/fuzzy, Arabic normalisation) + adaptive results backend | ✅ Done, integration-tested |
| 4 | Source write-back pipeline (backup→temp→validate→atomic replace, conflict detection) for CSV/TSV/TXT, JSON, JSONL/NDJSON, VCF | ✅ Done, integration-tested incl. external-change conflict |
| 5 | Export engine (XLSX, ODS, CSV, TSV, TXT, JSON, JSONL, NDJSON, XML, VCF, HTML, SQLite; scopes, field selection, splitting, RTL) | ✅ Done, round-trip tested |
| 6 | Tauri 2 shell (IPC commands, independent windows, progress/cancel, capabilities) | ✅ Compiles and builds on Windows CI (shell-only compile fixes applied from CI logs: imports, moved `job_id`, opener path type, `EditOutcome: Serialize`) |
| 7 | React frontend (design system tokens, Home/Library/Dataset/Record/Settings/Import wizard, RTL, dark/light) | ✅ Typechecks + production build passes (also in CI); browser-preview adapter for out-of-Tauri preview |
| 8 | Packaging (NSIS config, portable assembly script, make_icons) | ✅ **Built by GitHub Actions (windows-latest)**: `DataNest_1.0.0_x64-setup.exe`, MSI and portable zip published in the v1.0.0 GitHub Release |
| 9 | Docs & reports (this set) | ✅ Done |

## Verification in this environment

- `cargo test --workspace` — **21 tests pass** (6 core units, 2 storage/search units, 13 end-to-end integration tests). See TEST_REPORT.md.
- `npm run build` (tsc + Vite) — passes; bundle ≈ 314 KB JS (95 KB gzip) + 28 KB CSS.
- Benchmark harness (`examples/bench.rs`) measured on the dev device — see PERFORMANCE.md. No invented numbers.
- **Windows CI (GitHub Actions, windows-latest)**: Tests workflow green; Build Windows workflow green — NSIS Setup.exe + MSI built by tauri-action and `datanest.exe` (PE32+ x86-64, 10.7 MB) verified from the portable artifact. Published as the v1.0.0 GitHub Release with all three assets. (Initial CI failures — Rust 1.82 vs edition2024 lockfile deps, shell compile errors, missing `contents:write` — were diagnosed from CI logs and fixed.)

## Deliberately incomplete / deferred

See KNOWN_LIMITATIONS.md. Headlines: Parquet reading (planned, correctly not offered), PDF export (use HTML→print), Excel/ODS/XML/SQLite write-back (read-only by design), add/delete record write-back to source files (local/dirty only), 1,000,000-row benchmark (100k measured).
