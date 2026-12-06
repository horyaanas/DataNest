use crate::sink::DatasetSink;
use crate::{draft_for_path, normalize_path, DataNestApp};
use datanest_core::model::*;
use datanest_core::ports::ImportReader;
use datanest_core::{DataNestError, Result};
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Instant;

impl DataNestApp {
    pub fn analyze_paths(&self, paths: &[String], options: &ImportOptions) -> Vec<FileAnalysis> {
        paths
            .iter()
            .map(|p| {
                datanest_import::analyze_file(Path::new(p), options).unwrap_or_else(|e| {
                    let mut a = datanest_import::common::base_analysis(
                        Path::new(p),
                        datanest_core::DataFormat::Unknown,
                    );
                    a.error = Some(e.to_string());
                    a
                })
            })
            .collect()
    }

    pub fn import_plan_items(
        &self,
        paths: &[String],
        options: &ImportOptions,
    ) -> Result<ImportPlan> {
        let analyses = self.analyze_paths(paths, options);
        let mut items = vec![];
        for a in &analyses {
            if !a.sheets.is_empty() {
                for s in &a.sheets {
                    items.push(ImportItem {
                        path: a.path.clone(),
                        format: a.format,
                        selector: Some(s.selector.clone()),
                        include: true,
                        display_name: Some(s.name.clone()),
                    });
                }
            } else {
                items.push(ImportItem {
                    path: a.path.clone(),
                    format: a.format,
                    selector: None,
                    include: a.can_import,
                    display_name: None,
                });
            }
        }
        Ok(ImportPlan {
            items,
            options: options.clone(),
            job_id: None,
        })
    }

    pub fn import_paths(
        &self,
        paths: &[String],
        options: &ImportOptions,
        progress: &mut dyn ProgressSink,
    ) -> Result<ImportReport> {
        let plan = self.import_plan_items(paths, options)?;
        self.import_plan(&plan, progress)
    }

    pub fn import_plan(
        &self,
        plan: &ImportPlan,
        progress: &mut dyn ProgressSink,
    ) -> Result<ImportReport> {
        let started = Instant::now();
        let job_id = plan.job_id.clone().unwrap_or_else(new_id);
        let plan_json = serde_json::to_string(plan).unwrap_or_default();
        self.storage.start_job(&job_id, Some(&plan_json))?;

        let mut report = ImportReport {
            job_id: job_id.clone(),
            datasets: vec![],
            total_records: 0,
            skipped_records: 0,
            warnings: vec![],
            errors: vec![],
            duration_ms: 0,
            cancelled: false,
        };

        // Group included items by file, preserving first-seen order.
        let mut files: Vec<String> = Vec::new();
        let mut seen_files: BTreeSet<String> = BTreeSet::new();
        for item in plan.items.iter().filter(|i| i.include) {
            if seen_files.insert(item.path.clone()) {
                files.push(item.path.clone());
            }
        }

        'files: for (fi, file_path) in files.iter().enumerate() {
            if progress.is_cancelled() {
                report.cancelled = true;
                break;
            }
            let path = Path::new(file_path);
            let format = datanest_import::sniff_format(path);
            let file_name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("file")
                .to_string();
            progress.report(ImportProgress {
                job_id: job_id.clone(),
                phase: "analyzing".into(),
                file_name: file_name.clone(),
                files_done: fi,
                files_total: files.len(),
                records: report.total_records,
                datasets: report.datasets.len(),
                message: format!("Analyzing {file_name}"),
                cancelled: false,
            });

            if !format.importable() {
                report
                    .errors
                    .push(format!("{file_name}: {}", format.capabilities().notes));
                continue;
            }
            let reader = match datanest_import::reader_for(format) {
                Ok(r) => r,
                Err(e) => {
                    report.errors.push(format!("{file_name}: {e}"));
                    continue;
                }
            };

            // Resolve or create the source row. Re-importing the same path
            // replaces its datasets so the library never duplicates a file.
            let normalized = normalize_path(path);
            let existing = self.storage.source_by_path(&normalized)?;
            let (source_id, is_new) = match &existing {
                Some(src) => {
                    datanest_storage::import_sink::clear_source_datasets(&self.storage, &src.id)?;
                    (src.id.clone(), false)
                }
                None => {
                    let draft = draft_for_path(path, format, &file_name)?;
                    let created = self.storage.create_source(&draft)?;
                    (created.id, true)
                }
            };
            let _ = self
                .storage
                .mark_source_status(&source_id, SourceStatus::Importing);
            let _ = is_new;

            let collection_name = datanest_import::common::file_stem(path);
            let mut sink =
                DatasetSink::new(self.storage.clone(), source_id.clone(), collection_name);

            let file_items: Vec<&ImportItem> = plan
                .items
                .iter()
                .filter(|i| i.include && i.path == *file_path)
                .collect();
            let file_items_owned: Vec<ImportItem> = if file_items.is_empty() {
                vec![ImportItem {
                    path: file_path.clone(),
                    format,
                    selector: None,
                    include: true,
                    display_name: None,
                }]
            } else {
                file_items.iter().map(|i| (*i).clone()).collect()
            };

            for item in &file_items_owned {
                if progress.is_cancelled() {
                    report.cancelled = true;
                    break 'files;
                }
                progress.report(ImportProgress {
                    job_id: job_id.clone(),
                    phase: "importing".into(),
                    file_name: file_name.clone(),
                    files_done: fi,
                    files_total: files.len(),
                    records: report.total_records,
                    datasets: report.datasets.len(),
                    message: format!(
                        "Importing {}",
                        item.display_name.as_deref().unwrap_or(&file_name)
                    ),
                    cancelled: false,
                });
                match reader.read(path, item, &plan.options, &mut sink) {
                    Ok(outcome) => {
                        report.total_records += outcome.records;
                        report.skipped_records += outcome.skipped;
                        report.warnings.extend(outcome.warnings);
                    }
                    Err(e) => {
                        report.errors.push(format!("{file_name}: {e}"));
                        let _ = self.storage.record_operation(
                            "import-error",
                            &format!("Import failed for {file_name}"),
                            Some(&source_id),
                            None,
                            None,
                            "error",
                            Some(&e.to_string()),
                        );
                    }
                }
            }

            for finished in sink.finished() {
                report.datasets.push(ImportedDataset {
                    dataset_id: finished.dataset_id.clone(),
                    source_id: source_id.clone(),
                    collection_id: String::new(),
                    name: finished.name.clone(),
                    records: finished.records,
                    fields: finished.fields,
                });
            }
            let _ = self.storage.update_source_format_meta(
                &source_id,
                sink.encoding(),
                sink.delimiter(),
            );
            let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            let hash = datanest_writeback::hash_file(path).ok();
            let _ = self.storage.refresh_source_meta(
                &source_id,
                hash.as_deref(),
                size,
                datanest_import::common::modified_iso(path).as_deref(),
            );
            let status = if sink.finished().is_empty() {
                SourceStatus::Error
            } else {
                SourceStatus::Ready
            };
            let _ = self.storage.mark_source_status(&source_id, status);

            progress.report(ImportProgress {
                job_id: job_id.clone(),
                phase: "file-done".into(),
                file_name: file_name.clone(),
                files_done: fi + 1,
                files_total: files.len(),
                records: report.total_records,
                datasets: report.datasets.len(),
                message: format!("Finished {file_name}"),
                cancelled: false,
            });
        }

        if report.cancelled {
            // Roll back anything imported by this run: datasets are cleared
            // but the (now empty) source row stays visible with an error
            // state so the user can see what happened and retry.
            for ds in &report.datasets {
                if let Some(src) = self.storage.source(&ds.source_id)? {
                    datanest_storage::import_sink::clear_source_datasets(&self.storage, &src.id)?;
                    let _ = self
                        .storage
                        .mark_source_status(&src.id, SourceStatus::Error);
                }
            }
            report.datasets.clear();
            report.total_records = 0;
        }

        report.duration_ms = started.elapsed().as_millis() as u64;
        self.storage.finish_job(
            &job_id,
            if report.cancelled {
                "cancelled"
            } else if report.errors.is_empty() {
                "completed"
            } else {
                "completed_with_errors"
            },
            report.total_records,
            Some(&report.errors.join("; ")),
        )?;
        self.storage.record_operation(
            "import",
            &format!(
                "Imported {} record(s) from {} file(s)",
                report.total_records,
                files.len()
            ),
            None,
            None,
            None,
            if report.cancelled {
                "cancelled"
            } else {
                "success"
            },
            None,
        )?;
        Ok(report)
    }
}

pub fn cancelled_error() -> DataNestError {
    DataNestError::Cancelled
}
