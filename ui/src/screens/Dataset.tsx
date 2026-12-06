import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useSettings } from "../lib/settings";
import { useT } from "../lib/i18n";
import { getApi } from "../lib/api";
import { useDebouncedValue } from "../lib/hooks";
import type {
  Dataset,
  FieldSummary,
  SortSpec,
} from "../lib/types";
import { copyText, cx, formatCount } from "../lib/utils";
import {
  DownloadIcon,
  EyeIcon,
  FilterIcon,
  PlusIcon,
  RefreshIcon,
  SearchIcon,
  TableIcon,
  TrashIcon,
} from "../components/Icon";
import {
  Badge,
  Button,
  ConfirmDialog,
  ErrorState,
  IconButton,
  Spinner,
  useToast,
} from "../components/ui";
import { DatasetTable, FieldsPanel, rowToText } from "../components/DatasetTable";
import { ExportDialog } from "../components/ExportDialog";
import { RecordDetails } from "../components/RecordDetails";
import { RecordEditorDialog } from "../components/RecordDetails";
import { Dialog } from "../components/ui";

export function DatasetScreen({
  datasetId,
  embedded,
  focusRecordId,
  onOpenRecord,
  onCloseWindow,
}: {
  datasetId: string;
  embedded?: boolean;
  focusRecordId?: string | null;
  onOpenRecord?: (id: string) => void;
  onCloseWindow?: () => void;
}) {
  const { t, lang } = useT();
  const { settings, isTauri } = useSettings();
  const toast = useToast();
  const [dataset, setDataset] = useState<Dataset | null>(null);
  const [fields, setFields] = useState<FieldSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [searchText, setSearchText] = useState("");
  const debouncedSearch = useDebouncedValue(searchText, 300);
  const [sort, setSort] = useState<SortSpec | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [showFields, setShowFields] = useState(false);
  const [total, setTotal] = useState(0);
  const [refreshKey, setRefreshKey] = useState(0);
  const [exportOpen, setExportOpen] = useState(false);
  const [addOpen, setAddOpen] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [pinnedKeys, setPinnedKeys] = useState<string[]>([]);
  const [previewRecordId, setPreviewRecordId] = useState<string | null>(null);
  const geometryTimer = useRef<number | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const api = await getApi();
      const [ds, flds, settingsMap] = await Promise.all([
        api.getDataset(datasetId),
        api.datasetFields(datasetId),
        api.getSettings(),
      ]);
      setDataset(ds);
      setFields(flds);
      const pinned = settingsMap[`pinned:${datasetId}`];
      if (Array.isArray(pinned)) {
        setPinnedKeys(pinned.filter((x): x is string => typeof x === "string"));
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [datasetId]);

  useEffect(() => {
    void load();
  }, [load, refreshKey]);

  // Restore + persist this window's geometry (Tauri windows only).
  useEffect(() => {
    if (!isTauri || embedded) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    (async () => {
      try {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        const win = getCurrentWindow();
        const api = await getApi();
        const map = await api.getSettings();
        const saved = map[`win:dataset:${datasetId}`] as
          | { width?: number; height?: number; x?: number; y?: number }
          | undefined;
        if (!cancelled && saved?.width && saved?.height) {
          await win.setSize({ type: "Size", width: saved.width, height: saved.height } as never).catch(() => {});
          if (saved.x != null && saved.y != null) {
            await win.setPosition({ type: "Physical", x: saved.x, y: saved.y } as never).catch(() => {});
          }
        }
        const persist = async () => {
          try {
            const size = await win.innerSize();
            const pos = await win.outerPosition().catch(() => null);
            await api.setSettings({
              [`win:dataset:${datasetId}`]: {
                width: size.width,
                height: size.height,
                x: pos?.x ?? null,
                y: pos?.y ?? null,
              },
            });
          } catch {
            /* best effort */
          }
        };
        const onResize = await win.onResized(() => {
          if (geometryTimer.current) window.clearTimeout(geometryTimer.current);
          geometryTimer.current = window.setTimeout(() => void persist(), 600);
        });
        const onMove = await win.onMoved(() => {
          if (geometryTimer.current) window.clearTimeout(geometryTimer.current);
          geometryTimer.current = window.setTimeout(() => void persist(), 600);
        });
        unlisten = () => {
          void onResize();
          void onMove();
        };
      } catch {
        /* preview */
      }
    })();
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [datasetId, embedded, isTauri]);

  const toggleSelect = useCallback((id: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }, []);

  const toggleSelectMany = useCallback((ids: string[], select: boolean) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      for (const id of ids) {
        if (select) next.add(id);
        else next.delete(id);
      }
      return next;
    });
  }, []);

  const openRecord = useCallback(
    async (id: string) => {
      if (onOpenRecord) {
        onOpenRecord(id);
        return;
      }
      const api = await getApi();
      if (api.isTauri) await api.openRecordWindow(id);
      else setPreviewRecordId(id);
    },
    [onOpenRecord],
  );

  const togglePin = async (key: string) => {
    const next = pinnedKeys.includes(key)
      ? pinnedKeys.filter((k) => k !== key)
      : [...pinnedKeys, key];
    setPinnedKeys(next);
    const api = await getApi();
    await api.setSettings({ [`pinned:${datasetId}`]: next });
  };

  const toggleHidden = async (field: FieldSummary) => {
    const api = await getApi();
    await api.setFieldHidden(field.id, !field.hidden);
    setFields((prev) =>
      prev.map((f) => (f.id === field.id ? { ...f, hidden: !f.hidden } : f)),
    );
  };

  const moveField = async (key: string, dir: 1 | -1) => {
    const keys = fields.map((f) => f.key).filter((k) => k !== key);
    const from = fields.findIndex((f) => f.key === key);
    const to = Math.max(0, Math.min(keys.length, from + dir));
    keys.splice(to, 0, key);
    const api = await getApi();
    await api.reorderFields(datasetId, keys);
    setFields((prev) =>
      prev
        .slice()
        .sort((a, b) => keys.indexOf(a.key) - keys.indexOf(b.key))
        .map((f, i) => ({ ...f, ordinal: i })),
    );
    setRefreshKey((v) => v + 1);
  };

  const copySelectedRows = async () => {
    const api = await getApi();
    const ids = [...selectedIds].slice(0, 200);
    const parts: string[] = [];
    for (const id of ids) {
      const detail = await api.getRecord(id);
      if (detail) {
        parts.push(
          detail.values
            .filter((v) => v.text != null)
            .map((v) => `${v.label}: ${v.text}`)
            .join("\n"),
        );
      }
    }
    if (await copyText(parts.join("\n\n"))) toast.push(t("copied"), "success");
  };

  const deleteSelected = async () => {
    const api = await getApi();
    await Promise.allSettled([...selectedIds].map((id) => api.deleteRecord(id)));
    setSelectedIds(new Set());
    setRefreshKey((v) => v + 1);
    toast.push(t("deleted"), "success");
  };

  const visibleCount = useMemo(() => fields.filter((f) => !f.hidden).length, [fields]);

  if (loading && !dataset) {
    return (
      <div style={{ display: "flex", gap: 10, alignItems: "center", padding: 24 }}>
        <Spinner />
        <span>{t("loading")}</span>
      </div>
    );
  }
  if (error || !dataset) {
    return (
      <div style={{ padding: 20 }}>
        <ErrorState message={error ?? t("errorTitle")} onRetry={() => void load()} />
      </div>
    );
  }

  return (
    <div className="window-shell">
      <div className="window-header">
        <div className="window-title-row">
          <span className="brand-mark" style={{ width: 34, height: 34, borderRadius: 10 }} aria-hidden="true">
            <TableIcon size={18} />
          </span>
          <div style={{ flex: 1, minWidth: 0 }}>
            <div className="window-title" style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
              {dataset.name}
            </div>
            <div className="breadcrumb">
              <span>{dataset.sourceName}</span>
              <span aria-hidden="true">/</span>
              <span>{dataset.collectionName}</span>
              <span aria-hidden="true">/</span>
              <span>{dataset.name}</span>
            </div>
          </div>
          {dataset.canWrite ? (
            <Badge tone="primary">{t("writeBackNote")}</Badge>
          ) : (
            <Badge tone="neutral">{t("readOnly")}</Badge>
          )}
          {selectedIds.size > 0 ? <Badge tone="info">{selectedIds.size} {t("selected")}</Badge> : null}
        </div>

        <div className="dataset-toolbar">
          <span className="search-inline" style={{ flex: "1 1 240px", maxWidth: 420 }}>
            <SearchIcon size={16} />
            <input
              value={searchText}
              placeholder={t("searchInDataset")}
              aria-label={t("searchInDataset")}
              onChange={(e) => setSearchText(e.target.value)}
            />
          </span>
          <Button small variant="ghost" onClick={() => setAddOpen(true)}>
            <PlusIcon size={15} />
            {t("addRecord")}
          </Button>
          <Button small variant="ghost" onClick={() => setExportOpen(true)}>
            <DownloadIcon size={15} />
            {t("export")}
          </Button>
          <Button
            small
            variant="ghost"
            disabled={selectedIds.size === 0}
            onClick={() => void copySelectedRows()}
          >
            {t("copy")}
          </Button>
          <Button
            small
            variant="dangerGhost"
            disabled={selectedIds.size === 0}
            onClick={() => setConfirmDelete(true)}
          >
            <TrashIcon size={15} />
            {t("delete")}
          </Button>
          <Button
            small
            variant={showFields ? "primary" : "ghost"}
            onClick={() => setShowFields((v) => !v)}
            aria-expanded={showFields}
          >
            <EyeIcon size={15} />
            {t("fieldsPanel")}
          </Button>
          <IconButton label={t("refreshSync")} onClick={() => setRefreshKey((v) => v + 1)}>
            <RefreshIcon size={17} />
          </IconButton>
          <span className="toolbar-spacer" />
          <span style={{ color: "var(--muted)", fontSize: "var(--fs-small)" }}>
            <FilterIcon size={13} /> {formatCount(total, lang)} {t("records")}
          </span>
        </div>
      </div>

      <div className="dataset-body">
        <div className="dataset-main">
          <DatasetTable
            datasetId={dataset.id}
            fields={fields}
            searchText={debouncedSearch}
            sort={sort}
            onSortChange={setSort}
            selectedIds={selectedIds}
            onToggleSelect={toggleSelect}
            onToggleSelectMany={toggleSelectMany}
            onOpenRecord={(id) => void openRecord(id)}
            refreshKey={refreshKey}
            pinnedKeys={pinnedKeys}
            focusRecordId={focusRecordId}
            onTotalChange={setTotal}
          />
          <div className="window-footer">
            <span>
              {t("records")}: <b className="num">{formatCount(total, lang)}</b>
            </span>
            <span>
              {t("fieldsPanel")}: <b className="num">{visibleCount}/{fields.length}</b>
            </span>
            <span>
              {t("selected")}: <b className="num">{selectedIds.size}</b>
            </span>
            <span style={{ color: "var(--muted)" }}>
              {dataset.canWrite ? t("writeBackNote") : t("localOnlyNote")}
            </span>
            <span className="toolbar-spacer" />
            <span className="ltr-value" style={{ color: "var(--muted)" }}>
              {dataset.sourceName} • {dataset.format.toUpperCase()}
            </span>
          </div>
        </div>
        {showFields ? (
          <FieldsPanel
            fields={fields}
            pinnedKeys={pinnedKeys}
            onToggleHidden={(f) => void toggleHidden(f)}
            onTogglePin={(k) => void togglePin(k)}
            onMove={(k, d) => void moveField(k, d)}
            onClose={() => setShowFields(false)}
          />
        ) : null}
      </div>

      <ExportDialog
        open={exportOpen}
        onClose={() => setExportOpen(false)}
        datasetIds={selectedIds.size ? [] : [dataset.id]}
        recordIds={[...selectedIds]}
        singleDatasetId={dataset.id}
        defaultName={dataset.name}
      />
      <RecordEditorDialog
        open={addOpen}
        title={t("addRecordTitle")}
        fields={fields}
        onClose={() => setAddOpen(false)}
        onSubmit={async (values) => {
          const api = await getApi();
          const created = await api.addRecord(dataset.id, values);
          setAddOpen(false);
          setRefreshKey((v) => v + 1);
          toast.push(t("saved"), "success");
          void rowToText;
          void created;
        }}
      />
      <ConfirmDialog
        open={confirmDelete}
        title={t("delete")}
        message={t("deleteRecordConfirm")}
        danger
        onCancel={() => setConfirmDelete(false)}
        onConfirm={() => {
          setConfirmDelete(false);
          void deleteSelected();
        }}
      />
      <Dialog
        open={previewRecordId !== null}
        title={t("details")}
        onClose={() => setPreviewRecordId(null)}
        wide
      >
        {previewRecordId ? (
          <div style={{ minHeight: 420 }}>
            <RecordDetails
              recordId={previewRecordId}
              onClose={() => setPreviewRecordId(null)}
              onDeleted={() => setRefreshKey((v) => v + 1)}
            />
          </div>
        ) : null}
      </Dialog>
      {onCloseWindow && !embedded ? (
        <span className="sr-only">{t("close")}</span>
      ) : null}
      <span className="sr-only">{settings.language}</span>
    </div>
  );
}
