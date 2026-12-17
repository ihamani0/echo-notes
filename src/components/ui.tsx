import { useState } from "react";
import type {
  ButtonHTMLAttributes,
  InputHTMLAttributes,
  ReactNode,
  TextareaHTMLAttributes,
} from "react";
import { Icon } from "./Icon";

export function cx(...parts: Array<string | false | null | undefined>): string {
  return parts.filter(Boolean).join(" ");
}

export function Spinner({ className }: { className?: string }) {
  return (
    <span
      aria-hidden="true"
      className={cx(
        "inline-block h-3.5 w-3.5 shrink-0 animate-spin rounded-full border-2 border-current border-t-transparent",
        className,
      )}
    />
  );
}

type ButtonVariant = "primary" | "secondary" | "ghost" | "danger" | "dangerGhost" | "success";
type ButtonSize = "sm" | "md" | "lg";

const BUTTON_VARIANTS: Record<ButtonVariant, string> = {
  primary:
    "bg-indigo-500 text-white shadow-[0_10px_28px_-12px_rgba(99,102,241,0.95)] hover:bg-indigo-400 active:bg-indigo-500",
  secondary:
    "border border-white/10 bg-white/[0.04] text-zinc-200 hover:border-white/15 hover:bg-white/[0.08] active:bg-white/[0.05]",
  ghost: "text-zinc-400 hover:bg-white/[0.06] hover:text-zinc-100 active:bg-white/[0.04]",
  danger:
    "bg-rose-500 text-white shadow-[0_10px_28px_-12px_rgba(244,63,94,0.95)] hover:bg-rose-400 active:bg-rose-500",
  dangerGhost:
    "border border-rose-400/25 bg-rose-500/[0.07] text-rose-200 hover:bg-rose-500/[0.14] active:bg-rose-500/[0.08]",
  success:
    "border border-emerald-400/25 bg-emerald-400/[0.08] text-emerald-200 hover:bg-emerald-400/[0.15]",
};

const BUTTON_SIZES: Record<ButtonSize, string> = {
  sm: "h-8 gap-1.5 rounded-lg px-2.5 text-xs",
  md: "h-9 gap-2 rounded-xl px-3.5 text-[13px]",
  lg: "h-11 gap-2 rounded-xl px-5 text-sm",
};

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  loading?: boolean;
}

export function Button({
  variant = "secondary",
  size = "md",
  loading = false,
  className,
  children,
  disabled,
  type = "button",
  ...rest
}: ButtonProps) {
  return (
    <button
      type={type}
      disabled={disabled || loading}
      className={cx(
        "inline-flex shrink-0 items-center justify-center whitespace-nowrap font-medium transition-colors duration-150",
        "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400/70 focus-visible:ring-offset-2 focus-visible:ring-offset-ink-950",
        "disabled:cursor-not-allowed disabled:opacity-45",
        BUTTON_SIZES[size],
        BUTTON_VARIANTS[variant],
        className,
      )}
      {...rest}
    >
      {loading && <Spinner />}
      {children}
    </button>
  );
}

const INPUT_CLASS =
  "w-full rounded-xl border border-white/10 bg-ink-900/80 px-3.5 py-2.5 text-sm text-zinc-100 placeholder:text-zinc-600 shadow-inner shadow-black/20 transition focus:border-indigo-400/70 focus:outline-none focus:ring-2 focus:ring-indigo-500/20 disabled:opacity-50";

export function TextInput({ className, ...rest }: InputHTMLAttributes<HTMLInputElement>) {
  return <input className={cx(INPUT_CLASS, className)} {...rest} />;
}

export function Textarea({ className, ...rest }: TextareaHTMLAttributes<HTMLTextAreaElement>) {
  return (
    <textarea
      className={cx(INPUT_CLASS, "resize-y leading-relaxed", className)}
      {...rest}
    />
  );
}

interface PasswordInputProps extends Omit<InputHTMLAttributes<HTMLInputElement>, "type"> {
  toggleLabel?: string;
}

export function PasswordInput({ className, toggleLabel, ...rest }: PasswordInputProps) {
  const [visible, setVisible] = useState(false);
  return (
    <div className="relative">
      <input
        type={visible ? "text" : "password"}
        className={cx(INPUT_CLASS, "pr-11", className)}
        autoComplete="off"
        autoCapitalize="off"
        spellCheck={false}
        {...rest}
      />
      <button
        type="button"
        tabIndex={-1}
        aria-label={visible ? `Hide ${toggleLabel ?? "value"}` : `Show ${toggleLabel ?? "value"}`}
        title={visible ? "Hide" : "Show"}
        onClick={() => setVisible((current) => !current)}
        className="absolute right-2 top-1/2 flex h-7 w-7 -translate-y-1/2 items-center justify-center rounded-lg text-zinc-500 transition hover:bg-white/[0.06] hover:text-zinc-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400/70"
      >
        <Icon name={visible ? "eyeOff" : "eye"} className="h-4 w-4" />
      </button>
    </div>
  );
}

interface FieldProps {
  label: string;
  hint?: ReactNode;
  htmlFor?: string;
  action?: ReactNode;
  className?: string;
  children: ReactNode;
}

export function Field({ label, hint, htmlFor, action, className, children }: FieldProps) {
  return (
    <div className={cx("space-y-1.5", className)}>
      <div className="flex items-center justify-between gap-3">
        <label htmlFor={htmlFor} className="text-[13px] font-medium text-zinc-200">
          {label}
        </label>
        {action}
      </div>
      {children}
      {hint && <p className="text-xs leading-relaxed text-zinc-500">{hint}</p>}
    </div>
  );
}

interface PanelProps {
  title?: string;
  description?: ReactNode;
  action?: ReactNode;
  className?: string;
  children: ReactNode;
}

export function Panel({ title, description, action, className, children }: PanelProps) {
  return (
    <section
      className={cx(
        "rounded-2xl border border-white/[0.07] bg-white/[0.025] p-4 shadow-[0_1px_0_0_rgba(255,255,255,0.03)_inset]",
        className,
      )}
    >
      {(title || description || action) && (
        <header className="mb-3.5 flex items-start justify-between gap-4">
          <div className="min-w-0">
            {title && (
              <h2 className="text-[13px] font-semibold tracking-tight text-zinc-100">{title}</h2>
            )}
            {description && (
              <p className="mt-0.5 text-xs leading-relaxed text-zinc-500">{description}</p>
            )}
          </div>
          {action && <div className="shrink-0">{action}</div>}
        </header>
      )}
      {children}
    </section>
  );
}

interface ToggleProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
  disabled?: boolean;
}

export function Toggle({ checked, onChange, label, disabled }: ToggleProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={cx(
        "relative inline-flex h-6 w-11 shrink-0 items-center rounded-full border p-[3px] transition-colors duration-150",
        "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400/70 focus-visible:ring-offset-2 focus-visible:ring-offset-ink-950",
        "disabled:cursor-not-allowed disabled:opacity-50",
        checked
          ? "border-indigo-400/50 bg-indigo-500"
          : "border-white/10 bg-white/[0.08] hover:bg-white/[0.12]",
      )}
    >
      <span
        aria-hidden="true"
        className={cx(
          "block h-[18px] w-[18px] rounded-full bg-white shadow-sm transition-transform duration-150",
          checked ? "translate-x-5" : "translate-x-0",
        )}
      />
    </button>
  );
}

interface ToggleRowProps {
  title: string;
  description: ReactNode;
  checked: boolean;
  onChange: (checked: boolean) => void;
  icon?: ReactNode;
}

export function ToggleRow({ title, description, checked, onChange, icon }: ToggleRowProps) {
  return (
    <div className="flex items-start justify-between gap-5">
      <div className="flex min-w-0 items-start gap-3">
        {icon && (
          <span className="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-white/[0.07] bg-white/[0.03] text-indigo-300">
            {icon}
          </span>
        )}
        <div className="min-w-0">
          <p className="text-[13px] font-medium text-zinc-200">{title}</p>
          <p className="mt-0.5 text-xs leading-relaxed text-zinc-500">{description}</p>
        </div>
      </div>
      <Toggle checked={checked} onChange={onChange} label={title} />
    </div>
  );
}

interface IconButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  label: string;
}

export function IconButton({ label, className, children, ...rest }: IconButtonProps) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={cx(
        "inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-zinc-500 transition hover:bg-white/[0.07] hover:text-zinc-200",
        "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400/70 disabled:pointer-events-none disabled:opacity-40",
        className,
      )}
      {...rest}
    >
      {children}
    </button>
  );
}

export function Kbd({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <kbd
      className={cx(
        "inline-flex h-5 min-w-[20px] items-center justify-center rounded-md border border-white/15 bg-white/[0.06] px-1.5 font-mono text-[10px] font-medium text-zinc-200 shadow-[0_1px_0_rgba(0,0,0,0.35)]",
        className,
      )}
    >
      {children}
    </kbd>
  );
}
