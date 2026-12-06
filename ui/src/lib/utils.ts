import type { DataFormat } from "./types";

export function cx(...parts: Array<string | false | null | undefined>): string {
  return parts.filter(Boolean).join(" ");
}

export function formatBytes(bytes: number, lang: "ar" | "en"): string {
  if (!bytes) return "0 B";
  const units = lang === "ar" ? ["B", "KB", "MB", "GB"] : ["B", "KB", "MB", "GB"];
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  const locale = lang === "ar" ? "ar-EG" : "en-US";
  return `${v >= 100 ? Math.round(v) : v.toFixed(1)} ${units[i]}`;
}

export function formatCount(n: number, lang: "ar" | "en"): string {
  return new Intl.NumberFormat(lang === "ar" ? "ar-EG" : "en-US").format(n);
}

export function formatDateTime(iso: string | null, lang: "ar" | "en"): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return new Intl.DateTimeFormat(lang === "ar" ? "ar-EG" : "en-US", {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(d);
}

export function formatDateOnly(iso: string | null, lang: "ar" | "en"): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return new Intl.DateTimeFormat(lang === "ar" ? "ar-EG" : "en-US", {
    dateStyle: "medium",
  }).format(d);
}

export const formatBadgeClass: Record<string, string> = {
  xlsx: "fmt-xlsx",
  xls: "fmt-xls",
  xlsm: "fmt-xlsm",
  ods: "fmt-ods",
  csv: "fmt-csv",
  tsv: "fmt-csv",
  txt: "fmt-txt",
  json: "fmt-json",
  jsonl: "fmt-json",
  ndjson: "fmt-json",
  xml: "fmt-xml",
  vcf: "fmt-vcf",
  html: "fmt-html",
  sqlite: "fmt-sqlite",
  parquet: "fmt-parquet",
  unknown: "fmt-unknown",
};

export function formatBadge(format: DataFormat): string {
  return format.toUpperCase().slice(0, 4);
}

export function formatCategory(format: DataFormat): string {
  if (["xlsx", "xls", "xlsm", "ods"].includes(format)) return "excel";
  if (["csv", "tsv", "txt"].includes(format)) return "csv";
  if (["json", "jsonl", "ndjson"].includes(format)) return "json";
  if (format === "vcf") return "contacts";
  return "other";
}

export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    try {
      const ta = document.createElement("textarea");
      ta.value = text;
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.select();
      const ok = document.execCommand("copy");
      document.body.removeChild(ta);
      return ok;
    } catch {
      return false;
    }
  }
}

export function escapeRegExp(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/** Split text into highlighted segments for matched search terms. */
export function highlightSegments(
  text: string,
  terms: string[],
): Array<{ text: string; match: boolean }> {
  if (!text || terms.length === 0) return [{ text, match: false }];
  const lower = text.toLowerCase();
  const ranges: Array<{ start: number; end: number }> = [];
  for (const term of terms) {
    const t = term.trim().toLowerCase();
    if (!t) continue;
    let idx = 0;
    for (;;) {
      const found = lower.indexOf(t, idx);
      if (found < 0) break;
      ranges.push({ start: found, end: found + t.length });
      idx = found + t.length;
    }
  }
  if (ranges.length === 0) return [{ text, match: false }];
  ranges.sort((a, b) => a.start - b.start);
  const merged: Array<{ start: number; end: number }> = [];
  for (const r of ranges) {
    const last = merged[merged.length - 1];
    if (last && r.start <= last.end) last.end = Math.max(last.end, r.end);
    else merged.push({ ...r });
  }
  const out: Array<{ text: string; match: boolean }> = [];
  let pos = 0;
  for (const r of merged) {
    if (r.start > pos) out.push({ text: text.slice(pos, r.start), match: false });
    out.push({ text: text.slice(r.start, r.end), match: true });
    pos = r.end;
  }
  if (pos < text.length) out.push({ text: text.slice(pos), match: false });
  return out;
}

export function newJobId(): string {
  return typeof crypto !== "undefined" && "randomUUID" in crypto
    ? crypto.randomUUID()
    : `job-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
}
