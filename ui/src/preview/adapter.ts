import type { DataNestApi, ImportHandlers } from "../lib/api";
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
  ImportReport,
  LibraryFilter,
  OperationEntry,
  RecordDetail,
  RecordPage,
  SavedFilter,
  SearchOptions,
  SearchPage,
  SettingsMap,
  Source,
} from "../lib/types";
import { defaultImportOptions } from "../lib/types";

/**
 * Browser-preview adapter.
 *
 * This exists only so the UI can be exercised outside the Tauri shell
 * (vite dev server). The shipped desktop app always selects TauriApi
 * because `__TAURI_INTERNALS__` is present there; this adapter is never
 * used on Windows. Its dataset is clearly-generated preview content.
 */
export class PreviewApi implements DataNestApi {
  readonly isTauri = false;

  private sources: Source[] = [];
  private datasets: Dataset[] = [];
  private fieldsByDataset = new Map<string, FieldSummary[]>();
  private rowsByDataset = new Map<string, RecordDetail[]>();
  private settings: SettingsMap = {};
  private folders: Folder[] = [];
  private savedFilters: SavedFilter[] = [];
  private backups: BackupInfo[] = [];
  private cancelled = false;

  constructor() {
    this.seed();
  }

  private seed() {
    const now = new Date().toISOString();
    const peopleFields: FieldSummary[] = [
      ["name", "الاسم"],
      ["phone", "الهاتف"],
      ["email", "البريد الإلكتروني"],
      ["city", "المدينة"],
      ["company", "الشركة"],
    ].map(([key, label], i) => ({
      id: `f-${key}`,
      datasetId: "ds-people",
      key,
      label,
      ordinal: i,
      valueType: key === "phone" ? "text" : "text",
      hidden: false,
      nullCount: 0,
    }));
    const first = ["أحمد", "سارة", "محمد", "فاطمة", "خالد", "نورة", "عمر", "ليلى", "يوسف", "هند"];
    const last = ["العتيبي", "القحطاني", "الشمري", "الغامدي", "الحربي", "الدوسري"];
    const cities = ["الرياض", "جدة", "الدمام", "مكة", "المدينة"];
    const companies = ["شركة الأفق", "مؤسسة النور", "آفاق للتجارة", "بيت الخبرة"];
    const rows: RecordDetail[] = [];
    let seed = 42;
    const rand = () => {
      seed = (seed * 1103515245 + 12345) % 2147483648;
      return seed / 2147483648;
    };
    for (let i = 0; i < 120; i++) {
      const name = `${first[Math.floor(rand() * first.length)]} ${last[Math.floor(rand() * last.length)]}`;
      const phone = `05${String(10000000 + Math.floor(rand() * 89999999))}`;
      const values = [
        { key: "name", label: "الاسم", text: name },
        { key: "phone", label: "الهاتف", text: phone },
        {
          key: "email",
          label: "البريد الإلكتروني",
          text: `${name.replace(/\s/g, ".")}@example.com`.replace(/[^\x00-\x7F]/g, "user"),
        },
        { key: "city", label: "المدينة", text: cities[Math.floor(rand() * cities.length)] },
        { key: "company", label: "الشركة", text: companies[Math.floor(rand() * companies.length)] },
      ];
      rows.push({
        id: `rec-${i}`,
        datasetId: "ds-people",
        datasetName: "People",
        collectionName: "customers",
        sourceId: "src-1",
        sourceName: "customers.xlsx",
        sourcePath: "C:\\Data\\customers.xlsx",
        format: "xlsx",
        canWrite: false,
        sourceRow: i + 1,
        ordinal: i,
        dirty: false,
        title: name,
        values: values.map((v, vi) => ({
          fieldId: `f-${v.key}`,
          key: v.key,
          label: v.label,
          ordinal: vi,
          text: v.text,
          valueType: "text" as const,
        })),
      });
    }
    this.fieldsByDataset.set("ds-people", peopleFields);
    this.rowsByDataset.set("ds-people", rows);
    this.sources = [
      {
        id: "src-1",
        displayName: "customers.xlsx",
        originalPath: "C:\\Data\\customers.xlsx",
        format: "xlsx",
        sizeBytes: 184320,
        modifiedAt: now,
        contentHash: "preview",
        encoding: null,
        delimiter: null,
        status: "ready",
        canWrite: false,
        readOnlyReason: "Preview source",
        favorite: false,
        folderId: null,
        createdAt: now,
        updatedAt: now,
        lastSyncedAt: now,
        datasetCount: 1,
        recordCount: 120,
        missingFile: false,
      },
    ];
    this.datasets = [
      {
        id: "ds-people",
        collectionId: "col-1",
        sourceId: "src-1",
        sourceName: "customers.xlsx",
        collectionName: "customers",
        name: "People",
        kind: "worksheet",
        ordinal: 0,
        rowCount: 120,
        fieldCount: 5,
        createdAt: now,
        updatedAt: now,
        format: "xlsx",
        canWrite: false,
        selector: "People",
        importMeta: null,
      },
    ];
    try {
      const raw = localStorage.getItem("datanest-preview-settings");
      if (raw) this.settings = JSON.parse(raw) as SettingsMap;
    } catch {
      /* ignore */
    }
  }

  async getDashboardStats(): Promise<DashboardStats> {
    return {
      sourceCount: this.sources.length,
      datasetCount: this.datasets.length,
      recordCount: this.datasets.reduce((a, d) => a + d.rowCount, 0),
      fieldCount: this.datasets.reduce((a, d) => a + d.fieldCount, 0),
      databaseBytes: 245760,
      dirtyRecords: 0,
      missingSources: 0,
      lastImportAt: new Date().toISOString(),
      formats: [{ format: "xlsx", count: 1, recordCount: 120 }],
    };
  }
  async listSources(filter: LibraryFilter): Promise<Source[]> {
    let out = this.sources;
    if (filter.favoriteOnly) out = out.filter((s) => s.favorite);
    if (filter.text) {
      const t = filter.text.toLowerCase();
      out = out.filter((s) => s.displayName.toLowerCase().includes(t));
    }
    return out;
  }
  async listDatasets(sourceId?: string): Promise<Dataset[]> {
    return this.datasets.filter((d) => !sourceId || d.sourceId === sourceId);
  }
  async getDataset(datasetId: string) {
    return this.datasets.find((d) => d.id === datasetId) ?? null;
  }
  async datasetFields(datasetId: string): Promise<FieldSummary[]> {
    return this.fieldsByDataset.get(datasetId) ?? [];
  }
  async recordsPage(
    datasetId: string,
    offset: number,
    limit: number,
    sort?: { key: string; descending: boolean } | null,
  ): Promise<RecordPage> {
    const all = [...(this.rowsByDataset.get(datasetId) ?? [])];
    if (sort) {
      all.sort((a, b) => {
        const av = a.values.find((v) => v.key === sort.key)?.text ?? "";
        const bv = b.values.find((v) => v.key === sort.key)?.text ?? "";
        const cmp = av.localeCompare(bv);
        return sort.descending ? -cmp : cmp;
      });
    }
    const slice = all.slice(offset, offset + limit);
    return {
      datasetId,
      fields: this.fieldsByDataset.get(datasetId) ?? [],
      rows: slice.map((r) => ({
        id: r.id,
        ordinal: r.ordinal,
        sourceRow: r.sourceRow,
        dirty: r.dirty,
        values: Object.fromEntries(r.values.map((v) => [v.key, v.text])),
      })),
      total: all.length,
      offset,
      limit,
      sort: sort ?? null,
      filters: [],
    };
  }
  async getRecord(recordId: string): Promise<RecordDetail | null> {
    for (const rows of this.rowsByDataset.values()) {
      const found = rows.find((r) => r.id === recordId);
      if (found) return structuredClone(found);
    }
    return null;
  }
  async updateRecordValue(
    recordId: string,
    fieldKey: string,
    value: string | null,
  ): Promise<EditOutcome> {
    const detail = await this.getRecord(recordId);
    if (!detail) throw new Error("record not found (preview)");
    const v = detail.values.find((x) => x.key === fieldKey);
    if (v) v.text = value;
    detail.dirty = true;
    const rows = this.rowsByDataset.get(detail.datasetId);
    if (rows) {
      const idx = rows.findIndex((r) => r.id === recordId);
      if (idx >= 0) rows[idx] = detail;
    }
    return { detail, writtenToSource: false, backupPath: null, warnings: ["معاينة المتصفح: يُحفظ محلياً فقط"] };
  }
  async addRecord(datasetId: string, values: Record<string, string | null>): Promise<RecordDetail> {
    const fields = this.fieldsByDataset.get(datasetId) ?? [];
    const detail: RecordDetail = {
      id: `rec-new-${Date.now()}`,
      datasetId,
      datasetName: "People",
      collectionName: "customers",
      sourceId: "src-1",
      sourceName: "customers.xlsx",
      sourcePath: "C:\\Data\\customers.xlsx",
      format: "xlsx",
      canWrite: false,
      sourceRow: null,
      ordinal: (this.rowsByDataset.get(datasetId)?.length ?? 0),
      dirty: true,
      title: Object.values(values).find(Boolean) ?? "جديد",
      values: fields.map((f) => ({
        fieldId: f.id,
        key: f.key,
        label: f.label,
        ordinal: f.ordinal,
        text: values[f.key] ?? null,
        valueType: f.valueType,
      })),
    };
    this.rowsByDataset.get(datasetId)?.push(detail);
    return detail;
  }
  async deleteRecord(recordId: string): Promise<void> {
    for (const rows of this.rowsByDataset.values()) {
      const idx = rows.findIndex((r) => r.id === recordId);
      if (idx >= 0) rows.splice(idx, 1);
    }
  }
  async search(query: string, options: SearchOptions): Promise<SearchPage> {
    const started = performance.now();
    const needle = query.trim().toLowerCase();
    const all = [...this.rowsByDataset.values()].flat();
    const hits = all
      .filter((r) =>
        r.values.some((v) => (v.text ?? "").toLowerCase().includes(needle)),
      )
      .slice(options.offset, options.offset + options.limit)
      .map((r) => ({
        recordId: r.id,
        datasetId: r.datasetId,
        datasetName: r.datasetName,
        collectionName: r.collectionName,
        sourceId: r.sourceId,
        sourceName: r.sourceName,
        sourcePath: r.sourcePath,
        format: r.format,
        title: r.title,
        snippet: r.values
          .filter((v) => (v.text ?? "").toLowerCase().includes(needle))
          .map((v) => `${v.label}: ${v.text}`)
          .join(" • "),
        matchedFields: r.values
          .filter((v) => (v.text ?? "").toLowerCase().includes(needle))
          .map((v) => v.key),
        score: 1,
        ordinal: r.ordinal,
        sourceRow: r.sourceRow,
        values: Object.fromEntries(r.values.map((v) => [v.key, v.text])),
        canWrite: r.canWrite,
      }));
    return {
      hits,
      total: all.filter((r) => r.values.some((v) => (v.text ?? "").toLowerCase().includes(needle))).length,
      tookMs: Math.max(1, Math.round(performance.now() - started)),
      query,
      mode: options.mode,
    };
  }
  async analyzeFiles(paths: string[], _options: ImportOptions): Promise<FileAnalysis[]> {
    return paths.map((path) => ({
      path,
      fileName: path.split(/[\\/]/).pop() ?? path,
      format: "csv" as const,
      sizeBytes: 1024,
      encoding: "utf-8",
      delimiter: ",",
      headerDetected: true,
      sheets: [
        {
          name: "Sheet1",
          selector: "Sheet1",
          rows: 3,
          columns: 2,
          hasHeaders: true,
          sampleRows: [["name", "phone"], ["Preview", "0500000000"]],
        },
      ],
      jsonPaths: [],
      xmlRecordNodes: [],
      sampleRows: [["name", "phone"], ["Preview", "0500000000"]],
      totalRows: 3,
      totalColumns: 2,
      warnings: ["معاينة المتصفح: الاستيراد الحقيقي يعمل داخل تطبيق Windows"],
      canImport: true,
      error: null,
    }));
  }
  async importFiles(
    _paths: string[],
    _options: ImportOptions,
    handlers?: ImportHandlers,
  ): Promise<ImportReport> {
    return this.importPlan(
      { items: [], options: defaultImportOptions(), jobId: handlers?.jobId ?? null },
      handlers,
    );
  }
  async importPlan(_plan: ImportPlan, handlers?: ImportHandlers): Promise<ImportReport> {
    this.cancelled = false;
    handlers?.onProgress?.({
      jobId: handlers.jobId ?? "preview",
      phase: "importing",
      fileName: "preview",
      filesDone: 0,
      filesTotal: 1,
      records: 0,
      datasets: 0,
      message: "معاينة...",
      cancelled: false,
    });
    await new Promise((r) => setTimeout(r, 300));
    return {
      jobId: handlers?.jobId ?? "preview",
      datasets: [],
      totalRecords: 0,
      skippedRecords: 0,
      warnings: ["وضع معاينة المتصفح: لم يتم استيراد أي ملف فعلياً"],
      errors: [],
      durationMs: 300,
      cancelled: this.cancelled,
    };
  }
  async cancelImport(): Promise<void> {
    this.cancelled = true;
  }
  async exportData(request: ExportRequest): Promise<ExportResult> {
    return {
      paths: [request.options.destination || "preview-export"],
      rows: request.recordIds.length || 120,
      bytes: 2048,
      durationMs: 12,
      warnings: ["وضع معاينة المتصفح: لم يُكتب أي ملف"],
    };
  }
  async checkSource(): Promise<import("../lib/types").SourceCheck> {
    return {
      exists: true,
      writable: false,
      canWriteBack: false,
      reason: "معاينة",
      currentHash: null,
      storedHash: null,
      changedExternally: false,
      modifiedAt: null,
      sizeBytes: 0,
    };
  }
  async syncSource(_sourceId: string, handlers?: ImportHandlers): Promise<ImportReport> {
    return this.importFiles([], defaultImportOptions(), handlers);
  }
  async deleteSource(sourceId: string): Promise<void> {
    this.sources = this.sources.filter((s) => s.id !== sourceId);
    this.datasets = this.datasets.filter((d) => d.sourceId !== sourceId);
  }
  async renameSource(sourceId: string, name: string): Promise<void> {
    const s = this.sources.find((x) => x.id === sourceId);
    if (s) s.displayName = name;
  }
  async setSourceFavorite(sourceId: string, favorite: boolean): Promise<void> {
    const s = this.sources.find((x) => x.id === sourceId);
    if (s) s.favorite = favorite;
  }
  async listFolders(): Promise<Folder[]> {
    return this.folders;
  }
  async createFolder(name: string, parentId?: string | null): Promise<Folder> {
    const folder = { id: `folder-${Date.now()}`, name, parentId: parentId ?? null, createdAt: new Date().toISOString() };
    this.folders.push(folder);
    return folder;
  }
  async deleteFolder(folderId: string): Promise<void> {
    this.folders = this.folders.filter((f) => f.id !== folderId);
  }
  async moveSourceToFolder(sourceId: string, folderId: string | null): Promise<void> {
    const s = this.sources.find((x) => x.id === sourceId);
    if (s) s.folderId = folderId;
  }
  async setFieldHidden(fieldId: string, hidden: boolean): Promise<void> {
    for (const fields of this.fieldsByDataset.values()) {
      const f = fields.find((x) => x.id === fieldId);
      if (f) f.hidden = hidden;
    }
  }
  async reorderFields(datasetId: string, orderedKeys: string[]): Promise<void> {
    const fields = this.fieldsByDataset.get(datasetId);
    if (!fields) return;
    fields.sort((a, b) => orderedKeys.indexOf(a.key) - orderedKeys.indexOf(b.key));
    fields.forEach((f, i) => (f.ordinal = i));
  }
  async createBackup(kind = "manual", label = "معاينة"): Promise<BackupInfo> {
    const info: BackupInfo = {
      id: `bak-${Date.now()}`,
      kind,
      label,
      path: "preview-backup.db",
      createdAt: new Date().toISOString(),
      sizeBytes: 245760,
      verified: false,
      schemaVersion: 2,
    };
    this.backups.unshift(info);
    return info;
  }
  async listBackups(): Promise<BackupInfo[]> {
    return this.backups;
  }
  async verifyBackup(backupId: string): Promise<boolean> {
    const b = this.backups.find((x) => x.id === backupId);
    if (b) b.verified = true;
    return true;
  }
  async restoreBackup(): Promise<void> {}
  async getSettings(): Promise<SettingsMap> {
    return { ...this.settings };
  }
  async setSettings(values: SettingsMap): Promise<void> {
    Object.assign(this.settings, values);
    try {
      localStorage.setItem("datanest-preview-settings", JSON.stringify(this.settings));
    } catch {
      /* ignore */
    }
  }
  async listSavedFilters(): Promise<SavedFilter[]> {
    return this.savedFilters;
  }
  async saveSavedFilter(name: string, query: string, optionsJson: string): Promise<SavedFilter> {
    const f = { id: `sf-${Date.now()}`, name, query, optionsJson, createdAt: new Date().toISOString() };
    this.savedFilters.unshift(f);
    return f;
  }
  async deleteSavedFilter(filterId: string): Promise<void> {
    this.savedFilters = this.savedFilters.filter((f) => f.id !== filterId);
  }
  async operationHistory(): Promise<OperationEntry[]> {
    return [];
  }
  async formatCapabilities(): Promise<FormatCapabilities[]> {
    const mk = (format: FormatCapabilities["format"], wb: FormatCapabilities["writeBack"]): FormatCapabilities => ({
      format,
      read: "supported",
      writeBack: wb,
      export: "supported",
      notes: "",
    });
    return [
      mk("xlsx", { kind: "export_only", reason: "للقراءة والتصدير" }),
      mk("csv", { kind: "write_back" }),
      mk("json", { kind: "write_back" }),
      mk("vcf", { kind: "write_back" }),
      mk("sqlite", { kind: "read_only", reason: "للقراءة فقط" }),
      mk("parquet", { kind: "read_only", reason: "غير مدعوم في هذه النسخة" }),
    ];
  }
  async databasePath(): Promise<string> {
    return "preview://datanest.db";
  }
  async openDatasetWindow(): Promise<string> {
    return "preview-dataset";
  }
  async openRecordWindow(): Promise<string> {
    return "preview-record";
  }
  async openSettingsWindow(): Promise<string> {
    return "preview-settings";
  }
  async openImportWindow(): Promise<string> {
    return "preview-import";
  }
  async revealSource(): Promise<void> {}
  async pickFiles(): Promise<string[]> {
    return [];
  }
  async pickSavePath(defaultName: string): Promise<string | null> {
    return defaultName;
  }
}
