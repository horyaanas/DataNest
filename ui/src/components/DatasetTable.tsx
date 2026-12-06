import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useT } from "../lib/i18n";
import { useSettings } from "../lib/settings";
import { getApi } from "../lib/api";
import type {
  FieldSummary,
  FilterSpec,
  RecordRow,
  SortSpec,
} from "../lib/types";
import { copyText, cx } from "../lib/utils";
import {
  ArrowDownIcon,
  ArrowUpIcon,
  EyeIcon,
  EyeOffIcon,
  PinIcon,
  SearchIcon,
} from "./Icon";
import {
  ConfirmDialog,
  EmptyState,
  IconButton,
  Spinner,
  useToast,
} from "./ui";
import { DatabaseIcon } from "./Icon";

const CHUNK = 200;
const CHECK_W = 48;

function defaultWidth(field: FieldSummary): number {
  const label = field.label.toLowerCase();
  if (label.includes("name") || label.includes("اسم") || label.includes("عنوان")) return 230;
  if (label.includes("email") || label.includes("بريد")) return 220;
  if (label.includes("phone") || label.includes("هاتف") || label.includes("جوال")) return 170;
  return 180;
}

export function DatasetTable({
  datasetId,
  fields,
  searchText,
  sort,
  onSortChange,
  selectedIds,
  onToggleSelect,
  onToggleSelectMany,
  onOpenRecord,
  refreshKey,
  pinnedKeys,
  focusRecordId,
  onTotalChange,
}: {
  datasetId: string;
  fields: FieldSummary[];
  searchText: string;
  sort: SortSpec | null;
  onSortChange: (s: SortSpec | null) => void;
  selectedIds: Set<string>;
  onToggleSelect: (id: string) => void;
  onToggleSelectMany: (ids: string[], select: boolean) => void;
  onOpenRecord: (id: string) => void;
  refreshKey: number;
  pinnedKeys: string[];
  focusRecordId?: string | null;
  onTotalChange?: (total: number) => void;
}) {
  const { t } = useT();
  const { settings } = useSettings();
  const toast = useToast();
  const rowHeight = settings.density === "compact" ? 32 : 40;
  const scrollRef = useRef<HTMLDivElement>(null);
  const [total, setTotal] = useState(0);
  const [cache, setCache] = useState<Map<number, RecordRow>>(new Map());
  const [loadingChunks, setLoadingChunks] = useState<Set<number>>(new Set());
  const [widths, setWidths] = useState<Record<string, number>>({});
  const [editing, setEditing] = useState<{ recordId: string; key: string; value: string } | null>(null);
  const [conflict, setConflict] = useState<{ recordId: string; key: string; value: string | null } | null>(null);
  const resizeRef = useRef<{ key: string; startX: number; startW: number; rtl: boolean } | null>(null);

  const filters: FilterSpec[] = useMemo(
    () =>
      searchText.trim()
        ? [{ key: "__any", op: "any_contains", value: searchText.trim() }]
        : [],
    [searchText],
  );
  const filtersKey = JSON.stringify(filters);
  const sortKey = sort ? `${sort.key}:${sort.descending}` : "";

  // Reset cache when dataset / sort / filter changes.
  useEffect(() => {
    setCache(new Map());
    setTotal(0);
    setEditing(null);
  }, [datasetId, filtersKey, sortKey, refreshKey]);

  const fetchChunk = useCallback(
    async (chunkStart: number) => {
      setLoadingChunks((prev) => {
        if (prev.has(chunkStart)) return prev;
        const next = new Set(prev);
        next.add(chunkStart);
        return next;
      });
      try {
        const api = await getApi();
        const page = await api.recordsPage(datasetId, chunkStart, CHUNK, sort, filters);
        setTotal(page.total);
        onTotalChange?.(page.total);
        setCache((prev) => {
          const next = new Map(prev);
          page.rows.forEach((row, i) => next.set(chunkStart + i, row));
          return next;
        });
      } catch (e) {
        toast.push(e instanceof Error ? e.message : String(e), "error");
      } finally {
        setLoadingChunks((prev) => {
          const next = new Set(prev);
          next.delete(chunkStart);
          return next;
        });
      }
    },
    [datasetId, sort, filters, toast, onTotalChange],
  );

  const visibleFields = fields.filter((f) => !f.hidden);
  const totalWidth =
    CHECK_W + visibleFields.reduce((sum, f) => sum + (widths[f.key] ?? defaultWidth(f)), 0);

  const pinnedOffsets = useMemo(() => {
    const offsets = new Map<string, number>();
    let acc = CHECK_W;
    for (const f of visibleFields) {
      if (pinnedKeys.includes(f.key)) {
        offsets.set(f.key, acc);
        acc += widths[f.key] ?? defaultWidth(f);
      }
    }
    return offsets;
  }, [visibleFields, pinnedKeys, widths]);

  const virtualizer = useVirtualizer({
    count: total,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowHeight,
    overscan: 12,
  });

  const virtualItems = virtualizer.getVirtualItems();

  // Fetch chunks covering the visible window.
  useEffect(() => {
    if (!virtualItems.length) return;
    const needed = new Set<number>();
    for (const item of virtualItems) {
      needed.add(Math.floor(item.index / CHUNK) * CHUNK);
    }
    for (const chunkStart of needed) {
      const hasAll = Array.from({ length: CHUNK }, (_, i) => chunkStart + i).every(
        (i) => cache.has(i) || i >= total,
      );
      if (!hasAll && total >= 0 && !loadingChunks.has(chunkStart)) {
        void fetchChunk(chunkStart);
      }
    }
  }, [virtualItems, cache, total, loadingChunks, fetchChunk]);

  // Initial chunk when the grid mounts with total=0.
  useEffect(() => {
    if (total === 0 && cache.size === 0) void fetchChunk(0);
  }, [total, cache.size, fetchChunk]);

  // Scroll to a focused record (e.g. from global search "navigate").
  useEffect(() => {
    if (!focusRecordId || sort || searchText.trim()) return;
    let cancelled = false;
    (async () => {
      const api = await getApi();
      const detail = await api.getRecord(focusRecordId);
      if (!cancelled && detail) {
        virtualizer.scrollToIndex(detail.ordinal, { align: "center" });
      }
    })();
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [focusRecordId]);

  const saveEdit = async (recordId: string, key: string, raw: string, force = false) => {
    try {
      const api = await getApi();
      await api.updateRecordValue(recordId, key, raw === "" ? null : raw, force);
      setEditing(null);
      setConflict(null);
      if (refreshKey !== undefined) {
        const page = await api.recordsPage(datasetId, 0, 1, sort, filters);
        void page;
      }
      // Refetch the edited chunk.
      setCache((prev) => {
        const next = new Map(prev);
        for (const [idx, row] of next) {
          if (row.id === recordId) {
            next.set(idx, { ...row, values: { ...row.values, [key]: raw === "" ? null : raw } });
          }
        }
        return next;
      });
      toast.push(t("saved"), "success");
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      if (/changed on disk|SourceConflict/i.test(msg) && !force) {
        setConflict({ recordId, key, value: raw === "" ? null : raw });
      } else {
        toast.push(msg, "error");
      }
    }
  };

  const onResizePointerDown = (key: string) => (e: React.PointerEvent) => {
    e.preventDefault();
    e.stopPropagation();
    const rtl = document.documentElement.dir === "rtl";
    resizeRef.current = {
      key,
      startX: e.clientX,
      startW: widths[key] ?? defaultWidth(visibleFields.find((f) => f.key === key)!),
      rtl,
    };
    const move = (ev: PointerEvent) => {
      const r = resizeRef.current;
      if (!r) return;
      const delta = (ev.clientX - r.startX) * (r.rtl ? -1 : 1);
      setWidths((prev) => ({ ...prev, [r.key]: Math.max(70, r.startW + delta) }));
    };
    const up = () => {
      resizeRef.current = null;
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };

  const headerSort = (field: FieldSummary) => {
    if (!sort || sort.key !== field.key) onSortChange({ key: field.key, descending: false });
    else if (!sort.descending) onSortChange({ key: field.key, descending: true });
    else onSortChange(null);
  };

  const visibleRowIds = virtualItems
    .map((i) => cache.get(i.index)?.id)
    .filter((x): x is string => Boolean(x));
  const allVisibleSelected =
    visibleRowIds.length > 0 && visibleRowIds.every((id) => selectedIds.has(id));

  if (visibleFields.length === 0) {
    return (
      <EmptyState
        icon={<DatabaseIcon size={30} />}
        title={t("noFields")}
      />
    );
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", flex: 1, minHeight: 0 }}>
      <div className="grid-scroll" ref={scrollRef}>
        <div className="grid-table" style={{ width: totalWidth, minWidth: "100%" }}>
          <div className="grid-head" role="row">
            <div className="grid-th grid-rownum" style={{ width: CHECK_W }} role="columnheader">
              <input
                type="checkbox"
                checked={allVisibleSelected}
                aria-label={t("selectAllPage")}
                onChange={(e) => onToggleSelectMany(visibleRowIds, e.target.checked)}
                style={{ accentColor: "var(--primary)", width: 15, height: 15 }}
              />
            </div>
            {visibleFields.map((f) => {
              const w = widths[f.key] ?? defaultWidth(f);
              const pinned = pinnedKeys.includes(f.key);
              const active = sort?.key === f.key;
              return (
                <div
                  key={f.key}
                  role="columnheader"
                  className={cx("grid-th", pinned && "pinned")}
                  style={{
                    width: w,
                    ...(pinned ? { insetInlineStart: pinnedOffsets.get(f.key) ?? CHECK_W } : {}),
                  }}
                  title={f.label}
                  onClick={() => headerSort(f)}
                >
                  <span style={{ overflow: "hidden", textOverflow: "ellipsis" }}>{f.label}</span>
                  {active ? (sort.descending ? <ArrowDownIcon size={13} /> : <ArrowUpIcon size={13} />) : null}
                  <span
                    className="col-resizer"
                    onPointerDown={onResizePointerDown(f.key)}
                    onClick={(e) => e.stopPropagation()}
                  />
                </div>
              );
            })}
          </div>

          <div style={{ height: total * rowHeight, position: "relative" }}>
            {virtualItems.map((item) => {
              const row = cache.get(item.index);
              const isSelected = row ? selectedIds.has(row.id) : false;
              return (
                <div
                  key={item.key}
                  className={cx("grid-row", isSelected && "selected", row?.dirty && "dirty")}
                  role="row"
                  style={{
                    transform: `translateY(${item.start}px)`,
                    height: rowHeight,
                    width: totalWidth,
                    minWidth: "100%",
                  }}
                >
                  <div className="grid-td grid-rownum" style={{ width: CHECK_W }}>
                    {row ? (
                      <input
                        type="checkbox"
                        checked={isSelected}
                        aria-label={row.values[visibleFields[0]?.key] ?? ""}
                        onChange={() => onToggleSelect(row.id)}
                        style={{ accentColor: "var(--primary)", width: 15, height: 15 }}
                      />
                    ) : (
                      <Spinner />
                    )}
                  </div>
                  {visibleFields.map((f) => {
                    const w = widths[f.key] ?? defaultWidth(f);
                    const pinned = pinnedKeys.includes(f.key);
                    const value = row?.values[f.key] ?? null;
                    const isEditing =
                      editing && row && editing.recordId === row.id && editing.key === f.key;
                    return (
                      <div
                        key={f.key}
                        className={cx("grid-td", pinned && "pinned", row?.dirty && "modified")}
                        style={{
                          width: w,
                          ...(pinned ? { insetInlineStart: pinnedOffsets.get(f.key) ?? CHECK_W } : {}),
                        }}
                        title={value ?? ""}
                        onDoubleClick={() => {
                          if (!row) return;
                          if (f.key === visibleFields[0]?.key) {
                            onOpenRecord(row.id);
                          } else {
                            setEditing({ recordId: row.id, key: f.key, value: value ?? "" });
                          }
                        }}
                        onClick={(e) => {
                          if (e.detail === 2) return;
                        }}
                      >
                        {!row ? (
                          <span className="skeleton" style={{ width: "70%", height: 12 }} />
                        ) : isEditing ? (
                          <input
                            className="cell-editor"
                            autoFocus
                            value={editing!.value}
                            onChange={(e) =>
                              setEditing((prev) => (prev ? { ...prev, value: e.target.value } : prev))
                            }
                            onBlur={() => {
                              if (editing!.value !== (value ?? "")) {
                                void saveEdit(editing!.recordId, editing!.key, editing!.value);
                              } else setEditing(null);
                            }}
                            onKeyDown={(e) => {
                              if (e.key === "Enter") (e.target as HTMLInputElement).blur();
                              if (e.key === "Escape") setEditing(null);
                            }}
                          />
                        ) : (
                          <span
                            className={cx(
                              value && /[\w.+-]+@[\w.-]+|\+?[\d\s-]{7,}/.test(value) && "ltr-value",
                            )}
                            style={{ overflow: "hidden", textOverflow: "ellipsis" }}
                            onContextMenu={(e) => {
                              e.preventDefault();
                              void copyText(value ?? "");
                            }}
                          >
                            {value ?? ""}
                          </span>
                        )}
                      </div>
                    );
                  })}
                </div>
              );
            })}
          </div>
        </div>
      </div>

      <ConfirmDialog
        open={conflict !== null}
        title={t("conflictTitle")}
        message={t("conflictMessage")}
        confirmLabel={t("overwriteAnyway")}
        onCancel={() => setConflict(null)}
        onConfirm={() => {
          if (conflict) void saveEdit(conflict.recordId, conflict.key, conflict.value ?? "", true);
        }}
      />
    </div>
  );
}

export function FieldsPanel({
  fields,
  pinnedKeys,
  onToggleHidden,
  onTogglePin,
  onMove,
  onClose,
}: {
  fields: FieldSummary[];
  pinnedKeys: string[];
  onToggleHidden: (field: FieldSummary) => void;
  onTogglePin: (key: string) => void;
  onMove: (key: string, dir: 1 | -1) => void;
  onClose: () => void;
}) {
  const { t } = useT();
  const [filter, setFilter] = useState("");
  const visible = fields.filter((f) =>
    f.label.toLowerCase().includes(filter.trim().toLowerCase()),
  );
  return (
    <aside className="fields-panel" aria-label={t("fieldsPanel")}>
      <div className="fields-panel-head">
        <span>{t("fieldsPanel")}</span>
        <IconButton label={t("close")} onClick={onClose}>
          <XIconInline />
        </IconButton>
      </div>
      <div style={{ padding: "var(--s-2) var(--s-3)" }}>
        <span className="search-inline" style={{ width: "100%" }}>
          <SearchIcon size={15} />
          <input
            value={filter}
            placeholder={t("searchWithin")}
            aria-label={t("fieldsPanel")}
            onChange={(e) => setFilter(e.target.value)}
          />
        </span>
      </div>
      <div className="fields-list">
        {visible.map((f) => {
          const pinned = pinnedKeys.includes(f.key);
          return (
            <div key={f.key} className="field-row">
              <span className="field-row-name" title={f.label}>
                {f.label}
                <span className="field-row-type"> • {f.valueType}</span>
              </span>
              <IconButton
                label={pinned ? t("unpinField") : t("pinField")}
                className={cx(pinned && "active")}
                onClick={() => onTogglePin(f.key)}
              >
                <PinIcon size={15} />
              </IconButton>
              <IconButton
                label={f.hidden ? t("showField") : t("hideField")}
                onClick={() => onToggleHidden(f)}
              >
                {f.hidden ? <EyeOffIcon size={15} /> : <EyeIcon size={15} />}
              </IconButton>
              <IconButton label={t("moveUp")} onClick={() => onMove(f.key, -1)}>
                <ArrowUpIcon size={14} />
              </IconButton>
              <IconButton label={t("moveDown")} onClick={() => onMove(f.key, 1)}>
                <ArrowDownIcon size={14} />
              </IconButton>
            </div>
          );
        })}
      </div>
    </aside>
  );
}

function XIconInline() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
      <path d="M18 6 6 18M6 6l12 12" />
    </svg>
  );
}

// Re-exported helper used by Dataset screen for copy actions.
export function rowToText(row: RecordRow, fields: FieldSummary[]): string {
  return fields
    .filter((f) => row.values[f.key] != null)
    .map((f) => `${f.label}: ${row.values[f.key]}`)
    .join("\n");
}
