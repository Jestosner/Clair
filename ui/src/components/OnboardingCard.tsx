import { Check } from "lucide-react";

import type { CompanionTab } from "../lib/api";

export function OnboardingCard({
  hotkey,
  ocrHotkey,
  hasApiKey,
  hasFirstLookup,
  hasExtras,
  onOpenPopup,
  onNavigateTab,
  onDismiss,
}: {
  hotkey: string;
  ocrHotkey: string;
  hasApiKey: boolean;
  hasFirstLookup: boolean;
  hasExtras: boolean;
  onOpenPopup: () => void;
  onNavigateTab: (tab: CompanionTab) => void;
  onDismiss: () => void;
}) {
  const lookupHint = ocrHotkey ? `${hotkey}, or ${ocrHotkey} for Screen OCR` : hotkey;

  const steps = [
    {
      id: "key",
      done: hasApiKey,
      label: "Add a Gemini or Groq API key",
      actionLabel: "Open Settings",
      onAction: () => onNavigateTab("settings"),
    },
    {
      id: "lookup",
      done: hasFirstLookup,
      label: `Try your first lookup (${lookupHint})`,
      actionLabel: "Open Popup",
      onAction: onOpenPopup,
    },
    {
      id: "extras",
      done: hasExtras,
      label: "Optional: install Screen OCR or an offline voice",
      actionLabel: "Open Extras",
      onAction: () => onNavigateTab("extras"),
    },
  ];

  return (
    <section
      aria-label="First-run checklist"
      className="w-full overflow-hidden rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[20px] py-[14px]"
    >
      <div className="mb-[8px] flex items-center justify-between gap-[12px]">
        <h2 className="text-[13px] font-semibold leading-[18px] text-[var(--clair-text-primary)]">
          Getting started
        </h2>
        <button
          type="button"
          onClick={onDismiss}
          className="text-[11px] font-medium text-[var(--clair-text-muted)] transition-colors hover:text-[var(--clair-text-primary)]"
        >
          Dismiss
        </button>
      </div>

      <ul className="divide-y divide-[var(--clair-border-subtle)]">
        {steps.map((step) => (
          <li
            key={step.id}
            className="flex items-center justify-between gap-[12px] py-[9px]"
          >
            <div className="flex min-w-0 items-center gap-[10px]">
              <span
                aria-hidden="true"
                className={`inline-flex size-[18px] shrink-0 items-center justify-center rounded-full border ${
                  step.done
                    ? "border-[var(--clair-border-emerald)] bg-[var(--clair-bg-emerald-soft)] text-[var(--clair-text-emerald)]"
                    : "border-[var(--clair-border-default)] bg-[var(--clair-bg-canvas)]"
                }`}
              >
                {step.done && <Check className="size-[11px]" />}
              </span>
              <span
                className={`text-[12.5px] leading-[18px] ${
                  step.done
                    ? "text-[var(--clair-text-muted)] line-through"
                    : "text-[var(--clair-text-primary)]"
                }`}
              >
                {step.label}
              </span>
            </div>

            {!step.done && (
              <button
                type="button"
                onClick={step.onAction}
                className="shrink-0 rounded-[8px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[10px] py-[5px] text-[11px] font-semibold leading-[14px] text-[var(--clair-text-primary)] transition-colors hover:bg-[var(--clair-bg-subtle)]"
              >
                {step.actionLabel}
              </button>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}
