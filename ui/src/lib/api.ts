import type {
  BackupInfo,
  DashboardStats,
  Dataset,
  EditOutcome,
  ExportRequest,
  ExportResult,
  FieldSummary,
  FileAnalysis,
  Folder,
  FormatCapabilities,
  ImportOptions,
  ImportPlan,
  ImportProgress,
  ImportReport,
  LibraryFilter,
  OperationEntry,
  RecordDetail,
  RecordPage,
  SavedFilter,
  SearchOptions,
  SearchPage,
  SettingsMap,
  SortSpec,
  FilterSpec,
  Source,
  SourceCheck,
} from "./types";

export interface ImportHandlers {
  onProgress?: (p: ImportProgress) => void;
  jobId?: string;
}

export interface DataNestApi {
  readonly isTauri: boolean;
  getDashboardStats(): Promise<DashboardStats>;
  listSources(filter: LibraryFilter): Promise<Source[]>;
  listDatasets(sourceId?: string): Promise<Dataset[]>;
  getDataset(datasetId: string): Promise<Dataset | null>;
  datasetFields(datasetId: string): Promise<FieldSummary[]>;
  recordsPage(
    datasetId: string,
    offset: number,
    limit: number,
    sort?: SortSpec | null,
    filters?: FilterSpec[],
  ): Promise<RecordPage>;
  getRecord(recordId: string): Promise<RecordDetail | null>;
  updateRecordValue(
    recordId: string,
    fieldKey: string,
    value: string | null,
    force?: boolean,
  ): Promise<EditOutcome>;
  addRecord(
    datasetId: string,
    values: Record<string, string | null>,
  ): Promise<RecordDetail>;
  deleteRecord(recordId: string): Promise<void>;
  search(query: string, options: SearchOptions): Promise<SearchPage>;
  analyzeFiles(paths: string[], options: ImportOptions): Promise<FileAnalysis[]>;
  importFiles(
    paths: string[],
    options: ImportOptions,
    handlers?: ImportHandlers,
  ): Promise<ImportReport>;
  importPlan(plan: ImportPlan, handlers?: ImportHandlers): Promise<ImportReport>;
  cancelImport(jobId: string): Promise<void>;
  exportData(request: ExportRequest): Promise<ExportResult>;
  checkSource(sourceId: string): Promise<SourceCheck>;
  syncSource(sourceId: string, handlers?: ImportHandlers): Promise<ImportReport>;
  deleteSource(sourceId: string): Promise<void>;
  renameSource(sourceId: string, name: string): Promise<void>;
  setSourceFavorite(sourceId: string, favorite: boolean): Promise<void>;
  listFolders(): Promise<Folder[]>;
  createFolder(name: string, parentId?: string | null): Promise<Folder>;
  deleteFolder(folderId: string): Promise<void>;
  moveSourceToFolder(sourceId: string, folderId: string | null): Promise<void>;
  setFieldHidden(fieldId: string, hidden: boolean): Promise<void>;
  reorderFields(datasetId: string, orderedKeys: string[]): Promise<void>;
  createBackup(kind?: string, label?: string): Promise<BackupInfo>;
  listBackups(): Promise<BackupInfo[]>;
  verifyBackup(backupId: string): Promise<boolean>;
  restoreBackup(backupId: string): Promise<void>;
  getSettings(): Promise<SettingsMap>;
  setSettings(values: SettingsMap): Promise<void>;
  listSavedFilters(): Promise<SavedFilter[]>;
  saveSavedFilter(
    name: string,
    query: string,
    optionsJson: string,
  ): Promise<SavedFilter>;
  deleteSavedFilter(filterId: string): Promise<void>;
  operationHistory(limit?: number): Promise<OperationEntry[]>;
  formatCapabilities(): Promise<FormatCapabilities[]>;
  databasePath(): Promise<string>;
  openDatasetWindow(datasetId: string): Promise<string>;
  openRecordWindow(recordId: string): Promise<string>;
  openSettingsWindow(): Promise<string>;
  openImportWindow(): Promise<string>;
  revealSource(sourceId: string): Promise<void>;
  pickFiles(): Promise<string[]>;
  pickSavePath(defaultName: string, extension: string): Promise<string | null>;
}

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

class TauriApi implements DataNestApi {
  readonly isTauri = true;

  private async invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>(cmd, args);
  }

  private async listenProgress(
    handlers?: ImportHandlers,
  ): Promise<() => void> {
    if (!handlers?.onProgress) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    const unlisten = await listen<ImportProgress>("import-progress", (e) => {
      handlers.onProgress?.(e.payload);
    });
    return unlisten;
  }

  getDashboardStats() {
    return this.invoke<DashboardStats>("get_dashboard_stats");
  }
  listSources(filter: LibraryFilter) {
    return this.invoke<Source[]>("list_sources", { filter });
  }
  listDatasets(sourceId?: string) {
    return this.invoke<Dataset[]>("list_datasets", { sourceId: sourceId ?? null });
  }
  getDataset(datasetId: string) {
    return this.invoke<Dataset | null>("get_dataset", { datasetId });
  }
  datasetFields(datasetId: string) {
    return this.invoke<FieldSummary[]>("dataset_fields", { datasetId });
  }
  recordsPage(
    datasetId: string,
    offset: number,
    limit: number,
    sort?: SortSpec | null,
    filters?: FilterSpec[],
  ) {
    return this.invoke<RecordPage>("records_page", {
      datasetId,
      offset,
      limit,
      sort: sort ?? null,
      filters: filters ?? [],
    });
  }
  getRecord(recordId: string) {
    return this.invoke<RecordDetail | null>("get_record", { recordId });
  }
  updateRecordValue(recordId: string, fieldKey: string, value: string | null, force?: boolean) {
    return this.invoke<EditOutcome>("update_record_value", {
      recordId,
      fieldKey,
      value,
      force: force ?? false,
    });
  }
  addRecord(datasetId: string, values: Record<string, string | null>) {
    return this.invoke<RecordDetail>("add_record", { datasetId, values });
  }
  deleteRecord(recordId: string) {
    return this.invoke<void>("delete_record", { recordId });
  }
  search(query: string, options: SearchOptions) {
    return this.invoke<SearchPage>("search_records", { query, options });
  }
  analyzeFiles(paths: string[], options: ImportOptions) {
    return this.invoke<FileAnalysis[]>("analyze_files", { paths, options });
  }
  async importFiles(paths: string[], options: ImportOptions, handlers?: ImportHandlers) {
    const unlisten = await this.listenProgress(handlers);
    try {
      return await this.invoke<ImportReport>("import_files", {
        paths,
        options,
      });
    } finally {
      unlisten();
    }
  }
  async importPlan(plan: ImportPlan, handlers?: ImportHandlers) {
    const unlisten = await this.listenProgress(handlers);
    try {
      return await this.invoke<ImportReport>("import_plan", { plan });
    } finally {
      unlisten();
    }
  }
  cancelImport(jobId: string) {
    return this.invoke<void>("cancel_import", { jobId });
  }
  exportData(request: ExportRequest) {
    return this.invoke<ExportResult>("export_data", { request });
  }
  checkSource(sourceId: string) {
    return this.invoke<SourceCheck>("check_source", { sourceId });
  }
  async syncSource(sourceId: string, handlers?: ImportHandlers) {
    const unlisten = await this.listenProgress(handlers);
    try {
      return await this.invoke<ImportReport>("sync_source", { sourceId });
    } finally {
      unlisten();
    }
  }
  deleteSource(sourceId: string) {
    return this.invoke<void>("delete_source", { sourceId });
  }
  renameSource(sourceId: string, name: string) {
    return this.invoke<void>("rename_source", { sourceId, name });
  }
  setSourceFavorite(sourceId: string, favorite: boolean) {
    return this.invoke<void>("set_source_favorite", { sourceId, favorite });
  }
  listFolders() {
    return this.invoke<Folder[]>("list_folders");
  }
  createFolder(name: string, parentId?: string | null) {
    return this.invoke<Folder>("create_folder", { name, parentId: parentId ?? null });
  }
  deleteFolder(folderId: string) {
    return this.invoke<void>("delete_folder", { folderId });
  }
  moveSourceToFolder(sourceId: string, folderId: string | null) {
    return this.invoke<void>("move_source_to_folder", { sourceId, folderId });
  }
  setFieldHidden(fieldId: string, hidden: boolean) {
    return this.invoke<void>("set_field_hidden", { fieldId, hidden });
  }
  reorderFields(datasetId: string, orderedKeys: string[]) {
    return this.invoke<void>("reorder_fields", { datasetId, orderedKeys });
  }
  createBackup(kind?: string, label?: string) {
    return this.invoke<BackupInfo>("create_backup", {
      kind: kind ?? null,
      label: label ?? null,
    });
  }
  listBackups() {
    return this.invoke<BackupInfo[]>("list_backups");
  }
  verifyBackup(backupId: string) {
    return this.invoke<boolean>("verify_backup", { backupId });
  }
  restoreBackup(backupId: string) {
    return this.invoke<void>("restore_backup", { backupId });
  }
  getSettings() {
    return this.invoke<SettingsMap>("get_settings");
  }
  setSettings(values: SettingsMap) {
    return this.invoke<void>("set_settings", { values });
  }
  listSavedFilters() {
    return this.invoke<SavedFilter[]>("list_saved_filters");
  }
  saveSavedFilter(name: string, query: string, optionsJson: string) {
    return this.invoke<SavedFilter>("save_saved_filter", {
      name,
      query,
      optionsJson,
    });
  }
  deleteSavedFilter(filterId: string) {
    return this.invoke<void>("delete_saved_filter", { filterId });
  }
  operationHistory(limit?: number) {
    return this.invoke<OperationEntry[]>("operation_history", { limit: limit ?? null });
  }
  formatCapabilities() {
    return this.invoke<FormatCapabilities[]>("format_capabilities");
  }
  databasePath() {
    return this.invoke<string>("database_path");
  }
  openDatasetWindow(datasetId: string) {
    return this.invoke<string>("open_dataset_window", { datasetId });
  }
  openRecordWindow(recordId: string) {
    return this.invoke<string>("open_record_window", { recordId });
  }
  openSettingsWindow() {
    return this.invoke<string>("open_settings_window");
  }
  openImportWindow() {
    return this.invoke<string>("open_import_window");
  }
  revealSource(sourceId: string) {
    return this.invoke<void>("reveal_source", { sourceId });
  }
  async pickFiles(): Promise<string[]> {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const selected = await open({
      multiple: true,
      directory: false,
      filters: [
        {
          name: "Data files",
          extensions: [
            "xlsx", "xls", "xlsm", "ods", "csv", "tsv", "txt", "json",
            "jsonl", "ndjson", "xml", "vcf", "html", "htm", "sqlite", "db",
          ],
        },
      ],
    });
    if (!selected) return [];
    return Array.isArray(selected) ? selected : [selected];
  }
  async pickSavePath(defaultName: string, extension: string): Promise<string | null> {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const selected = await save({
      defaultPath: defaultName,
      filters: [{ name: extension.toUpperCase(), extensions: [extension] }],
    });
    return selected ?? null;
  }
}

let cached: DataNestApi | null = null;

export async function getApi(): Promise<DataNestApi> {
  if (cached) return cached;
  if (isTauriRuntime()) {
    cached = new TauriApi();
  } else {
    const { PreviewApi } = await import("../preview/adapter");
    cached = new PreviewApi();
  }
  return cached;
}

// Synchronous accessor used after App boots (components call getApi()).
let syncApi: DataNestApi | null = null;
export function setSyncApi(api: DataNestApi) {
  syncApi = api;
  cached = api;
}
export function useApiSync(): DataNestApi {
  if (!syncApi) throw new Error("API not synchronised yet");
  return syncApi;
}
