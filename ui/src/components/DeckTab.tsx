import { useCallback, useEffect, useState } from "react";
import { ChevronDown, Pencil, Search, Trash2, X } from "lucide-react";

import { clairApi, parseCommandError } from "../lib/api";
import type { Flashcard, Register } from "../types/clair";
import { LANGUAGE_OPTIONS } from "../types/clair";
import { RegisterBadge, SpeakButton } from "./RegisterBadge";

export function DeckTab({ onCardsChanged }: { onCardsChanged: () => void }) {
  const [loading, setLoading] = useState(true);
  const [cards, setCards] = useState<Flashcard[]>([]);
  const [search, setSearch] = useState("");
  const [langFilter, setLangFilter] = useState("");
  const [editing, setEditing] = useState<Flashcard | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const loadCards = useCallback(async () => {
    try {
      const list = await clairApi.listFlashcards(langFilter || undefined, search || undefined);
      setCards(list);
      setError(null);
    } catch (err) {
      setError(parseCommandError(err).message);
    } finally {
      setLoading(false);
    }
  }, [langFilter, search]);

  useEffect(() => {
    const timer = setTimeout(() => {
      void loadCards();
    }, 140);
    return () => clearTimeout(timer);
  }, [loadCards]);

  useEffect(() => {
    const unlistenPromise = clairApi
      .onCardsChanged(() => {
        void loadCards();
      })
      .catch(() => () => {});
    return () => {
      void unlistenPromise.then((unlisten) => unlisten());
    };
  }, [loadCards]);

  useEffect(() => {
    if (!editing) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setEditing(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [editing]);

  const handleDelete = async (card: Flashcard) => {
    try {
      await clairApi.deleteFlashcard(card.id);
      await loadCards();
      onCardsChanged();
    } catch (err) {
      setError(parseCommandError(err).message);
    }
  };

  const handleSaveEdit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!editing || saving) return;
    setSaving(true);
    try {
      await clairApi.updateFlashcard({
        id: editing.id,
        phrase: editing.phrase.trim(),
        context_sentence: editing.context_sentence,
        meaning: editing.meaning.trim(),
        literal_translation: editing.literal_translation?.trim() || null,
        register: editing.register,
        notes: editing.notes,
        example: editing.example,
      });
      setEditing(null);
      await loadCards();
      onCardsChanged();
    } catch (err) {
      setError(parseCommandError(err).message);
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="flex flex-col gap-[22px] px-[40px] pt-[8px] pb-[28px]">
      {/* Page Header */}
      <div className="flex items-center justify-between">
        <h1 className="text-[22px] font-bold leading-[28px] tracking-[-0.4px] text-[var(--clair-text-primary)]">
          Deck
        </h1>
        <span className="text-[12px] leading-[18px] text-[var(--clair-text-muted)]">
          {cards.length} {cards.length === 1 ? "card" : "cards"}
        </span>
      </div>

      {/* Search + Language Filter */}
      <div className="flex items-center gap-[10px]">
        <div className="flex h-[38px] flex-1 items-center gap-[8px] rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] transition-colors focus-within:border-[1.5px] focus-within:border-[var(--clair-border-brand-focus)]">
          <Search className="size-[15px] shrink-0 text-[var(--clair-text-muted)]" />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search phrases or meanings…"
            className="w-full bg-transparent text-[13px] leading-[20px] text-[var(--clair-text-primary)] placeholder:text-[var(--clair-text-muted)] focus:outline-none"
          />
        </div>

        <div className="relative h-[38px] w-[168px] shrink-0">
          <select
            value={langFilter}
            onChange={(e) => setLangFilter(e.target.value)}
            aria-label="Filter by language"
            className="h-full w-full appearance-none rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] pr-[32px] pl-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] transition-colors focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
          >
            <option value="">All languages</option>
            {LANGUAGE_OPTIONS.map((opt) => (
              <option key={opt.code} value={opt.code}>
                {opt.label}
              </option>
            ))}
          </select>
          <ChevronDown className="pointer-events-none absolute top-1/2 right-[12px] size-[15px] -translate-y-1/2 text-[var(--clair-text-muted)]" />
        </div>
      </div>

      {error && (
        <div
          role="alert"
          className="rounded-[12px] border border-[var(--clair-border-rose)] bg-[var(--clair-bg-rose-soft)] px-[14px] py-[10px] text-[12px] text-[var(--clair-text-rose)]"
        >
          {error}
        </div>
      )}

      {/* Deck List Card */}
      {loading ? (
        <div
          aria-busy="true"
          className="flex animate-pulse flex-col gap-[12px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] p-[20px] shadow-[var(--clair-shadow-card)]"
        >
          <div className="h-[44px] rounded-[10px] bg-[var(--clair-bg-subtle)]" />
          <div className="h-[44px] rounded-[10px] bg-[var(--clair-bg-subtle)]" />
          <div className="h-[44px] rounded-[10px] bg-[var(--clair-bg-subtle)]" />
        </div>
      ) : cards.length === 0 ? (
        <div className="rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[24px] py-[56px] text-center shadow-[var(--clair-shadow-card)]">
          <p className="text-[13px] leading-[20px] text-[var(--clair-text-secondary)]">
            {search || langFilter
              ? "No flashcards match your search."
              : "No flashcards yet. Highlight an expression and save it from the Lookup Popup."}
          </p>
        </div>
      ) : (
        <div className="divide-y divide-[var(--clair-border-subtle)] overflow-hidden rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] shadow-[var(--clair-shadow-card)]">
          {cards.map((card) => (
            <div
              key={card.id}
              role="button"
              tabIndex={0}
              onClick={() => setEditing(card)}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  setEditing(card);
                }
              }}
              className="flex cursor-pointer items-center justify-between gap-[16px] px-[20px] py-[16px] transition-colors hover:bg-[var(--clair-bg-canvas)]/55 focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-[var(--clair-border-brand-focus)]"
            >
              <div className="flex min-w-0 flex-1 flex-col gap-[4px]">
                <div className="flex flex-wrap items-center gap-[8px]">
                  <h3
                    dir="auto"
                    className="break-words text-[19px] font-semibold leading-[25px] tracking-[-0.2px] text-[var(--clair-text-primary)]"
                  >
                    {card.phrase}
                  </h3>
                  <RegisterBadge register={card.register} />
                  <span className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-muted)]">
                    {card.source_lang.toUpperCase()}
                  </span>
                </div>
                <p className="truncate text-[12px] leading-[18px] text-[var(--clair-text-secondary)]">
                  {card.meaning}
                </p>
              </div>

              <div
                className="flex shrink-0 items-center gap-[6px]"
                onClick={(e) => e.stopPropagation()}
              >
                <SpeakButton text={card.phrase} lang={card.source_lang} size="md" />
                <button
                  type="button"
                  onClick={() => setEditing(card)}
                  title="Edit card"
                  aria-label="Edit card"
                  className="inline-flex size-[28px] items-center justify-center rounded-[8px] bg-[var(--clair-bg-subtle)] text-[var(--clair-text-secondary)] transition-colors hover:bg-[var(--clair-bg-subtle-hover)] hover:text-[var(--clair-text-primary)]"
                >
                  <Pencil className="size-[14px]" />
                </button>
                <button
                  type="button"
                  onClick={() => void handleDelete(card)}
                  title="Delete card"
                  aria-label="Delete card"
                  className="inline-flex size-[28px] items-center justify-center rounded-[8px] bg-[var(--clair-bg-subtle)] text-[var(--clair-text-secondary)] transition-colors hover:bg-[var(--clair-bg-rose-soft)] hover:text-[var(--clair-text-rose)]"
                >
                  <Trash2 className="size-[14px]" />
                </button>
              </div>
            </div>
          ))}
        </div>
      )}

      {/* Edit Card Modal (Figma Proto / 05) */}
      {editing && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-[var(--clair-scrim)] p-[16px]"
          onClick={() => setEditing(null)}
        >
          <form
            role="dialog"
            aria-modal="true"
            aria-labelledby="edit-card-title"
            onSubmit={handleSaveEdit}
            onClick={(e) => e.stopPropagation()}
            className="flex w-[440px] max-w-full flex-col gap-[16px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] p-[24px] shadow-[var(--clair-shadow-modal)]"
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
                onClick={() => setEditing(null)}
                aria-label="Close modal"
                className="inline-flex size-[28px] items-center justify-center rounded-[8px] text-[var(--clair-text-muted)] transition-colors hover:bg-[var(--clair-bg-subtle)] hover:text-[var(--clair-text-primary)]"
              >
                <X className="size-[14px]" />
              </button>
            </div>

            <label className="flex flex-col gap-[4px]">
              <span className="text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
                Phrase
              </span>
              <input
                type="text"
                required
                autoFocus
                value={editing.phrase}
                onChange={(e) => setEditing({ ...editing, phrase: e.target.value })}
                className="h-[38px] w-full rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] transition-colors focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
              />
            </label>

            <label className="flex flex-col gap-[4px]">
              <span className="text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
                Meaning
              </span>
              <input
                type="text"
                required
                value={editing.meaning}
                onChange={(e) => setEditing({ ...editing, meaning: e.target.value })}
                className="h-[38px] w-full rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] transition-colors focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
              />
            </label>

            <div className="grid grid-cols-[1fr_120px] gap-[10px]">
              <label className="flex flex-col gap-[4px]">
                <span className="text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
                  Literal
                </span>
                <input
                  type="text"
                  value={editing.literal_translation ?? ""}
                  onChange={(e) =>
                    setEditing({
                      ...editing,
                      literal_translation: e.target.value || null,
                    })
                  }
                  placeholder="Optional literal gloss"
                  className="h-[38px] w-full rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] placeholder:text-[var(--clair-text-muted)] transition-colors focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
                />
              </label>

              <label className="flex flex-col gap-[4px]">
                <span className="text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
                  Register
                </span>
                <div className="relative h-[38px]">
                  <select
                    value={editing.register}
                    onChange={(e) =>
                      setEditing({ ...editing, register: e.target.value as Register })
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

            <div className="flex items-center justify-end gap-[8px] pt-[6px]">
              <button
                type="button"
                onClick={() => setEditing(null)}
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
      )}
    </div>
  );
}
