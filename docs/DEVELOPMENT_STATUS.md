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
| 6 | Tauri 2 shell (IPC commands, independent windows, progress/cancel, capabilities) | ✅ Source complete; **not compiled in the dev sandbox** (needs Windows/WebView2) — CI workflow provided |
| 7 | React frontend (design system tokens, Home/Library/Dataset/Record/Settings/Import wizard, RTL, dark/light) | ✅ Typechecks + production build passes; browser-preview adapter for out-of-Tauri preview |
| 8 | Packaging (NSIS config, portable assembly script, make_icons) | ✅ Scripts + CI ready; installer produced by the Windows CI workflow / `scripts/build-windows.ps1` on a Windows machine |
| 9 | Docs & reports (this set) | ✅ Done |

## Verification in this environment

- `cargo test --workspace` — **21 tests pass** (6 core units, 2 storage/search units, 13 end-to-end integration tests). See TEST_REPORT.md.
- `npm run build` (tsc + Vite) — passes; bundle ≈ 314 KB JS (95 KB gzip) + 28 KB CSS.
- Benchmark harness (`examples/bench.rs`) measured on the dev device — see PERFORMANCE.md. No invented numbers.
- Tauri shell JSON/TOML configs validated; Rust shell code reviewed against Tauri 2 APIs but **not compiled here** (no WebView2/Windows toolchain in the sandbox). First Windows build may surface minor shell-only compile fixes — the headless workspace is unaffected.

## Deliberately incomplete / deferred

See KNOWN_LIMITATIONS.md. Headlines: Parquet reading (planned, correctly not offered), PDF export (use HTML→print), Excel/ODS/XML/SQLite write-back (read-only by design), add/delete record write-back to source files (local/dirty only), 1,000,000-row benchmark (100k measured).
