//! DataNest application services.
//!
//! `DataNestApp` orchestrates storage, import readers, export writers and
//! source write-back. The Tauri shell is a thin adapter over this API; the
//! same services back the headless CLI/tests.

pub mod export_service;
pub mod import_service;
pub mod sink;

use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::SourceWriter;
use datanest_core::{DataNestError, Result};
use datanest_storage::{SourceDraft, Storage};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone)]
pub struct DataNestApp {
    pub storage: Storage,
}

impl DataNestApp {
    pub fn open(db_path: impl AsRef<Path>) -> Result<Self> {
        Ok(Self {
            storage: Storage::open(db_path)?,
        })
    }

    pub fn storage(&self) -> &Storage {
        &self.storage
    }

    // -- sources / library ------------------------------------------------

    pub fn check_source(&self, source_id: &str) -> Result<SourceCheck> {
        let source = self
            .storage
            .source(source_id)?
            .ok_or_else(|| DataNestError::NotFound(source_id.into()))?;
        let path = Path::new(&source.original_path);
        let format_reason = match &source.format.capabilities().write_back {
            datanest_core::format::WriteCapability::WriteBack => None,
            datanest_core::format::WriteCapability::ExportOnly { reason } => Some(reason.clone()),
            datanest_core::format::WriteCapability::ReadOnly { reason } => Some(reason.clone()),
        };
        let mut check = datanest_writeback::source_check(
            path,
            source.content_hash.as_deref(),
            source.can_write,
            format_reason,
        );
        if !source.can_write {
            check.can_write_back = false;
        }
        Ok(check)
    }

    /// Edit one cell. Writable sources are updated in the original file
    /// first (transactional write-back); read-only sources keep a local,
    /// dirty edit. External changes abort with `SourceConflict` unless
    /// `force` is set (the caller confirmed overwriting after re-reading).
    pub fn update_record_value(
        &self,
        record_id: &str,
        field_key: &str,
        value: Option<String>,
        force: bool,
    ) -> Result<EditOutcome> {
        let detail = self
            .storage
            .record(record_id)?
            .ok_or_else(|| DataNestError::NotFound(record_id.into()))?;
        let field = detail
            .values
            .iter()
            .find(|v| v.key == field_key)
            .ok_or_else(|| DataNestError::NotFound(format!("field {field_key}")))?
            .clone();
        let source = self
            .storage
            .source(&detail.source_id)?
            .ok_or_else(|| DataNestError::NotFound(detail.source_id.clone()))?;
        let dataset = self
            .storage
            .dataset(&detail.dataset_id)?
            .ok_or_else(|| DataNestError::NotFound(detail.dataset_id.clone()))?;

        let mut warnings: Vec<String> = Vec::new();
        let mut written = false;
        let mut backup_path: Option<String> = None;

        if detail.can_write {
            let check = self.check_source(&detail.source_id)?;
            if !check.exists {
                return Err(DataNestError::NotFound(source.original_path.clone()));
            }
            if check.changed_externally && !force {
                return Err(DataNestError::SourceConflict(format!(
                    "source {} changed on disk since it was imported",
                    source.display_name
                )));
            }
            let expected_hash = if check.changed_externally {
                check.current_hash.clone()
            } else {
                source.content_hash.clone()
            };
            let meta: serde_json::Value = dataset
                .import_meta
                .as_deref()
                .and_then(|m| serde_json::from_str(m).ok())
                .unwrap_or(serde_json::Value::Null);
            let headers: Vec<String> = self
                .storage
                .fields(&detail.dataset_id)?
                .iter()
                .map(|f| f.field.label.clone())
                .collect();
            let request = SourceWriteRequest {
                source_id: detail.source_id.clone(),
                dataset_id: detail.dataset_id.clone(),
                record_id: record_id.to_string(),
                selector: dataset.selector.clone(),
                source_row: detail.source_row,
                field_key: field.key.clone(),
                field_label: field.label.clone(),
                value: value.clone(),
                expected_hash,
                backup_dir: self.storage.backups_dir().to_string_lossy().to_string(),
                source_path: source.original_path.clone(),
                encoding: meta
                    .get("encoding")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .or_else(|| source.encoding.clone()),
                delimiter: meta
                    .get("delimiter")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .or_else(|| source.delimiter.clone()),
                headers,
                has_header: meta
                    .get("hasHeader")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            };
            let writer = datanest_writeback::writer_for(source.format)?;
            let outcome = writer.write_record(&request)?;
            written = true;
            backup_path = outcome.backup_path.clone();
            let size = std::fs::metadata(&source.original_path)
                .map(|m| m.len())
                .unwrap_or(0);
            self.storage.refresh_source_meta(
                &detail.source_id,
                outcome.new_hash.as_deref(),
                size,
                outcome.new_modified_at.as_deref(),
            )?;
            self.storage.record_operation(
                "edit",
                &format!("Edited {} / {}", detail.dataset_name, field.label),
                Some(&detail.source_id),
                Some(&detail.dataset_id),
                Some(record_id),
                "success",
                backup_path.as_deref(),
            )?;
        } else {
            warnings.push(
                source
                    .read_only_reason
                    .clone()
                    .unwrap_or_else(|| "source is read-only; edit kept locally".into()),
            );
        }

        self.storage
            .update_value(record_id, &field.key, value.as_deref(), !written)?;
        if written {
            self.storage.clear_dirty(record_id)?;
        }
        let updated = self
            .storage
            .record(record_id)?
            .ok_or_else(|| DataNestError::NotFound(record_id.into()))?;
        Ok(EditOutcome {
            detail: updated,
            written_to_source: written,
            backup_path,
            warnings,
        })
    }

    pub fn add_record(
        &self,
        dataset_id: &str,
        values: &BTreeMap<String, Option<String>>,
    ) -> Result<RecordDetail> {
        let id = self.storage.add_record(dataset_id, values)?;
        self.storage.record_operation(
            "add",
            "Added a local record",
            None,
            Some(dataset_id),
            Some(&id),
            "success",
            None,
        )?;
        self.storage
            .record(&id)?
            .ok_or_else(|| DataNestError::NotFound(id))
    }

    pub fn delete_record(&self, record_id: &str) -> Result<()> {
        let detail = self.storage.record(record_id)?;
        self.storage.delete_record_by_id(record_id)?;
        if let Some(d) = detail {
            self.storage.record_operation(
                "delete",
                &format!("Deleted record from {}", d.dataset_name),
                Some(&d.source_id),
                Some(&d.dataset_id),
                Some(record_id),
                "success",
                Some("local delete only; original source file was not modified"),
            )?;
        }
        Ok(())
    }

    pub fn sync_source(&self, source_id: &str) -> Result<ImportReport> {
        let source = self
            .storage
            .source(source_id)?
            .ok_or_else(|| DataNestError::NotFound(source_id.into()))?;
        let path = Path::new(&source.original_path);
        if !path.exists() {
            self.storage
                .mark_source_status(source_id, SourceStatus::Missing)?;
            return Err(DataNestError::NotFound(source.original_path.clone()));
        }
        let mut noop = datanest_core::model::NoopProgress;
        self.import_paths(
            &[source.original_path.clone()],
            &ImportOptions::default(),
            &mut noop,
        )
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct EditOutcome {
    pub detail: RecordDetail,
    pub written_to_source: bool,
    pub backup_path: Option<String>,
    pub warnings: Vec<String>,
}

pub fn normalize_path(path: &Path) -> String {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let text = absolute.to_string_lossy().to_string();
    text.strip_prefix("\\\\?\\").unwrap_or(&text).to_string()
}

pub fn draft_for_path(path: &Path, format: DataFormat, display_name: &str) -> Result<SourceDraft> {
    let caps = format.capabilities();
    let read_only_reason = match &caps.write_back {
        datanest_core::format::WriteCapability::WriteBack => None,
        datanest_core::format::WriteCapability::ExportOnly { reason } => Some(reason.clone()),
        datanest_core::format::WriteCapability::ReadOnly { reason } => Some(reason.clone()),
    };
    Ok(SourceDraft {
        display_name: display_name.to_string(),
        original_path: normalize_path(path),
        format,
        size_bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        modified_at: datanest_import::common::modified_iso(path),
        content_hash: datanest_writeback::hash_file(path).ok(),
        encoding: None,
        delimiter: None,
        can_write: format.can_write_back(),
        read_only_reason,
        status: SourceStatus::Importing,
    })
}
