import { useCallback, useEffect, useMemo, useState } from "react";
import { useT } from "../lib/i18n";
import { useSettings } from "../lib/settings";
import { getApi } from "../lib/api";
import type {
  FileAnalysis,
  ImportItem,
  ImportOptions,
  ImportProgress,
  ImportReport,
} from "../lib/types";
import { defaultImportOptions } from "../lib/types";
import { cx, formatBadge, formatBadgeClass, formatBytes, formatCount, newJobId } from "../lib/utils";
import {
  AlertIcon,
  CheckIcon,
  FileIcon,
  PlusIcon,
  RefreshIcon,
  UploadIcon,
  XIcon,
} from "./Icon";
import { Badge, Button, Dialog, ErrorState, IconButton, ProgressBar, useToast } from "./ui";

const STEP_KEYS = ["wizFiles", "wizSheets", "wizPreview", "wizOptions", "wizExecute", "wizDone"] as const;

export function ImportWizard({
  open,
  onClose,
  initialPaths = [],
  onImported,
}: {
  open: boolean;
  onClose: () => void;
  initialPaths?: string[];
  onImported?: () => void;
}) {
  const { t, lang } = useT();
  const { settings } = useSettings();
  const toast = useToast();
  const [step, setStep] = useState(0);
  const [paths, setPaths] = useState<string[]>([]);
  const [analyses, setAnalyses] = useState<FileAnalysis[]>([]);
  const [analysing, setAnalysing] = useState(false);
  const [selections, setSelections] = useState<Record<string, Record<string, boolean>>>({});
  const [jsonChoices, setJsonChoices] = useState<Record<string, string>>({});
  const [xmlChoices, setXmlChoices] = useState<Record<string, string>>({});
  const [options, setOptions] = useState<ImportOptions>(defaultImportOptions);
  const [progress, setProgress] = useState<ImportProgress | null>(null);
  const [log, setLog] = useState<string[]>([]);
  const [report, setReport] = useState<ImportReport | null>(null);
  const [jobId, setJobId] = useState<string>("");

  const addPaths = useCallback(async (next: string[]) => {
    setPaths((prev) => Array.from(new Set([...prev, ...next])));
  }, []);

  const analyzeAll = useCallback(
    async (filePaths: string[]) => {
      if (!filePaths.length) {
        setAnalyses([]);
        return;
      }
      setAnalysing(true);
      try {
        const api = await getApi();
        const results = await api.analyzeFiles(filePaths, options);
        setAnalyses(results);
        setSelections((prev) => {
          const next = { ...prev };
          for (const a of results) {
            if (!next[a.path]) {
              const map: Record<string, boolean> = {};
              for (const s of a.sheets) map[s.selector] = true;
              if (a.jsonPaths.length && !a.sheets.length) map[a.jsonPaths[0]] = true;
              next[a.path] = map;
            }
          }
          return next;
        });
        setJsonChoices((prev) => {
          const next = { ...prev };
          for (const a of results) {
            if (!next[a.path] && a.jsonPaths.length) {
              next[a.path] = a.sheets[0]?.selector ?? a.jsonPaths[0];
            }
          }
          return next;
        });
        setXmlChoices((prev) => {
          const next = { ...prev };
          for (const a of results) {
            if (!next[a.path] && a.xmlRecordNodes.length) next[a.path] = a.xmlRecordNodes[0];
          }
          return next;
        });
      } catch (e) {
        toast.push(e instanceof Error ? e.message : String(e), "error");
      } finally {
        setAnalysing(false);
      }
    },
    [options, toast],
  );

  // Reset + analyse when opened with initial paths.
  useEffect(() => {
    if (!open) return;
    setStep(0);
    setReport(null);
    setProgress(null);
    setLog([]);
    setPaths(initialPaths);
    setOptions({
      ...defaultImportOptions(),
      flattenJson: settings.flattenJson,
      typeDetection: settings.typeDetection,
      duplicatePolicy: settings.duplicatePolicy,
      csv: {
        ...defaultImportOptions().csv,
        trimWhitespace: settings.trimWhitespace,
      },
    });
    if (initialPaths.length) void analyzeAll(initialPaths);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  useEffect(() => {
    if (!open) return;
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    (async () => {
      try {
        const { getCurrentWebview } = await import("@tauri-apps/api/webview");
        const fn = await getCurrentWebview().onDragDropEvent((event) => {
          if (!cancelled && event.payload.type === "drop") void addPaths(event.payload.paths);
        });
        unlisten = fn;
      } catch {
        /* browser preview */
      }
    })();
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [open, addPaths]);

  useEffect(() => {
    if (open && paths.length) void analyzeAll(paths);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [paths.join("|")]);

  const items: ImportItem[] = useMemo(() => {
    const out: ImportItem[] = [];
    for (const a of analyses) {
      if (a.format === "json" || a.format === "jsonl" || a.format === "ndjson") {
        const chosen = jsonChoices[a.path] ?? a.sheets[0]?.selector ?? "";
        out.push({
          path: a.path,
          format: a.format,
          selector: chosen,
          include: a.canImport,
          displayName: a.sheets[0]?.name ?? null,
        });
        continue;
      }
      if (a.format === "xml") {
        out.push({
          path: a.path,
          format: a.format,
          selector: xmlChoices[a.path] ?? a.xmlRecordNodes[0] ?? null,
          include: a.canImport,
          displayName: xmlChoices[a.path] ?? a.xmlRecordNodes[0] ?? null,
        });
        continue;
      }
      if (a.sheets.length) {
        const sel = selections[a.path] ?? {};
        for (const s of a.sheets) {
          out.push({
            path: a.path,
            format: a.format,
            selector: s.selector,
            include: sel[s.selector] !== false,
            displayName: s.name,
          });
        }
      } else {
        out.push({
          path: a.path,
          format: a.format,
          selector: null,
          include: a.canImport,
          displayName: null,
        });
      }
    }
    return out;
  }, [analyses, selections, jsonChoices, xmlChoices]);

  const includedCount = items.filter((i) => i.include).length;
  const canProceedSheets = includedCount > 0;

  const execute = async () => {
    const id = newJobId();
    setJobId(id);
    setStep(4);
    setLog([]);
    setProgress(null);
    try {
      const api = await getApi();
      const rep = await api.importPlan(
        { items, options: { ...options, jsonRecordPath: null, xmlRecordNode: null }, jobId: id },
        {
          jobId: id,
          onProgress: (p) => {
            setProgress(p);
            setLog((prev) => [...prev.slice(-60), p.message]);
          },
        },
      );
      setReport(rep);
      setStep(5);
      if (rep.cancelled) toast.push(t("importCancelled"), "warning");
      else toast.push(t("importedOk"), rep.errors.length ? "warning" : "success");
    } catch (e) {
      setLog((prev) => [...prev, e instanceof Error ? e.message : String(e)]);
      setStep(5);
    }
  };

  const cancelExecute = async () => {
    const api = await getApi();
    await api.cancelImport(jobId);
  };

  const close = () => {
    if (report && !report.cancelled) onImported?.();
    onClose();
  };

  const percent = progress
    ? progress.filesTotal > 0
      ? ((progress.filesDone + (progress.phase === "file-done" ? 0 : 0)) / progress.filesTotal) * 100
      : 0
    : 0;

  return (
    <Dialog
      open={open}
      title={t("advancedImport")}
      onClose={close}
      wide
      footer={
        <>
          {step === 0 ? (
            <>
              <Button variant="ghost" onClick={close}>
                {t("cancel")}
              </Button>
              <Button
                variant="primary"
                disabled={!paths.length || !analyses.some((a) => a.canImport)}
                onClick={() => setStep(1)}
              >
                {t("wizNext")}
              </Button>
            </>
          ) : step === 1 ? (
            <>
              <Button variant="ghost" onClick={() => setStep(0)}>
                {t("wizBack")}
              </Button>
              <Button variant="primary" disabled={!canProceedSheets} onClick={() => setStep(2)}>
                {t("wizNext")}
              </Button>
            </>
          ) : step === 2 ? (
            <>
              <Button variant="ghost" onClick={() => setStep(1)}>
                {t("wizBack")}
              </Button>
              <Button variant="primary" onClick={() => setStep(3)}>
                {t("wizNext")}
              </Button>
            </>
          ) : step === 3 ? (
            <>
              <Button variant="ghost" onClick={() => setStep(2)}>
                {t("wizBack")}
              </Button>
              <Button variant="primary" disabled={!canProceedSheets} onClick={() => void execute()}>
                <UploadIcon size={16} />
                {t("wizStart")} ({includedCount})
              </Button>
            </>
          ) : step === 4 ? (
            <Button variant="danger" onClick={() => void cancelExecute()}>
              {t("wizCancel")}
            </Button>
          ) : (
            <>
              <Button variant="ghost" onClick={close}>
                {t("close")}
              </Button>
              <Button
                variant="primary"
                onClick={() => {
                  setStep(0);
                  setPaths([]);
                  setAnalyses([]);
                  setSelections({});
                  setReport(null);
                }}
              >
                {t("wizImportMore")}
              </Button>
            </>
          )}
        </>
      }
    >
      <div className="wizard-steps" aria-label="Import wizard">
        {STEP_KEYS.map((key, i) => (
          <span
            key={key}
            className={cx("wizard-step", i === step && "active", i < step && "done")}
          >
            <span className="step-num">{i < step ? "✓" : i + 1}</span>
            {t(key)}
          </span>
        ))}
      </div>

      {step === 0 ? (
        <div style={{ display: "flex", flexDirection: "column", gap: "var(--s-3)" }}>
          <p style={{ color: "var(--text-2)" }}>{t("wizChoose")}</p>
          <div>
            <Button
              variant="primary"
              onClick={async () => {
                const api = await getApi();
                const picked = await api.pickFiles();
                if (picked.length) void addPaths(picked);
              }}
            >
              <PlusIcon size={16} />
              {t("chooseFiles")}
            </Button>
          </div>
          {analysing ? (
            <p style={{ display: "flex", gap: 8, alignItems: "center" }}>
              <RefreshIcon size={16} /> {t("loading")}
            </p>
          ) : null}
          {analyses.map((a) => (
            <div key={a.path} className="file-row">
              <span className={`fmt-badge ${formatBadgeClass[a.format] ?? "fmt-unknown"}`}>
                {formatBadge(a.format)}
              </span>
              <div style={{ flex: 1, minWidth: 0 }}>
                <div style={{ fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {a.fileName}
                </div>
                <div style={{ color: "var(--muted)", fontSize: "var(--fs-caption)" }}>
                  {formatBytes(a.sizeBytes, lang)}
                  {a.totalRows ? ` • ${formatCount(a.totalRows, lang)} ${t("rows")}` : ""}
                  {a.encoding ? ` • ${a.encoding}` : ""}
                </div>
                {a.error ? (
                  <div style={{ color: "var(--danger)", fontSize: "var(--fs-small)" }}>{a.error}</div>
                ) : null}
              </div>
              {a.canImport ? <Badge tone="success">{t("ready")}</Badge> : <Badge tone="danger">{t("error")}</Badge>}
              <IconButton
                label={t("delete")}
                onClick={() => {
                  setPaths((prev) => prev.filter((p) => p !== a.path));
                  setAnalyses((prev) => prev.filter((x) => x.path !== a.path));
                }}
              >
                <XIcon size={16} />
              </IconButton>
            </div>
          ))}
          {!paths.length ? (
            <div className="dropzone" style={{ padding: "var(--s-5)" }}>
              <span className="dropzone-icon">
                <UploadIcon size={26} />
              </span>
              <p className="dropzone-hint">{t("addFilesHint")}</p>
            </div>
          ) : null}
        </div>
      ) : null}

      {step === 1 ? (
        <div style={{ display: "flex", flexDirection: "column", gap: "var(--s-4)" }}>
          <p style={{ color: "var(--text-2)" }}>{t("wizSelectSheets")}</p>
          {analyses.map((a) => (
            <div key={a.path} style={{ display: "flex", flexDirection: "column", gap: "var(--s-2)" }}>
              <strong style={{ display: "flex", gap: 8, alignItems: "center" }}>
                <span className={`fmt-badge ${formatBadgeClass[a.format] ?? "fmt-unknown"}`}>
                  {formatBadge(a.format)}
                </span>
                {a.fileName}
                {a.error ? <Badge tone="danger">{a.error}</Badge> : null}
              </strong>

              {(a.format === "json" || a.format === "jsonl" || a.format === "ndjson") && a.jsonPaths.length > 1 ? (
                <label>
                  <span className="field-label">JSON path</span>
                  <select
                    className="select"
                    style={{ width: "100%" }}
                    value={jsonChoices[a.path] ?? ""}
                    onChange={(e) =>
                      setJsonChoices((prev) => ({ ...prev, [a.path]: e.target.value }))
                    }
                  >
                    {a.jsonPaths.map((p) => (
                      <option key={p || "(root)"} value={p}>
                        {p || "(root)"}
                      </option>
                    ))}
                  </select>
                </label>
              ) : null}

              {a.format === "xml" && a.xmlRecordNodes.length > 1 ? (
                <label>
                  <span className="field-label">XML record node</span>
                  <select
                    className="select"
                    style={{ width: "100%" }}
                    value={xmlChoices[a.path] ?? ""}
                    onChange={(e) =>
                      setXmlChoices((prev) => ({ ...prev, [a.path]: e.target.value }))
                    }
                  >
                    {a.xmlRecordNodes.map((n) => (
                      <option key={n} value={n}>
                        {n}
                      </option>
                    ))}
                  </select>
                </label>
              ) : null}

              {a.sheets.map((s) => {
                const checked = (selections[a.path]?.[s.selector] ?? true) && a.canImport;
                return (
                  <div key={s.selector} className="sheet-row">
                    <input
                      type="checkbox"
                      checked={checked}
                      disabled={!a.canImport}
                      aria-label={s.name}
                      onChange={(e) =>
                        setSelections((prev) => ({
                          ...prev,
                          [a.path]: { ...(prev[a.path] ?? {}), [s.selector]: e.target.checked },
                        }))
                      }
                      style={{ accentColor: "var(--primary)", width: 16, height: 16 }}
                    />
                    <FileIcon size={17} />
                    <strong style={{ flex: 1, minWidth: 140 }}>{s.name}</strong>
                    <span style={{ color: "var(--text-2)", fontSize: "var(--fs-small)" }}>
                      {formatCount(s.rows, lang)} {t("rows")} • {formatCount(s.columns, lang)} {t("columns")}
                    </span>
                    <Badge tone={s.hasHeaders ? "primary" : "neutral"}>
                      {s.hasHeaders ? t("hasHeaders") : t("noHeaders")}
                    </Badge>
                  </div>
                );
              })}
            </div>
          ))}
        </div>
      ) : null}

      {step === 2 ? (
        <div style={{ display: "flex", flexDirection: "column", gap: "var(--s-5)" }}>
          {analyses
            .filter((a) => a.canImport)
            .map((a) => {
              const included = items.filter((i) => i.path === a.path && i.include);
              const firstSheet = included[0]
                ? a.sheets.find((s) => s.selector === included[0].selector) ?? a.sheets[0]
                : a.sheets[0];
              const rows = firstSheet?.sampleRows ?? a.sampleRows;
              if (!rows?.length) return null;
              return (
                <div key={a.path}>
                  <strong>
                    {a.fileName}
                    {firstSheet ? ` — ${firstSheet.name}` : ""}
                  </strong>
                  <div style={{ overflowX: "auto", marginTop: "var(--s-2)" }}>
                    <table className="data-table">
                      <tbody>
                        {rows.slice(0, 8).map((r, ri) => (
                          <tr key={ri} style={ri === 0 && firstSheet?.hasHeaders ? { fontWeight: 700 } : undefined}>
                            {r.slice(0, 10).map((c, ci) => (
                              <td key={ci} style={{ maxWidth: 180, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                                {c || "—"}
                              </td>
                            ))}
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                </div>
              );
            })}
        </div>
      ) : null}

      {step === 3 ? (
        <div style={{ display: "flex", flexDirection: "column", gap: "var(--s-4)" }}>
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))", gap: "var(--s-4)" }}>
            <label>
              <span className="field-label">{t("wizEncoding")}</span>
              <select
                className="select"
                style={{ width: "100%" }}
                value={options.csv.encoding ?? ""}
                onChange={(e) =>
                  setOptions((o) => ({
                    ...o,
                    csv: { ...o.csv, encoding: e.target.value || null },
                  }))
                }
              >
                <option value="">{t("headerAuto")}</option>
                <option value="utf-8">UTF-8</option>
                <option value="utf-8-bom">UTF-8 BOM</option>
                <option value="windows-1256">Windows-1256</option>
                <option value="windows-1252">Windows-1252</option>
                <option value="utf-16le">UTF-16LE</option>
              </select>
            </label>
            <label>
              <span className="field-label">{t("wizDelimiter")}</span>
              <select
                className="select"
                style={{ width: "100%" }}
                value={options.csv.delimiter ?? ""}
                onChange={(e) =>
                  setOptions((o) => ({
                    ...o,
                    csv: { ...o.csv, delimiter: e.target.value || null },
                  }))
                }
              >
                <option value="">{t("headerAuto")}</option>
                <option value=",">,</option>
                <option value=";">;</option>
                <option value={"\t"}>{"\t"}</option>
                <option value="|">|</option>
              </select>
            </label>
            <label>
              <span className="field-label">{t("wizHeaderMode")}</span>
              <select
                className="select"
                style={{ width: "100%" }}
                value={options.csv.headerMode}
                onChange={(e) =>
                  setOptions((o) => ({
                    ...o,
                    csv: { ...o.csv, headerMode: e.target.value as ImportOptions["csv"]["headerMode"] },
                  }))
                }
              >
                <option value="auto">{t("headerAuto")}</option>
                <option value="present">{t("headerPresent")}</option>
                <option value="absent">{t("headerAbsent")}</option>
              </select>
            </label>
            <label>
              <span className="field-label">{t("wizDuplicates")}</span>
              <select
                className="select"
                style={{ width: "100%" }}
                value={options.duplicatePolicy}
                onChange={(e) =>
                  setOptions((o) => ({ ...o, duplicatePolicy: e.target.value as ImportOptions["duplicatePolicy"] }))
                }
              >
                <option value="keep">{t("keepDuplicates")}</option>
                <option value="skip">{t("skipDuplicates")}</option>
              </select>
            </label>
          </div>
          <div style={{ display: "flex", gap: "var(--s-5)", flexWrap: "wrap" }}>
            <label className="check-row">
              <input
                type="checkbox"
                checked={options.csv.trimWhitespace}
                onChange={(e) =>
                  setOptions((o) => ({ ...o, csv: { ...o.csv, trimWhitespace: e.target.checked } }))
                }
              />
              {t("wizTrim")}
            </label>
            <label className="check-row">
              <input
                type="checkbox"
                checked={options.flattenJson}
                onChange={(e) => setOptions((o) => ({ ...o, flattenJson: e.target.checked }))}
              />
              {t("wizFlatten")}
            </label>
            <label className="check-row">
              <input
                type="checkbox"
                checked={options.typeDetection}
                onChange={(e) => setOptions((o) => ({ ...o, typeDetection: e.target.checked }))}
              />
              {t("wizTypes")}
            </label>
          </div>
        </div>
      ) : null}

      {step === 4 ? (
        <div style={{ display: "flex", flexDirection: "column", gap: "var(--s-4)" }}>
          <ProgressBar value={percent} />
          <div style={{ display: "flex", gap: "var(--s-4)", flexWrap: "wrap", color: "var(--text-2)", fontSize: "var(--fs-small)" }}>
            <span>{progress?.message ?? t("loading")}</span>
            <span className="num">
              {progress ? `${progress.filesDone}/${progress.filesTotal}` : ""}
            </span>
            <span className="num">
              {progress ? `${formatCount(progress.records, lang)} ${t("records")}` : ""}
            </span>
          </div>
          <div className="log-box" aria-live="polite">
            {log.map((line, i) => (
              <div key={i}>{line}</div>
            ))}
          </div>
        </div>
      ) : null}

      {step === 5 ? (
        <div style={{ display: "flex", flexDirection: "column", gap: "var(--s-4)" }}>
          {report?.cancelled ? (
            <ErrorState message={t("importCancelled")} />
          ) : null}
          {report ? (
            <>
              <div style={{ display: "flex", gap: "var(--s-5)", flexWrap: "wrap" }}>
                <span>
                  <strong className="num">{formatCount(report.totalRecords, lang)}</strong> {t("records")}
                </span>
                <span>
                  <strong className="num">{report.datasets.length}</strong> {t("datasets")}
                </span>
                <span className="num">
                  {formatCount(report.durationMs, lang)} {t("ms")}
                </span>
              </div>
              {report.datasets.map((d) => (
                <div key={d.datasetId} className="file-row">
                  <CheckIcon size={17} />
                  <span style={{ flex: 1 }}>{d.name}</span>
                  <span className="num" style={{ color: "var(--text-2)" }}>
                    {formatCount(d.records, lang)} {t("records")} • {formatCount(d.fields, lang)} {t("columns")}
                  </span>
                </div>
              ))}
              {report.warnings.map((w, i) => (
                <p key={i} style={{ color: "var(--warning)", fontSize: "var(--fs-small)" }}>
                  <AlertIcon size={14} /> {w}
                </p>
              ))}
              {report.errors.map((e, i) => (
                <p key={i} style={{ color: "var(--danger)", fontSize: "var(--fs-small)" }}>
                  <AlertIcon size={14} /> {e}
                </p>
              ))}
            </>
          ) : (
            <ErrorState message={log[log.length - 1] ?? t("errorTitle")} />
          )}
        </div>
      ) : null}
    </Dialog>
  );
}

export function ImportWizardScreen({ initialPaths = [] }: { initialPaths?: string[] }) {
  const [closed, setClosed] = useState(false);
  if (closed) return null;
  return (
    <div style={{ padding: 20 }}>
      <ImportWizard open onClose={() => setClosed(true)} initialPaths={initialPaths} />
    </div>
  );
}
