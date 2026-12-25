import type { ReactNode } from "react";
import { AlertCircle, Loader2, RotateCcw } from "lucide-react";

import type { CommandError, FollowUpMessage } from "../types/clair";

/** Safely renders `**bold**` and inline `` `code` `` spans without HTML injection. */
function renderInline(text: string): ReactNode[] {
  const parts = text.split(/(`[^`]+`|\*\*[^*]+\*\*)/g);
  return parts.map((part, idx) => {
    if (part.startsWith("`") && part.endsWith("`") && part.length >= 2) {
      return (
        <code
          key={idx}
          className="rounded-[4px] bg-[var(--clair-bg-subtle)] px-[4px] py-[1px] font-mono text-[11px] text-[var(--clair-text-primary)]"
        >
          {part.slice(1, -1)}
        </code>
      );
    }
    if (part.startsWith("**") && part.endsWith("**") && part.length >= 4) {
      return (
        <strong key={idx} className="font-semibold text-[var(--clair-text-primary)]">
          {part.slice(2, -2)}
        </strong>
      );
    }
    return part;
  });
}

function isBulletLine(line: string): boolean {
  return /^\s*[-*•]\s+/.test(line);
}

function AssistantMessageContent({ content }: { content: string }) {
  const blocks = content.trim().split(/\n\s*\n/);
  return (
    <div className="flex flex-col gap-[6px]">
      {blocks.map((block, bIdx) => {
        const lines = block.split("\n").filter((l) => l.trim().length > 0);
        if (lines.length === 0) return null;

        if (lines.every(isBulletLine)) {
          return (
            <ul key={bIdx} className="flex flex-col gap-[3px] pl-[14px] list-disc">
              {lines.map((line, lIdx) => (
                <li key={lIdx} dir="auto" className="break-words">
                  {renderInline(line.replace(/^\s*[-*•]\s+/, ""))}
                </li>
              ))}
            </ul>
          );
        }

        return (
          <div key={bIdx} className="flex flex-col gap-[2px]">
            {lines.map((line, lIdx) => (
              <p key={lIdx} dir="auto" className="break-words">
                {renderInline(line)}
              </p>
            ))}
          </div>
        );
      })}
    </div>
  );
}

export function FollowUpChat({
  messages,
  pendingQuestion = null,
  error = null,
  onRetry,
  variant = "popup",
}: {
  messages: FollowUpMessage[];
  pendingQuestion?: string | null;
  error?: { question: string; error: CommandError } | null;
  onRetry?: (question: string) => void;
  variant?: "popup" | "history";
}) {
  const assistantBubbleBg =
    variant === "popup"
      ? "border-[var(--clair-border-subtle)] bg-[var(--clair-bg-canvas)]"
      : "border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)]";

  return (
    <div className="flex flex-col gap-[8px]">
      {messages.map((msg, idx) =>
        msg.role === "user" ? (
          <div
            key={idx}
            dir="auto"
            className="max-w-[88%] self-end break-words rounded-[12px] rounded-br-[4px] border border-[var(--clair-border-brand)] bg-[var(--clair-bg-brand-soft)] px-[11px] py-[7px] text-[12px] leading-[18px] text-[var(--clair-text-primary)]"
          >
            {msg.content}
          </div>
        ) : (
          <div
            key={idx}
            className={`max-w-[94%] self-start break-words rounded-[12px] rounded-bl-[4px] border px-[11px] py-[8px] text-[12px] leading-[18px] text-[var(--clair-text-secondary)] ${assistantBubbleBg}`}
          >
            <AssistantMessageContent content={msg.content} />
          </div>
        ),
      )}

      {pendingQuestion && (
        <>
          <div
            dir="auto"
            className="max-w-[88%] self-end break-words rounded-[12px] rounded-br-[4px] border border-[var(--clair-border-brand)] bg-[var(--clair-bg-brand-soft)] px-[11px] py-[7px] text-[12px] leading-[18px] text-[var(--clair-text-primary)]"
          >
            {pendingQuestion}
          </div>
          <div
            className={`inline-flex items-center gap-[6px] self-start rounded-[12px] rounded-bl-[4px] border px-[11px] py-[7px] text-[12px] text-[var(--clair-text-muted)] ${assistantBubbleBg}`}
          >
            <Loader2 className="size-[12px] animate-spin text-[var(--clair-text-brand)]" />
            <span>Thinking…</span>
          </div>
        </>
      )}

      {error && !pendingQuestion && (
        <div className="flex flex-col gap-[6px]">
          <div
            dir="auto"
            className="max-w-[88%] self-end break-words rounded-[12px] rounded-br-[4px] border border-[var(--clair-border-rose)] bg-[var(--clair-bg-rose-soft)]/50 px-[11px] py-[7px] text-[12px] leading-[18px] text-[var(--clair-text-primary)]"
          >
            {error.question}
          </div>
          <div className="flex flex-col gap-[6px] self-start rounded-[10px] border border-[var(--clair-border-rose)] bg-[var(--clair-bg-rose-soft)] px-[10px] py-[7px] text-[11px] leading-[16px] text-[var(--clair-text-rose)]">
            <div className="flex items-start gap-[6px]">
              <AlertCircle className="mt-[1px] size-[13px] shrink-0" />
              <span className="break-words text-[var(--clair-text-primary)]">
                {error.error.message}
              </span>
            </div>
            {onRetry && (
              <button
                type="button"
                onClick={() => onRetry(error.question)}
                className="inline-flex w-fit items-center gap-[4px] rounded-[6px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[8px] py-[3px] text-[11px] font-semibold text-[var(--clair-text-primary)] transition-colors hover:bg-[var(--clair-bg-subtle)]"
              >
                <RotateCcw className="size-[11px]" />
                Retry
              </button>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
