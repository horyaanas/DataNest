import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import type { ReactNode } from "react";
import { getApi } from "./api";
import type { SettingsMap } from "./types";
import { I18nProvider, type Language } from "./i18n";
import type { MatchMode } from "./types";

export interface AppSettings {
  theme: "light" | "dark" | "system";
  language: Language;
  density: "comfortable" | "compact";
  fontScale: "normal" | "large";
  resultsView: "cards" | "table" | "list";
  libraryView: "grid" | "list" | "table";
  pageSize: number;
  arabicNormalize: boolean;
  defaultSearchMode: MatchMode;
  trimWhitespace: boolean;
  typeDetection: boolean;
  flattenJson: boolean;
  duplicatePolicy: "keep" | "skip";
  exportEncoding: string;
  exportDelimiter: string;
}

export const defaultSettings: AppSettings = {
  theme: "system",
  language: "ar",
  density: "comfortable",
  fontScale: "normal",
  resultsView: "cards",
  libraryView: "grid",
  pageSize: 50,
  arabicNormalize: true,
  defaultSearchMode: "full_text",
  trimWhitespace: true,
  typeDetection: true,
  flattenJson: true,
  duplicatePolicy: "keep",
  exportEncoding: "utf-8-bom",
  exportDelimiter: ",",
};

interface SettingsContextValue {
  settings: AppSettings;
  update: (partial: Partial<AppSettings>) => Promise<void>;
  loaded: boolean;
  isTauri: boolean;
}

const SettingsContext = createContext<SettingsContextValue>({
  settings: defaultSettings,
  update: async () => {},
  loaded: false,
  isTauri: false,
});

export function useSettings() {
  return useContext(SettingsContext);
}

function parseSettings(map: SettingsMap): AppSettings {
  const merged = { ...defaultSettings };
  for (const [key, value] of Object.entries(map)) {
    if (key in merged) {
      (merged as Record<string, unknown>)[key] = value;
    }
  }
  return merged;
}

export function SettingsProvider({ children }: { children: ReactNode }) {
  const [settings, setSettings] = useState<AppSettings>(defaultSettings);
  const [loaded, setLoaded] = useState(false);
  const [isTauri, setIsTauri] = useState(false);
  const saveTimer = useRef<number | null>(null);
  const pending = useRef<Partial<AppSettings>>({});

  useEffect(() => {
    let cancelled = false;
    (async () => {
      const api = await getApi();
      if (cancelled) return;
      setIsTauri(api.isTauri);
      try {
        const map = await api.getSettings();
        if (!cancelled) setSettings(parseSettings(map));
      } catch {
        /* keep defaults */
      }
      if (!cancelled) setLoaded(true);
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  // Apply theme / language / density to the document.
  useEffect(() => {
    const root = document.documentElement;
    const systemDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
    const effective =
      settings.theme === "system" ? (systemDark ? "dark" : "light") : settings.theme;
    root.dataset.theme = effective;
    root.dataset.density = settings.density;
    root.lang = settings.language;
    root.dir = settings.language === "ar" ? "rtl" : "ltr";
    root.style.fontSize = settings.fontScale === "large" ? "112.5%" : "100%";
  }, [settings.theme, settings.density, settings.language, settings.fontScale]);

  useEffect(() => {
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = () => {
      if (settings.theme !== "system") return;
      document.documentElement.dataset.theme = mq.matches ? "dark" : "light";
    };
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [settings.theme]);

  const update = useCallback(async (partial: Partial<AppSettings>) => {
    setSettings((prev) => ({ ...prev, ...partial }));
    pending.current = { ...pending.current, ...partial };
    if (saveTimer.current) window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(async () => {
      const api = await getApi();
      const values: SettingsMap = { ...pending.current };
      pending.current = {};
      try {
        await api.setSettings(values);
      } catch {
        /* persistence is best-effort in preview */
      }
    }, 150);
  }, []);

  const value = useMemo(
    () => ({ settings, update, loaded, isTauri }),
    [settings, update, loaded, isTauri],
  );

  return (
    <SettingsContext.Provider value={value}>
      <I18nProvider language={settings.language}>{children}</I18nProvider>
    </SettingsContext.Provider>
  );
}
