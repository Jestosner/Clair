import { Fragment, useCallback, useEffect, useRef, useState } from "react";
import { Keyboard, X } from "lucide-react";

import {
  captureShortcutFromKeyEvent,
  getHeldModifiers,
  normalizeShortcutKey,
  splitShortcutTokens,
  type ModifierName,
} from "../lib/hotkey";

interface HotkeyRecorderProps {
  id: string;
  label: string;
  value: string;
  recording: boolean;
  allowEmpty?: boolean;
  emptyLabel?: string;
  conflictWith?: string;
  onRecordingChange: (recording: boolean) => void;
  onChange: (nextValue: string) => void;
}

export function HotkeyRecorder({
  id,
  label,
  value,
  recording,
  allowEmpty = false,
  emptyLabel = "Disabled",
  conflictWith,
  onRecordingChange,
  onChange,
}: HotkeyRecorderProps) {
  const buttonRef = useRef<HTMLButtonElement | null>(null);
  const [heldModifiers, setHeldModifiers] = useState<ModifierName[]>([]);
  const [warning, setWarning] = useState<string | null>(null);

  const tokens = splitShortcutTokens(value);
  const isConflicting = useCallback(
    (candidate: string) =>
      Boolean(
        candidate.trim() &&
          conflictWith?.trim() &&
          normalizeShortcutKey(candidate) === normalizeShortcutKey(conflictWith),
      ),
    [conflictWith],
  );
  const hasConflict = isConflicting(value);

  const stopRecording = useCallback(() => {
    setHeldModifiers([]);
    onRecordingChange(false);
  }, [onRecordingChange]);

  useEffect(() => {
    if (recording) {
      setHeldModifiers([]);
      setWarning(null);
      buttonRef.current?.focus();
    } else {
      setHeldModifiers([]);
    }
  }, [recording]);

  const handleKeyDown = (e: React.KeyboardEvent<HTMLButtonElement>) => {
    if (!recording) {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        setWarning(null);
        onRecordingChange(true);
      } else if (allowEmpty && value && (e.key === "Backspace" || e.key === "Delete")) {
        e.preventDefault();
        setWarning(null);
        onChange("");
      }
      return;
    }

    e.preventDefault();
    e.stopPropagation();

    if (e.repeat) {
      return;
    }

    const result = captureShortcutFromKeyEvent(e.nativeEvent);
    switch (result.kind) {
      case "cancel":
        setWarning(null);
        stopRecording();
        break;
      case "clear":
        if (allowEmpty) {
          setWarning(null);
          onChange("");
          stopRecording();
        } else {
          setWarning("Lookup hotkey is required. Press Esc to cancel.");
        }
        break;
      case "modifier-only":
        setHeldModifiers(result.modifiers);
        setWarning(null);
        break;
      case "invalid":
        setHeldModifiers(getHeldModifiers(e.nativeEvent));
        setWarning(result.reason);
        break;
      case "captured": {
        if (isConflicting(result.shortcut)) {
          setHeldModifiers([]);
          setWarning("Already assigned to the other shortcut.");
          return;
        }
        setWarning(null);
        onChange(result.shortcut);
        stopRecording();
        break;
      }
    }
  };

  const handleKeyUp = (e: React.KeyboardEvent<HTMLButtonElement>) => {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    setHeldModifiers(getHeldModifiers(e.nativeEvent));
  };

  const handleBlur = () => {
    if (recording) {
      setWarning(null);
      stopRecording();
    }
  };

  const showClearButton = !recording && allowEmpty && tokens.length > 0;
  const showActionSlot = recording || showClearButton;
  const activeError = warning ?? (hasConflict ? "Duplicates the other shortcut." : null);

  return (
    <div className="flex flex-col gap-[4px]">
      <label
        htmlFor={id}
        className="text-[11px] font-medium leading-[15px] text-[var(--clair-text-muted)]"
      >
        {label}
      </label>

      <div className="relative flex h-[38px] w-full items-center">
        <button
          ref={buttonRef}
          id={id}
          type="button"
          aria-pressed={recording}
          aria-describedby={recording || activeError ? `${id}-hint` : undefined}
          onClick={() => {
            if (!recording) {
              setWarning(null);
              onRecordingChange(true);
            }
          }}
          onKeyDown={handleKeyDown}
          onKeyUp={handleKeyUp}
          onBlur={handleBlur}
          className={`flex h-full w-full items-center gap-[8px] rounded-[12px] pl-[11px] text-left transition-colors focus:outline-none ${
            showActionSlot ? "pr-[34px]" : "pr-[12px]"
          } ${
            recording
              ? "border-[1.5px] border-[var(--clair-border-brand-focus)] bg-[var(--clair-bg-brand-soft)]"
              : activeError
                ? "border-[1.5px] border-[var(--clair-border-rose)] bg-[var(--clair-bg-surface)]"
                : "border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] hover:border-[var(--clair-border-brand)] hover:bg-[var(--clair-bg-subtle)]/40 focus-visible:border-[1.5px] focus-visible:border-[var(--clair-border-brand-focus)]"
          }`}
        >
          <Keyboard
            className={`size-[14px] shrink-0 ${
              recording
                ? "text-[var(--clair-text-brand)]"
                : tokens.length > 0
                  ? "text-[var(--clair-text-muted)]"
                  : "text-[var(--clair-text-muted)] opacity-60"
            }`}
          />

          <span className="flex min-w-0 flex-1 items-center gap-[4px] overflow-hidden">
            {recording ? (
              heldModifiers.length > 0 ? (
                <>
                  <KeycapList tokens={heldModifiers} variant="recording" />
                  <span className="text-[11px] font-medium text-[var(--clair-text-muted)]">+</span>
                  <span className="truncate text-[12px] font-medium text-[var(--clair-text-brand)]">
                    …
                  </span>
                </>
              ) : (
                <span className="truncate text-[12.5px] font-medium text-[var(--clair-text-brand)]">
                  Press shortcut…
                </span>
              )
            ) : tokens.length > 0 ? (
              <KeycapList tokens={tokens} variant="idle" />
            ) : (
              <span className="truncate text-[13px] leading-[20px] text-[var(--clair-text-muted)]">
                {emptyLabel}
              </span>
            )}
          </span>
        </button>

        {recording && (
          <button
            type="button"
            tabIndex={-1}
            title="Cancel recording (Esc)"
            aria-label={`Cancel recording ${label}`}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => {
              setWarning(null);
              stopRecording();
            }}
            className="absolute right-[7px] inline-flex size-[22px] items-center justify-center rounded-[6px] text-[var(--clair-text-brand)] transition-colors hover:bg-[var(--clair-bg-brand-soft-hover)]"
          >
            <X className="size-[13px]" />
          </button>
        )}

        {showClearButton && (
          <button
            type="button"
            title={`Disable ${label}`}
            aria-label={`Disable ${label}`}
            onClick={() => {
              setWarning(null);
              onChange("");
            }}
            className="absolute right-[7px] inline-flex size-[22px] items-center justify-center rounded-[6px] text-[var(--clair-text-muted)] transition-colors hover:bg-[var(--clair-bg-subtle)] hover:text-[var(--clair-text-primary)]"
          >
            <X className="size-[13px]" />
          </button>
        )}
      </div>

      {(recording || activeError) && (
        <p
          id={`${id}-hint`}
          aria-live="polite"
          className={`text-[11px] leading-[15px] ${
            activeError ? "text-[var(--clair-text-rose)]" : "text-[var(--clair-text-muted)]"
          }`}
        >
          {activeError ??
            (allowEmpty
              ? "Press keys · Esc to cancel · Backspace to disable"
              : "Press keys · Esc to cancel")}
        </p>
      )}
    </div>
  );
}

function KeycapList({
  tokens,
  variant,
}: {
  tokens: readonly string[];
  variant: "idle" | "recording";
}) {
  const kbdClass =
    variant === "recording"
      ? "inline-flex h-[22px] min-w-[24px] shrink-0 items-center justify-center rounded-[6px] border border-[var(--clair-border-brand)] bg-[var(--clair-bg-surface)] px-[7px] font-sans text-[11.5px] font-semibold leading-none text-[var(--clair-text-brand)]"
      : "inline-flex h-[22px] min-w-[24px] shrink-0 items-center justify-center rounded-[6px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-subtle)] px-[7px] font-sans text-[11.5px] font-semibold leading-none text-[var(--clair-text-primary)] shadow-[0_1px_0_var(--clair-border-default)]";

  return (
    <>
      {tokens.map((token, idx) => (
        <Fragment key={`${token}-${idx}`}>
          {idx > 0 && (
            <span className="text-[11px] font-medium text-[var(--clair-text-muted)]">+</span>
          )}
          <kbd className={kbdClass}>{token}</kbd>
        </Fragment>
      ))}
    </>
  );
}
