# Requirements traceability

Maps the engineering document (وثيقة الهندسة البرمجية) + design system (§ references) to implementation and tests. Test names refer to `crates/datanest-app/tests/integration.rs` unless noted.

| Req | Requirement | Implementation | Verification |
|---|---|---|---|
| §1 | Universal local-first viewer, arbitrary schemas | Dynamic sources/collections/datasets/fields/records (datanest-storage schema), no contact-only tables | integration: wide 30-col CSV, multi-sheet XLSX |
| §2 | Rust + Tauri 2 + React/TS + SQLite FTS5 + TanStack virtualization + tokens | Workspace crates + src-tauri + ui (@tanstack/react-virtual) | cargo workspace + `npm run build` |
| §3 | Clean Architecture modules & ports | core ports.rs; import/export/writeback/storage adapters declare capabilities | code structure; FORMAT_MATRIX.md |
| §4 | Core data model, stable IDs, source locations | schema.rs (v2), model.rs; `source_row` preserved per record | integration: original-row navigation data |
| §5 | Home (stats + global search) & Library (views, filters) | HomeScreen/LibraryScreen | frontend build; preview run |
| §6 | Independent windows per dataset | Tauri WebviewWindow per dataset/record/settings/import; geometry persisted in settings | shell source (Windows build pending, see status) |
| §7 | Import readers: XLSX/XLS/XLSM/CSV/TSV/TXT/JSON/JSONL/NDJSON/XML/VCF (+ODS/HTML/SQLite) | datanest-import readers; all Excel worksheets; dynamic/duplicate/empty headers | integration: csv_*, json_*, jsonl_*, vcf_*, xlsx_*, xlsm_*, sqlite_*, xml_and_html_import |
| §8 | Import wizard (analyze→sheets→preview→options→execute→report), drag&drop, cancel, streaming | ImportWizard.tsx + import_service (progress events, cooperative cancel, batched writer) | integration: malformed_json_*, many_rows_*; wizard build |
| §9 | Global FTS5 search (partial/exact/phrase/prefix/AND-OR, Arabic norm, fuzzy, filters) | storage/search.rs (FTS5 + exact/partial/fuzzy modes) | integration: arabic FTS, exact phone, fuzzy jsonl |
| §10 | Adaptive result cards | Results.tsx (fields derived per record, highlight, copy actions, card/table/list) | frontend build |
| §11 | Record details window | RecordDetails.tsx + RecordScreen (all fields, copy/edit/delete, prev/next, source row) | frontend build |
| §12 | Virtualized data grid (dynamic cols, sort/filter, resize/reorder/hide/pin, copy, edit) | DatasetTable.tsx (TanStack Virtual, server paging) + FieldsPanel | frontend build; any_contains filter server-side |
| §13 | Source write-back (transactional, backup, conflict detection) | datanest-writeback pipeline; per-format writers; read-only formats refuse honestly | integration: csv write-back + conflict/force, json nested, vcf unknowns, xlsx read-only local edit |
| §14 | Export engine (11 formats, scopes, fields, encoding, RTL, splitting) | datanest-export + export_service planning | integration: json/jsonl/sqlite/ods/xlsx round-trips |
| §15 | Settings (ar/en, RTL/LTR, themes, persisted) | SettingsScreen + settings store (DB-backed) | frontend build |
| §16 | Backup & restore (manual, verify, safe restore, integrity) | storage/backup.rs (online backup API, schema guard, pre-restore safety backup) | integration: backup_verify_and_restore |
| §17 / DS §2–4 | Design system tokens, no hardcoded component colors | tokens.css light/dark from spec values; components use vars only | code review; frontend build |
| §18 | Performance (streaming, batches, virtualization, pagination) | DatasetWriter batches + prepare_cached; grid server paging; bench example | PERFORMANCE.md (measured 100k rows) |
| §19 | Security (local-first, no macro/script execution, parameterized SQL, least-privilege Tauri caps) | capabilities/default.json; read-only SQLite open; no shell execution of imports | code review; xlsm test |
| §20 | Testing (unit/integration/round-trip/write-back/conflict/migration-adjacent/perf) | 21 tests (see TEST_REPORT.md) | `cargo test --workspace` green |
| §21 | Process docs (status/traceability/limitations) | docs/DEVELOPMENT_STATUS.md, this file, KNOWN_LIMITATIONS.md | — |
| §22 | Windows deliverables (installer, portable, sources, locks, guides, reports) | scripts/build-windows.ps1 + GitHub Windows workflow produce Setup/portable; Cargo.lock + package-lock.json included | CI (Windows runner) — see DEVELOPMENT_STATUS honesty note |
| §23 | Final acceptance checklist | Covered component-wise above; itemised status in DEVELOPMENT_STATUS.md | tests + CI |
| DS §6 | Home layout: stats → import zone → sticky search → results; stats shrink on search; import zone hides on search | HomeScreen states (compact stats class, conditional dropzone) | frontend build |
| DS §19 | Design acceptance (no black sidebar, top bar, two tabs, adaptive cards, dark/light, RTL…) | AppHeader (top bar, Home/Library tabs only), tokens, themes | code review vs checklist |

Arabic/English typography: system font stack with IBM Plex Sans Arabic/Tajawal/Inter first (no webfont download — offline-first); numbers use tabular figures; phone/email/path values forced LTR via `.ltr-value`.
