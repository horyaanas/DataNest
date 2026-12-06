# DataNest developer guide

## Prerequisites

- Rust ≥ 1.82 (rustup), Node.js ≥ 20.
- Windows builds: MSVC build tools + WebView2 runtime (preinstalled on Windows 11; the installer can bundle it with `downloadBootstrapper` if desired).
- Linux headless builds: `pkg-config` not required for the workspace crates (rusqlite is bundled); Tauri shell needs the usual WebKitGTK stack — prefer building the shell on Windows or via CI.

## Layout

- `crates/datanest-core` — domain types, ports, format capabilities, Arabic text normalisation. No I/O.
- `crates/datanest-storage` — SQLite (`folders`, `sources`, `collections`, `datasets`, `fields`, `records`, `record_values`, `record_search` FTS5, jobs, saved filters, history, settings, backups), migrations via `PRAGMA user_version`, online backups.
- `crates/datanest-import` — one `ImportReader` per format family; `analyze_file` + `sniff_format` dispatch.
- `crates/datanest-export` — one `ExportWriter` per format; workbook writers take all tables at once.
- `crates/datanest-writeback` — `WriteSession` transactional pipeline + per-format single-cell writers with temp-file validation.
- `crates/datanest-app` — services used by both the shell and tests; `examples/bench.rs` is the benchmark harness.
- `src-tauri` — thin IPC layer (commands in `src/lib.rs`), window creation, progress events (`import-progress`), per-job cancellation flags.
- `ui` — React 18 + TS + Vite. Design tokens in `src/styles/tokens.css`; screens in `src/screens`; API abstraction in `src/lib/api.ts` (Tauri implementation + browser-preview adapter).

## Common commands

```bash
# Headless workspace (from repo root)
cargo test --workspace
cargo run --release -p datanest-app --example bench -- 100000 8

# Frontend
cd ui && npm install && npm run build   # typechecks first (tsc --noEmit)

# Desktop dev (Windows/macOS/Linux with WebView2/WebKitGTK)
cd src-tauri && cargo tauri dev
cd src-tauri && cargo tauri build         # -> bundle/ (nsis/msi/appimage…)
```

`scripts/build-windows.ps1` runs the whole Windows pipeline (frontend → tests → installer → portable folder).

## Environment quirk: symlink-less filesystems

On filesystems that forbid symlinks (some Android/FUSE mounts), `npm install`/`pnpm install` fail when creating `node_modules/.bin` links and Vite's native binaries cannot execute from shared storage. `scripts/build-linux.sh` handles this by mirroring `ui/` into `$DATANEST_UI_WORKDIR` (a normal writable directory), building there, and copying `dist/` back. On normal Windows/macOS/Linux checkouts just use npm directly.

## Adding a format

1. Add the variant handling in `datanest-core::format` (capabilities must be truthful).
2. Implement `ImportReader` and/or `ExportWriter` (+ `SourceWriter` only if write-back is provably safe).
3. Register it in `datanest-import::reader_for` / `datanest-export::writer_for` / `datanest-writeback::writer_for`.
4. Add round-trip + write-back tests in `crates/datanest-app/tests/integration.rs`. Never expose a format in the UI before its reader works (`importable()` gates the wizard).

## Testing notes

- Integration tests build real fixtures (CSV with duplicate/empty headers and Windows-1256 bytes, nested JSON, VCF with unknown properties, multi-sheet XLSX via rust_xlsxwriter, SQLite via rusqlite, XML/HTML strings, ODS/XLSX export→re-import round-trips, backup/restore, external-change conflicts).
- `cargo test --workspace` must stay green; CI runs it plus the frontend build on every push (`.github/workflows/test.yml`), and the Windows installer build on tags/manual dispatch (`.github/workflows/build-windows.yml`).

## Database & migrations

Schema lives in `crates/datanest-storage/src/schema.rs`. Migrations are additive and versioned (`user_version`); bump `SCHEMA_VERSION` and append a migration — never edit an applied one. Restore refuses backups newer than the running schema.
