//! DataNest Tauri shell: a thin IPC adapter over `datanest-app`.
//!
//! The main window owns Home/Library. Datasets, records, settings and the
//! import wizard open as real independent OS windows (one per dataset).

use datanest_app::DataNestApp;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::ProgressSink;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

pub struct AppState {
    pub app: DataNestApp,
    cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

struct TauriProgress {
    handle: AppHandle,
    flag: Arc<AtomicBool>,
}

impl ProgressSink for TauriProgress {
    fn report(&mut self, progress: ImportProgress) {
        let _ = self.handle.emit("import-progress", progress);
    }
    fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

fn err<T>(r: datanest_core::Result<T>) -> Result<T, String> {
    r.map_err(|e| e.to_string())
}

async fn run_blocking<T, F>(app: DataNestApp, f: F) -> Result<T, String>
where
    F: FnOnce(&DataNestApp) -> datanest_core::Result<T> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || f(&app))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Library / datasets / records
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_dashboard_stats(state: State<'_, AppState>) -> Result<DashboardStats, String> {
    err(state.app.storage.dashboard_stats())
}

#[tauri::command]
fn list_sources(
    state: State<'_, AppState>,
    filter: Option<LibraryFilter>,
) -> Result<Vec<Source>, String> {
    err(state.app.storage.list_sources(&filter.unwrap_or_default()))
}

#[tauri::command]
fn list_datasets(
    state: State<'_, AppState>,
    source_id: Option<String>,
) -> Result<Vec<Dataset>, String> {
    err(state.app.storage.list_datasets(source_id.as_deref()))
}

#[tauri::command]
fn get_dataset(state: State<'_, AppState>, dataset_id: String) -> Result<Option<Dataset>, String> {
    err(state.app.storage.dataset(&dataset_id))
}

#[tauri::command]
fn dataset_fields(
    state: State<'_, AppState>,
    dataset_id: String,
) -> Result<Vec<FieldSummary>, String> {
    err(state.app.storage.fields(&dataset_id))
}

#[tauri::command]
fn records_page(
    state: State<'_, AppState>,
    dataset_id: String,
    offset: i64,
    limit: i64,
    sort: Option<SortSpec>,
    filters: Option<Vec<FilterSpec>>,
) -> Result<RecordPage, String> {
    err(state.app.storage.records_page(
        &dataset_id,
        offset,
        limit,
        sort,
        &filters.unwrap_or_default(),
    ))
}

#[tauri::command]
fn get_record(
    state: State<'_, AppState>,
    record_id: String,
) -> Result<Option<RecordDetail>, String> {
    err(state.app.storage.record(&record_id))
}

#[tauri::command]
fn update_record_value(
    state: State<'_, AppState>,
    record_id: String,
    field_key: String,
    value: Option<String>,
    force: Option<bool>,
) -> Result<EditOutcome, String> {
    err(state.app.update_record_value(
        &record_id,
        &field_key,
        value,
        force.unwrap_or(false),
    ))
}

#[tauri::command]
fn add_record(
    state: State<'_, AppState>,
    dataset_id: String,
    values: BTreeMap<String, Option<String>>,
) -> Result<RecordDetail, String> {
    err(state.app.add_record(&dataset_id, &values))
}

#[tauri::command]
fn delete_record(state: State<'_, AppState>, record_id: String) -> Result<(), String> {
    err(state.app.delete_record(&record_id))
}

#[tauri::command]
fn search_records(
    state: State<'_, AppState>,
    query: String,
    options: SearchOptions,
) -> Result<SearchPage, String> {
    err(state.app.storage.search(&query, &options))
}

// ---------------------------------------------------------------------------
// Import / export
// ---------------------------------------------------------------------------

#[tauri::command]
fn analyze_files(
    state: State<'_, AppState>,
    paths: Vec<String>,
    options: Option<ImportOptions>,
) -> Result<Vec<FileAnalysis>, String> {
    Ok(state
        .app
        .analyze_paths(&paths, &options.unwrap_or_default()))
}

fn register_cancel(state: &AppState, job_id: &str) -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    state
        .cancels
        .lock()
        .unwrap()
        .insert(job_id.to_string(), flag.clone());
    flag
}

#[tauri::command]
async fn import_files(
    app_handle: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
    options: Option<ImportOptions>,
) -> Result<ImportReport, String> {
    let job_id = new_id();
    let flag = register_cancel(&state, &job_id);
    let nest = state.app.clone();
    let handle = app_handle.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut options = options.unwrap_or_default();
        let plan = nest.import_plan_items(&paths, &options)?;
        let _ = &mut options;
        let mut plan = plan;
        plan.job_id = Some(job_id.clone());
        let mut progress = TauriProgress {
            handle,
            flag,
        };
        nest.import_plan(&plan, &mut progress)
    })
    .await
    .map_err(|e| e.to_string())?;
    state.cancels.lock().unwrap().remove(&job_id);
    result.map_err(|e| e.to_string())
}

#[tauri::command]
async fn import_plan(
    app_handle: AppHandle,
    state: State<'_, AppState>,
    plan: ImportPlan,
) -> Result<ImportReport, String> {
    let job_id = plan.job_id.clone().unwrap_or_else(new_id);
    let flag = register_cancel(&state, &job_id);
    let nest = state.app.clone();
    let handle = app_handle.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut plan = plan;
        plan.job_id = Some(job_id.clone());
        let mut progress = TauriProgress { handle, flag };
        nest.import_plan(&plan, &mut progress)
    })
    .await
    .map_err(|e| e.to_string())?;
    state.cancels.lock().unwrap().remove(&job_id);
    result.map_err(|e| e.to_string())
}

#[tauri::command]
fn cancel_import(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
    if let Some(flag) = state.cancels.lock().unwrap().get(&job_id) {
        flag.store(true, Ordering::SeqCst);
    }
    Ok(())
}

#[tauri::command]
async fn export_data(
    state: State<'_, AppState>,
    request: ExportRequest,
) -> Result<ExportResult, String> {
    run_blocking(state.app.clone(), move |app| app.export(&request)).await
}

#[tauri::command]
fn check_source(state: State<'_, AppState>, source_id: String) -> Result<SourceCheck, String> {
    err(state.app.check_source(&source_id))
}

#[tauri::command]
async fn sync_source(
    app_handle: AppHandle,
    state: State<'_, AppState>,
    source_id: String,
) -> Result<ImportReport, String> {
    let job_id = new_id();
    let flag = register_cancel(&state, &job_id);
    let nest = state.app.clone();
    let handle = app_handle.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let source = nest
            .storage
            .source(&source_id)?
            .ok_or_else(|| datanest_core::DataNestError::NotFound(source_id.clone()))?;
        let mut sink = TauriProgress { handle, flag };
        nest.import_paths(
            &[source.original_path.clone()],
            &ImportOptions::default(),
            &mut sink,
        )
    })
    .await
    .map_err(|e| e.to_string())?;
    state.cancels.lock().unwrap().remove(&job_id);
    result.map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Source / folder management
// ---------------------------------------------------------------------------

#[tauri::command]
fn delete_source(state: State<'_, AppState>, source_id: String) -> Result<(), String> {
    err(state.app.storage.delete_source(&source_id))
}

#[tauri::command]
fn rename_source(
    state: State<'_, AppState>,
    source_id: String,
    name: String,
) -> Result<(), String> {
    err(state.app.storage.rename_source(&source_id, &name))
}

#[tauri::command]
fn set_source_favorite(
    state: State<'_, AppState>,
    source_id: String,
    favorite: bool,
) -> Result<(), String> {
    err(state.app.storage.set_source_favorite(&source_id, favorite))
}

#[tauri::command]
fn list_folders(state: State<'_, AppState>) -> Result<Vec<Folder>, String> {
    err(state.app.storage.list_folders())
}

#[tauri::command]
fn create_folder(
    state: State<'_, AppState>,
    name: String,
    parent_id: Option<String>,
) -> Result<Folder, String> {
    err(state.app.storage.create_folder(&name, parent_id.as_deref()))
}

#[tauri::command]
fn delete_folder(state: State<'_, AppState>, folder_id: String) -> Result<(), String> {
    err(state.app.storage.delete_folder(&folder_id))
}

#[tauri::command]
fn move_source_to_folder(
    state: State<'_, AppState>,
    source_id: String,
    folder_id: Option<String>,
) -> Result<(), String> {
    err(state
        .app
        .storage
        .move_source_to_folder(&source_id, folder_id.as_deref()))
}

#[tauri::command]
fn set_field_hidden(
    state: State<'_, AppState>,
    field_id: String,
    hidden: bool,
) -> Result<(), String> {
    err(state.app.storage.set_field_hidden(&field_id, hidden))
}

#[tauri::command]
fn reorder_fields(
    state: State<'_, AppState>,
    dataset_id: String,
    ordered_keys: Vec<String>,
) -> Result<(), String> {
    err(state.app.storage.reorder_fields(&dataset_id, &ordered_keys))
}

// ---------------------------------------------------------------------------
// Backup / settings / history / filters
// ---------------------------------------------------------------------------

#[tauri::command]
fn create_backup(
    state: State<'_, AppState>,
    kind: Option<String>,
    label: Option<String>,
) -> Result<BackupInfo, String> {
    err(state.app.storage.create_backup(
        &kind.unwrap_or_else(|| "manual".into()),
        &label.unwrap_or_else(|| "Manual backup".into()),
    ))
}

#[tauri::command]
fn list_backups(state: State<'_, AppState>) -> Result<Vec<BackupInfo>, String> {
    err(state.app.storage.list_backups())
}

#[tauri::command]
fn verify_backup(state: State<'_, AppState>, backup_id: String) -> Result<bool, String> {
    err(state.app.storage.verify_backup(&backup_id))
}

#[tauri::command]
fn restore_backup(state: State<'_, AppState>, backup_id: String) -> Result<(), String> {
    err(state.app.storage.restore_backup(&backup_id))
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Result<SettingsMap, String> {
    err(state.app.storage.settings())
}

#[tauri::command]
fn set_settings(state: State<'_, AppState>, values: SettingsMap) -> Result<(), String> {
    err(state.app.storage.set_settings(&values))
}

#[tauri::command]
fn list_saved_filters(state: State<'_, AppState>) -> Result<Vec<SavedFilter>, String> {
    err(state.app.storage.list_saved_filters())
}

#[tauri::command]
fn save_saved_filter(
    state: State<'_, AppState>,
    name: String,
    query: String,
    options_json: String,
) -> Result<SavedFilter, String> {
    err(state.app.storage.save_filter(&name, &query, &options_json))
}

#[tauri::command]
fn delete_saved_filter(state: State<'_, AppState>, filter_id: String) -> Result<(), String> {
    err(state.app.storage.delete_saved_filter(&filter_id))
}

#[tauri::command]
fn operation_history(
    state: State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<OperationEntry>, String> {
    err(state.app.storage.history(limit.unwrap_or(100).clamp(1, 500)))
}

#[tauri::command]
fn format_capabilities() -> Vec<datanest_core::format::FormatCapabilities> {
    [
        DataFormat::Xlsx,
        DataFormat::Xls,
        DataFormat::Xlsm,
        DataFormat::Ods,
        DataFormat::Csv,
        DataFormat::Tsv,
        DataFormat::Txt,
        DataFormat::Json,
        DataFormat::Jsonl,
        DataFormat::Ndjson,
        DataFormat::Xml,
        DataFormat::Vcf,
        DataFormat::Html,
        DataFormat::Sqlite,
        DataFormat::Parquet,
    ]
    .iter()
    .map(|f| f.capabilities())
    .collect()
}

#[tauri::command]
fn database_path(state: State<'_, AppState>) -> String {
    state.app.storage.db_path().to_string_lossy().to_string()
}

// ---------------------------------------------------------------------------
// Independent windows
// ---------------------------------------------------------------------------

fn focus_or_create(
    app: &AppHandle,
    label: &str,
    title: &str,
    url: &str,
    width: f64,
    height: f64,
) -> Result<String, String> {
    if let Some(win) = app.get_webview_window(label) {
        let _ = win.set_focus();
        let _ = win.unminimize();
        return Ok(label.to_string());
    }
    WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
        .title(title)
        .inner_size(width, height)
        .min_inner_size(700.0, 460.0)
        .resizable(true)
        .center()
        .build()
        .map_err(|e| e.to_string())?;
    Ok(label.to_string())
}

#[tauri::command]
fn open_dataset_window(
    app: AppHandle,
    state: State<'_, AppState>,
    dataset_id: String,
) -> Result<String, String> {
    let dataset = state
        .app
        .storage
        .dataset(&dataset_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "dataset not found".to_string())?;
    let label = format!("dataset-{}", dataset.id.replace('/', "-"));
    let title = format!("{} — {}", dataset.source_name, dataset.name);
    let url = format!("index.html?window=dataset&datasetId={}", dataset.id);
    focus_or_create(&app, &label, &title, &url, 1220.0, 780.0)
}

#[tauri::command]
fn open_record_window(
    app: AppHandle,
    state: State<'_, AppState>,
    record_id: String,
) -> Result<String, String> {
    let detail = state
        .app
        .storage
        .record(&record_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "record not found".to_string())?;
    let label = format!("record-{}", detail.id.replace('/', "-"));
    let url = format!("index.html?window=record&recordId={}", detail.id);
    focus_or_create(&app, &label, &detail.title, &url, 920.0, 680.0)
}

#[tauri::command]
fn open_settings_window(app: AppHandle) -> Result<String, String> {
    focus_or_create(
        &app,
        "settings",
        "DataNest Settings",
        "index.html?window=settings",
        920.0,
        700.0,
    )
}

#[tauri::command]
fn open_import_window(app: AppHandle) -> Result<String, String> {
    focus_or_create(
        &app,
        "import",
        "DataNest — Import",
        "index.html?window=import",
        1040.0, 760.0,
    )
}

#[tauri::command]
fn reveal_source(state: State<'_, AppState>, source_id: String) -> Result<(), String> {
    let source = state
        .app
        .storage
        .source(&source_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "source not found".to_string())?;
    let path = PathBuf::from(&source.original_path);
    let target = path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| path.clone());
    tauri_plugin_opener::open_path(target.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db_path = dir.join("datanest.db");
            let nest = DataNestApp::open(&db_path).map_err(|e| -> Box<dyn std::error::Error> {
                Box::new(std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))
            })?;
            app.manage(AppState {
                app: nest,
                cancels: Mutex::new(HashMap::new()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_dashboard_stats,
            list_sources,
            list_datasets,
            get_dataset,
            dataset_fields,
            records_page,
            get_record,
            update_record_value,
            add_record,
            delete_record,
            search_records,
            analyze_files,
            import_files,
            import_plan,
            cancel_import,
            export_data,
            check_source,
            sync_source,
            delete_source,
            rename_source,
            set_source_favorite,
            list_folders,
            create_folder,
            delete_folder,
            move_source_to_folder,
            set_field_hidden,
            reorder_fields,
            create_backup,
            list_backups,
            verify_backup,
            restore_backup,
            get_settings,
            set_settings,
            list_saved_filters,
            save_saved_filter,
            delete_saved_filter,
            operation_history,
            format_capabilities,
            database_path,
            open_dataset_window,
            open_record_window,
            open_settings_window,
            open_import_window,
            reveal_source,
        ])
        .run(tauri::generate_context!())
        .expect("error while running DataNest");
}
