# Supported format matrix

Capabilities are declared in code (`DataFormat::capabilities()`) and surfaced in Settings → About. "Write-back" means editing a record updates the original file through the transactional pipeline.

| Format | Read | Write-back | Export | Import notes |
|---|---|---|---|---|
| XLSX | ✅ all worksheets | ⛔ export-only | ✅ XLSX | Worksheet order/names/rows preserved; values only (formulas use cached results; formatting not preserved on re-import). |
| XLSM | ✅ read-only | ⛔ macros never removed/executed | ✅ XLSX/CSV… | Treated as read-only snapshot. |
| XLS | ✅ | ⛔ export-only | ✅ XLSX/CSV… | Legacy binary read via calamine. |
| ODS | ✅ all sheets | ⛔ export-only | ✅ ODS | Export writes a standards-compliant ODS package. |
| CSV | ✅ | ✅ | ✅ | UTF-8/BOM/Windows-1256/1252/UTF-16, `,` `;` tab `\|`, quoted/multiline fields, header auto/present/absent, duplicate & empty headers (generated unique keys, original labels kept). |
| TSV | ✅ | ✅ | ✅ | Tab-delimited variant of the CSV engine. |
| TXT | ✅ delimited text | ✅ | ✅ (tab default) | Detected or chosen delimiter/encoding. |
| JSON | ✅ | ✅ | ✅ | Arrays of objects, nested objects/arrays, record-path selection, flattening via dot/bracket paths; unrelated keys preserved on write-back. Whole-document read (see limitations). |
| JSONL | ✅ streamed (2-pass) | ✅ rewrites target line only | ✅ | One object per line; empty lines tolerated. |
| NDJSON | ✅ streamed (2-pass) | ✅ | ✅ | Same engine as JSONL. |
| XML | ✅ | ⛔ export-only | ✅ | Record-node selection; attributes (`@name`) and nested elements become fields. |
| VCF | ✅ | ✅ | ✅ | vCard 2.1/3.0/4.0, multiple TEL/EMAIL/ORG/ADR/NOTE, unknown properties preserved as fields and on write-back. |
| HTML | ✅ tables | ⛔ read-only | ✅ HTML | Every `<table>` becomes a dataset (caption or Table N). |
| SQLite | ✅ all tables, read-only open | ⛔ | ✅ new SQLite file (TEXT columns) | Rowid used as source row when available. |
| Parquet | 🕐 planned | — | ⛔ | Recognised and explained, never offered as working. |
| PDF | — | — | ⛔ | Export HTML and print to PDF from the browser/OS. |

Export scopes: whole dataset(s), selected records, (search results are exported by selecting them or exporting their datasets — see user guide). Options per format: fields subset/order, headers, encoding, delimiter, RTL sheets, date reformatting, row splitting into multiple files/sheets.
