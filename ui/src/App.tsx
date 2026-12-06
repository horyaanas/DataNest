import { useCallback, useState } from "react";
import { useSettings } from "./lib/settings";
import { useT } from "./lib/i18n";
import { getApi } from "./lib/api";
import { AppHeader } from "./components/Chrome";
import { ImportWizard } from "./components/ImportWizard";
import { HomeScreen } from "./screens/Home";
import { LibraryScreen } from "./screens/Library";
import { DatasetScreen } from "./screens/Dataset";
import { RecordScreen } from "./screens/Record";
import { SettingsScreen } from "./screens/Settings";
import { LogoMark } from "./components/Icon";

type MainTab = "home" | "library" | "settings";

function useWindowParams() {
  const params = new URLSearchParams(window.location.search);
  return {
    kind: params.get("window") ?? "main",
    datasetId: params.get("datasetId"),
    recordId: params.get("recordId"),
  };
}

function MainWindow() {
  const { t } = useT();
  const [tab, setTab] = useState<MainTab>("home");
  const [wizard, setWizard] = useState<{ open: boolean; paths: string[] }>({
    open: false,
    paths: [],
  });
  const [refresh, setRefresh] = useState(0);

  const openImport = useCallback((paths: string[] = []) => {
    setWizard({ open: true, paths });
  }, []);

  const onOpenSettings = useCallback(async () => {
    const api = await getApi();
    if (api.isTauri) {
      await api.openSettingsWindow();
    } else {
      setTab("settings");
    }
  }, []);

  return (
    <div className="app-shell">
      <AppHeader tab={tab} onTab={setTab} onOpenSettings={() => void onOpenSettings()} />
      <div className="main-scroll">
        {tab === "home" ? (
          <HomeScreen onImport={openImport} refreshKey={refresh} />
        ) : tab === "library" ? (
          <LibraryScreen onImport={openImport} refreshKey={refresh} />
        ) : (
          <SettingsScreen />
        )}
      </div>
      <ImportWizard
        open={wizard.open}
        initialPaths={wizard.paths}
        onClose={() => setWizard({ open: false, paths: [] })}
        onImported={() => setRefresh((v) => v + 1)}
      />
      <span className="sr-only">{t("appName")}</span>
    </div>
  );
}

function StandaloneShell({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="window-shell">
      <header className="app-header" style={{ height: 56 }}>
        <span className="brand-mark" style={{ width: 34, height: 34, borderRadius: 10 }}>
          <LogoMark size={19} />
        </span>
        <span className="brand-name" style={{ fontSize: "1.05rem" }}>
          DataNest
        </span>
        <span style={{ color: "var(--muted)", fontSize: "var(--fs-small)" }}>{title}</span>
      </header>
      <div className="main-scroll">{children}</div>
    </div>
  );
}

export default function App() {
  const { kind, datasetId, recordId } = useWindowParams();
  const { loaded } = useSettings();

  if (!loaded) {
    return (
      <div style={{ display: "grid", placeItems: "center", height: "100%", color: "var(--muted)" }}>
        <span className="brand-mark" style={{ width: 52, height: 52, borderRadius: 14 }}>
          <LogoMark size={28} />
        </span>
      </div>
    );
  }

  if (kind === "dataset" && datasetId) {
    return (
      <DatasetScreen
        datasetId={datasetId}
        focusRecordId={recordId}
      />
    );
  }
  if (kind === "record" && recordId) {
    return <RecordScreen recordId={recordId} />;
  }
  if (kind === "settings") {
    return (
      <StandaloneShell title="">
        <SettingsScreen />
      </StandaloneShell>
    );
  }
  if (kind === "import") {
    return (
      <StandaloneShell title="">
        <div style={{ padding: 20 }}>
          <ImportWizard
            open
            initialPaths={[]}
            onClose={() => {
              void (async () => {
                try {
                  const { getCurrentWindow } = await import("@tauri-apps/api/window");
                  await getCurrentWindow().close();
                } catch {
                  /* preview */
                }
              })();
            }}
          />
        </div>
      </StandaloneShell>
    );
  }
  return <MainWindow />;
}
