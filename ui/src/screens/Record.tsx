import { useCallback } from "react";
import { useT } from "../lib/i18n";
import { RecordDetails } from "../components/RecordDetails";
import { FileIcon } from "../components/Icon";
import { Button } from "../components/ui";

export function RecordScreen({ recordId }: { recordId: string }) {
  const { t } = useT();

  const closeWindow = useCallback(async () => {
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      await getCurrentWindow().close();
    } catch {
      /* preview: nothing to close */
    }
  }, []);

  return (
    <div className="window-shell">
      <div className="window-header">
        <div className="window-title-row">
          <span className="brand-mark" style={{ width: 34, height: 34, borderRadius: 10 }} aria-hidden="true">
            <FileIcon size={18} />
          </span>
          <span className="window-title">{t("details")}</span>
          <span className="toolbar-spacer" />
          <Button small variant="ghost" onClick={() => void closeWindow()}>
            {t("close")}
          </Button>
        </div>
      </div>
      <div style={{ flex: 1, minHeight: 0, display: "flex" }}>
        <RecordDetails
          recordId={recordId}
          onClose={() => void closeWindow()}
        />
      </div>
    </div>
  );
}
