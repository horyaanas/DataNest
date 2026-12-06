use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;

/// Every file format DataNest knows about, whether or not every capability is
/// implemented. Formats that are not importable are never offered in the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataFormat {
    Xlsx,
    Xls,
    Xlsm,
    Ods,
    Csv,
    Tsv,
    Txt,
    Json,
    Jsonl,
    Ndjson,
    Xml,
    Vcf,
    Html,
    Sqlite,
    Parquet,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityLevel {
    Supported,
    Planned,
    Unsupported,
}

pub type ReadCapability = CapabilityLevel;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WriteCapability {
    /// Edits are written back to the original file through a transactional,
    /// backed-up pipeline.
    WriteBack,
    /// The file can be read but never modified in place. A new export file can
    /// be produced instead.
    ExportOnly { reason: String },
    /// The file cannot be read reliably on this platform.
    ReadOnly { reason: String },
}

pub type ExportCapability = CapabilityLevel;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatCapabilities {
    pub format: DataFormat,
    pub read: ReadCapability,
    pub write_back: WriteCapability,
    pub export: ExportCapability,
    pub notes: String,
}

impl DataFormat {
    pub fn from_extension(ext: &str) -> Self {
        match ext.trim_start_matches('.').to_ascii_lowercase().as_str() {
            "xlsx" => Self::Xlsx,
            "xls" => Self::Xls,
            "xlsm" => Self::Xlsm,
            "ods" => Self::Ods,
            "csv" => Self::Csv,
            "tsv" | "tab" => Self::Tsv,
            "txt" => Self::Txt,
            "json" => Self::Json,
            "jsonl" => Self::Jsonl,
            "ndjson" => Self::Ndjson,
            "xml" => Self::Xml,
            "vcf" | "vcard" => Self::Vcf,
            "html" | "htm" => Self::Html,
            "sqlite" | "sqlite3" | "db" => Self::Sqlite,
            "parquet" => Self::Parquet,
            _ => Self::Unknown,
        }
    }

    pub fn from_path(path: impl AsRef<Path>) -> Self {
        path.as_ref()
            .extension()
            .and_then(|e| e.to_str())
            .map(Self::from_extension)
            .unwrap_or(Self::Unknown)
    }

    /// Stable database/serialisation key.
    pub fn key(self) -> &'static str {
        match self {
            Self::Xlsx => "xlsx",
            Self::Xls => "xls",
            Self::Xlsm => "xlsm",
            Self::Ods => "ods",
            Self::Csv => "csv",
            Self::Tsv => "tsv",
            Self::Txt => "txt",
            Self::Json => "json",
            Self::Jsonl => "jsonl",
            Self::Ndjson => "ndjson",
            Self::Xml => "xml",
            Self::Vcf => "vcf",
            Self::Html => "html",
            Self::Sqlite => "sqlite",
            Self::Parquet => "parquet",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_key(key: &str) -> Self {
        Self::from_extension(key)
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Xlsx => "xlsx",
            Self::Xls => "xls",
            Self::Xlsm => "xlsm",
            Self::Ods => "ods",
            Self::Csv => "csv",
            Self::Tsv => "tsv",
            Self::Txt => "txt",
            Self::Json => "json",
            Self::Jsonl => "jsonl",
            Self::Ndjson => "ndjson",
            Self::Xml => "xml",
            Self::Vcf => "vcf",
            Self::Html => "html",
            Self::Sqlite => "sqlite",
            Self::Parquet => "parquet",
            Self::Unknown => "",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Xlsx => "Excel Workbook",
            Self::Xls => "Excel 97-2003",
            Self::Xlsm => "Excel Macro-enabled",
            Self::Ods => "OpenDocument Spreadsheet",
            Self::Csv => "CSV",
            Self::Tsv => "TSV",
            Self::Txt => "Text",
            Self::Json => "JSON",
            Self::Jsonl => "JSON Lines",
            Self::Ndjson => "NDJSON",
            Self::Xml => "XML",
            Self::Vcf => "vCard",
            Self::Html => "HTML Table",
            Self::Sqlite => "SQLite Database",
            Self::Parquet => "Parquet",
            Self::Unknown => "Unknown",
        }
    }

    /// Formats offered by the import wizard.
    pub fn importable(self) -> bool {
        !matches!(self, Self::Parquet | Self::Unknown)
    }

    pub fn exportable(self) -> bool {
        matches!(
            self,
            Self::Xlsx
                | Self::Ods
                | Self::Csv
                | Self::Tsv
                | Self::Txt
                | Self::Json
                | Self::Jsonl
                | Self::Ndjson
                | Self::Xml
                | Self::Vcf
                | Self::Html
                | Self::Sqlite
        )
    }

    pub fn capabilities(self) -> FormatCapabilities {
        use CapabilityLevel::{Planned, Supported, Unsupported};
        use WriteCapability::{ExportOnly, ReadOnly, WriteBack};

        let (read, write_back, export, notes): (_, _, _, &str) = match self {
            Self::Csv => (
                Supported,
                WriteBack,
                Supported,
                "Full write-back. Encoding, delimiter, quoting and row order are preserved.",
            ),
            Self::Tsv => (
                Supported,
                WriteBack,
                Supported,
                "Full write-back with tab delimiter.",
            ),
            Self::Txt => (
                Supported,
                WriteBack,
                Supported,
                "Delimited text; delimiter is detected or chosen during import.",
            ),
            Self::Json => (
                Supported,
                WriteBack,
                Supported,
                "Object arrays and nested paths. Unrelated keys and nesting are preserved on write-back.",
            ),
            Self::Jsonl => (
                Supported,
                WriteBack,
                Supported,
                "One JSON object per line; write-back rewrites only the affected line.",
            ),
            Self::Ndjson => (
                Supported,
                WriteBack,
                Supported,
                "One JSON object per line; write-back rewrites only the affected line.",
            ),
            Self::Vcf => (
                Supported,
                WriteBack,
                Supported,
                "vCard 2.1/3.0/4.0. Unknown properties and unrelated contacts are preserved.",
            ),
            Self::Xlsx => (
                Supported,
                ExportOnly {
                    reason: "Editing XLSX in place would rewrite workbook internals with a partial writer. DataNest keeps XLSX read-only and offers a safe export instead.".into(),
                },
                Supported,
                "All worksheets are imported. Source edits are exported to a new workbook.",
            ),
            Self::Xlsm => (
                Supported,
                ReadOnly {
                    reason: "XLSM contains VBA macros. DataNest never rewrites macro-enabled workbooks; export a copy instead.".into(),
                },
                Supported,
                "Read-only for safety: macros are never removed or executed.",
            ),
            Self::Xls => (
                Supported,
                ExportOnly {
                    reason: "Legacy binary XLS cannot be written safely; export to XLSX/CSV instead.".into(),
                },
                Supported,
                "Read via a safe conversion path; export to a modern format.",
            ),
            Self::Ods => (
                Supported,
                ExportOnly {
                    reason: "ODS write-back is not supported; export a new ODS file instead.".into(),
                },
                Supported,
                "Read all sheets; export creates a standards-compliant ODS package.",
            ),
            Self::Xml => (
                Supported,
                ExportOnly {
                    reason: "XML structure varies too much for safe in-place element replacement; export a new file instead.".into(),
                },
                Supported,
                "Record nodes are selected explicitly; attributes and child elements become fields.",
            ),
            Self::Html => (
                Supported,
                ReadOnly {
                    reason: "HTML files are treated as read-only snapshots.".into(),
                },
                Supported,
                "Every table becomes a dataset; export to HTML/CSV/XLSX.",
            ),
            Self::Sqlite => (
                Supported,
                ReadOnly {
                    reason: "Imported SQLite files stay read-only so DataNest never mutates an external schema.".into(),
                },
                Supported,
                "All tables are imported as datasets. Export to a new SQLite file.",
            ),
            Self::Parquet => (
                Planned,
                ReadOnly {
                    reason: "Parquet support is planned and not shipped in this build.".into(),
                },
                Unsupported,
                "Not offered in the UI until a verified reader is included.",
            ),
            Self::Unknown => (
                Unsupported,
                ReadOnly {
                    reason: "Unknown format.".into(),
                },
                Unsupported,
                "Not supported.",
            ),
        };

        FormatCapabilities {
            format: self,
            read,
            write_back,
            export,
            notes: notes.to_string(),
        }
    }

    pub fn can_write_back(self) -> bool {
        matches!(self.capabilities().write_back, WriteCapability::WriteBack)
    }
}

impl fmt::Display for DataFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_formats_case_insensitively() {
        assert_eq!(DataFormat::from_path("A.XLSX"), DataFormat::Xlsx);
        assert_eq!(DataFormat::from_path("b.vcf"), DataFormat::Vcf);
        assert_eq!(DataFormat::from_path("c.unknown"), DataFormat::Unknown);
    }

    #[test]
    fn read_only_formats_are_never_write_back() {
        assert!(!DataFormat::Xlsm.can_write_back());
        assert!(!DataFormat::Xlsx.can_write_back());
        assert!(DataFormat::Csv.can_write_back());
        assert!(DataFormat::Json.can_write_back());
        assert!(DataFormat::Vcf.can_write_back());
    }

    #[test]
    fn parquet_is_not_importable() {
        assert!(!DataFormat::Parquet.importable());
        assert!(!DataFormat::Parquet.exportable());
    }
}
