# DataNest architecture

Clean Architecture with strict dependency direction: inner crates never depend on outer ones.

```
┌─────────────────────────────────────────────────────────────┐
│ src-tauri (Tauri 2 shell)                                   │
│  IPC commands · independent windows · progress events       │
├─────────────────────────────────────────────────────────────┤
│ datanest-app (application services)                         │
│  import orchestration · export planning · edit/write-back   │
├──────────────┬───────────────┬───────────────┬────────────┤
│ datanest-    │ datanest-     │ datanest-     │ datanest-  │
│ import       │ export        │ writeback     │ storage    │
│ readers      │ writers       │ source edits  │ SQLite/FTS │
├──────────────┴───────────────┴───────────────┴────────────┤
│ datanest-core (domain)                                      │
│  model · ports (traits) · formats/capabilities · text utils │
└─────────────────────────────────────────────────────────────┘
        React + TypeScript frontend (ui/) talks only to Tauri IPC
```

## Ports (datanest-core/src/ports.rs)

- `ImportReader` — stream a file into a `RowSink` (analyze + read).
- `ExportWriter` — write one `ExportTable` to a destination.
- `SourceWriter` — check + transactional single-record write-back.
- `DatasetRepository` / `RecordRepository` / `SearchProvider` / `BackupProvider` — persistence contracts (implemented by datanest-storage).

Every format adapter declares real capabilities (`FormatCapabilities`): read level, write-back mode with a human reason, export level. The UI never offers an unsupported operation as working.

## Data model (SQLite, datanest-storage)

Sources → Collections → Datasets (worksheets/tables/record sets) → Fields + Records → RecordValues, plus FTS5 `record_search`, import/export jobs, saved filters, operation history, settings, backups. Dynamic schemas only — no fixed contact tables. Original values, labels, source row indexes and per-dataset import metadata (selector, encoding, delimiter, has-header) are preserved for safe write-back and "navigate to original row".

Migrations are versioned with `PRAGMA user_version` (currently v2: v1 base schema, v2 dataset selector/import_meta). Restore refuses backups from a newer schema.

## Import pipeline

`analyze` (extension + content sniffing, sheet/path discovery, encoding/delimiter/header detection, samples) → user selection in the wizard → streaming/batched read into `DatasetWriter` (500-row transactions, prepared statements, incremental FTS) with progress events and cooperative cancellation. Re-importing the same path replaces its datasets (idempotent by path+hash refresh).

## Search

FTS5 unicode61 over `Label: value` documents (original + Arabic-normalised copy), plus exact/partial/fuzzy modes over the normalised value column with Rust-side Levenshtein verification. Arabic folding (hamza/tatweel/diacritics, ة→ه, Eastern Arabic digits) affects indexes/queries only — stored values are never rewritten.

## Write-back pipeline (critical)

For writable formats (CSV/TSV/TXT, JSON, JSONL/NDJSON, VCF):

1. Verify source exists, is writable, and hash matches the imported hash (external change ⇒ conflict error, never silent overwrite).
2. Copy a timestamped backup into the app backups folder.
3. Rewrite a temp file beside the source with only the targeted cell/line/card property changed.
4. **Validate** the temp file (re-parse; row/card/line counts unchanged; new value present).
5. Atomically replace the original (rename-aside/rename/restore-on-failure), then update SQLite, refresh FTS, clear dirty, record history.

Any failure aborts before replacement and is reported as an error. Read-only formats (XLSX/XLSM/XLS/ODS/XML/HTML/SQLite) keep edits local+dirty and say so in the UI.

## Desktop windows

Main window (Home/Library tabs, top bar — no permanent sidebar, per design system) plus real Tauri `WebviewWindow`s per dataset/record/settings/import, routed by `?window=` query params. Dataset windows save geometry to app settings; record windows support prev/next by ordinal.

## Frontend

React 18 + TypeScript, centralized CSS design tokens (`ui/src/styles/tokens.css`, light/dark), logical RTL properties throughout, TanStack Virtual for the data grid, adaptive result cards derived from actual record fields, and a typed API layer (`ui/src/lib/api.ts`) with a browser-preview adapter used only outside Tauri.
