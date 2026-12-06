//! Ports (interfaces) that isolate the domain from infrastructure.
//!
//! The desktop layer and the application services only know these contracts.
//! Concrete adapters live in `datanest-import`, `datanest-export`,
//! `datanest-writeback` and `datanest-storage`.

use crate::error::Result;
use crate::format::DataFormat;
use crate::model::*;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct FieldHeader {
    pub key: String,
    pub label: String,
    pub value_type: ValueType,
}

#[derive(Clone, Debug)]
pub struct DatasetHeader {
    pub name: String,
    pub kind: DatasetKind,
    pub selector: Option<String>,
    pub fields: Vec<FieldHeader>,
    pub source_encoding: Option<String>,
    pub source_delimiter: Option<String>,
    pub has_header: bool,
}

impl Default for DatasetHeader {
    fn default() -> Self {
        Self {
            name: String::new(),
            kind: DatasetKind::Table,
            selector: None,
            fields: Vec::new(),
            source_encoding: None,
            source_delimiter: None,
            has_header: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ReadOutcome {
    pub records: i64,
    pub skipped: i64,
    pub warnings: Vec<String>,
}

/// Receives streamed rows. Implementations must not buffer a whole file.
pub trait RowSink {
    fn begin_dataset(&mut self, header: DatasetHeader) -> Result<()>;
    fn push_row(&mut self, row: Vec<Option<String>>) -> Result<()> {
        self.push_row_at(row, None)
    }
    /// Push a row together with its 0-based position inside the source
    /// structure (data-row index, worksheet row, array index, rowid, ...).
    /// Keeping the original position is what makes safe write-back possible
    /// even when empty rows are skipped during import.
    fn push_row_at(&mut self, row: Vec<Option<String>>, source_index: Option<i64>) -> Result<()>;
    fn end_dataset(&mut self) -> Result<ReadOutcome>;
}

pub trait ImportReader: Send + Sync {
    fn format(&self) -> DataFormat;
    fn analyze(&self, path: &Path, options: &ImportOptions) -> Result<FileAnalysis>;
    fn read(
        &self,
        path: &Path,
        item: &ImportItem,
        options: &ImportOptions,
        sink: &mut dyn RowSink,
    ) -> Result<ReadOutcome>;
}

pub trait ExportWriter: Send + Sync {
    fn format(&self) -> DataFormat;
    /// Writes one table and returns the output size in bytes.
    fn write(
        &self,
        destination: &Path,
        table: &ExportTable,
        options: &ExportOptions,
    ) -> Result<u64>;
}

pub trait SourceWriter: Send + Sync {
    fn format(&self) -> DataFormat;
    fn check(&self, path: &Path, stored_hash: Option<&str>, can_write: bool)
        -> Result<SourceCheck>;
    fn write_record(&self, request: &SourceWriteRequest) -> Result<WriteOutcome>;
}

pub trait DatasetRepository: Send + Sync {
    fn dashboard_stats(&self) -> Result<DashboardStats>;
    fn list_sources(&self, filter: &LibraryFilter) -> Result<Vec<Source>>;
    fn list_datasets(&self, source_id: Option<&str>) -> Result<Vec<Dataset>>;
    fn get_dataset(&self, dataset_id: &str) -> Result<Option<Dataset>>;
    fn fields(&self, dataset_id: &str) -> Result<Vec<FieldSummary>>;
}

pub trait RecordRepository: Send + Sync {
    fn records_page(
        &self,
        dataset_id: &str,
        offset: i64,
        limit: i64,
        sort: Option<SortSpec>,
        filters: &[FilterSpec],
    ) -> Result<RecordPage>;
    fn record(&self, record_id: &str) -> Result<Option<RecordDetail>>;
    fn update_value(
        &self,
        record_id: &str,
        field_key: &str,
        value: Option<&str>,
        mark_dirty: bool,
    ) -> Result<()>;
}

pub trait SearchProvider: Send + Sync {
    fn search(&self, query: &str, options: &SearchOptions) -> Result<SearchPage>;
}

pub trait BackupProvider: Send + Sync {
    fn create_backup(&self, kind: &str, label: &str) -> Result<BackupInfo>;
    fn list_backups(&self) -> Result<Vec<BackupInfo>>;
    fn verify_backup(&self, id: &str) -> Result<bool>;
    fn restore_backup(&self, id: &str) -> Result<()>;
}
