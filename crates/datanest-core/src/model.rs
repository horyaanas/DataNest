use crate::format::DataFormat;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub type Id = String;

pub fn new_id() -> Id {
    uuid::Uuid::new_v4().to_string()
}

pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceStatus {
    Ready,
    Missing,
    Error,
    Importing,
}

impl Default for SourceStatus {
    fn default() -> Self {
        Self::Ready
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueType {
    Text,
    Integer,
    Decimal,
    Boolean,
    Date,
    DateTime,
    Json,
    Null,
}

impl ValueType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Integer => "integer",
            Self::Decimal => "decimal",
            Self::Boolean => "boolean",
            Self::Date => "date",
            Self::DateTime => "datetime",
            Self::Json => "json",
            Self::Null => "null",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "integer" => Self::Integer,
            "decimal" => Self::Decimal,
            "boolean" => Self::Boolean,
            "date" => Self::Date,
            "datetime" => Self::DateTime,
            "json" => Self::Json,
            "null" => Self::Null,
            _ => Self::Text,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DatasetKind {
    Worksheet,
    Table,
    Records,
    Objects,
    Contacts,
    SqliteTable,
}

impl DatasetKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Worksheet => "worksheet",
            Self::Table => "table",
            Self::Records => "records",
            Self::Objects => "objects",
            Self::Contacts => "contacts",
            Self::SqliteTable => "sqlite_table",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "worksheet" => Self::Worksheet,
            "records" => Self::Records,
            "objects" => Self::Objects,
            "contacts" => Self::Contacts,
            "sqlite_table" => Self::SqliteTable,
            _ => Self::Table,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: Id,
    pub display_name: String,
    pub original_path: String,
    pub format: DataFormat,
    pub size_bytes: u64,
    pub modified_at: Option<String>,
    pub content_hash: Option<String>,
    pub encoding: Option<String>,
    pub delimiter: Option<String>,
    pub status: SourceStatus,
    pub can_write: bool,
    pub read_only_reason: Option<String>,
    pub favorite: bool,
    pub folder_id: Option<Id>,
    pub created_at: String,
    pub updated_at: String,
    pub last_synced_at: Option<String>,
    pub dataset_count: i64,
    pub record_count: i64,
    pub missing_file: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: Id,
    pub name: String,
    pub parent_id: Option<Id>,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: Id,
    pub source_id: Id,
    pub name: String,
    pub kind: DatasetKind,
    pub ordinal: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dataset {
    pub id: Id,
    pub collection_id: Id,
    pub source_id: Id,
    pub source_name: String,
    pub collection_name: String,
    pub name: String,
    pub kind: DatasetKind,
    pub ordinal: i64,
    pub row_count: i64,
    pub field_count: i64,
    pub created_at: String,
    pub updated_at: String,
    pub format: DataFormat,
    pub can_write: bool,
    /// In-source selector captured at import (sheet, JSON path, table...).
    #[serde(default)]
    pub selector: Option<String>,
    /// JSON with encoding / delimiter / has_header for write-back.
    #[serde(default)]
    pub import_meta: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub id: Id,
    pub dataset_id: Id,
    pub key: String,
    pub label: String,
    pub ordinal: i64,
    pub value_type: ValueType,
    pub hidden: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldSummary {
    #[serde(flatten)]
    pub field: Field,
    pub null_count: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: Id,
    pub dataset_id: Id,
    pub source_row: Option<i64>,
    pub ordinal: i64,
    pub updated_at: String,
    pub dirty: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordValue {
    pub field_id: Id,
    pub text: Option<String>,
    pub value_type: ValueType,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordRow {
    pub id: Id,
    pub ordinal: i64,
    pub source_row: Option<i64>,
    pub dirty: bool,
    /// field key -> original text
    pub values: BTreeMap<String, Option<String>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordPage {
    pub dataset_id: Id,
    pub fields: Vec<FieldSummary>,
    pub rows: Vec<RecordRow>,
    pub total: i64,
    pub offset: i64,
    pub limit: i64,
    pub sort: Option<SortSpec>,
    pub filters: Vec<FilterSpec>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortSpec {
    pub key: String,
    pub descending: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterSpec {
    pub key: String,
    /// eq | contains | not_empty | empty | gt | lt | in
    pub op: String,
    pub value: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordDetail {
    pub id: Id,
    pub dataset_id: Id,
    pub dataset_name: String,
    pub collection_name: String,
    pub source_id: Id,
    pub source_name: String,
    pub source_path: String,
    pub format: DataFormat,
    pub can_write: bool,
    pub source_row: Option<i64>,
    pub ordinal: i64,
    pub dirty: bool,
    pub values: Vec<RecordValueView>,
    pub title: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordValueView {
    pub field_id: Id,
    pub key: String,
    pub label: String,
    pub ordinal: i64,
    pub text: Option<String>,
    pub value_type: ValueType,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardStats {
    pub source_count: i64,
    pub dataset_count: i64,
    pub record_count: i64,
    pub field_count: i64,
    pub database_bytes: u64,
    pub dirty_records: i64,
    pub missing_sources: i64,
    pub last_import_at: Option<String>,
    pub formats: Vec<FormatCount>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatCount {
    pub format: DataFormat,
    pub count: i64,
    pub record_count: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchMode {
    /// FTS5 with prefix matching; fast and ranked.
    FullText,
    /// Exact whole-cell match.
    Exact,
    /// Substring match over normalised values.
    Partial,
    /// Fuzzy (edit distance) matching over normalised values.
    Fuzzy,
}

impl Default for MatchMode {
    fn default() -> Self {
        Self::FullText
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchSort {
    Relevance,
    Dataset,
    Newest,
}

impl Default for SearchSort {
    fn default() -> Self {
        Self::Relevance
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchOptions {
    pub mode: MatchMode,
    pub source_ids: Vec<Id>,
    pub dataset_ids: Vec<Id>,
    pub fields: Vec<String>,
    pub arabic_normalize: bool,
    pub case_sensitive: bool,
    pub fuzzy_distance: Option<u8>,
    pub sort: SearchSort,
    pub limit: i64,
    pub offset: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub record_id: Id,
    pub dataset_id: Id,
    pub dataset_name: String,
    pub collection_name: String,
    pub source_id: Id,
    pub source_name: String,
    pub source_path: String,
    pub format: DataFormat,
    pub title: String,
    pub snippet: String,
    pub matched_fields: Vec<String>,
    pub score: f64,
    pub ordinal: i64,
    pub source_row: Option<i64>,
    pub values: BTreeMap<String, Option<String>>,
    pub can_write: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub hits: Vec<SearchHit>,
    pub total: i64,
    pub took_ms: u64,
    pub query: String,
    pub mode: MatchMode,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedFilter {
    pub id: Id,
    pub name: String,
    pub query: String,
    pub options_json: String,
    pub created_at: String,
}

// ---------------------------------------------------------------------------
// Import
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaderMode {
    Auto,
    Present,
    Absent,
}

impl Default for HeaderMode {
    fn default() -> Self {
        Self::Auto
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmptyPolicy {
    /// Keep empty cells as null values.
    Keep,
    /// Skip rows whose every cell is empty.
    SkipRows,
}

impl Default for EmptyPolicy {
    fn default() -> Self {
        Self::Keep
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DuplicatePolicy {
    Keep,
    Skip,
}

impl Default for DuplicatePolicy {
    fn default() -> Self {
        Self::Keep
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CsvOptions {
    pub encoding: Option<String>,
    pub delimiter: Option<String>,
    pub header_mode: HeaderMode,
    pub trim_whitespace: bool,
    pub empty_policy: EmptyPolicy,
}

impl Default for CsvOptions {
    fn default() -> Self {
        Self {
            encoding: None,
            delimiter: None,
            header_mode: HeaderMode::Auto,
            trim_whitespace: true,
            empty_policy: EmptyPolicy::Keep,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOptions {
    pub csv: CsvOptions,
    pub flatten_json: bool,
    pub json_record_path: Option<String>,
    pub xml_record_node: Option<String>,
    pub type_detection: bool,
    pub duplicate_policy: DuplicatePolicy,
    pub source_name_override: Option<String>,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            csv: CsvOptions::default(),
            flatten_json: true,
            json_record_path: None,
            xml_record_node: None,
            type_detection: true,
            duplicate_policy: DuplicatePolicy::Keep,
            source_name_override: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetAnalysis {
    pub name: String,
    pub selector: String,
    pub rows: u64,
    pub columns: u64,
    pub has_headers: bool,
    pub sample_rows: Vec<Vec<String>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileAnalysis {
    pub path: String,
    pub file_name: String,
    pub format: DataFormat,
    pub size_bytes: u64,
    pub encoding: Option<String>,
    pub delimiter: Option<String>,
    pub header_detected: bool,
    pub sheets: Vec<SheetAnalysis>,
    pub json_paths: Vec<String>,
    pub xml_record_nodes: Vec<String>,
    pub sample_rows: Vec<Vec<String>>,
    pub total_rows: u64,
    pub total_columns: u64,
    pub warnings: Vec<String>,
    pub can_import: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportItem {
    pub path: String,
    pub format: DataFormat,
    /// Worksheet name, JSON record path, XML record node or SQLite table.
    pub selector: Option<String>,
    pub include: bool,
    pub display_name: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPlan {
    pub items: Vec<ImportItem>,
    pub options: ImportOptions,
    pub job_id: Option<Id>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedDataset {
    pub dataset_id: Id,
    pub source_id: Id,
    pub collection_id: Id,
    pub name: String,
    pub records: i64,
    pub fields: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub job_id: Id,
    pub datasets: Vec<ImportedDataset>,
    pub total_records: i64,
    pub skipped_records: i64,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    pub duration_ms: u64,
    pub cancelled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportProgress {
    pub job_id: Id,
    pub phase: String,
    pub file_name: String,
    pub files_done: usize,
    pub files_total: usize,
    pub records: i64,
    pub datasets: usize,
    pub message: String,
    pub cancelled: bool,
}

pub trait ProgressSink: Send {
    fn report(&mut self, progress: ImportProgress);
    fn is_cancelled(&self) -> bool;
}

pub struct NoopProgress;

impl ProgressSink for NoopProgress {
    fn report(&mut self, _progress: ImportProgress) {}
    fn is_cancelled(&self) -> bool {
        false
    }
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportScope {
    Dataset,
    SearchResults,
    SelectedRecords,
    Source,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportField {
    pub key: String,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportTable {
    pub name: String,
    pub fields: Vec<ExportField>,
    pub rows: Vec<Vec<Option<String>>>,
    pub source_name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    pub format: DataFormat,
    pub destination: String,
    pub include_headers: bool,
    pub encoding: Option<String>,
    pub delimiter: Option<String>,
    pub rtl: bool,
    pub date_format: Option<String>,
    pub split_rows: Option<u32>,
    pub sheet_name: Option<String>,
    pub flatten_json: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            format: DataFormat::Csv,
            destination: String::new(),
            include_headers: true,
            encoding: Some("utf-8-bom".into()),
            delimiter: Some(",".into()),
            rtl: false,
            date_format: None,
            split_rows: None,
            sheet_name: None,
            flatten_json: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub dataset_ids: Vec<Id>,
    pub record_ids: Vec<Id>,
    pub fields: Vec<String>,
    pub options: ExportOptions,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub paths: Vec<String>,
    pub rows: i64,
    pub bytes: u64,
    pub duration_ms: u64,
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------------------
// Source write-back
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceWriteRequest {
    pub source_id: Id,
    pub dataset_id: Id,
    pub record_id: Id,
    pub selector: Option<String>,
    pub source_row: Option<i64>,
    pub field_key: String,
    pub field_label: String,
    /// `None` deletes the value.
    pub value: Option<String>,
    pub expected_hash: Option<String>,
    pub backup_dir: String,
    /// Absolute path of the original source file, resolved by the
    /// application layer from the library database.
    #[serde(default)]
    pub source_path: String,
    /// Source encoding/delimiter captured at import time (delimited formats).
    #[serde(default)]
    pub encoding: Option<String>,
    #[serde(default)]
    pub delimiter: Option<String>,
    /// Ordered column labels of the dataset (delimited formats).
    #[serde(default)]
    pub headers: Vec<String>,
    #[serde(default)]
    pub has_header: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteOutcome {
    pub source_path: String,
    pub backup_path: Option<String>,
    pub new_hash: Option<String>,
    pub new_modified_at: Option<String>,
    pub changed_rows: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceCheck {
    pub exists: bool,
    pub writable: bool,
    pub can_write_back: bool,
    pub reason: Option<String>,
    pub current_hash: Option<String>,
    pub stored_hash: Option<String>,
    pub changed_externally: bool,
    pub modified_at: Option<String>,
    pub size_bytes: u64,
}

// ---------------------------------------------------------------------------
// Backup / history / settings
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub id: Id,
    pub kind: String,
    pub label: String,
    pub path: String,
    pub created_at: String,
    pub size_bytes: u64,
    pub verified: bool,
    pub schema_version: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationEntry {
    pub id: Id,
    pub kind: String,
    pub description: String,
    pub source_id: Option<Id>,
    pub dataset_id: Option<Id>,
    pub record_id: Option<Id>,
    pub status: String,
    pub created_at: String,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryFilter {
    pub text: Option<String>,
    pub formats: Vec<DataFormat>,
    pub favorite_only: bool,
    pub folder_id: Option<Id>,
    pub view: String,
}

impl Default for LibraryFilter {
    fn default() -> Self {
        Self {
            text: None,
            formats: vec![],
            favorite_only: false,
            folder_id: None,
            view: "grid".into(),
        }
    }
}

/// Free-form application settings persisted as JSON values.
pub type SettingsMap = HashMap<String, serde_json::Value>;
