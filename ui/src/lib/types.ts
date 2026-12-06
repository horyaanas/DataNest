// Mirrors of the Rust serde models (camelCase) exposed over Tauri IPC.

export type DataFormat =
  | "xlsx" | "xls" | "xlsm" | "ods" | "csv" | "tsv" | "txt"
  | "json" | "jsonl" | "ndjson" | "xml" | "vcf" | "html"
  | "sqlite" | "parquet" | "unknown";

export type SourceStatus = "ready" | "missing" | "error" | "importing";
export type ValueType =
  | "text" | "integer" | "decimal" | "boolean" | "date" | "datetime" | "json" | "null";
export type DatasetKind =
  | "worksheet" | "table" | "records" | "objects" | "contacts" | "sqlite_table";
export type MatchMode = "full_text" | "exact" | "partial" | "fuzzy";
export type SearchSort = "relevance" | "dataset" | "newest";
export type HeaderMode = "auto" | "present" | "absent";
export type EmptyPolicy = "keep" | "skip_rows";
export type DuplicatePolicy = "keep" | "skip";
export type ExportScope = "dataset" | "search_results" | "selected_records" | "source";
export type CapabilityLevel = "supported" | "planned" | "unsupported";

export type WriteCapability =
  | { kind: "write_back" }
  | { kind: "export_only"; reason: string }
  | { kind: "read_only"; reason: string };

export interface FormatCapabilities {
  format: DataFormat;
  read: CapabilityLevel;
  writeBack: WriteCapability;
  export: CapabilityLevel;
  notes: string;
}

export interface Source {
  id: string;
  displayName: string;
  originalPath: string;
  format: DataFormat;
  sizeBytes: number;
  modifiedAt: string | null;
  contentHash: string | null;
  encoding: string | null;
  delimiter: string | null;
  status: SourceStatus;
  canWrite: boolean;
  readOnlyReason: string | null;
  favorite: boolean;
  folderId: string | null;
  createdAt: string;
  updatedAt: string;
  lastSyncedAt: string | null;
  datasetCount: number;
  recordCount: number;
  missingFile: boolean;
}

export interface Folder {
  id: string;
  name: string;
  parentId: string | null;
  createdAt: string;
}

export interface Dataset {
  id: string;
  collectionId: string;
  sourceId: string;
  sourceName: string;
  collectionName: string;
  name: string;
  kind: DatasetKind;
  ordinal: number;
  rowCount: number;
  fieldCount: number;
  createdAt: string;
  updatedAt: string;
  format: DataFormat;
  canWrite: boolean;
  selector: string | null;
  importMeta: string | null;
}

export interface FieldSummary {
  id: string;
  datasetId: string;
  key: string;
  label: string;
  ordinal: number;
  valueType: ValueType;
  hidden: boolean;
  nullCount: number;
}

export interface SortSpec {
  key: string;
  descending: boolean;
}

export interface FilterSpec {
  key: string;
  op: string;
  value: string | null;
}

export interface RecordRow {
  id: string;
  ordinal: number;
  sourceRow: number | null;
  dirty: boolean;
  values: Record<string, string | null>;
}

export interface RecordPage {
  datasetId: string;
  fields: FieldSummary[];
  rows: RecordRow[];
  total: number;
  offset: number;
  limit: number;
  sort: SortSpec | null;
  filters: FilterSpec[];
}

export interface RecordValueView {
  fieldId: string;
  key: string;
  label: string;
  ordinal: number;
  text: string | null;
  valueType: ValueType;
}

export interface RecordDetail {
  id: string;
  datasetId: string;
  datasetName: string;
  collectionName: string;
  sourceId: string;
  sourceName: string;
  sourcePath: string;
  format: DataFormat;
  canWrite: boolean;
  sourceRow: number | null;
  ordinal: number;
  dirty: boolean;
  values: RecordValueView[];
  title: string;
}

export interface FormatCount {
  format: DataFormat;
  count: number;
  recordCount: number;
}

export interface DashboardStats {
  sourceCount: number;
  datasetCount: number;
  recordCount: number;
  fieldCount: number;
  databaseBytes: number;
  dirtyRecords: number;
  missingSources: number;
  lastImportAt: string | null;
  formats: FormatCount[];
}

export interface SearchOptions {
  mode: MatchMode;
  sourceIds: string[];
  datasetIds: string[];
  fields: string[];
  arabicNormalize: boolean;
  caseSensitive: boolean;
  fuzzyDistance: number | null;
  sort: SearchSort;
  limit: number;
  offset: number;
}

export interface SearchHit {
  recordId: string;
  datasetId: string;
  datasetName: string;
  collectionName: string;
  sourceId: string;
  sourceName: string;
  sourcePath: string;
  format: DataFormat;
  title: string;
  snippet: string;
  matchedFields: string[];
  score: number;
  ordinal: number;
  sourceRow: number | null;
  values: Record<string, string | null>;
  canWrite: boolean;
}

export interface SearchPage {
  hits: SearchHit[];
  total: number;
  tookMs: number;
  query: string;
  mode: MatchMode;
}

export interface SavedFilter {
  id: string;
  name: string;
  query: string;
  optionsJson: string;
  createdAt: string;
}

export interface CsvOptions {
  encoding: string | null;
  delimiter: string | null;
  headerMode: HeaderMode;
  trimWhitespace: boolean;
  emptyPolicy: EmptyPolicy;
}

export interface ImportOptions {
  csv: CsvOptions;
  flattenJson: boolean;
  jsonRecordPath: string | null;
  xmlRecordNode: string | null;
  typeDetection: boolean;
  duplicatePolicy: DuplicatePolicy;
  sourceNameOverride: string | null;
}

export interface SheetAnalysis {
  name: string;
  selector: string;
  rows: number;
  columns: number;
  hasHeaders: boolean;
  sampleRows: string[][];
}

export interface FileAnalysis {
  path: string;
  fileName: string;
  format: DataFormat;
  sizeBytes: number;
  encoding: string | null;
  delimiter: string | null;
  headerDetected: boolean;
  sheets: SheetAnalysis[];
  jsonPaths: string[];
  xmlRecordNodes: string[];
  sampleRows: string[][];
  totalRows: number;
  totalColumns: number;
  warnings: string[];
  canImport: boolean;
  error: string | null;
}

export interface ImportItem {
  path: string;
  format: DataFormat;
  selector: string | null;
  include: boolean;
  displayName: string | null;
}

export interface ImportPlan {
  items: ImportItem[];
  options: ImportOptions;
  jobId: string | null;
}

export interface ImportedDataset {
  datasetId: string;
  sourceId: string;
  collectionId: string;
  name: string;
  records: number;
  fields: number;
}

export interface ImportReport {
  jobId: string;
  datasets: ImportedDataset[];
  totalRecords: number;
  skippedRecords: number;
  warnings: string[];
  errors: string[];
  durationMs: number;
  cancelled: boolean;
}

export interface ImportProgress {
  jobId: string;
  phase: string;
  fileName: string;
  filesDone: number;
  filesTotal: number;
  records: number;
  datasets: number;
  message: string;
  cancelled: boolean;
}

export interface ExportOptions {
  format: DataFormat;
  destination: string;
  includeHeaders: boolean;
  encoding: string | null;
  delimiter: string | null;
  rtl: boolean;
  dateFormat: string | null;
  splitRows: number | null;
  sheetName: string | null;
  flattenJson: boolean;
}

export interface ExportRequest {
  datasetIds: string[];
  recordIds: string[];
  fields: string[];
  options: ExportOptions;
}

export interface ExportResult {
  paths: string[];
  rows: number;
  bytes: number;
  durationMs: number;
  warnings: string[];
}

export interface SourceCheck {
  exists: boolean;
  writable: boolean;
  canWriteBack: boolean;
  reason: string | null;
  currentHash: string | null;
  storedHash: string | null;
  changedExternally: boolean;
  modifiedAt: string | null;
  sizeBytes: number;
}

export interface EditOutcome {
  detail: RecordDetail;
  writtenToSource: boolean;
  backupPath: string | null;
  warnings: string[];
}

export interface BackupInfo {
  id: string;
  kind: string;
  label: string;
  path: string;
  createdAt: string;
  sizeBytes: number;
  verified: boolean;
  schemaVersion: number;
}

export interface OperationEntry {
  id: string;
  kind: string;
  description: string;
  sourceId: string | null;
  datasetId: string | null;
  recordId: string | null;
  status: string;
  createdAt: string;
  detail: string | null;
}

export interface LibraryFilter {
  text: string | null;
  formats: DataFormat[];
  favoriteOnly: boolean;
  folderId: string | null;
  view: string;
}

export type SettingsMap = Record<string, unknown>;

export const defaultImportOptions = (): ImportOptions => ({
  csv: {
    encoding: null,
    delimiter: null,
    headerMode: "auto",
    trimWhitespace: true,
    emptyPolicy: "keep",
  },
  flattenJson: true,
  jsonRecordPath: null,
  xmlRecordNode: null,
  typeDetection: true,
  duplicatePolicy: "keep",
  sourceNameOverride: null,
});

export const defaultSearchOptions = (): SearchOptions => ({
  mode: "full_text",
  sourceIds: [],
  datasetIds: [],
  fields: [],
  arabicNormalize: true,
  caseSensitive: false,
  fuzzyDistance: null,
  sort: "relevance",
  limit: 50,
  offset: 0,
});

export const defaultExportOptions = (): ExportOptions => ({
  format: "csv",
  destination: "",
  includeHeaders: true,
  encoding: "utf-8-bom",
  delimiter: ",",
  rtl: false,
  dateFormat: null,
  splitRows: null,
  sheetName: null,
  flattenJson: false,
});
