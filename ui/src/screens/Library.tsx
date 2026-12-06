import { useCallback, useEffect, useMemo, useState } from "react";
import { useSettings } from "../lib/settings";
import { useT, type DictKey } from "../lib/i18n";
import { getApi } from "../lib/api";
import type {
  DataFormat,
  Dataset,
  Folder,
  Source,
} from "../lib/types";
import {
  copyText,
  cx,
  formatBadge,
  formatBadgeClass,
  formatBytes,
  formatCount,
  formatDateTime,
} from "../lib/utils";
import {
  CheckIcon,
  CopyIcon,
  DatabaseIcon,
  DownloadIcon,
  ExternalIcon,
  EyeIcon,
  FolderIcon,
  GridIcon,
  ListIcon,
  MoreIcon,
  PlusIcon,
  RefreshIcon,
  SearchIcon,
  StarIcon,
  TableIcon,
  TrashIcon,
} from "../components/Icon";
import {
  Badge,
  Button,
  ConfirmDialog,
  Dialog,
  EmptyState,
  ErrorState,
  IconButton,
  Menu,
  MenuItem,
  PromptDialog,
  SourceStatusBadge,
  useToast,
} from "../components/ui";
import { ExportDialog } from "../components/ExportDialog";
import { DatasetScreen } from "./Dataset";
import { RecordDetails } from "../components/RecordDetails";

type CategoryKey = "all" | "excel" | "csv" | "json" | "contacts" | "favorites" | "errors" | "processing";

const CATEGORY_FORMATS: Record<string, DataFormat[]> = {
  excel: ["xlsx", "xls", "xlsm", "ods"],
  csv: ["csv", "tsv", "txt"],
  json: ["json", "jsonl", "ndjson"],
  contacts: ["vcf"],
};

function matchesCategory(source: Source, category: CategoryKey): boolean {
  switch (category) {
    case "all":
      return true;
    case "favorites":
      return source.favorite;
    case "errors":
      return source.status === "error" || source.status === "missing" || source.missingFile;
    case "processing":
      return source.status === "importing";
    default:
      return CATEGORY_FORMATS[category]?.includes(source.format) ?? false;
  }
}

export function LibraryScreen({
  onImport,
  refreshKey: externalRefresh,
}: {
  onImport: (paths?: string[]) => void;
  refreshKey?: number;
}) {
  const { t, lang } = useT();
  const { settings, update } = useSettings();
  const toast = useToast();
  const [sources, setSources] = useState<Source[]>([]);
  const [datasets, setDatasets] = useState<Dataset[]>([]);
  const [folders, setFolders] = useState<Folder[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [category, setCategory] = useState<CategoryKey>("all");
  const [text, setText] = useState("");
  const [folderFilter, setFolderFilter] = useState<string>("__all");
  const [localRefresh, setLocalRefresh] = useState(0);
  const [exportSource, setExportSource] = useState<Source | null>(null);
  const [propertiesSource, setPropertiesSource] = useState<Source | null>(null);
  const [renameTarget, setRenameTarget] = useState<Source | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<Source | null>(null);
  const [folderPrompt, setFolderPrompt] = useState(false);
  const [previewDatasetId, setPreviewDatasetId] = useState<string | null>(null);
  const [previewRecordId, setPreviewRecordId] = useState<string | null>(null);
  const [syncingId, setSyncingId] = useState<string | null>(null);
  const [syncConfirm, setSyncConfirm] = useState<{ source: Source; reason: string } | null>(null);

  const view = settings.libraryView;
  const refreshKey = localRefresh + (externalRefresh ?? 0);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const api = await getApi();
      const [srcs, dss, flds] = await Promise.all([
        api.listSources({ text: null, formats: [], favoriteOnly: false, folderId: null, view: "grid" }),
        api.listDatasets(),
        api.listFolders(),
      ]);
      setSources(srcs);
      setDatasets(dss);
      setFolders(flds);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load, refreshKey]);

  const datasetsBySource = useMemo(() => {
    const map = new Map<string, Dataset[]>();
    for (const d of datasets) {
      const list = map.get(d.sourceId) ?? [];
      list.push(d);
      map.set(d.sourceId, list);
    }
    return map;
  }, [datasets]);

  const filtered = useMemo(() => {
    const needle = text.trim().toLowerCase();
    return sources.filter((s) => {
      if (!matchesCategory(s, category)) return false;
      if (folderFilter === "__none" && s.folderId) return false;
      if (folderFilter !== "__all" && folderFilter !== "__none" && s.folderId !== folderFilter) return false;
      if (needle && !s.displayName.toLowerCase().includes(needle) && !s.originalPath.toLowerCase().includes(needle)) return false;
      return true;
    });
  }, [sources, category, text, folderFilter]);

  const openDataset = useCallback(async (datasetId: string) => {
    const api = await getApi();
    if (api.isTauri) await api.openDatasetWindow(datasetId);
    else setPreviewDatasetId(datasetId);
  }, []);

  const openRecord = useCallback(async (recordId: string) => {
    const api = await getApi();
    if (api.isTauri) await api.openRecordWindow(recordId);
    else setPreviewRecordId(recordId);
  }, []);

  const doSync = useCallback(
    async (source: Source) => {
      setSyncingId(source.id);
      try {
        const api = await getApi();
        const report = await api.syncSource(source.id);
        toast.push(
          report.errors.length
            ? report.errors.join("; ")
            : `${t("synced")} — ${formatCount(report.totalRecords, lang)} ${t("records")}`,
          report.errors.length ? "error" : "success",
        );
        setLocalRefresh((v) => v + 1);
      } catch (e) {
        toast.push(e instanceof Error ? e.message : String(e), "error");
      } finally {
        setSyncingId(null);
        setSyncConfirm(null);
      }
    },
    [lang, t, toast],
  );

  const requestSync = async (source: Source) => {
    const api = await getApi();
    try {
      const check = await api.checkSource(source.id);
      if (!check.exists) {
        toast.push(t("sourceMissing"), "error");
        return;
      }
      if (check.changedExternally) {
        setSyncConfirm({ source, reason: check.reason ?? t("sourceMissing") });
      } else {
        await doSync(source);
      }
    } catch (e) {
      toast.push(e instanceof Error ? e.message : String(e), "error");
    }
  };

  const chips: Array<{ key: CategoryKey; labelKey: DictKey }> = [
    { key: "all", labelKey: "filterAll" },
    { key: "excel", labelKey: "filterExcel" },
    { key: "csv", labelKey: "filterCsv" },
    { key: "json", labelKey: "filterJson" },
    { key: "contacts", labelKey: "filterContacts" },
    { key: "favorites", labelKey: "filterFavorites" },
    { key: "errors", labelKey: "filterErrors" },
    { key: "processing", labelKey: "filterProcessing" },
  ];

  return (
    <div className="page">
      <div className="library-head">
        <h1 className="page-title">{t("libraryTitle")}</h1>
        <p className="page-hint">{t("libraryHint")}</p>
      </div>

      <div className="library-toolbar">
        <span className="search-inline" style={{ flex: "1 1 260px" }}>
          <SearchIcon size={16} />
          <input
            value={text}
            placeholder={t("librarySearch")}
            aria-label={t("librarySearch")}
            onChange={(e) => setText(e.target.value)}
          />
        </span>
        <select
          className="select"
          value={folderFilter}
          aria-label={t("allFolders")}
          onChange={(e) => setFolderFilter(e.target.value)}
        >
          <option value="__all">{t("allFolders")}</option>
          <option value="__none">{t("noFolder")}</option>
          {folders.map((f) => (
            <option key={f.id} value={f.id}>
              {f.name}
            </option>
          ))}
        </select>
        <Button variant="ghost" onClick={() => setFolderPrompt(true)}>
          <FolderIcon size={16} />
          {t("newFolder")}
        </Button>
        <Button variant="primary" onClick={() => onImport([])}>
          <PlusIcon size={16} />
          {t("importFiles")}
        </Button>
        <span className="toolbar-spacer" />
        <div className="segmented">
          <button type="button" className={cx(view === "grid" && "active")} title={t("viewCards")} onClick={() => void update({ libraryView: "grid" })}>
            <GridIcon size={15} />
          </button>
          <button type="button" className={cx(view === "list" && "active")} title={t("viewList")} onClick={() => void update({ libraryView: "list" })}>
            <ListIcon size={15} />
          </button>
          <button type="button" className={cx(view === "table" && "active")} title={t("viewTable")} onClick={() => void update({ libraryView: "table" })}>
            <TableIcon size={15} />
          </button>
        </div>
      </div>

      <div className="chips-row">
        {chips.map((c) => (
          <button
            key={c.key}
            type="button"
            className={cx("chip", category === c.key && "active")}
            onClick={() => setCategory(c.key)}
          >
            {t(c.labelKey)}
          </button>
        ))}
      </div>

      {error ? <ErrorState message={error} onRetry={() => void load()} /> : null}

      {loading ? (
        <div className="files-grid">
          {[0, 1, 2].map((i) => (
            <div key={i} className="skeleton" style={{ height: 170 }} />
          ))}
        </div>
      ) : filtered.length === 0 ? (
        <EmptyState
          icon={<FolderIcon size={30} />}
          title={sources.length ? t("noResults") : t("emptyLibrary")}
          hint={sources.length ? t("noResultsHint") : t("emptyLibraryHint")}
          action={
            !sources.length ? (
              <Button variant="primary" onClick={() => onImport([])}>
                {t("importNow")}
              </Button>
            ) : undefined
          }
        />
      ) : view === "table" ? (
        <div style={{ overflowX: "auto" }}>
          <table className="data-table">
            <thead>
              <tr>
                <th>{t("colFormat")}</th>
                <th>{t("libraryTitle")}</th>
                <th>{t("datasets")}</th>
                <th>{t("records")}</th>
                <th>{t("size")}</th>
                <th>{t("status")}</th>
                <th>{t("updated")}</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {filtered.map((s) => (
                <tr key={s.id}>
                  <td>
                    <span className={`fmt-badge ${formatBadgeClass[s.format] ?? "fmt-unknown"}`}>
                      {formatBadge(s.format)}
                    </span>
                  </td>
                  <td style={{ fontWeight: 700 }}>{s.displayName}</td>
                  <td className="num">{formatCount(s.datasetCount, lang)}</td>
                  <td className="num">{formatCount(s.recordCount, lang)}</td>
                  <td className="ltr-value">{formatBytes(s.sizeBytes, lang)}</td>
                  <td>
                    <SourceStatusBadge status={s.missingFile ? "missing" : s.status} />
                  </td>
                  <td>{formatDateTime(s.updatedAt, lang)}</td>
                  <td>
                    <Button small variant="subtle" onClick={() => {
                      const first = (datasetsBySource.get(s.id) ?? [])[0];
                      if (first) void openDataset(first.id);
                    }}>
                      {t("open")}
                    </Button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : view === "list" ? (
        <div className="list-results">
          {filtered.map((s) => (
            <FileListItem
              key={s.id}
              source={s}
              datasets={datasetsBySource.get(s.id) ?? []}
              syncing={syncingId === s.id}
              onOpenDataset={openDataset}
              onExport={() => setExportSource(s)}
              onSync={() => void requestSync(s)}
              onRename={() => setRenameTarget(s)}
              onDelete={() => setDeleteTarget(s)}
              onProperties={() => setPropertiesSource(s)}
              onChanged={() => setLocalRefresh((v) => v + 1)}
            />
          ))}
        </div>
      ) : (
        <div className="files-grid">
          {filtered.map((s) => (
            <FileCard
              key={s.id}
              source={s}
              datasets={datasetsBySource.get(s.id) ?? []}
              syncing={syncingId === s.id}
              onOpenDataset={openDataset}
              onExport={() => setExportSource(s)}
              onSync={() => void requestSync(s)}
              onRename={() => setRenameTarget(s)}
              onDelete={() => setDeleteTarget(s)}
              onProperties={() => setPropertiesSource(s)}
              onChanged={() => setLocalRefresh((v) => v + 1)}
            />
          ))}
        </div>
      )}

      <ExportDialog
        open={exportSource !== null}
        onClose={() => setExportSource(null)}
        datasetIds={exportSource ? (datasetsBySource.get(exportSource.id) ?? []).map((d) => d.id) : []}
        defaultName={exportSource?.displayName.replace(/\.[^.]+$/, "") ?? "datanest-export"}
      />

      <PromptDialog
        open={renameTarget !== null}
        title={t("rename")}
        label={t("libraryTitle")}
        initial={renameTarget?.displayName ?? ""}
        onCancel={() => setRenameTarget(null)}
        onSubmit={async (name) => {
          if (!renameTarget) return;
          const api = await getApi();
          await api.renameSource(renameTarget.id, name);
          setRenameTarget(null);
          setLocalRefresh((v) => v + 1);
          toast.push(t("saved"), "success");
        }}
      />
      <PromptDialog
        open={folderPrompt}
        title={t("newFolder")}
        label={t("folderName")}
        initial=""
        onCancel={() => setFolderPrompt(false)}
        onSubmit={async (name) => {
          const api = await getApi();
          const folder = await api.createFolder(name, folderFilter.startsWith("__") ? null : folderFilter);
          setFolderPrompt(false);
          setLocalRefresh((v) => v + 1);
          setFolderFilter(folder.id);
          toast.push(t("saved"), "success");
        }}
      />
      <ConfirmDialog
        open={deleteTarget !== null}
        title={t("delete")}
        message={`${t("deleteSourceConfirm")} ${t("removeSourceHint")}`}
        danger
        onCancel={() => setDeleteTarget(null)}
        onConfirm={() => {
          const target = deleteTarget;
          setDeleteTarget(null);
          if (!target) return;
          void (async () => {
            const api = await getApi();
            await api.deleteSource(target.id);
            setLocalRefresh((v) => v + 1);
            toast.push(t("deleted"), "success");
          })();
        }}
      />
      <ConfirmDialog
        open={syncConfirm !== null}
        title={t("refreshSync")}
        message={`${syncConfirm?.reason ?? ""} ${t("refreshSync")}؟`}
        onCancel={() => setSyncConfirm(null)}
        onConfirm={() => {
          if (syncConfirm) void doSync(syncConfirm.source);
        }}
      />
      <SourcePropertiesDialog
        source={propertiesSource}
        folders={folders}
        onClose={() => setPropertiesSource(null)}
        onChanged={() => setLocalRefresh((v) => v + 1)}
      />
      <Dialog
        open={previewDatasetId !== null}
        title={t("dataset")}
        onClose={() => setPreviewDatasetId(null)}
        wide
      >
        {previewDatasetId ? (
          <div style={{ height: 560 }}>
            <DatasetScreen
              datasetId={previewDatasetId}
              embedded
              onOpenRecord={(id) => void openRecord(id)}
            />
          </div>
        ) : null}
      </Dialog>
      <Dialog
        open={previewRecordId !== null}
        title={t("details")}
        onClose={() => setPreviewRecordId(null)}
        wide
      >
        {previewRecordId ? (
          <div style={{ minHeight: 420 }}>
            <RecordDetails recordId={previewRecordId} onClose={() => setPreviewRecordId(null)} />
          </div>
        ) : null}
      </Dialog>
    </div>
  );
}

interface FileActionsProps {
  source: Source;
  datasets: Dataset[];
  syncing: boolean;
  onOpenDataset: (id: string) => void;
  onExport: () => void;
  onSync: () => void;
  onRename: () => void;
  onDelete: () => void;
  onProperties: () => void;
  onChanged: () => void;
}

function useSourceActions(props: FileActionsProps) {
  const { t } = useT();
  const toast = useToast();
  const [menuOpen, setMenuOpen] = useState(false);
  const [datasetsOpen, setDatasetsOpen] = useState(false);

  const copyPath = async () => {
    if (await copyText(props.source.originalPath)) toast.push(t("copied"), "success");
  };

  const reveal = async () => {
    const api = await getApi();
    await api.revealSource(props.source.id);
  };

  const toggleFavorite = async () => {
    const api = await getApi();
    await api.setSourceFavorite(props.source.id, !props.source.favorite);
    props.onChanged();
  };

  const openPrimary = () => {
    const first = props.datasets[0];
    if (first) props.onOpenDataset(first.id);
  };

  return { menuOpen, setMenuOpen, datasetsOpen, setDatasetsOpen, copyPath, reveal, toggleFavorite, openPrimary };
}

function SourceMenu(props: FileActionsProps & ReturnType<typeof useSourceActions>) {
  const { t } = useT();
  const { source, datasets, syncing } = props;
  return (
    <Menu open={props.menuOpen} onClose={() => props.setMenuOpen(false)}>
      <MenuItem
        icon={<EyeIcon size={16} />}
        onClick={() => {
          props.setMenuOpen(false);
          props.onProperties();
        }}
      >
        {t("properties")}
      </MenuItem>
      <MenuItem
        icon={<RefreshIcon size={16} />}
        onClick={() => {
          props.setMenuOpen(false);
          props.onSync();
        }}
      >
        {t("refreshSync")}
      </MenuItem>
      <MenuItem
        icon={<DownloadIcon size={16} />}
        onClick={() => {
          props.setMenuOpen(false);
          props.onExport();
        }}
      >
        {t("export")}
      </MenuItem>
      <MenuItem
        icon={<ExternalIcon size={16} />}
        onClick={() => {
          props.setMenuOpen(false);
          void props.reveal();
        }}
      >
        {t("openFolder")}
      </MenuItem>
      <MenuItem
        icon={<CopyIcon size={16} />}
        onClick={() => {
          props.setMenuOpen(false);
          void props.copyPath();
        }}
      >
        {t("copyPath")}
      </MenuItem>
      {datasets.length > 1 ? (
        <>
          <div className="menu-sep" />
          {datasets.map((d) => (
            <MenuItem
              key={d.id}
              icon={<DatabaseIcon size={16} />}
              onClick={() => {
                props.setMenuOpen(false);
                props.onOpenDataset(d.id);
              }}
            >
              {d.collectionName ? `${d.collectionName} / ` : ""}
              {d.name}
            </MenuItem>
          ))}
        </>
      ) : null}
      <div className="menu-sep" />
      <MenuItem
        icon={<TrashIcon size={16} />}
        danger
        onClick={() => {
          props.setMenuOpen(false);
          props.onDelete();
        }}
      >
        {t("removeFromLibrary")}
      </MenuItem>
      {syncing ? <MenuItem onClick={() => {}}>{t("importing")}…</MenuItem> : null}
      <span className="sr-only">{source.displayName}</span>
    </Menu>
  );
}

export function FileCard(props: FileActionsProps) {
  const { t, lang } = useT();
  const actions = useSourceActions(props);
  const { source, datasets } = props;
  return (
    <article className="file-card">
      <div className="file-card-head">
        <span className={`fmt-badge ${formatBadgeClass[source.format] ?? "fmt-unknown"}`}>
          {formatBadge(source.format)}
        </span>
        <div style={{ flex: 1, minWidth: 0 }}>
          <div className="file-name">{source.displayName}</div>
          <div className="file-path ltr-value" title={source.originalPath}>
            {source.originalPath}
          </div>
        </div>
        <IconButton
          label={t("favorite")}
          className={cx("fav-btn", source.favorite && "active")}
          onClick={() => void actions.toggleFavorite()}
        >
          <StarIcon size={18} className={source.favorite ? "filled" : undefined} />
        </IconButton>
        <div className="menu-wrap">
          <IconButton label={t("details")} onClick={() => actions.setMenuOpen((v) => !v)}>
            <MoreIcon size={18} />
          </IconButton>
          <SourceMenu {...props} {...actions} />
        </div>
      </div>

      <div className="file-stats">
        <span>
          <b className="num">{formatCount(source.datasetCount, lang)}</b> {t("datasets")}
        </span>
        <span>
          <b className="num">{formatCount(source.recordCount, lang)}</b> {t("records")}
        </span>
        <span className="ltr-value">{formatBytes(source.sizeBytes, lang)}</span>
      </div>

      <div style={{ display: "flex", gap: "var(--s-2)", alignItems: "center", flexWrap: "wrap" }}>
        <SourceStatusBadge status={source.missingFile ? "missing" : source.status} />
        {source.canWrite ? (
          <Badge tone="primary">{t("writable")}</Badge>
        ) : (
          <Badge tone="neutral">{t("readOnly")}</Badge>
        )}
        <span style={{ color: "var(--muted)", fontSize: "var(--fs-caption)" }}>
          {formatDateTime(source.updatedAt, lang)}
        </span>
      </div>

      <div className="file-actions">
        <Button variant="primary" small onClick={actions.openPrimary} disabled={!datasets.length}>
          {t("open")}
        </Button>
        <Button variant="ghost" small onClick={props.onExport} disabled={!datasets.length}>
          <DownloadIcon size={14} />
          {t("export")}
        </Button>
        <Button variant="ghost" small onClick={props.onSync} disabled={props.syncing}>
          <RefreshIcon size={14} />
          {props.syncing ? t("importing") : t("refreshSync")}
        </Button>
      </div>
    </article>
  );
}

export function FileListItem(props: FileActionsProps) {
  const { t, lang } = useT();
  const actions = useSourceActions(props);
  const { source } = props;
  return (
    <div className="list-result">
      <span className={`fmt-badge ${formatBadgeClass[source.format] ?? "fmt-unknown"}`}>
        {formatBadge(source.format)}
      </span>
      <div style={{ flex: 1, minWidth: 0 }}>
        <div style={{ fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {source.displayName}
        </div>
        <div style={{ color: "var(--muted)", fontSize: "var(--fs-caption)" }}>
          {formatCount(source.datasetCount, lang)} {t("datasets")} • {formatCount(source.recordCount, lang)}{" "}
          {t("records")} • {formatDateTime(source.updatedAt, lang)}
        </div>
      </div>
      <SourceStatusBadge status={source.missingFile ? "missing" : source.status} />
      <Button small variant="subtle" onClick={actions.openPrimary}>
        {t("open")}
      </Button>
      <div className="menu-wrap">
        <IconButton label={t("details")} onClick={() => actions.setMenuOpen((v) => !v)}>
          <MoreIcon size={18} />
        </IconButton>
        <SourceMenu {...props} {...actions} />
      </div>
    </div>
  );
}

function SourcePropertiesDialog({
  source,
  folders,
  onClose,
  onChanged,
}: {
  source: Source | null;
  folders: Folder[];
  onClose: () => void;
  onChanged: () => void;
}) {
  const { t, lang } = useT();
  const toast = useToast();
  const [folderId, setFolderId] = useState<string>("");

  useEffect(() => {
    setFolderId(source?.folderId ?? "");
  }, [source]);

  if (!source) return null;

  const rows: Array<[string, string]> = [
    [t("source"), source.displayName],
    [t("colFormat"), source.format.toUpperCase()],
    [t("size"), formatBytes(source.sizeBytes, lang)],
    [t("updated"), formatDateTime(source.updatedAt, lang)],
    [t("datasets"), formatCount(source.datasetCount, lang)],
    [t("records"), formatCount(source.recordCount, lang)],
    [t("status"), source.status],
    [t("wizEncoding"), source.encoding ?? "—"],
    [t("wizDelimiter"), source.delimiter ?? "—"],
  ];

  return (
    <Dialog
      open={source !== null}
      title={t("properties")}
      onClose={onClose}
      footer={
        <Button
          variant="primary"
          onClick={async () => {
            const api = await getApi();
            await api.moveSourceToFolder(source.id, folderId || null);
            toast.push(t("saved"), "success");
            onChanged();
            onClose();
          }}
        >
          {t("save")}
        </Button>
      }
    >
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        {rows.map(([k, v]) => (
          <div key={k} style={{ display: "flex", gap: 12 }}>
            <span style={{ width: 130, color: "var(--text-2)", fontWeight: 600, flex: "0 0 auto" }}>{k}</span>
            <span className="ltr-value" style={{ overflowWrap: "anywhere" }}>{v}</span>
          </div>
        ))}
        <div style={{ display: "flex", gap: 12 }}>
          <span style={{ width: 130, color: "var(--text-2)", fontWeight: 600, flex: "0 0 auto" }}>
            {t("noFolder")}
          </span>
          <span className="ltr-value" style={{ overflowWrap: "anywhere", fontSize: "var(--fs-small)" }}>
            {source.originalPath}
          </span>
        </div>
        {source.contentHash ? (
          <div style={{ display: "flex", gap: 12 }}>
            <span style={{ width: 130, color: "var(--text-2)", fontWeight: 600, flex: "0 0 auto" }}>SHA-256</span>
            <span className="ltr-value" style={{ overflowWrap: "anywhere", fontSize: "var(--fs-caption)" }}>
              {source.contentHash}
            </span>
          </div>
        ) : null}
        {source.readOnlyReason ? (
          <p style={{ color: "var(--warning)", fontSize: "var(--fs-small)" }}>{source.readOnlyReason}</p>
        ) : null}
        <label>
          <span className="field-label">{t("folderName")}</span>
          <select className="select" style={{ width: "100%" }} value={folderId} onChange={(e) => setFolderId(e.target.value)}>
            <option value="">{t("noFolder")}</option>
            {folders.map((f) => (
              <option key={f.id} value={f.id}>
                {f.name}
              </option>
            ))}
          </select>
        </label>
        <p style={{ display: "flex", gap: 7, alignItems: "center", color: "var(--muted)", fontSize: "var(--fs-caption)" }}>
          <CheckIcon size={14} />
          {t("libraryHint")}
        </p>
      </div>
    </Dialog>
  );
}
