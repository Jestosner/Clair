import { useEffect, useId, useState } from "react";
import { ChevronDown, X } from "lucide-react";

import { clairApi, parseCommandError } from "../lib/api";
import type { Flashcard, Register } from "../types/clair";

const MAX_TAGS = 10;
const MAX_TAG_LEN = 32;

export function normalizeTagList(raw: string[]): string[] {
  const out: string[] = [];
  for (const item of raw) {
    const stripped = item.trim().replace(/^#+/, "").trim();
    if (!stripped) continue;
    const collapsed = stripped.toLowerCase().split(/\s+/).join("-");
    if (!collapsed) continue;
    const tag = Array.from(collapsed).slice(0, MAX_TAG_LEN).join("").replace(/-+$/, "");
    if (!tag || out.includes(tag)) continue;
    out.push(tag);
    if (out.length >= MAX_TAGS) break;
  }
  return out;
}

export function commitTagText(existing: string[], pending: string): string[] {
  if (!pending.trim()) return existing;
  return normalizeTagList([...existing, ...pending.split(",")]);
}

export function TagInput({
  tags,
  pending,
  onTagsChange,
  onPendingChange,
  suggestions = [],
  placeholder = "Add tag (Enter or comma)",
}: {
  tags: string[];
  pending: string;
  onTagsChange: (next: string[]) => void;
  onPendingChange: (next: string) => void;
  suggestions?: string[];
  placeholder?: string;
}) {
  const listId = useId();

  const commit = (raw: string) => {
    const next = commitTagText(tags, raw);
    onTagsChange(next);
    onPendingChange("");
  };

  return (
    <div className="flex min-h-[38px] w-full flex-wrap items-center gap-[6px] rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[10px] py-[6px] transition-colors focus-within:border-[1.5px] focus-within:border-[var(--clair-border-brand-focus)]">
      {tags.map((tag) => (
        <span
          key={tag}
          className="inline-flex items-center gap-[4px] rounded-[6px] bg-[var(--clair-bg-subtle)] px-[7px] py-[2px] text-[11px] font-medium leading-[14px] text-[var(--clair-text-secondary)]"
        >
          {tag}
          <button
            type="button"
            aria-label={`Remove tag ${tag}`}
            onClick={() => onTagsChange(tags.filter((t) => t !== tag))}
            className="text-[var(--clair-text-muted)] transition-colors hover:text-[var(--clair-text-rose)]"
          >
            <X className="size-[11px]" />
          </button>
        </span>
      ))}
      {tags.length < MAX_TAGS && (
        <input
          type="text"
          list={suggestions.length > 0 ? listId : undefined}
          value={pending}
          onChange={(e) => {
            const value = e.target.value;
            if (value.includes(",")) {
              commit(value);
            } else {
              onPendingChange(value);
            }
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && pending.trim()) {
              e.preventDefault();
              commit(pending);
            } else if (e.key === "Backspace" && !pending && tags.length > 0) {
              onTagsChange(tags.slice(0, -1));
            }
          }}
          onBlur={() => {
            if (pending.trim()) commit(pending);
          }}
          placeholder={tags.length === 0 ? placeholder : ""}
          className="min-w-[90px] flex-1 bg-transparent text-[12.5px] leading-[18px] text-[var(--clair-text-primary)] placeholder:text-[var(--clair-text-muted)] focus:outline-none"
        />
      )}
      {suggestions.length > 0 && (
        <datalist id={listId}>
          {suggestions
            .filter((s) => !tags.includes(s))
            .map((s) => (
              <option key={s} value={s} />
            ))}
        </datalist>
      )}
    </div>
  );
}

export function EditCardModal({
  card,
  availableTags = [],
  onClose,
  onSaved,
}: {
  card: Flashcard;
  availableTags?: string[];
  onClose: () => void;
  onSaved: (updated: Flashcard) => void;
}) {
  const [draft, setDraft] = useState<Flashcard>(card);
  const [tags, setTags] = useState<string[]>(card.tags ?? []);
  const [pendingTag, setPendingTag] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (saving) return;
    const finalTags = commitTagText(tags, pendingTag);
    setSaving(true);
    setError(null);
    try {
      const updated = await clairApi.updateFlashcard({
        id: draft.id,
        phrase: draft.phrase.trim(),
        context_sentence: draft.context_sentence?.trim() || null,
        meaning: draft.meaning.trim(),
        literal_translation: draft.literal_translation?.trim() || null,
        register: draft.register,
        notes: draft.notes?.trim() || null,
        tags: finalTags,
        example: draft.example,
      });
      onSaved(updated);
    } catch (err) {
      setError(parseCommandError(err).message);
    } finally {
      setSaving(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-[var(--clair-scrim)] p-[16px]"
      onClick={onClose}
    >
      <form
        role="dialog"
        aria-modal="true"
        aria-labelledby="edit-card-title"
        onSubmit={handleSubmit}
        onClick={(e) => e.stopPropagation()}
        className="flex max-h-[90vh] w-[460px] max-w-full flex-col gap-[13px] overflow-y-auto rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] p-[22px] shadow-[var(--clair-shadow-modal)]"
      >
        <div className="flex items-center justify-between">
          <h2
            id="edit-card-title"
            className="text-[15px] font-semibold leading-[21px] tracking-[-0.15px] text-[var(--clair-text-primary)]"
          >
            Edit card
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close modal"
            className="inline-flex size-[28px] items-center justify-center rounded-[8px] text-[var(--clair-text-muted)] transition-colors hover:bg-[var(--clair-bg-subtle)] hover:text-[var(--clair-text-primary)]"
          >
            <X className="size-[14px]" />
          </button>
        </div>

        <label className="flex flex-col gap-[4px]">
          <span className="text-[11px] font-medium leading-[15px] text-[var(--clair-text-muted)]">
            Phrase
          </span>
          <input
            type="text"
            required
            autoFocus
            value={draft.phrase}
            onChange={(e) => setDraft({ ...draft, phrase: e.target.value })}
            className="h-[38px] w-full rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] transition-colors focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
          />
        </label>

        <label className="flex flex-col gap-[4px]">
          <span className="text-[11px] font-medium leading-[15px] text-[var(--clair-text-muted)]">
            Meaning
          </span>
          <input
            type="text"
            required
            value={draft.meaning}
            onChange={(e) => setDraft({ ...draft, meaning: e.target.value })}
            className="h-[38px] w-full rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] transition-colors focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
          />
        </label>

        <div className="grid grid-cols-[1fr_120px] gap-[10px]">
          <label className="flex flex-col gap-[4px]">
            <span className="text-[11px] font-medium leading-[15px] text-[var(--clair-text-muted)]">
              Literal
            </span>
            <input
              type="text"
              value={draft.literal_translation ?? ""}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  literal_translation: e.target.value || null,
                })
              }
              placeholder="Optional"
              className="h-[38px] w-full rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] placeholder:text-[var(--clair-text-muted)] transition-colors focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
            />
          </label>

          <label className="flex flex-col gap-[4px]">
            <span className="text-[11px] font-medium leading-[15px] text-[var(--clair-text-muted)]">
              Register
            </span>
            <div className="relative h-[38px]">
              <select
                value={draft.register}
                onChange={(e) =>
                  setDraft({ ...draft, register: e.target.value as Register })
                }
                className="h-full w-full appearance-none rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] pr-[28px] pl-[10px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
              >
                <option value="formal">Formal</option>
                <option value="neutral">Neutral</option>
                <option value="casual">Casual</option>
                <option value="slang">Slang</option>
              </select>
              <ChevronDown className="pointer-events-none absolute top-1/2 right-[8px] size-[14px] -translate-y-1/2 text-[var(--clair-text-muted)]" />
            </div>
          </label>
        </div>

        <label className="flex flex-col gap-[4px]">
          <span className="text-[11px] font-medium leading-[15px] text-[var(--clair-text-muted)]">
            Context
          </span>
          <input
            type="text"
            value={draft.context_sentence ?? ""}
            onChange={(e) =>
              setDraft({ ...draft, context_sentence: e.target.value || null })
            }
            placeholder="Optional sentence"
            className="h-[38px] w-full rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] placeholder:text-[var(--clair-text-muted)] transition-colors focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
          />
        </label>

        <label className="flex flex-col gap-[4px]">
          <span className="text-[11px] font-medium leading-[15px] text-[var(--clair-text-muted)]">
            Notes
          </span>
          <textarea
            rows={2}
            value={draft.notes ?? ""}
            onChange={(e) => setDraft({ ...draft, notes: e.target.value || null })}
            placeholder="Optional grammar or usage note"
            className="w-full resize-none rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] py-[8px] text-[13px] leading-[19px] text-[var(--clair-text-primary)] placeholder:text-[var(--clair-text-muted)] transition-colors focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
          />
        </label>

        <div className="flex flex-col gap-[4px]">
          <span className="text-[11px] font-medium leading-[15px] text-[var(--clair-text-muted)]">
            Tags
          </span>
          <TagInput
            tags={tags}
            pending={pendingTag}
            onTagsChange={setTags}
            onPendingChange={setPendingTag}
            suggestions={availableTags}
            placeholder="slang, work, podcasts"
          />
        </div>

        {error && (
          <p role="alert" className="text-[12px] font-medium text-[var(--clair-text-rose)]">
            {error}
          </p>
        )}

        <div className="flex items-center justify-end gap-[8px] pt-[4px]">
          <button
            type="button"
            onClick={onClose}
            className="inline-flex items-center justify-center rounded-[8px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] py-[6px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-primary)] transition-colors hover:bg-[var(--clair-bg-subtle)]"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={saving}
            className="inline-flex items-center justify-center rounded-[8px] bg-[var(--clair-bg-brand-solid)] px-[12px] py-[6px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-on-brand)] transition-colors hover:bg-[var(--clair-bg-brand-hover)] disabled:opacity-50"
          >
            {saving ? "Saving…" : "Save changes"}
          </button>
        </div>
      </form>
    </div>
  );
}
