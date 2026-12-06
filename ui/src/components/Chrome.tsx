import { useCallback, useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { useT } from "../lib/i18n";
import { useSettings } from "../lib/settings";
import { getApi } from "../lib/api";
import type {
  DashboardStats,
  Dataset,
  SavedFilter,
  SearchOptions,
  Source,
} from "../lib/types";
import { cx, formatBytes, formatCount } from "../lib/utils";
import {
  DatabaseIcon,
  FileIcon,
  FilterIcon,
  GlobeIcon,
  GridIcon,
  LayersIcon,
  LibraryIcon,
  LogoMark,
  MoonIcon,
  PlusIcon,
  SearchIcon,
  SettingsIcon,
  SunIcon,
  TableIcon,
  UploadIcon,
  XIcon,
  HomeIcon,
} from "./Icon";
import { Button, IconButton } from "./ui";

/* ---------------- App header ---------------- */

export function AppHeader({
  tab,
  onTab,
  onOpenSettings,
}: {
  tab: "home" | "library" | "settings";
  onTab: (tab: "home" | "library") => void;
  onOpenSettings: () => void;
}) {
  const { t, lang } = useT();
  const { settings, update, isTauri } = useSettings();

  const cycleTheme = () => {
    const next =
      settings.theme === "light" ? "dark" : settings.theme === "dark" ? "system" : "light";
    void update({ theme: next });
  };
  const themeIcon =
    settings.theme === "dark" ? <MoonIcon size={19} /> : settings.theme === "light" ? <SunIcon size={19} /> : <GlobeIcon size={19} />;

  return (
    <header className="app-header">
      <div className="brand">
        <span className="brand-mark" aria-hidden="true">
          <LogoMark size={22} />
        </span>
        <span className="brand-name">DataNest</span>
      </div>

      <nav className="nav-tabs" aria-label="DataNest">
        <button
          type="button"
          className={cx("nav-tab", tab === "home" && "active")}
          onClick={() => onTab("home")}
        >
          <span style={{ display: "inline-flex", alignItems: "center", gap: 7 }}>
            <HomeIcon size={16} />
            {t("home")}
          </span>
        </button>
        <button
          type="button"
          className={cx("nav-tab", tab === "library" && "active")}
          onClick={() => onTab("library")}
        >
          <span style={{ display: "inline-flex", alignItems: "center", gap: 7 }}>
            <LibraryIcon size={16} />
            {t("library")}
          </span>
        </button>
      </nav>

      <div className="header-actions">
        {!isTauri ? <span className="preview-badge">{t("previewMode")}</span> : null}
        <IconButton label={t("settings")} onClick={onOpenSettings}>
          <SettingsIcon size={19} />
        </IconButton>
        <IconButton
          label={lang === "ar" ? "English" : "العربية"}
          onClick={() => void update({ language: lang === "ar" ? "en" : "ar" })}
        >
          <GlobeIcon size={19} />
        </IconButton>
        <IconButton label={t("themeSystem")} onClick={cycleTheme}>
          {themeIcon}
        </IconButton>
      </div>
    </header>
  );
}

/* ---------------- Stats ---------------- */

export function StatCards({ stats, compact }: { stats: DashboardStats; compact?: boolean }) {
  const { t, lang } = useT();
  const cards: Array<{
    label: string;
    value: string;
    sub?: string;
    icon: ReactNode;
    bg: string;
    fg: string;
  }> = [
    {
      label: t("statFiles"),
      value: formatCount(stats.sourceCount, lang),
      sub: stats.missingSources > 0 ? `${formatCount(stats.missingSources, lang)} ${t("missing")}` : undefined,
      icon: <FileIcon size={22} />,
      bg: "color-mix(in srgb, var(--info) 14%, transparent)",
      fg: "var(--info)",
    },
    {
      label: t("statDatasets"),
      value: formatCount(stats.datasetCount, lang),
      icon: <LayersIcon size={22} />,
      bg: "color-mix(in srgb, var(--primary) 14%, transparent)",
      fg: "var(--primary)",
    },
    {
      label: t("statRecords"),
      value: formatCount(stats.recordCount, lang),
      sub: stats.dirtyRecords > 0 ? `${formatCount(stats.dirtyRecords, lang)} ${t("localEdits")}` : undefined,
      icon: <TableIcon size={22} />,
      bg: "color-mix(in srgb, var(--success) 14%, transparent)",
      fg: "var(--success)",
    },
    {
      label: t("statFields"),
      value: formatCount(stats.fieldCount, lang),
      icon: <GridIcon size={22} />,
      bg: "color-mix(in srgb, var(--warning) 16%, transparent)",
      fg: "var(--warning)",
    },
    {
      label: t("statSize"),
      value: formatBytes(stats.databaseBytes, lang),
      icon: <DatabaseIcon size={22} />,
      bg: "color-mix(in srgb, var(--secondary) 14%, transparent)",
      fg: "var(--secondary)",
    },
  ];
  return (
    <section className={cx("stats-row", compact && "compact")} aria-label={t("statRecords")}>
      {cards.map((c) => (
        <div key={c.label} className="stat-card">
          <span className="stat-icon" style={{ background: c.bg, color: c.fg }}>
            {c.icon}
          </span>
          <div className="stat-body">
            <div className="stat-label">{c.label}</div>
            <div className="stat-value">{c.value}</div>
            {c.sub ? <div className="stat-sub">{c.sub}</div> : null}
          </div>
        </div>
      ))}
    </section>
  );
}

/* ---------------- Import dropzone ---------------- */

export function ImportDropZone({
  onFiles,
  onAdvanced,
}: {
  onFiles: (paths: string[]) => void;
  onAdvanced?: () => void;
}) {
  const { t } = useT();
  const [dragging, setDragging] = useState(false);
  const dragCounter = useRef(0);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    (async () => {
      try {
        const { getCurrentWebview } = await import("@tauri-apps/api/webview");
        const fn = await getCurrentWebview().onDragDropEvent((event) => {
          if (cancelled) return;
          if (event.payload.type === "over" || event.payload.type === "enter") {
            dragCounter.current += 1;
            setDragging(true);
          } else if (event.payload.type === "leave") {
            dragCounter.current = Math.max(0, dragCounter.current - 1);
            if (dragCounter.current === 0) setDragging(false);
          } else if (event.payload.type === "drop") {
            dragCounter.current = 0;
            setDragging(false);
            onFiles(event.payload.paths);
          }
        });
        unlisten = fn;
      } catch {
        /* browser preview: HTML5 handlers below are decorative */
      }
    })();
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [onFiles]);

  const choose = useCallback(async () => {
    const api = await getApi();
    const paths = await api.pickFiles();
    if (paths.length) onFiles(paths);
  }, [onFiles]);

  return (
    <section
      className={cx("dropzone", dragging && "dragging")}
      onDragEnter={(e) => {
        e.preventDefault();
        dragCounter.current += 1;
        setDragging(true);
      }}
      onDragLeave={() => {
        dragCounter.current = Math.max(0, dragCounter.current - 1);
        if (dragCounter.current === 0) setDragging(false);
      }}
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault();
        dragCounter.current = 0;
        setDragging(false);
      }}
      aria-label={t("addFiles")}
    >
      <span className="dropzone-icon">
        <UploadIcon size={30} />
      </span>
      <div className="dropzone-title">{t("addFiles")}</div>
      <p className="dropzone-hint">{t("addFilesHint")}</p>
      <div style={{ display: "flex", gap: "var(--s-2)", flexWrap: "wrap", justifyContent: "center" }}>
        <Button variant="primary" onClick={choose}>
          <PlusIcon size={17} />
          {t("chooseFiles")}
        </Button>
        {onAdvanced ? (
          <Button variant="ghost" onClick={onAdvanced}>
            <FilterIcon size={16} />
            {t("advancedImport")}
          </Button>
        ) : null}
      </div>
      <div className="dropzone-formats">{t("supportedFormats")}</div>
    </section>
  );
}

/* ---------------- Global search ---------------- */

export function GlobalSearchBar({
  value,
  onChange,
  onClear,
  onToggleAdvanced,
  advancedOpen,
  inputRef,
}: {
  value: string;
  onChange: (v: string) => void;
  onClear: () => void;
  onToggleAdvanced: () => void;
  advancedOpen: boolean;
  inputRef?: React.Ref<HTMLInputElement>;
}) {
  const { t } = useT();
  return (
    <div className="search-bar" role="search">
      <SearchIcon size={21} />
      <input
        ref={inputRef}
        type="search"
        value={value}
        placeholder={t("searchPlaceholder")}
        aria-label={t("searchPlaceholder")}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape" && value) onClear();
        }}
      />
      {value ? (
        <IconButton label={t("clearSearch")} onClick={onClear}>
          <XIcon size={17} />
        </IconButton>
      ) : (
        <span className="search-kbd">Ctrl+K</span>
      )}
      <Button
        small
        variant={advancedOpen ? "primary" : "subtle"}
        onClick={onToggleAdvanced}
        aria-expanded={advancedOpen}
      >
        <FilterIcon size={15} />
        {t("advancedSearch")}
      </Button>
    </div>
  );
}

export function AdvancedSearchPanel({
  options,
  onChange,
  sources,
  datasets,
  savedFilters,
  onSaveFilter,
  onDeleteSavedFilter,
  onApplySavedFilter,
}: {
  options: SearchOptions;
  onChange: (o: SearchOptions) => void;
  sources: Source[];
  datasets: Dataset[];
  savedFilters: SavedFilter[];
  onSaveFilter: (name: string) => void;
  onDeleteSavedFilter: (id: string) => void;
  onApplySavedFilter: (f: SavedFilter) => void;
}) {
  const { t } = useT();
  const [filterName, setFilterName] = useState("");
  const sourceId = options.sourceIds[0] ?? "";
  const datasetOptions = sourceId
    ? datasets.filter((d) => d.sourceId === sourceId)
    : datasets;

  return (
    <div className="advanced-panel">
      <label>
        <span className="field-label">{t("searchMode")}</span>
        <select
          className="select"
          value={options.mode}
          onChange={(e) => onChange({ ...options, mode: e.target.value as SearchOptions["mode"] })}
        >
          <option value="full_text">{t("fullText")}</option>
          <option value="exact">{t("exact")}</option>
          <option value="partial">{t("partial")}</option>
          <option value="fuzzy">{t("fuzzy")}</option>
        </select>
      </label>

      <label>
        <span className="field-label">{t("source")}</span>
        <select
          className="select"
          value={sourceId}
          onChange={(e) =>
            onChange({
              ...options,
              sourceIds: e.target.value ? [e.target.value] : [],
              datasetIds: [],
            })
          }
        >
          <option value="">{t("allSources")}</option>
          {sources.map((s) => (
            <option key={s.id} value={s.id}>
              {s.displayName}
            </option>
          ))}
        </select>
      </label>

      <label>
        <span className="field-label">{t("dataset")}</span>
        <select
          className="select"
          value={options.datasetIds[0] ?? ""}
          onChange={(e) =>
            onChange({ ...options, datasetIds: e.target.value ? [e.target.value] : [] })
          }
        >
          <option value="">{t("allDatasets")}</option>
          {datasetOptions.map((d) => (
            <option key={d.id} value={d.id}>
              {d.sourceName} / {d.name}
            </option>
          ))}
        </select>
      </label>

      <label className="check-row" style={{ paddingBottom: 8 }}>
        <input
          type="checkbox"
          checked={options.arabicNormalize}
          onChange={(e) => onChange({ ...options, arabicNormalize: e.target.checked })}
        />
        {t("arabicNormalize")}
      </label>

      <div style={{ display: "flex", gap: "var(--s-2)", alignItems: "flex-end", flexWrap: "wrap" }}>
        <label>
          <span className="field-label">{t("saveFilter")}</span>
          <input
            className="input"
            style={{ width: 190 }}
            value={filterName}
            placeholder={t("filterNamePlaceholder")}
            onChange={(e) => setFilterName(e.target.value)}
          />
        </label>
        <Button
          variant="ghost"
          disabled={!filterName.trim()}
          onClick={() => {
            onSaveFilter(filterName.trim());
            setFilterName("");
          }}
        >
          {t("save")}
        </Button>
      </div>

      {savedFilters.length ? (
        <div className="saved-filters" style={{ flexBasis: "100%" }}>
          <span className="field-label" style={{ margin: 0 }}>
            {t("savedFilters")}:
          </span>
          {savedFilters.map((f) => (
            <span key={f.id} className="chip" style={{ paddingInlineEnd: 6 }}>
              <button
                type="button"
                style={{ border: 0, background: "transparent", color: "inherit", font: "inherit", cursor: "pointer", padding: 0 }}
                onClick={() => onApplySavedFilter(f)}
              >
                {f.name}
              </button>
              <IconButton label={t("delete")} onClick={() => onDeleteSavedFilter(f.id)}>
                <XIcon size={13} />
              </IconButton>
            </span>
          ))}
        </div>
      ) : null}
    </div>
  );
}
