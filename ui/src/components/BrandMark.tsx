import icon20Url from "../assets/clair-icon-20.svg";
import icon32Url from "../assets/clair-icon-32.svg";
import icon128Url from "../assets/clair-icon-128.svg";

export function BrandAppIcon({
  size = 32,
  className = "",
}: {
  size?: 20 | 32 | 48 | 64 | 128;
  className?: string;
}) {
  const src = size <= 20 ? icon20Url : size <= 32 ? icon32Url : icon128Url;
  return (
    <img
      src={src}
      alt="Clair"
      width={size}
      height={size}
      draggable={false}
      className={`block shrink-0 select-none ${className}`}
      style={{ width: size, height: size }}
    />
  );
}

export function BrandLogoLockup({
  variant = "full",
}: {
  variant?: "full" | "compact";
}) {
  if (variant === "compact") {
    return (
      <div className="flex items-center gap-[8px] select-none">
        <BrandAppIcon size={20} />
        <span className="font-display text-[15px] font-bold leading-[21px] tracking-[0.4px] text-[var(--clair-text-primary)]">
          Clair
        </span>
      </div>
    );
  }

  return (
    <div className="flex items-center gap-[10px] select-none">
      <BrandAppIcon size={32} />
      <span className="font-display text-[21px] font-bold leading-[24px] tracking-[0.4px] text-[var(--clair-text-primary)]">
        Clair
      </span>
    </div>
  );
}

export function ToggleSwitch({
  checked,
  onChange,
  ariaLabel,
  disabled = false,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  ariaLabel: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`relative inline-flex h-[20px] w-[36px] shrink-0 items-center rounded-full transition-colors duration-150 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--clair-border-brand-focus)] disabled:opacity-45 ${
        checked
          ? "bg-[var(--clair-bg-brand-solid)]"
          : "bg-[var(--clair-border-default)]"
      }`}
    >
      <span
        className={`pointer-events-none inline-block h-[16px] w-[16px] rounded-full bg-white shadow-xs transition-transform duration-150 ${
          checked ? "translate-x-[18px]" : "translate-x-[2px]"
        }`}
      />
    </button>
  );
}
