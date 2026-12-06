# Known limitations

Honest list of what DataNest 1.0 does **not** do (yet). Anything not listed here as supported should be treated as unsupported.

## Formats & fidelity

- **Parquet** is recognised and explained but not readable/exportable in this build (planned). It is never offered as a working option.
- **PDF export** is not implemented. Export HTML and print to PDF, or export XLSX/CSV.
- **Excel (XLSX/XLSM/XLS)** and **ODS** are read-only by design: edits stay local (dirty) because the available writers cannot safely rewrite workbook internals. Use Export to save a copy. XLSM macros are never executed or stripped.
- **XML/HTML/SQLite** sources are read-only (export a new file instead of in-place edits).
- **Excel fidelity:** values only — formulas resolve to calamine's cached results, cell formatting/charts/macros are not preserved on re-import, and merged-cell display values may repeat or blank depending on the file.
- **JSON (whole document)** files are parsed fully in memory (JSONL/NDJSON stream). Very large single JSON documents (>~500 MB) may exhaust memory.
- **XML/VCF import** buffer the record list in memory after a streaming collect pass.
- **Delimited write-back** rewrites the whole file from parsed rows (quoting normalised to "necessary" style); extremely large CSVs are slow to edit (correctness first).

## Editing model

- **Add/delete record** operate on the DataNest library copy only (marked dirty). Appending/removing rows in the original CSV/JSONL/VCF file is not yet written back; use Export for a new file.
- **JSON scalar-array fields** imported flattened (`"a, b"`) write back as arrays only when the original cell was an array; nested-array-of-objects paths use `[index]` addressing.
- **CSV files whose header row is entirely empty** (all labels generated) cannot be distinguished from header-less files after import; write-back row offsets may be off by the header row in that edge case.
- **Conflict detection** is hash-based at save time (no background file watcher). External changes are caught when you save or sync, not instantly.

## Scale & performance

- Verified by measurement up to **100,000 rows** (see PERFORMANCE.md). 500k–1M row runs were not executed on the dev hardware available here; the architecture (streaming import, server paging, virtualized grid) targets them, but treat 1M+ as unproven.
- In-sheet search and global value-mode searches scan normalised values; FTS candidate results are capped at 5,000 ranked hits per query.
- Export materializes an `ExportTable` in memory in the application layer (rows are paged from SQLite but accumulated) — very large exports need RAM proportional to result size.
- The search index stores original + normalised documents, so the database is larger than the raw CSV (measured ~340 MB DB for a 100k×8 / 11 MB CSV on the bench device). VACUUM/backup accordingly.

## Desktop shell & packaging

- The Tauri shell (`src-tauri`) and Windows installer/portable were **not compiled in the original dev sandbox** (no Windows/WebView2 toolchain there). They are built by `.github/workflows/build-windows.yml` on a Windows runner, or locally via `scripts/build-windows.ps1`. First Windows build may need minor shell-only fixes; the headless crates are the tested core.
- `src-tauri/Cargo.lock` is generated on the first Windows build (the root workspace lock is committed).
- Dataset window geometry is saved/restored; multi-monitor positions may clamp to the primary display by the OS.
- macOS/Linux bundles are possible via Tauri (`cargo tauri build`) but only the Windows targets are part of this release's CI.

## UI / preview

- The browser-preview adapter (`ui/src/preview/adapter.ts`) is development scaffolding for running the UI outside Tauri; it contains generated sample data and is never used inside the Windows app (Tauri IPC presence selects the real API). It is labelled "Browser preview mode" in the header.
- Bundled webfonts are not shipped (offline-first): the UI uses locally installed fonts (IBM Plex Sans Arabic / Segoe UI / Inter if present, else system sans).
- Visual screenshot QA on Windows/WebView2 is pending the first CI Windows build; the frontend is verified by typecheck + production build here.
