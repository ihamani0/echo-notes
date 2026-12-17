import { useAppStore, type Toast } from "../store";
import { cx } from "./ui";
import { Icon, type IconName } from "./Icon";

const TOAST_STYLES: Record<Toast["kind"], { icon: IconName; className: string; iconClass: string }> = {
  error: {
    icon: "alert",
    className: "border-rose-400/25 bg-[#1c1014f2] text-rose-100",
    iconClass: "text-rose-400",
  },
  success: {
    icon: "check",
    className: "border-emerald-400/25 bg-[#0d1714f2] text-emerald-50",
    iconClass: "text-emerald-400",
  },
  info: {
    icon: "info",
    className: "border-indigo-400/25 bg-[#10101cf2] text-indigo-50",
    iconClass: "text-indigo-300",
  },
};

export function ToastStack({ variant = "control" }: { variant?: "control" | "overlay" }) {
  const toasts = useAppStore((state) => state.toasts);
  const dismissToast = useAppStore((state) => state.dismissToast);

  if (toasts.length === 0) return null;
  const overlay = variant === "overlay";

  return (
    <div
      aria-live="polite"
      className={cx(
        "pointer-events-none fixed z-50 flex flex-col gap-2",
        overlay
          ? "bottom-5 left-1/2 w-[min(380px,calc(100%_-_2.5rem))] -translate-x-1/2"
          : "bottom-5 right-5 w-[min(360px,calc(100vw_-_2.5rem))]",
      )}
    >
      {toasts.map((toast) => {
        const style = TOAST_STYLES[toast.kind];
        return (
          <div
            key={toast.id}
            role={toast.kind === "error" ? "alert" : "status"}
            className={cx(
              "pointer-events-auto flex animate-rise items-start gap-2.5 rounded-xl border px-3.5 py-2.5 text-xs leading-relaxed shadow-card backdrop-blur-md",
              style.className,
            )}
          >
            <Icon name={style.icon} className={cx("mt-0.5 h-4 w-4 shrink-0", style.iconClass)} />
            <p className="min-w-0 flex-1 break-words">{toast.message}</p>
            <button
              type="button"
              aria-label="Dismiss notification"
              onClick={() => dismissToast(toast.id)}
              className="-mr-1 -mt-0.5 flex h-5 w-5 shrink-0 items-center justify-center rounded-md opacity-60 transition hover:bg-white/10 hover:opacity-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-current"
            >
              <Icon name="x" className="h-3.5 w-3.5" />
            </button>
          </div>
        );
      })}
    </div>
  );
}
