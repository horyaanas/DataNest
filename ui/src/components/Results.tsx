import { useMemo, useState } from "react";
import { useT } from "../lib/i18n";
import type { SearchHit, SearchSort } from "../lib/types";
import { copyText, cx, formatBadge, formatBadgeClass, highlightSegments } from "../lib/utils";
import {
  ChevronLeftIcon,
  ChevronRightIcon,
  CopyIcon,
  DatabaseIcon,
  DownloadIcon,
  ExternalIcon,
  GridIcon,
  ListIcon,
  MoreIcon,
  TableIcon,
  TrashIcon,
  XIcon,
} from "./Icon";
import { Badge, Button, IconButton, Menu, MenuItem, useToast } from "./ui";

export function HighlightText({ text, terms }: { text: string; terms: string[] }) {
  const segments = useMemo(() => highlightSegments(text, terms), [text, terms]);
  return (
    <>
      {segments.map((s, i) =>
        s.match ? <mark key={i}>{s.text}</mark> : <span key={i}>{s.text}</span>,
      )}
    </>
  );
}

function stripMarks(s: string): string {
  return s.replace(/<\/?mark>/gi, "");
}

export function queryTerms(query: string): string[] {
  const withoutQuotes = query.replace(/"/g, " ");
  return withoutQuotes
    .split(/\s+/)
    .map((s) => s.trim())
    .filter((s) => s && !/^(and|or)$/i.test(s));
}

function formattedHit(hit: SearchHit): string {
  return Object.entries(hit.values)
    .filter(([, v]) => v != null && v !== "")
    .map(([k, v]) => `${k}: ${v}`)
    .join("\n");
}

export function AdaptiveResultCard({
  hit,
  terms,
  selected,
  onToggleSelect,
  onOpenRecord,
  onOpenDataset,
}: {
  hit: SearchHit;
  terms: string[];
  selected: boolean;
  onToggleSelect: (id: string) => void;
  onOpenRecord: (id: string) => void;
  onOpenDataset: (id: string) => void;
}) {
  const { t } = useT();
  const toast = useToast();
  const [menuOpen, setMenuOpen] = useState(false);

  const entries = Object.entries(hit.values).filter(([, v]) => v != null && String(v).trim() !== "");
  const matchedFirst = [
    ...entries.filter(([k]) => hit.matchedFields.includes(k)),
    ...entries.filter(([k]) => !hit.matchedFields.includes(k)),
  ];
  const visible = matchedFirst
    .filter(([, v]) => v !== hit.title)
    .slice(0, 4);
  const snippet = stripMarks(hit.snippet ?? "");

  const doCopy = async (text: string) => {
    if (await copyText(text)) toast.push(t("copied"), "success");
  };

  return (
    <article className={cx("result-card", selected && "selected")}>
      <div className="result-card-head">
        <input
          type="checkbox"
          checked={selected}
          aria-label={hit.title}
          onChange={() => onToggleSelect(hit.recordId)}
          style={{ marginTop: 4, accentColor: "var(--primary)", width: 16, height: 16 }}
        />
        <span className={`fmt-badge ${formatBadgeClass[hit.format] ?? "fmt-unknown"}`}>
          {formatBadge(hit.format)}
        </span>
        <h3 className="result-title" onClick={() => onOpenRecord(hit.recordId)} title={hit.title}>
          <HighlightText text={hit.title} terms={terms} />
        </h3>
        <div className="menu-wrap">
          <IconButton label={t("details")} onClick={() => setMenuOpen((v) => !v)}>
            <MoreIcon size={18} />
          </IconButton>
          <Menu open={menuOpen} onClose={() => setMenuOpen(false)}>
            <MenuItem
              icon={<CopyIcon size={16} />}
              onClick={() => {
                setMenuOpen(false);
                void doCopy(Object.values(hit.values).find((v) => v) ?? "");
              }}
            >
              {t("copyCell")}
            </MenuItem>
            <MenuItem
              icon={<CopyIcon size={16} />}
              onClick={() => {
                setMenuOpen(false);
                void doCopy(formattedHit(hit));
              }}
            >
              {t("copyFormatted")}
            </MenuItem>
            <MenuItem
              icon={<CopyIcon size={16} />}
              onClick={() => {
                setMenuOpen(false);
                void doCopy(JSON.stringify(hit.values, null, 2));
              }}
            >
              {t("copyJson")}
            </MenuItem>
            <MenuItem
              icon={<ExternalIcon size={16} />}
              onClick={() => {
                setMenuOpen(false);
                onOpenDataset(hit.datasetId);
              }}
            >
              {t("openDataset")}
            </MenuItem>
          </Menu>
        </div>
      </div>

      <div className="result-meta">
        <span>{hit.sourceName}</span>
        <span aria-hidden="true">•</span>
        <span>{hit.datasetName}</span>
        {hit.canWrite ? (
          <Badge tone="primary">{t("writable")}</Badge>
        ) : (
          <Badge tone="neutral">{t("readOnly")}</Badge>
        )}
      </div>

      {visible.length ? (
        <div className="result-fields">
          {visible.map(([k, v]) => (
            <div key={k} className="result-field">
              <span className="result-field-label">{k}:</span>
              <span className={cx("result-field-value", /[\w.+-]+@[\w.-]+|\+?[\d\s-]{7,}/.test(String(v)) && "ltr-value")}>
                <HighlightText text={String(v)} terms={terms} />
              </span>
            </div>
          ))}
        </div>
      ) : snippet ? (
        <p className="result-snippet">
          <HighlightText text={snippet} terms={terms} />
        </p>
      ) : null}

      <div className="result-actions">
        <Button small variant="subtle" onClick={() => onOpenRecord(hit.recordId)}>
          {t("details")}
        </Button>
        <Button
          small
          variant="ghost"
          onClick={() => void doCopy(formattedHit(hit))}
        >
          <CopyIcon size={14} />
          {t("copyAll")}
        </Button>
        <Button small variant="ghost" onClick={() => onOpenDataset(hit.datasetId)}>
          <DatabaseIcon size={14} />
          {t("openDataset")}
        </Button>
      </div>
    </article>
  );
}

export function ResultListItem({
  hit,
  terms,
  selected,
  onToggleSelect,
  onOpenRecord,
}: {
  hit: SearchHit;
  terms: string[];
  selected: boolean;
  onToggleSelect: (id: string) => void;
  onOpenRecord: (id: string) => void;
}) {
  const { t } = useT();
  const snippet = stripMarks(hit.snippet ?? "");
  return (
    <div className={cx("list-result", selected && "selected")}>
      <input
        type="checkbox"
        checked={selected}
        aria-label={hit.title}
        onChange={() => onToggleSelect(hit.recordId)}
        style={{ accentColor: "var(--primary)", width: 16, height: 16 }}
      />
      <span className={`fmt-badge ${formatBadgeClass[hit.format] ?? "fmt-unknown"}`}>
        {formatBadge(hit.format)}
      </span>
      <div style={{ flex: 1, minWidth: 0 }}>
        <div style={{ fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          <HighlightText text={hit.title} terms={terms} />
        </div>
        {snippet ? (
          <div style={{ color: "var(--text-2)", fontSize: "var(--fs-small)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
            <HighlightText text={snippet} terms={terms} />
          </div>
        ) : null}
      </div>
      <span style={{ color: "var(--muted)", fontSize: "var(--fs-caption)", whiteSpace: "nowrap" }}>
        {hit.sourceName} / {hit.datasetName}
      </span>
      <Button small variant="subtle" onClick={() => onOpenRecord(hit.recordId)}>
        {t("details")}
      </Button>
    </div>
  );
}

const viewOptions = [
  { key: "cards", icon: <GridIcon size={15} />, labelKey: "viewCards" as const },
  { key: "table", icon: <TableIcon size={15} />, labelKey: "viewTable" as const },
  { key: "list", icon: <ListIcon size={15} />, labelKey: "viewList" as const },
];

export function ResultsToolbar({
  total,
  tookMs,
  view,
  onView,
  sort,
  onSort,
  pageSize,
  onPageSize,
  selectedCount,
  onExportSelected,
  onCopySelected,
  onDeleteSelected,
  onClearSelection,
}: {
  total: number;
  tookMs: number;
  view: "cards" | "table" | "list";
  onView: (v: "cards" | "table" | "list") => void;
  sort: SearchSort;
  onSort: (s: SearchSort) => void;
  pageSize: number;
  onPageSize: (n: number) => void;
  selectedCount: number;
  onExportSelected: () => void;
  onCopySelected: () => void;
  onDeleteSelected: () => void;
  onClearSelection: () => void;
}) {
  const { t, lang } = useT();
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "var(--s-3)" }}>
      <div className="results-toolbar">
        <span className="results-title">{t("results")}</span>
        <span className="results-count">
          {total} • {tookMs} {t("ms")}
        </span>
        <span className="toolbar-spacer" />
        <label style={{ display: "inline-flex", alignItems: "center", gap: 7, fontSize: "var(--fs-small)", color: "var(--text-2)" }}>
          {t("sort")}
          <select
            className="select"
            style={{ height: 32 }}
            value={sort}
            onChange={(e) => onSort(e.target.value as SearchSort)}
          >
            <option value="relevance">{t("relevance")}</option>
            <option value="dataset">{t("byDataset")}</option>
            <option value="newest">{t("newest")}</option>
          </select>
        </label>
        <label style={{ display: "inline-flex", alignItems: "center", gap: 7, fontSize: "var(--fs-small)", color: "var(--text-2)" }}>
          {t("pageSize")}
          <select
            className="select num"
            style={{ height: 32 }}
            value={pageSize}
            onChange={(e) => onPageSize(Number(e.target.value))}
          >
            {[25, 50, 100, 200].map((n) => (
              <option key={n} value={n}>
                {n}
              </option>
            ))}
          </select>
        </label>
        <div className="segmented" role="group" aria-label={t("results")}>
          {viewOptions.map((v) => (
            <button
              key={v.key}
              type="button"
              className={cx(view === v.key && "active")}
              onClick={() => onView(v.key as "cards" | "table" | "list")}
              title={t(v.labelKey)}
            >
              {v.icon}
              {lang === "ar" ? null : t(v.labelKey)}
            </button>
          ))}
        </div>
      </div>
      {selectedCount > 0 ? (
        <div className="bulk-bar">
          <strong>
            {selectedCount} {t("selected")}
          </strong>
          <Button small variant="primary" onClick={onExportSelected}>
            <DownloadIcon size={14} />
            {t("export")}
          </Button>
          <Button small variant="ghost" onClick={onCopySelected}>
            <CopyIcon size={14} />
            {t("copy")}
          </Button>
          <Button small variant="dangerGhost" onClick={onDeleteSelected}>
            <TrashIcon size={14} />
            {t("delete")}
          </Button>
          <span className="toolbar-spacer" />
          <IconButton label={t("clearSearch")} onClick={onClearSelection}>
            <XIcon size={16} />
          </IconButton>
        </div>
      ) : null}
    </div>
  );
}

export function SearchResultsTable({
  hits,
  terms,
  selectedIds,
  onToggleSelect,
  onOpenRecord,
}: {
  hits: SearchHit[];
  terms: string[];
  selectedIds: Set<string>;
  onToggleSelect: (id: string) => void;
  onOpenRecord: (id: string) => void;
}) {
  const { t } = useT();
  const columns = useMemo(() => {
    const keys: string[] = [];
    for (const h of hits) {
      for (const k of Object.keys(h.values)) {
        if (!keys.includes(k)) keys.push(k);
        if (keys.length >= 5) break;
      }
      if (keys.length >= 5) break;
    }
    return keys;
  }, [hits]);

  return (
    <div style={{ overflowX: "auto" }}>
      <table className="data-table">
        <thead>
          <tr>
            <th style={{ width: 44 }}>
              <span className="sr-only">{t("selectAllPage")}</span>
            </th>
            <th>{t("details")}</th>
            {columns.map((k) => (
              <th key={k}>{k}</th>
            ))}
            <th>{t("source")} / {t("dataset")}</th>
          </tr>
        </thead>
        <tbody>
          {hits.map((h) => (
            <tr key={h.recordId} className={cx(selectedIds.has(h.recordId) && "selected")}>
              <td>
                <input
                  type="checkbox"
                  checked={selectedIds.has(h.recordId)}
                  onChange={() => onToggleSelect(h.recordId)}
                  style={{ accentColor: "var(--primary)" }}
                />
              </td>
              <td
                style={{ fontWeight: 700, cursor: "pointer", maxWidth: 240, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}
                onClick={() => onOpenRecord(h.recordId)}
              >
                <HighlightText text={h.title} terms={terms} />
              </td>
              {columns.map((k) => (
                <td key={k} style={{ maxWidth: 220, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {h.values[k] ?? "—"}
                </td>
              ))}
              <td style={{ color: "var(--text-2)", whiteSpace: "nowrap" }}>
                {h.sourceName} / {h.datasetName}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function Pagination({
  total,
  page,
  pageSize,
  onPage,
}: {
  total: number;
  page: number;
  pageSize: number;
  onPage: (page: number) => void;
}) {
  const { t } = useT();
  const pages = Math.max(1, Math.ceil(total / pageSize));
  const isRtl = document.documentElement.dir === "rtl";
  const PrevIcon = isRtl ? ChevronRightIcon : ChevronLeftIcon;
  const NextIcon = isRtl ? ChevronLeftIcon : ChevronRightIcon;
  return (
    <div className="pagination">
      <Button small variant="ghost" disabled={page <= 1} onClick={() => onPage(page - 1)}>
        <PrevIcon size={15} />
        {t("previous")}
      </Button>
      <span className="page-info">
        {page} / {pages} • {total}
      </span>
      <Button small variant="ghost" disabled={page >= pages} onClick={() => onPage(page + 1)}>
        {t("next")}
        <NextIcon size={15} />
      </Button>
    </div>
  );
}
