import { useCallback, useEffect, useState } from "react";
import { ChevronDown, Pencil, Search, Trash2 } from "lucide-react";

import { clairApi, parseCommandError } from "../lib/api";
import type { Flashcard } from "../types/clair";
import { LANGUAGE_OPTIONS } from "../types/clair";
import { EditCardModal } from "./EditCardModal";
import { RegisterBadge, SpeakButton } from "./RegisterBadge";

export function DeckTab({ onCardsChanged }: { onCardsChanged: () => void }) {
  const [loading, setLoading] = useState(true);
  const [cards, setCards] = useState<Flashcard[]>([]);
  const [availableTags, setAvailableTags] = useState<string[]>([]);
  const [search, setSearch] = useState("");
  const [langFilter, setLangFilter] = useState("");
  const [tagFilter, setTagFilter] = useState("");
  const [editing, setEditing] = useState<Flashcard | null>(null);
  const [error, setError] = useState<string | null>(null);

  const loadCards = useCallback(async () => {
    try {
      const [list, tags] = await Promise.all([
        clairApi.listFlashcards(
          langFilter || undefined,
          search || undefined,
          tagFilter || undefined,
        ),
        clairApi.listFlashcardTags(),
      ]);
      setCards(list);
      setAvailableTags(tags);
      if (tagFilter && !tags.includes(tagFilter)) {
        setTagFilter("");
      }
      setError(null);
    } catch (err) {
      setError(parseCommandError(err).message);
    } finally {
      setLoading(false);
    }
  }, [langFilter, search, tagFilter]);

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

  const handleDelete = async (card: Flashcard) => {
    try {
      await clairApi.deleteFlashcard(card.id);
      await loadCards();
      onCardsChanged();
    } catch (err) {
      setError(parseCommandError(err).message);
    }
  };

  const handleSavedEdit = async () => {
    setEditing(null);
    await loadCards();
    onCardsChanged();
  };

  const hasFilters = Boolean(search || langFilter || tagFilter);

  return (
    <div className="flex flex-col gap-[22px] px-[40px] pt-[8px] pb-[28px]">
      {/* Page Header */}
      <div className="flex items-center justify-between">
        <h1 className="text-[22px] font-bold leading-[28px] tracking-[-0.4px] text-[var(--clair-text-primary)]">
          Deck
        </h1>
        <span className="text-[12px] leading-[18px] text-[var(--clair-text-muted)] tabular-nums">
          {cards.length} {cards.length === 1 ? "card" : "cards"}
        </span>
      </div>

      {/* Search + Language + Optional Tag Filter */}
      <div className="flex flex-wrap items-center gap-[10px]">
        <div className="flex h-[38px] min-w-[200px] flex-1 items-center gap-[8px] rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] transition-colors focus-within:border-[1.5px] focus-within:border-[var(--clair-border-brand-focus)]">
          <Search className="size-[15px] shrink-0 text-[var(--clair-text-muted)]" />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search phrases, meanings, or tags…"
            className="w-full bg-transparent text-[13px] leading-[20px] text-[var(--clair-text-primary)] placeholder:text-[var(--clair-text-muted)] focus:outline-none"
          />
        </div>

        <div className="relative h-[38px] w-[156px] shrink-0">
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

        {availableTags.length > 0 && (
          <div className="relative h-[38px] w-[148px] shrink-0">
            <select
              value={tagFilter}
              onChange={(e) => setTagFilter(e.target.value)}
              aria-label="Filter by tag"
              className="h-full w-full appearance-none rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] pr-[32px] pl-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] transition-colors focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
            >
              <option value="">All tags</option>
              {availableTags.map((tag) => (
                <option key={tag} value={tag}>
                  #{tag}
                </option>
              ))}
            </select>
            <ChevronDown className="pointer-events-none absolute top-1/2 right-[12px] size-[15px] -translate-y-1/2 text-[var(--clair-text-muted)]" />
          </div>
        )}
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
            {hasFilters
              ? "No flashcards match your filters."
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
                {card.tags && card.tags.length > 0 && (
                  <div className="flex flex-wrap items-center gap-[5px] pt-[2px]">
                    {card.tags.map((tag) => (
                      <span
                        key={tag}
                        className="rounded-[5px] bg-[var(--clair-bg-subtle)] px-[6px] py-[1px] text-[10px] font-medium leading-[14px] text-[var(--clair-text-secondary)]"
                      >
                        #{tag}
                      </span>
                    ))}
                  </div>
                )}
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

      {editing && (
        <EditCardModal
          card={editing}
          availableTags={availableTags}
          onClose={() => setEditing(null)}
          onSaved={() => void handleSavedEdit()}
        />
      )}
    </div>
  );
}
