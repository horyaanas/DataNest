import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
} from "react";
import type { ButtonHTMLAttributes, ReactNode } from "react";
import { useT } from "../lib/i18n";
import { useOnClickOutside } from "../lib/hooks";
import { cx } from "../lib/utils";
import { AlertIcon, CheckIcon, InfoIcon, XIcon } from "./Icon";

/* ---------------- Buttons ---------------- */

type BtnVariant = "primary" | "ghost" | "subtle" | "danger" | "dangerGhost";
const variantClass: Record<BtnVariant, string> = {
  primary: "btn-primary",
  ghost: "btn-ghost",
  subtle: "btn-subtle",
  danger: "btn-danger",
  dangerGhost: "btn-danger-ghost",
};

export function Button({
  variant = "ghost",
  small,
  className,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: BtnVariant;
  small?: boolean;
}) {
  return (
    <button
      type="button"
      className={cx("btn", variantClass[variant], small && "btn-sm", className)}
      {...rest}
    />
  );
}

export function IconButton({
  label,
  className,
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { label: string }) {
  return (
    <button
      type="button"
      className={cx("icon-btn", className)}
      title={label}
      aria-label={label}
      {...rest}
    >
      {children}
    </button>
  );
}

/* ---------------- Badges ---------------- */

export function Badge({
  tone = "neutral",
  children,
}: {
  tone?: "success" | "warning" | "danger" | "info" | "neutral" | "primary";
  children: ReactNode;
}) {
  return <span className={cx("badge", `badge-${tone}`)}>{children}</span>;
}

export function SourceStatusBadge({ status }: { status: string }) {
  const { t } = useT();
  if (status === "ready") return <Badge tone="success">{t("ready")}</Badge>;
  if (status === "missing") return <Badge tone="danger">{t("missing")}</Badge>;
  if (status === "error") return <Badge tone="danger">{t("error")}</Badge>;
  if (status === "importing") return <Badge tone="warning">{t("importing")}</Badge>;
  return <Badge>{status}</Badge>;
}

/* ---------------- Dialog ---------------- */

export function Dialog({
  open,
  title,
  onClose,
  children,
  footer,
  wide,
}: {
  open: boolean;
  title: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  wide?: boolean;
}) {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;
  return (
    <div className="dialog-overlay" role="presentation" onMouseDown={onClose}>
      <div
        className={cx("dialog", wide && "wide")}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        onMouseDown={(e) => e.stopPropagation()}
      >
        <div className="dialog-head">
          <span className="dialog-title">{title}</span>
          <IconButton label={title} onClick={onClose}>
            <XIcon size={18} />
          </IconButton>
        </div>
        <div className="dialog-body">{children}</div>
        {footer ? <div className="dialog-foot">{footer}</div> : null}
      </div>
    </div>
  );
}

export function ConfirmDialog({
  open,
  title,
  message,
  confirmLabel,
  danger,
  onConfirm,
  onCancel,
}: {
  open: boolean;
  title: string;
  message: string;
  confirmLabel?: string;
  danger?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const { t } = useT();
  return (
    <Dialog
      open={open}
      title={title}
      onClose={onCancel}
      footer={
        <>
          <Button variant="ghost" onClick={onCancel}>
            {t("cancel")}
          </Button>
          <Button variant={danger ? "danger" : "primary"} onClick={onConfirm}>
            {confirmLabel ?? t("confirm")}
          </Button>
        </>
      }
    >
      <p style={{ lineHeight: 1.7 }}>{message}</p>
    </Dialog>
  );
}

export function PromptDialog({
  open,
  title,
  label,
  initial,
  onSubmit,
  onCancel,
}: {
  open: boolean;
  title: string;
  label: string;
  initial: string;
  onSubmit: (value: string) => void;
  onCancel: () => void;
}) {
  const { t } = useT();
  const [value, setValue] = useState(initial);
  useEffect(() => {
    if (open) setValue(initial);
  }, [open, initial]);
  return (
    <Dialog
      open={open}
      title={title}
      onClose={onCancel}
      footer={
        <>
          <Button variant="ghost" onClick={onCancel}>
            {t("cancel")}
          </Button>
          <Button
            variant="primary"
            disabled={!value.trim()}
            onClick={() => onSubmit(value.trim())}
          >
            {t("save")}
          </Button>
        </>
      }
    >
      <label>
        <span className="field-label">{label}</span>
        <input
          className="input"
          style={{ width: "100%" }}
          value={value}
          autoFocus
          onChange={(e) => setValue(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && value.trim()) onSubmit(value.trim());
          }}
        />
      </label>
    </Dialog>
  );
}

/* ---------------- Toasts ---------------- */

interface Toast {
  id: number;
  message: string;
  kind: "success" | "error" | "info" | "warning";
}

const ToastContext = createContext<{
  push: (message: string, kind?: Toast["kind"]) => void;
}>({ push: () => {} });

export const useToast = () => useContext(ToastContext);

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const nextId = useRef(1);

  const push = useCallback((message: string, kind: Toast["kind"] = "info") => {
    const id = nextId.current++;
    setToasts((prev) => [...prev.slice(-3), { id, message, kind }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 4500);
  }, []);

  return (
    <ToastContext.Provider value={{ push }}>
      {children}
      <div className="toasts" aria-live="polite">
        {toasts.map((toast) => (
          <div key={toast.id} className={cx("toast", toast.kind)}>
            {toast.kind === "success" ? (
              <CheckIcon size={18} />
            ) : toast.kind === "error" ? (
              <AlertIcon size={18} />
            ) : (
              <InfoIcon size={18} />
            )}
            <span style={{ flex: 1 }}>{toast.message}</span>
            <IconButton
              label="×"
              onClick={() =>
                setToasts((prev) => prev.filter((t) => t.id !== toast.id))
              }
            >
              <XIcon size={15} />
            </IconButton>
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  );
}

/* ---------------- States ---------------- */

export function Spinner() {
  return <span className="spinner" aria-hidden="true" />;
}

export function EmptyState({
  icon,
  title,
  hint,
  action,
}: {
  icon: ReactNode;
  title: string;
  hint?: string;
  action?: ReactNode;
}) {
  return (
    <div className="empty-state">
      <div className="empty-icon">{icon}</div>
      <h3>{title}</h3>
      {hint ? <p style={{ maxWidth: 480, lineHeight: 1.7 }}>{hint}</p> : null}
      {action}
    </div>
  );
}

export function ErrorState({
  message,
  onRetry,
}: {
  message: string;
  onRetry?: () => void;
}) {
  const { t } = useT();
  return (
    <div className="error-state" role="alert">
      <AlertIcon size={20} />
      <div style={{ flex: 1, minWidth: 0 }}>
        <strong>{t("errorTitle")}</strong>
        <div style={{ fontSize: "var(--fs-small)", marginTop: 2, overflowWrap: "anywhere" }}>
          {message}
        </div>
      </div>
      {onRetry ? (
        <Button small variant="ghost" onClick={onRetry}>
          {t("retry")}
        </Button>
      ) : null}
    </div>
  );
}

export function ProgressBar({ value }: { value: number }) {
  const pct = Math.max(0, Math.min(100, value));
  return (
    <div className="progress-track" role="progressbar" aria-valuenow={Math.round(pct)}>
      <div className="progress-fill" style={{ width: `${pct}%` }} />
    </div>
  );
}

/* ---------------- Dropdown menu ---------------- */

export function Menu({
  open,
  onClose,
  children,
  alignEnd = true,
}: {
  open: boolean;
  onClose: () => void;
  children: ReactNode;
  alignEnd?: boolean;
}) {
  const ref = useOnClickOutside(onClose, open);
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);
  if (!open) return null;
  return (
    <div
      ref={ref}
      className="menu"
      style={alignEnd ? { insetInlineEnd: 0, top: "calc(100% + 6px)" } : { insetInlineStart: 0, top: "calc(100% + 6px)" }}
      role="menu"
    >
      {children}
    </div>
  );
}

export function MenuItem({
  danger,
  onClick,
  icon,
  children,
}: {
  danger?: boolean;
  onClick: () => void;
  icon?: ReactNode;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      role="menuitem"
      className={cx("menu-item", danger && "danger")}
      onClick={onClick}
    >
      {icon}
      <span>{children}</span>
    </button>
  );
}
