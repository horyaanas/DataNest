import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useSettings } from "../lib/settings";
import { useT } from "../lib/i18n";
import { getApi } from "../lib/api";
import { useCtrlShortcut, useDebouncedValue } from "../lib/hooks";
import type {
  DashboardStats,
  Dataset,
  SavedFilter,
  SearchOptions,
  SearchPage,
  Source,
} from "../lib/types";
import { defaultSearchOptions } from "../lib/types";
import { copyText } from "../lib/utils";
import {
  AdvancedSearchPanel,
  GlobalSearchBar,
  ImportDropZone,
  StatCards,
} from "../components/Chrome";
import {
  AdaptiveResultCard,
  Pagination,
  queryTerms,
  ResultListItem,
  ResultsToolbar,
  SearchResultsTable,
} from "../components/Results";
import { ExportDialog } from "../components/ExportDialog";
import { RecordDetails } from "../components/RecordDetails";
import { DatasetScreen } from "./Dataset";
import {
  DatabaseIcon,
  SearchIcon,
} from "../components/Icon";
import {
  Button,
  ConfirmDialog,
  Dialog,
  EmptyState,
  ErrorState,
  useToast,
} from "../components/ui";

export function HomeScreen({
  onImport,
  refreshKey: externalRefresh,
}: {
  onImport: (paths?: string[]) => void;
  refreshKey?: number;
}) {
  const { t } = useT();
  const { settings, update } = useSettings();
  const toast = useToast();
  const [stats, setStats] = useState<DashboardStats | null>(null);
  const [statsError, setStatsError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const debouncedQuery = useDebouncedValue(query, 250);
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [searchOptions, setSearchOptions] = useState<SearchOptions>(() =>
    defaultSearchOptions(),
  );
  const [sources, setSources] = useState<Source[]>([]);
  const [datasets, setDatasets] = useState<Dataset[]>([]);
  const [savedFilters, setSavedFilters] = useState<SavedFilter[]>([]);
  const [results, setResults] = useState<SearchPage | null>(null);
  const [searching, setSearching] = useState(false);
  const [searchError, setSearchError] = useState<string | null>(null);
  const [page, setPage] = useState(1);
  const [sort, setSort] = useState<SearchOptions["sort"]>("relevance");
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [exportOpen, setExportOpen] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [previewRecordId, setPreviewRecordId] = useState<string | null>(null);
  const [previewDatasetId, setPreviewDatasetId] = useState<string | null>(null);
  const [localRefresh, setLocalRefresh] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  const pageSize = settings.pageSize;
  const view = settings.resultsView;
  const searchingNow = debouncedQuery.trim().length > 0;
  const refreshKey = localRefresh + (externalRefresh ?? 0);

  useEffect(() => {
    setSearchOptions((prev) => ({
      ...prev,
      mode: settings.defaultSearchMode,
      arabicNormalize: settings.arabicNormalize,
    }));
  }, [settings.defaultSearchMode, settings.arabicNormalize]);

  const loadStats = useCallback(async () => {
    try {
      const api = await getApi();
      const [s, srcs, dss, filters] = await Promise.all([
        api.getDashboardStats(),
        api.listSources({ text: null, formats: [], favoriteOnly: false, folderId: null, view: "grid" }),
        api.listDatasets(),
        api.listSavedFilters(),
      ]);
      setStats(s);
      setStatsError(null);
      setSources(srcs);
      setDatasets(dss);
      setSavedFilters(filters);
    } catch (e) {
      setStatsError(e instanceof Error ? e.message : String(e));
    }
  }, []);

  useEffect(() => {
    void loadStats();
  }, [loadStats, refreshKey]);

  useCtrlShortcut("k", () => inputRef.current?.focus());

  useEffect(() => {
    setPage(1);
    setSelectedIds(new Set());
  }, [debouncedQuery, searchOptions.mode, searchOptions.sourceIds.join(","), searchOptions.datasetIds.join(","), sort, pageSize]);

  useEffect(() => {
    if (!debouncedQuery.trim()) {
      setResults(null);
      setSearchError(null);
      setSearching(false);
      return;
    }
    let cancelled = false;
    setSearching(true);
    (async () => {
      try {
        const api = await getApi();
        const pageResult = await api.search(debouncedQuery, {
          ...searchOptions,
          sort,
          limit: pageSize,
          offset: (page - 1) * pageSize,
        });
        if (!cancelled) {
          setResults(pageResult);
          setSearchError(null);
        }
      } catch (e) {
        if (!cancelled) setSearchError(e instanceof Error ? e.message : String(e));
      } finally {
        if (!cancelled) setSearching(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [debouncedQuery, searchOptions, sort, page, pageSize, refreshKey]);

  const terms = useMemo(() => queryTerms(debouncedQuery), [debouncedQuery]);

  const toggleSelect = useCallback((id: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }, []);

  const openRecord = useCallback(async (id: string) => {
    const api = await getApi();
    if (api.isTauri) await api.openRecordWindow(id);
    else setPreviewRecordId(id);
  }, []);

  const openDataset = useCallback(
    async (id: string) => {
      const api = await getApi();
      if (api.isTauri) await api.openDatasetWindow(id);
      else setPreviewDatasetId(id);
    },
    [],
  );

  const saveFilter = async (name: string) => {
    const api = await getApi();
    await api.saveSavedFilter(
      name,
      debouncedQuery,
      JSON.stringify(searchOptions),
    );
    setSavedFilters(await api.listSavedFilters());
    toast.push(t("saved"), "success");
  };

  const applySavedFilter = (f: SavedFilter) => {
    setQuery(f.query);
    try {
      const parsed = JSON.parse(f.optionsJson) as SearchOptions;
      setSearchOptions({ ...defaultSearchOptions(), ...parsed });
    } catch {
      /* keep current options */
    }
    setAdvancedOpen(true);
  };

  const deleteSavedFilter = async (id: string) => {
    const api = await getApi();
    await api.deleteSavedFilter(id);
    setSavedFilters((prev) => prev.filter((x) => x.id !== id));
  };

  const copySelected = async () => {
    if (!results) return;
    const chosen = results.hits.filter((h) => selectedIds.has(h.recordId));
    const text = chosen
      .map((h) =>
        Object.entries(h.values)
          .filter(([, v]) => v != null)
          .map(([k, v]) => `${k}: ${v}`)
          .join("\n"),
      )
      .join("\n\n");
    if (await copyText(text)) toast.push(t("copied"), "success");
  };

  const deleteSelected = async () => {
    const api = await getApi();
    const ids = [...selectedIds];
    await Promise.allSettled(ids.map((id) => api.deleteRecord(id)));
    setSelectedIds(new Set());
    setLocalRefresh((v) => v + 1);
    toast.push(t("deleted"), "success");
  };

  const handleDroppedFiles = useCallback(
    (paths: string[]) => {
      if (paths.length) onImport(paths);
    },
    [onImport],
  );

  const hasSources = (stats?.sourceCount ?? 0) > 0;

  return (
    <div className="page">
      {stats ? <StatCards stats={stats} compact={searchingNow} /> : null}
      {statsError ? <ErrorState message={statsError} onRetry={() => void loadStats()} /> : null}

      {!searchingNow ? (
        <ImportDropZone
          onFiles={handleDroppedFiles}
          onAdvanced={() => onImport([])}
        />
      ) : null}

      <div className="search-shell">
        <GlobalSearchBar
          value={query}
          onChange={setQuery}
          onClear={() => setQuery("")}
          onToggleAdvanced={() => setAdvancedOpen((v) => !v)}
          advancedOpen={advancedOpen}
          inputRef={inputRef}
        />
        {advancedOpen ? (
          <AdvancedSearchPanel
            options={searchOptions}
            onChange={setSearchOptions}
            sources={sources}
            datasets={datasets}
            savedFilters={savedFilters}
            onSaveFilter={(name) => void saveFilter(name)}
            onDeleteSavedFilter={(id) => void deleteSavedFilter(id)}
            onApplySavedFilter={applySavedFilter}
          />
        ) : null}
      </div>

      {!searchingNow ? (
        hasSources ? null : stats ? (
          <EmptyState
            icon={<DatabaseIcon size={32} />}
            title={t("emptyLibrary")}
            hint={t("emptyLibraryHint")}
            action={
              <Button variant="primary" onClick={() => onImport([])}>
                {t("importNow")}
              </Button>
            }
          />
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            <div className="skeleton" style={{ height: 120 }} />
            <div className="skeleton" style={{ height: 52 }} />
          </div>
        )
      ) : searchError ? (
        <ErrorState message={searchError} />
      ) : searching && !results ? (
        <div className="cards-grid" aria-busy="true">
          {[0, 1, 2].map((i) => (
            <div key={i} className="skeleton" style={{ height: 168 }} />
          ))}
        </div>
      ) : results && results.hits.length === 0 ? (
        <EmptyState
          icon={<SearchIcon size={30} />}
          title={t("noResults")}
          hint={t("noResultsHint")}
          action={
            <Button
              variant="ghost"
              onClick={() => {
                setQuery("");
                setSearchOptions(defaultSearchOptions());
              }}
            >
              {t("clearSearch")}
            </Button>
          }
        />
      ) : results ? (
        <>
          <ResultsToolbar
            total={results.total}
            tookMs={results.tookMs}
            view={view}
            onView={(v) => void update({ resultsView: v })}
            sort={sort}
            onSort={setSort}
            pageSize={pageSize}
            onPageSize={(n) => void update({ pageSize: n })}
            selectedCount={selectedIds.size}
            onExportSelected={() => setExportOpen(true)}
            onCopySelected={() => void copySelected()}
            onDeleteSelected={() => setConfirmDelete(true)}
            onClearSelection={() => setSelectedIds(new Set())}
          />
          {view === "cards" ? (
            <div className="cards-grid">
              {results.hits.map((hit) => (
                <AdaptiveResultCard
                  key={hit.recordId}
                  hit={hit}
                  terms={terms}
                  selected={selectedIds.has(hit.recordId)}
                  onToggleSelect={toggleSelect}
                  onOpenRecord={(id) => void openRecord(id)}
                  onOpenDataset={(id) => void openDataset(id)}
                />
              ))}
            </div>
          ) : view === "list" ? (
            <div className="list-results">
              {results.hits.map((hit) => (
                <ResultListItem
                  key={hit.recordId}
                  hit={hit}
                  terms={terms}
                  selected={selectedIds.has(hit.recordId)}
                  onToggleSelect={toggleSelect}
                  onOpenRecord={(id) => void openRecord(id)}
                />
              ))}
            </div>
          ) : (
            <SearchResultsTable
              hits={results.hits}
              terms={terms}
              selectedIds={selectedIds}
              onToggleSelect={toggleSelect}
              onOpenRecord={(id) => void openRecord(id)}
            />
          )}
          <Pagination
            total={results.total}
            page={page}
            pageSize={pageSize}
            onPage={setPage}
          />
        </>
      ) : null}

      <ExportDialog
        open={exportOpen}
        onClose={() => setExportOpen(false)}
        datasetIds={[]}
        recordIds={[...selectedIds]}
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
              onDeleted={() => setLocalRefresh((v) => v + 1)}
            />
          </div>
        ) : null}
      </Dialog>
      <Dialog
        open={previewDatasetId !== null}
        title={t("dataset")}
        onClose={() => setPreviewDatasetId(null)}
        wide
      >
        {previewDatasetId ? (
          <div style={{ height: 560 }}>
            <DatasetScreen datasetId={previewDatasetId} embedded />
          </div>
        ) : null}
      </Dialog>
    </div>
  );
}
