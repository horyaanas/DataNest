# DataNest

**Universal local-first data library and viewer for Windows.**

DataNest imports structured data from Excel, CSV, JSON, XML, vCard, HTML, SQLite and more into a local SQLite library, then lets you search everything at once, open each dataset in its own window, edit records (with safe write-back to the original file where the format allows), and export results back out — entirely offline.

- **Local-first & private:** no uploads, no telemetry by default, macros/scripts from imported files are never executed.
- **Arabic + English, full RTL/LTR,** light/dark/system themes.
- **Independent windows:** every dataset and record opens in a real, separate Windows window.
- **Safe source write-back** for CSV/TSV/TXT, JSON, JSONL/NDJSON and vCard: backup → temp write → validate → atomic replace, with external-change conflict detection. Spreadsheets and other formats stay read-only (export a copy instead) — DataNest never pretends an edit reached a file it did not touch.

## Download & install (Windows)

1. Download `DataNest-Setup.exe` from the release assets (or run the CI workflow *Build Windows* and download the artifacts).
2. Run the installer (per-user install, no admin needed) — or unzip `DataNest-Portable.zip` anywhere and run `datanest.exe`.
3. Launch **DataNest**, press **Choose files** (or drag & drop), and search with `Ctrl+K`.

No Rust, Node.js or Python is required on the target machine. The app data (library database + backups) lives under `%APPDATA%\com.datanest.app\`.

See [docs/USER_GUIDE.md](docs/USER_GUIDE.md) for the full guide.

## Supported formats

| Format | Read | Write-back to source | Export |
|---|---|---|---|
| CSV / TSV / TXT | ✅ (UTF-8, BOM, Windows-1256, delimiters, no-header) | ✅ transactional | ✅ |
| JSON | ✅ object arrays, nested paths, flattening | ✅ preserves unrelated structure | ✅ |
| JSONL / NDJSON | ✅ streamed | ✅ rewrites only the target line | ✅ |
| VCF / vCard | ✅ multiple phones/emails, unknown props kept | ✅ preserves unknowns & other contacts | ✅ |
| XLSX | ✅ **all worksheets** | ⛔ read-only (export copy) | ✅ |
| XLSM | ✅ read-only, macros never touched/executed | ⛔ | ✅ |
| XLS (97–2003) | ✅ | ⛔ (export modern format) | ✅ |
| ODS | ✅ all sheets | ⛔ | ✅ |
| XML | ✅ record-node selection, attributes as fields | ⛔ (export) | ✅ |
| HTML tables | ✅ | ⛔ snapshot | ✅ |
| SQLite | ✅ all tables read-only | ⛔ | ✅ new SQLite file |
| Parquet | 🕐 planned (not offered) | — | — |
| PDF | — | — | ⛔ export HTML and print to PDF (see limitations) |

Full details: [docs/FORMAT_MATRIX.md](docs/FORMAT_MATRIX.md).

## Build from source (Windows)

Prerequisites: Rust (MSVC toolchain), Node.js 20+, Visual Studio C++ Build Tools.

```powershell
./scripts/build-windows.ps1
# or step by step:
cd ui; npm install; npm run build; cd ..
cargo test --workspace
cargo install tauri-cli --version "^2"
cargo tauri build   # run inside src-tauri/
```

Linux/macOS headless build & tests: `./scripts/build-linux.sh` (see [docs/DEVELOPER_GUIDE.md](docs/DEVELOPER_GUIDE.md)).

## Repository layout

```
crates/
  datanest-core       domain model, ports, format capabilities, Arabic text utils
  datanest-storage    SQLite schema/migrations, FTS5 search, backups
  datanest-import     streaming readers (CSV/Excel/JSON/XML/VCF/HTML/SQLite…)
  datanest-export     writers (CSV/JSON/XML/VCF/XLSX/ODS/SQLite/HTML…)
  datanest-writeback  transactional source write-back pipeline
  datanest-app        application services (import/export/edit/sync orchestration)
src-tauri/            Tauri 2 shell: IPC commands + independent windows
ui/                   React + TypeScript frontend (design system in src/styles)
docs/                 architecture, guides, status, traceability, reports
scripts/              build scripts + icon generator
```

## Status honesty

The headless Rust workspace and the frontend build and pass their test suites in CI (`.github/workflows/`), and the **Windows build is green on GitHub Actions (windows-latest)**: the v1.0.0 release ships `DataNest_1.0.0_x64-setup.exe`, the MSI, and `DataNest-Portable.zip`. See [docs/KNOWN_LIMITATIONS.md](docs/KNOWN_LIMITATIONS.md) for what is deliberately not yet supported, and [docs/DEVELOPMENT_STATUS.md](docs/DEVELOPMENT_STATUS.md) for phase-by-phase status.

License: MIT OR Apache-2.0. See [docs/THIRD_PARTY_LICENSES.md](docs/THIRD_PARTY_LICENSES.md).
