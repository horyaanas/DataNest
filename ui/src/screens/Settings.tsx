import { useCallback, useEffect, useState } from "react";
import { useSettings } from "../lib/settings";
import { useT, type DictKey } from "../lib/i18n";
import { getApi } from "../lib/api";
import type {
  BackupInfo,
  DashboardStats,
  FormatCapabilities,
  OperationEntry,
} from "../lib/types";
import { formatBytes, formatCount, formatDateTime } from "../lib/utils";
import {
  DatabaseIcon,
  EyeIcon,
  GlobeIcon,
  HistoryIcon,
  InfoIcon,
  LayersIcon,
  MoonIcon,
  RefreshIcon,
  SaveIcon,
  SearchIcon,
  SettingsIcon,
  ShieldIcon,
  SunIcon,
} from "../components/Icon";
import {
  Badge,
  Button,
  ConfirmDialog,
  ErrorState,
  Spinner,
  useToast,
} from "../components/ui";

type SectionKey =
  | "appearance"
  | "language"
  | "search"
  | "io"
  | "data"
  | "backup"
  | "privacy"
  | "history"
  | "about";

const SECTIONS: Array<{ key: SectionKey; labelKey: DictKey; icon: typeof SettingsIcon }> = [
  { key: "appearance", labelKey: "appearance", icon: SunIcon },
  { key: "language", labelKey: "languageSection", icon: GlobeIcon },
  { key: "search", labelKey: "searchSection", icon: SearchIcon },
  { key: "io", labelKey: "ioSection", icon: SaveIcon },
  { key: "data", labelKey: "dataSection", icon: DatabaseIcon },
  { key: "backup", labelKey: "backupSection", icon: LayersIcon },
  { key: "privacy", labelKey: "privacySection", icon: ShieldIcon },
  { key: "history", labelKey: "historySection", icon: HistoryIcon },
  { key: "about", labelKey: "aboutSection", icon: InfoIcon },
];

function Row({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: React.ReactNode;
}) {
  return (
    <div className="setting-row">
      <div>
        <div style={{ fontWeight: 600 }}>{label}</div>
        {hint ? <div className="hint">{hint}</div> : null}
      </div>
      <div>{children}</div>
    </div>
  );
}

export function SettingsScreen() {
  const { t, lang } = useT();
  const { settings, update } = useSettings();
  const toast = useToast();
  const [section, setSection] = useState<SectionKey>("appearance");
  const [backups, setBackups] = useState<BackupInfo[]>([]);
  const [history, setHistory] = useState<OperationEntry[]>([]);
  const [stats, setStats] = useState<DashboardStats | null>(null);
  const [dbPath, setDbPath] = useState("");
  const [capabilities, setCapabilities] = useState<FormatCapabilities[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [restoreTarget, setRestoreTarget] = useState<BackupInfo | null>(null);
  const [diagnostics, setDiagnostics] = useState(false);
  const [busyBackup, setBusyBackup] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const api = await getApi();
      const [bks, hist, st, path, caps, map] = await Promise.all([
        api.listBackups(),
        api.operationHistory(60),
        api.getDashboardStats(),
        api.databasePath(),
        api.formatCapabilities(),
        api.getSettings(),
      ]);
      setBackups(bks);
      setHistory(hist);
      setStats(st);
      setDbPath(path);
      setCapabilities(caps);
      setDiagnostics(map.diagnostics === true);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const createBackup = async () => {
    setBusyBackup(true);
    try {
      const api = await getApi();
      await api.createBackup("manual", `${t("backupSection")} — ${formatDateTime(new Date().toISOString(), lang)}`);
      setBackups(await api.listBackups());
      toast.push(t("backedUp"), "success");
    } catch (e) {
      toast.push(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setBusyBackup(false);
    }
  };

  const verify = async (id: string) => {
    const api = await getApi();
    const ok = await api.verifyBackup(id);
    setBackups(await api.listBackups());
    toast.push(ok ? t("verified") : t("errorTitle"), ok ? "success" : "error");
  };

  const restore = async () => {
    if (!restoreTarget) return;
    try {
      const api = await getApi();
      await api.restoreBackup(restoreTarget.id);
      toast.push(t("restoredOk"), "success");
      setBackups(await api.listBackups());
    } catch (e) {
      toast.push(e instanceof Error ? e.message : String(e), "error");
    } finally {
      setRestoreTarget(null);
    }
  };

  const capLabel = (level: string) =>
    level === "supported" ? t("supported") : level === "planned" ? t("planned") : t("unsupported");

  const capTone = (level: string): "success" | "warning" | "neutral" =>
    level === "supported" ? "success" : level === "planned" ? "warning" : "neutral";

  return (
    <div className="page" style={{ maxWidth: 1100 }}>
      <div className="library-head">
        <h1 className="page-title">{t("settings")}</h1>
      </div>

      {error ? <ErrorState message={error} onRetry={() => void load()} /> : null}

      <div className="settings-layout">
        <nav className="settings-nav" aria-label={t("settings")}>
          {SECTIONS.map((s) => {
            const Icon = s.icon;
            return (
              <button
                key={s.key}
                type="button"
                className={section === s.key ? "active" : undefined}
                onClick={() => setSection(s.key)}
              >
                <Icon size={17} />
                {t(s.labelKey)}
              </button>
            );
          })}
        </nav>

        <div>
          {loading ? (
            <div style={{ display: "flex", gap: 10, alignItems: "center" }}>
              <Spinner /> {t("loading")}
            </div>
          ) : section === "appearance" ? (
            <div className="settings-card">
              <h3>{t("appearance")}</h3>
              <Row label={t("appearance")}>
                <div className="segmented">
                  <button type="button" className={settings.theme === "light" ? "active" : ""} onClick={() => void update({ theme: "light" })}>
                    <SunIcon size={15} /> {t("themeLight")}
                  </button>
                  <button type="button" className={settings.theme === "dark" ? "active" : ""} onClick={() => void update({ theme: "dark" })}>
                    <MoonIcon size={15} /> {t("themeDark")}
                  </button>
                  <button type="button" className={settings.theme === "system" ? "active" : ""} onClick={() => void update({ theme: "system" })}>
                    <RefreshIcon size={15} /> {t("themeSystem")}
                  </button>
                </div>
              </Row>
              <Row label={t("density")}>
                <div className="segmented">
                  <button type="button" className={settings.density === "comfortable" ? "active" : ""} onClick={() => void update({ density: "comfortable" })}>
                    {t("densityComfortable")}
                  </button>
                  <button type="button" className={settings.density === "compact" ? "active" : ""} onClick={() => void update({ density: "compact" })}>
                    {t("densityCompact")}
                  </button>
                </div>
              </Row>
              <Row label={t("fontSize")}>
                <div className="segmented">
                  <button type="button" className={settings.fontScale === "normal" ? "active" : ""} onClick={() => void update({ fontScale: "normal" })}>
                    {t("fontNormal")}
                  </button>
                  <button type="button" className={settings.fontScale === "large" ? "active" : ""} onClick={() => void update({ fontScale: "large" })}>
                    {t("fontLarge")}
                  </button>
                </div>
              </Row>
            </div>
          ) : section === "language" ? (
            <div className="settings-card">
              <h3>{t("languageSection")}</h3>
              <Row label={t("languageSection")}>
                <div className="segmented">
                  <button type="button" className={settings.language === "ar" ? "active" : ""} onClick={() => void update({ language: "ar" })}>
                    العربية (RTL)
                  </button>
                  <button type="button" className={settings.language === "en" ? "active" : ""} onClick={() => void update({ language: "en" })}>
                    English (LTR)
                  </button>
                </div>
              </Row>
              <Row label={t("viewCards")} hint={t("results")}>
                <div className="segmented">
                  {(["cards", "table", "list"] as const).map((v) => (
                    <button
                      key={v}
                      type="button"
                      className={settings.resultsView === v ? "active" : ""}
                      onClick={() => void update({ resultsView: v })}
                    >
                      {v === "cards" ? t("viewCards") : v === "table" ? t("viewTable") : t("viewList")}
                    </button>
                  ))}
                </div>
              </Row>
            </div>
          ) : section === "search" ? (
            <div className="settings-card">
              <h3>{t("searchSection")}</h3>
              <Row label={t("arabicNormalize")}>
                <input
                  type="checkbox"
                  checked={settings.arabicNormalize}
                  onChange={(e) => void update({ arabicNormalize: e.target.checked })}
                  style={{ width: 18, height: 18, accentColor: "var(--primary)" }}
                />
              </Row>
              <Row label={t("searchMode")}>
                <select
                  className="select"
                  value={settings.defaultSearchMode}
                  onChange={(e) =>
                    void update({ defaultSearchMode: e.target.value as typeof settings.defaultSearchMode })
                  }
                >
                  <option value="full_text">{t("fullText")}</option>
                  <option value="exact">{t("exact")}</option>
                  <option value="partial">{t("partial")}</option>
                  <option value="fuzzy">{t("fuzzy")}</option>
                </select>
              </Row>
              <Row label={t("pageSize")}>
                <select
                  className="select num"
                  value={settings.pageSize}
                  onChange={(e) => void update({ pageSize: Number(e.target.value) })}
                >
                  {[25, 50, 100, 200].map((n) => (
                    <option key={n} value={n}>
                      {n}
                    </option>
                  ))}
                </select>
              </Row>
            </div>
          ) : section === "io" ? (
            <div className="settings-card">
              <h3>{t("ioSection")}</h3>
              <Row label={t("wizTrim")}>
                <input
                  type="checkbox"
                  checked={settings.trimWhitespace}
                  onChange={(e) => void update({ trimWhitespace: e.target.checked })}
                  style={{ width: 18, height: 18, accentColor: "var(--primary)" }}
                />
              </Row>
              <Row label={t("wizTypes")}>
                <input
                  type="checkbox"
                  checked={settings.typeDetection}
                  onChange={(e) => void update({ typeDetection: e.target.checked })}
                  style={{ width: 18, height: 18, accentColor: "var(--primary)" }}
                />
              </Row>
              <Row label={t("wizFlatten")}>
                <input
                  type="checkbox"
                  checked={settings.flattenJson}
                  onChange={(e) => void update({ flattenJson: e.target.checked })}
                  style={{ width: 18, height: 18, accentColor: "var(--primary)" }}
                />
              </Row>
              <Row label={t("wizDuplicates")}>
                <select
                  className="select"
                  value={settings.duplicatePolicy}
                  onChange={(e) =>
                    void update({ duplicatePolicy: e.target.value as typeof settings.duplicatePolicy })
                  }
                >
                  <option value="keep">{t("keepDuplicates")}</option>
                  <option value="skip">{t("skipDuplicates")}</option>
                </select>
              </Row>
              <Row label={t("wizEncoding")}>
                <select
                  className="select"
                  value={settings.exportEncoding}
                  onChange={(e) => void update({ exportEncoding: e.target.value })}
                >
                  <option value="utf-8-bom">UTF-8 BOM</option>
                  <option value="utf-8">UTF-8</option>
                  <option value="windows-1256">Windows-1256</option>
                  <option value="windows-1252">Windows-1252</option>
                </select>
              </Row>
              <Row label={t("wizDelimiter")}>
                <select
                  className="select"
                  value={settings.exportDelimiter}
                  onChange={(e) => void update({ exportDelimiter: e.target.value })}
                >
                  <option value=",">,</option>
                  <option value=";">;</option>
                  <option value={"\t"}>{"\t"}</option>
                  <option value="|">|</option>
                </select>
              </Row>
            </div>
          ) : section === "data" ? (
            <div className="settings-card">
              <h3>{t("dataSection")}</h3>
              <Row label={t("dbPath")} hint={t("storageUsed")}>
                <span className="ltr-value" style={{ fontSize: "var(--fs-small)", overflowWrap: "anywhere" }}>
                  {dbPath || "—"}
                </span>
              </Row>
              <Row label={t("storageUsed")}>
                <span className="num">{stats ? formatBytes(stats.databaseBytes, lang) : "—"}</span>
              </Row>
              <Row label={t("records")}>
                <span className="num">{stats ? formatCount(stats.recordCount, lang) : "—"}</span>
              </Row>
              <Row label={t("integrityOk")} hint={t("backupSection")}>
                <Badge tone="success">
                  <ShieldIcon size={13} />
                  {t("verified")}
                </Badge>
              </Row>
            </div>
          ) : section === "backup" ? (
            <div className="settings-card">
              <h3>{t("backupSection")}</h3>
              <div>
                <Button variant="primary" disabled={busyBackup} onClick={() => void createBackup()}>
                  {busyBackup ? <Spinner /> : <SaveIcon size={16} />}
                  {t("createBackup")}
                </Button>
              </div>
              {backups.length === 0 ? (
                <p style={{ color: "var(--muted)" }}>—</p>
              ) : (
                backups.map((b) => (
                  <div key={b.id} className="file-row">
                    <DatabaseIcon size={18} />
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div style={{ fontWeight: 700 }}>{b.label}</div>
                      <div style={{ color: "var(--muted)", fontSize: "var(--fs-caption)" }}>
                        {formatDateTime(b.createdAt, lang)} • {formatBytes(b.sizeBytes, lang)} • v{b.schemaVersion}
                      </div>
                    </div>
                    <Badge tone={b.verified ? "success" : "neutral"}>
                      {b.verified ? t("verified") : t("notVerified")}
                    </Badge>
                    <Button small variant="ghost" onClick={() => void verify(b.id)}>
                      {t("verify")}
                    </Button>
                    <Button small variant="dangerGhost" onClick={() => setRestoreTarget(b)}>
                      {t("restore")}
                    </Button>
                  </div>
                ))
              )}
            </div>
          ) : section === "privacy" ? (
            <div className="settings-card">
              <h3>{t("privacySection")}</h3>
              <p style={{ lineHeight: 1.8 }}>
                <ShieldIcon size={16} /> {t("privacyText")}
              </p>
              <Row
                label={lang === "ar" ? "بيانات التشخيص" : "Diagnostics"}
                hint={lang === "ar" ? "اختياري ويبقى على جهازك" : "Optional and stays on your device"}
              >
                <input
                  type="checkbox"
                  checked={diagnostics}
                  onChange={(e) => {
                    setDiagnostics(e.target.checked);
                    void (async () => {
                      const api = await getApi();
                      await api.setSettings({ diagnostics: e.target.checked });
                    })();
                  }}
                  style={{ width: 18, height: 18, accentColor: "var(--primary)" }}
                />
              </Row>
              <p style={{ color: "var(--muted)", fontSize: "var(--fs-small)", lineHeight: 1.7 }}>
                <EyeIcon size={14} /> {t("localEdits")}: {stats ? formatCount(stats.dirtyRecords, lang) : "0"}
              </p>
            </div>
          ) : section === "history" ? (
            <div className="settings-card">
              <h3>{t("historySection")}</h3>
              {history.length === 0 ? (
                <p style={{ color: "var(--muted)" }}>—</p>
              ) : (
                history.map((h) => (
                  <div key={h.id} className="file-row">
                    <HistoryIcon size={17} />
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div style={{ fontWeight: 600 }}>{h.description}</div>
                      {h.detail ? (
                        <div style={{ color: "var(--muted)", fontSize: "var(--fs-caption)", overflowWrap: "anywhere" }}>
                          {h.detail}
                        </div>
                      ) : null}
                    </div>
                    <span style={{ color: "var(--muted)", fontSize: "var(--fs-caption)", whiteSpace: "nowrap" }}>
                      {formatDateTime(h.createdAt, lang)}
                    </span>
                    <Badge tone={h.status === "success" ? "success" : h.status === "error" ? "danger" : "warning"}>
                      {h.status}
                    </Badge>
                  </div>
                ))
              )}
            </div>
          ) : (
            <div className="settings-card">
              <h3>{t("aboutSection")}</h3>
              <p style={{ lineHeight: 1.8 }}>
                DataNest {t("version")} 1.0.0 — {t("libraryHint")}
              </p>
              <p style={{ color: "var(--text-2)", fontSize: "var(--fs-small)", lineHeight: 1.7 }}>
                Rust · Tauri 2 · React + TypeScript · SQLite FTS5 · TanStack Virtual
              </p>
              <h4 style={{ marginTop: 8 }}>{t("formatMatrix")}</h4>
              <div style={{ overflowX: "auto" }}>
                <table className="data-table">
                  <thead>
                    <tr>
                      <th>{t("colFormat")}</th>
                      <th>{t("colRead")}</th>
                      <th>{t("colWriteBack")}</th>
                      <th>{t("colExport")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {capabilities.map((c) => (
                      <tr key={c.format}>
                        <td>
                          <strong>{c.format.toUpperCase()}</strong>
                          <div style={{ color: "var(--muted)", fontSize: "var(--fs-caption)" }}>{c.notes}</div>
                        </td>
                        <td><Badge tone={capTone(c.read)}>{capLabel(c.read)}</Badge></td>
                        <td>
                          {c.writeBack.kind === "write_back" ? (
                            <Badge tone="success">{capLabel("supported")}</Badge>
                          ) : (
                            <span title={c.writeBack.reason}>
                              <Badge tone="neutral">
                                {c.writeBack.kind === "export_only" ? t("export") : t("readOnly")}
                              </Badge>
                            </span>
                          )}
                        </td>
                        <td><Badge tone={capTone(c.export)}>{capLabel(c.export)}</Badge></td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </div>
      </div>

      <ConfirmDialog
        open={restoreTarget !== null}
        title={t("restore")}
        message={t("restoreConfirm")}
        confirmLabel={t("restore")}
        danger
        onCancel={() => setRestoreTarget(null)}
        onConfirm={() => void restore()}
      />
    </div>
  );
}
