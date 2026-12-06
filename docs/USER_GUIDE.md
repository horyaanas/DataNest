# DataNest user guide

## Install

- **Installer:** run `DataNest-Setup.exe` (per-user, no admin rights needed).
- **Portable:** unzip `DataNest-Portable.zip` anywhere and run `datanest.exe`. Your library still lives in `%APPDATA%\com.datanest.app\` unless you move it from Settings → Data & sources (backups include the path).

No internet connection is needed at any point. DataNest never uploads your files.

## First steps

1. On **Home**, drag files onto the import area or press **Choose files** (multi-select supported).
2. The import wizard analyses each file: pick Excel worksheets / JSON record paths / XML record nodes / SQLite tables, preview rows, and set encoding, delimiter and header handling.
3. Press **Start import**. Imports run in the background with progress and can be cancelled safely.
4. Search from the Home search bar (`Ctrl+K` to focus). Results appear as adaptive cards built from each record's real fields — click **Details** for the full record, or use the card menu to copy values/JSON or jump to the dataset.

## Home vs Library

- **Home** is your working dashboard: statistics (files, datasets, records, fields, database size), quick import, and global search across *every* imported source. While searching, the statistics strip collapses and the import area hides so results get the space.
- **Library** manages sources: filter by format category, search by name/path, view as cards/list/table, organize into virtual folders (moving a file in the library never moves it on disk), favorite, rename (library-only), sync/re-import, reveal in Explorer, export, or remove from the library (the original file is not touched).

## Dataset windows

Opening a dataset creates a separate window that stays open independently:

- Virtualized grid: dynamic columns, sorting, in-sheet text search, column resize/reorder/hide/pin (fields panel), multi-select, copy cell (right-click), inline edit (double-click a cell), previous/next via record details.
- **Add record** creates a local (dirty) record. **Delete** removes records from the library copy only.
- Header shows the source path context, read-only/writable state, and selection count. Window size/position are remembered per dataset.

## Editing & write-back

- Formats marked **Write to source** (CSV/TSV/TXT, JSON, JSONL/NDJSON, vCard): edits are written back to the original file transactionally (backup first, validate, atomic replace). If the file changed outside DataNest since import, you get a conflict prompt instead of a silent overwrite — re-read and force only if you mean it.
- Read-only formats (Excel, ODS, XML, HTML, SQLite): edits are kept inside DataNest and marked **unsaved/local**. Use Export to save a new file. XLSM macros are never removed or executed.

## Search

Modes: **Full text** (FTS5, prefix + phrase + AND/OR), **Exact**, **Partial**, **Fuzzy** (edit distance). Arabic normalisation (hamza/diacritics/tatweel/ة→ه, Arabic-Indic digits) is on by default and never changes your stored values. Scope by source/dataset in the advanced panel, and save reusable filters.

## Export

From Home results (select records), Library (whole source), or a dataset window:

- Formats: XLSX, ODS, CSV, TSV, TXT, JSON, JSONL, NDJSON, XML, VCF, HTML, SQLite.
- Choose fields, headers, encoding (UTF-8 BOM/UTF-8/Windows-1256…), delimiter, RTL spreadsheet layout, date reformatting, and optional row splitting (multiple files, or multiple sheets for workbooks).
- Phone-like values with leading zeros stay text in spreadsheets/CSV.

## Settings, backup & privacy

Settings live in their own window (gear icon): appearance (light/dark/system, density, text size), language (العربية RTL / English LTR), search/import/export defaults, database path & storage, **manual backups** (verify + restore with a safety backup taken first), operation history, and the supported-format matrix.

Everything is local. Backups and pre-write source backups are stored beside the database; restore always asks first and never overwrites without confirmation.

## Troubleshooting

- **"Source file changed on disk"** — someone edited the file outside DataNest. Re-import/sync the source first, then edit again.
- **Missing source** — the original file moved/was deleted. Use Library → Sync to re-import from its current path after fixing it, or remove it from the library.
- **Arabic shows as boxes/garbled in CSV** — re-import with encoding Windows-1256 (wizard, step 4).
- **Excel numbers lost leading zeros on import?** They are stored as text by design; check the export format settings.
