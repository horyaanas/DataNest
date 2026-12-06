import { useCallback, useEffect, useMemo, useState } from "react";
import { useT } from "../lib/i18n";
import { getApi } from "../lib/api";
import type { FieldSummary, RecordDetail } from "../lib/types";
import { copyText, cx, formatBadge, formatBadgeClass } from "../lib/utils";
import {
  ChevronLeftIcon,
  ChevronRightIcon,
  CopyIcon,
  DatabaseIcon,
  PencilIcon,
  SaveIcon,
  SearchIcon,
  TrashIcon,
} from "./Icon";
import {
  Badge,
  Button,
  ConfirmDialog,
  Dialog,
  EmptyState,
  ErrorState,
  IconButton,
  Spinner,
  useToast,
} from "./ui";
import { useSettings } from "../lib/settings";

function isConflictError(e: unknown): boolean {
  const msg = e instanceof Error ? e.message : String(e);
  return /changed on disk|SourceConflict/i.test(msg);
}

function tryPrettyJson(text: string): string | null {
  const t = text.trim();
  if (!(t.startsWith("{") || t.startsWith("["))) return null;
  try {
    return JSON.stringify(JSON.parse(t), null, 2);
  } catch {
    return null;
  }
}

export function RecordDetails({
  recordId,
  onClose,
  onDeleted,
}: {
  recordId: string;
  onClose?: () => void;
  onDeleted?: () => void;
}) {
  const { t } = useT();
  const toast = useToast();
  const { isTauri } = useSettings();
  const isRtl = document.documentElement.dir === "rtl";
  const PrevIcon = isRtl ? ChevronRightIcon : ChevronLeftIcon;
  const NextIcon = isRtl ? ChevronLeftIcon : ChevronRightIcon;

  const [detail, setDetail] = useState<RecordDetail | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [filterText, setFilterText] = useState("");
  const [editing, setEditing] = useState(false);
  const [editValues, setEditValues] = useState<Record<string, string>>({});
  const [savingKey, setSavingKey] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [conflict, setConflict] = useState<{ key: string; value: string | null } | null>(null);
  const [hasPrev, setHasPrev] = useState(false);
  const [hasNext, setHasNext] = useState(false);

  const load = useCallback(async (id: string) => {
    setLoading(true);
    setError(null);
    try {
      const api = await getApi();
      const found = await api.getRecord(id);
      if (!found) {
        setError(t("errorTitle"));
        setDetail(null);
        return;
      }
      setDetail(found);
      setEditValues(Object.fromEntries(found.values.map((v) => [v.key, v.text ?? ""])));
      // Neighbour availability by ordinal within the dataset.
      const prev = await api.recordsPage(found.datasetId, Math.max(0, found.ordinal - 1), 1);
      const next = await api.recordsPage(found.datasetId, found.ordinal + 1, 1);
      setHasPrev(found.ordinal > 0 && prev.rows.length > 0);
      setHasNext(next.rows.length > 0);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [t]);

  useEffect(() => {
    void load(recordId);
  }, [recordId, load]);

  const navigate = async (dir: 1 | -1) => {
    if (!detail) return;
    const api = await getApi();
    const page = await api.recordsPage(
      detail.datasetId,
      Math.max(0, detail.ordinal + dir),
      1,
    );
    if (page.rows[0]) {
      setEditing(false);
      void load(page.rows[0].id);
    }
  };

  const saveField = async (key: string, force = false) => {
    if (!detail) return;
    const raw = editValues[key] ?? "";
    const value = raw === "" ? null : raw;
    setSavingKey(key);
    try {
      const api = await getApi();
      const outcome = await api.updateRecordValue(detail.id, key, value, force);
      setDetail(outcome.detail);
      setEditValues(Object.fromEntries(outcome.detail.values.map((v) => [v.key, v.text ?? ""])));
      toast.push(
        outcome.writtenToSource
          ? `${t("saved")} — ${t("writeBackNote")}`
          : `${t("saved")} — ${t("localOnlyNote")}`,
        outcome.writtenToSource ? "success" : "warning",
      );
      if (!force) setConflict(null);
    } catch (e) {
      if (isConflictError(e) && !force) {
        setConflict({ key, value });
      } else {
        toast.push(e instanceof Error ? e.message : String(e), "error");
      }
    } finally {
      setSavingKey(null);
    }
  };

  const doCopy = async (text: string) => {
    if (await copyText(text)) toast.push(t("copied"), "success");
  };

  const visibleValues = useMemo(() => {
    if (!detail) return [];
    const needle = filterText.trim().toLowerCase();
    if (!needle) return detail.values;
    return detail.values.filter(
      (v) =>
        v.label.toLowerCase().includes(needle) ||
        (v.text ?? "").toLowerCase().includes(needle),
    );
  }, [detail, filterText]);

  if (loading) {
    return (
      <div style={{ display: "flex", gap: 10, alignItems: "center", padding: 24 }}>
        <Spinner />
        <span>{t("loading")}</span>
      </div>
    );
  }
  if (error || !detail) {
    return (
      <div style={{ padding: 20 }}>
        <ErrorState message={error ?? t("errorTitle")} onRetry={() => void load(recordId)} />
      </div>
    );
  }

  const allText = detail.values
    .filter((v) => v.text != null)
    .map((v) => `${v.label}: ${v.text}`)
    .join("\n");

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%", minHeight: 0 }}>
      <div style={{ padding: "var(--s-3) var(--s-5)", borderBottom: "1px solid var(--border)", display: "flex", flexDirection: "column", gap: "var(--s-2)" }}>
        <div style={{ display: "flex", alignItems: "center", gap: "var(--s-3)", flexWrap: "wrap" }}>
          <span className={`fmt-badge ${formatBadgeClass[detail.format] ?? "fmt-unknown"}`}>
            {formatBadge(detail.format)}
          </span>
          <h2 style={{ fontSize: "var(--fs-section)", flex: 1, minWidth: 0, overflowWrap: "anywhere" }}>
            {detail.title}
          </h2>
          {detail.dirty ? <Badge tone="warning">{t("unsavedChanges")}</Badge> : null}
          {detail.canWrite ? (
            <Badge tone="primary">{t("writeBackNote")}</Badge>
          ) : (
            <Badge tone="neutral">{t("readOnly")}</Badge>
          )}
        </div>
        <div className="breadcrumb">
          <span>{detail.sourceName}</span>
          <span aria-hidden="true">/</span>
          <span>{detail.collectionName}</span>
          <span aria-hidden="true">/</span>
          <span>{detail.datasetName}</span>
          {detail.sourceRow != null ? (
            <>
              <span aria-hidden="true">•</span>
              <span>
                {t("originalRow")} <span className="num">{detail.sourceRow + 1}</span>
              </span>
            </>
          ) : null}
        </div>
        <div style={{ display: "flex", gap: "var(--s-2)", flexWrap: "wrap", alignItems: "center" }}>
          <span className="search-inline" style={{ flex: "1 1 220px" }}>
            <SearchIcon size={16} />
            <input
              value={filterText}
              placeholder={t("searchWithin")}
              aria-label={t("searchWithin")}
              onChange={(e) => setFilterText(e.target.value)}
            />
          </span>
          <Button small variant={editing ? "primary" : "ghost"} onClick={() => setEditing((v) => !v)}>
            <PencilIcon size={14} />
            {t("edit")}
          </Button>
          <Button small variant="ghost" onClick={() => void doCopy(allText)}>
            <CopyIcon size={14} />
            {t("copyAll")}
          </Button>
          <Button
            small
            variant="ghost"
            onClick={() => void doCopy(JSON.stringify(Object.fromEntries(detail.values.map((v) => [v.label, v.text])), null, 2))}
          >
            {t("copyJson")}
          </Button>
          <Button small variant="dangerGhost" onClick={() => setConfirmDelete(true)}>
            <TrashIcon size={14} />
            {t("delete")}
          </Button>
          <span className="toolbar-spacer" />
          <IconButton label={t("prevRecord")} disabled={!hasPrev} onClick={() => void navigate(-1)}>
            <PrevIcon size={18} />
          </IconButton>
          <IconButton label={t("nextRecord")} disabled={!hasNext} onClick={() => void navigate(1)}>
            <NextIcon size={18} />
          </IconButton>
        </div>
        {!detail.canWrite ? (
          <p style={{ color: "var(--muted)", fontSize: "var(--fs-caption)" }}>{t("localOnlyNote")}</p>
        ) : (
          <p style={{ color: "var(--muted)", fontSize: "var(--fs-caption)" }}>{t("writeBackNote")}</p>
        )}
      </div>

      <div className="record-scroll">
        {visibleValues.length === 0 ? (
          <EmptyState icon={<DatabaseIcon size={30} />} title={t("noFields")} />
        ) : (
          <div className="detail-fields">
            {visibleValues.map((v) => {
              const edited = (editValues[v.key] ?? "") !== (v.text ?? "");
              const pretty = !editing && v.text ? tryPrettyJson(v.text) : null;
              return (
                <div key={v.key} className="detail-row">
                  <span className="detail-label">{v.label}</span>
                  {editing ? (
                    <span>
                      <input
                        className="input"
                        style={{ width: "100%" }}
                        value={editValues[v.key] ?? ""}
                        aria-label={`${t("editField")}: ${v.label}`}
                        onChange={(e) =>
                          setEditValues((prev) => ({ ...prev, [v.key]: e.target.value }))
                        }
                        onKeyDown={(e) => {
                          if (e.key === "Enter") void saveField(v.key);
                        }}
                      />
                    </span>
                  ) : pretty ? (
                    <span className="detail-value">
                      <pre>{pretty}</pre>
                    </span>
                  ) : (
                    <span
                      className={cx(
                        "detail-value",
                        v.text && /[\w.+-]+@[\w.-]+|\+?[\d\s-]{7,}/.test(v.text) && "ltr-value",
                      )}
                    >
                      {v.text ?? <span style={{ color: "var(--muted)" }}>{t("emptyValue")}</span>}
                    </span>
                  )}
                  <span className="detail-row-actions">
                    {editing && edited ? (
                      <IconButton
                        label={t("save")}
                        disabled={savingKey === v.key}
                        onClick={() => void saveField(v.key)}
                      >
                        {savingKey === v.key ? <Spinner /> : <SaveIcon size={16} />}
                      </IconButton>
                    ) : null}
                    <IconButton
                      label={t("copy")}
                      onClick={() => void doCopy(v.text ?? "")}
                    >
                      <CopyIcon size={15} />
                    </IconButton>
                  </span>
                </div>
              );
            })}
          </div>
        )}
      </div>

      <ConfirmDialog
        open={confirmDelete}
        title={t("delete")}
        message={t("deleteRecordConfirm")}
        danger
        onCancel={() => setConfirmDelete(false)}
        onConfirm={() => {
          setConfirmDelete(false);
          void (async () => {
            const api = await getApi();
            await api.deleteRecord(detail.id);
            toast.push(t("deleted"), "success");
            onDeleted?.();
            onClose?.();
          })();
        }}
      />
      <ConfirmDialog
        open={conflict !== null}
        title={t("conflictTitle")}
        message={t("conflictMessage")}
        confirmLabel={t("overwriteAnyway")}
        onCancel={() => setConflict(null)}
        onConfirm={() => {
          if (conflict) void saveField(conflict.key, true);
        }}
      />
      {!isTauri ? null : null}
    </div>
  );
}

export function RecordEditorDialog({
  open,
  title,
  fields,
  initial,
  onClose,
  onSubmit,
}: {
  open: boolean;
  title: string;
  fields: FieldSummary[];
  initial?: Record<string, string | null>;
  onClose: () => void;
  onSubmit: (values: Record<string, string | null>) => Promise<void>;
}) {
  const { t } = useT();
  const [values, setValues] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (open) {
      setValues(
        Object.fromEntries(fields.map((f) => [f.key, initial?.[f.key] ?? ""])),
      );
    }
  }, [open, fields, initial]);

  return (
    <Dialog
      open={open}
      title={title}
      onClose={onClose}
      wide
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("cancel")}
          </Button>
          <Button
            variant="primary"
            disabled={busy}
            onClick={() => {
              setBusy(true);
              void onSubmit(
                Object.fromEntries(
                  Object.entries(values).map(([k, v]) => [k, v === "" ? null : v]),
                ),
              ).finally(() => setBusy(false));
            }}
          >
            {t("save")}
          </Button>
        </>
      }
    >
      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(220px, 1fr))", gap: "var(--s-4)" }}>
        {fields.map((f) => (
          <label key={f.key}>
            <span className="field-label">{f.label}</span>
            <input
              className="input"
              style={{ width: "100%" }}
              value={values[f.key] ?? ""}
              onChange={(e) => setValues((prev) => ({ ...prev, [f.key]: e.target.value }))}
            />
          </label>
        ))}
      </div>
    </Dialog>
  );
}
