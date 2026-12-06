import { useEffect, useMemo, useState } from "react";
import { useT } from "../lib/i18n";
import { useSettings } from "../lib/settings";
import { getApi } from "../lib/api";
import type {
  DataFormat,
  ExportOptions,
  FieldSummary,
} from "../lib/types";
import { defaultExportOptions } from "../lib/types";
import { formatBytes, formatCount } from "../lib/utils";
import { DownloadIcon } from "./Icon";
import { Button, Dialog, ErrorState, useToast } from "./ui";

const EXPORTABLE: DataFormat[] = [
  "xlsx", "ods", "csv", "tsv", "txt", "json", "jsonl", "ndjson", "xml", "vcf", "html", "sqlite",
];

const EXTENSION: Record<string, string> = {
  xlsx: "xlsx", ods: "ods", csv: "csv", tsv: "tsv", txt: "txt",
  json: "json", jsonl: "jsonl", ndjson: "ndjson", xml: "xml", vcf: "vcf", html: "html", sqlite: "sqlite",
};

export function ExportDialog({
  open,
  onClose,
  datasetIds,
  recordIds,
  singleDatasetId,
  defaultName = "datanest-export",
}: {
  open: boolean;
  onClose: () => void;
  datasetIds: string[];
  recordIds?: string[];
  singleDatasetId?: string;
  defaultName?: string;
}) {
  const { t, lang } = useT();
  const { settings } = useSettings();
  const toast = useToast();
  const [options, setOptions] = useState<ExportOptions>(defaultExportOptions);
  const [fields, setFields] = useState<FieldSummary[]>([]);
  const [chosenFields, setChosenFields] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [capabilities, setCapabilities] = useState<Record<string, string>>({});

  useEffect(() => {
    if (!open) return;
    setError(null);
    setOptions({
      ...defaultExportOptions(),
      encoding: settings.exportEncoding,
      delimiter: settings.exportDelimiter,
    });
    (async () => {
      const api = await getApi();
      try {
        const caps = await api.formatCapabilities();
        const map: Record<string, string> = {};
        for (const c of caps) map[c.format] = c.export;
        setCapabilities(map);
      } catch {
        /* Excel/CSV defaults remain available */
      }
      if (singleDatasetId) {
        try {
          const f = await api.datasetFields(singleDatasetId);
          setFields(f);
          setChosenFields(f.map((x) => x.key));
        } catch {
          setFields([]);
        }
      } else {
        setFields([]);
        setChosenFields([]);
      }
    })();
  }, [open, singleDatasetId, settings.exportEncoding, settings.exportDelimiter]);

  const availableFormats = useMemo(
    () => EXPORTABLE.filter((f) => capabilities[f] !== "unsupported"),
    [capabilities],
  );

  const ext = EXTENSION[options.format] ?? "csv";
  const isTextFormat = ["csv", "tsv", "txt"].includes(options.format);
  const isJson = ["json", "jsonl", "ndjson"].includes(options.format);

  const chooseDestination = async () => {
    const api = await getApi();
    const picked = await api.pickSavePath(`${defaultName}.${ext}`, ext);
    if (picked) setOptions((o) => ({ ...o, destination: picked }));
  };

  const run = async () => {
    if (!options.destination.trim()) {
      setError(t("chooseDestination"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const api = await getApi();
      const result = await api.exportData({
        datasetIds,
        recordIds: recordIds ?? [],
        fields:
          fields.length && chosenFields.length < fields.length ? chosenFields : [],
        options,
      });
      toast.push(
        `${t("exportedOk")} — ${formatCount(result.rows, lang)} ${t("records")} (${formatBytes(result.bytes, lang)})`,
        "success",
      );
      onClose();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      title={t("exportTitle")}
      onClose={onClose}
      wide
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={busy}>
            {t("cancel")}
          </Button>
          <Button variant="primary" onClick={() => void run()} disabled={busy || !options.destination.trim()}>
            <DownloadIcon size={16} />
            {t("export")}
          </Button>
        </>
      }
    >
      {error ? <ErrorState message={error} /> : null}

      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))", gap: "var(--s-4)" }}>
        <label>
          <span className="field-label">{t("exportFormat")}</span>
          <select
            className="select"
            style={{ width: "100%" }}
            value={options.format}
            onChange={(e) => setOptions((o) => ({ ...o, format: e.target.value as DataFormat }))}
          >
            {availableFormats.map((f) => (
              <option key={f} value={f}>
                {f.toUpperCase()}
              </option>
            ))}
          </select>
        </label>

        <label style={{ gridColumn: "span 2" }}>
          <span className="field-label">{t("exportDestination")}</span>
          <div style={{ display: "flex", gap: "var(--s-2)" }}>
            <input
              className="input ltr-value"
              style={{ flex: 1 }}
              value={options.destination}
              placeholder={t("chooseDestination")}
              onChange={(e) => setOptions((o) => ({ ...o, destination: e.target.value }))}
            />
            <Button variant="ghost" onClick={() => void chooseDestination()}>
              {t("chooseDestination")}
            </Button>
          </div>
        </label>
      </div>

      <div style={{ display: "flex", gap: "var(--s-5)", flexWrap: "wrap", alignItems: "center" }}>
        {!isJson ? (
          <label className="check-row">
            <input
              type="checkbox"
              checked={options.includeHeaders}
              onChange={(e) => setOptions((o) => ({ ...o, includeHeaders: e.target.checked }))}
            />
            {t("includeHeaders")}
          </label>
        ) : null}
        <label className="check-row">
          <input
            type="checkbox"
            checked={options.rtl}
            onChange={(e) => setOptions((o) => ({ ...o, rtl: e.target.checked }))}
          />
          RTL
        </label>
        {isJson ? (
          <label className="check-row">
            <input
              type="checkbox"
              checked={options.flattenJson}
              onChange={(e) => setOptions((o) => ({ ...o, flattenJson: e.target.checked }))}
            />
            {t("wizFlatten")}
          </label>
        ) : null}
      </div>

      {isTextFormat ? (
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(180px, 1fr))", gap: "var(--s-4)" }}>
          <label>
            <span className="field-label">{t("wizEncoding")}</span>
            <select
              className="select"
              style={{ width: "100%" }}
              value={options.encoding ?? "utf-8-bom"}
              onChange={(e) => setOptions((o) => ({ ...o, encoding: e.target.value }))}
            >
              <option value="utf-8-bom">UTF-8 BOM</option>
              <option value="utf-8">UTF-8</option>
              <option value="windows-1256">Windows-1256</option>
              <option value="windows-1252">Windows-1252</option>
            </select>
          </label>
          <label>
            <span className="field-label">{t("wizDelimiter")}</span>
            <select
              className="select"
              style={{ width: "100%" }}
              value={options.delimiter ?? ","}
              onChange={(e) => setOptions((o) => ({ ...o, delimiter: e.target.value }))}
            >
              <option value=",">,</option>
              <option value=";">;</option>
              <option value={"\t"}>{"\t"}</option>
              <option value="|">|</option>
            </select>
          </label>
        </div>
      ) : null}

      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))", gap: "var(--s-4)" }}>
        <label>
          <span className="field-label">{t("splitRows")}</span>
          <input
            className="input num"
            type="number"
            min={1}
            placeholder="—"
            value={options.splitRows ?? ""}
            onChange={(e) =>
              setOptions((o) => ({
                ...o,
                splitRows: e.target.value ? Number(e.target.value) : null,
              }))
            }
          />
        </label>
        <label>
          <span className="field-label">{t("dateFormat")}</span>
          <select
            className="select"
            style={{ width: "100%" }}
            value={options.dateFormat ?? ""}
            onChange={(e) => setOptions((o) => ({ ...o, dateFormat: e.target.value || null }))}
          >
            <option value="">ISO</option>
            <option value="%d/%m/%Y">%d/%m/%Y</option>
            <option value="%Y/%m/%d">%Y/%m/%d</option>
            <option value="%d-%m-%Y %H:%M">%d-%m-%Y %H:%M</option>
          </select>
        </label>
      </div>

      {fields.length > 1 ? (
        <div>
          <span className="field-label">{t("exportFields")}</span>
          <div style={{ display: "flex", flexWrap: "wrap", gap: "var(--s-3)" }}>
            {fields.map((f) => (
              <label key={f.key} className="check-row">
                <input
                  type="checkbox"
                  checked={chosenFields.includes(f.key)}
                  onChange={(e) =>
                    setChosenFields((prev) =>
                      e.target.checked ? [...prev, f.key] : prev.filter((k) => k !== f.key),
                    )
                  }
                />
                {f.label}
              </label>
            ))}
          </div>
        </div>
      ) : null}
    </Dialog>
  );
}
