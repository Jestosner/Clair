import { useCallback, useEffect, useState } from "react";
import { BookmarkCheck, BookmarkPlus, ChevronDown, ChevronUp } from "lucide-react";

import { clairApi, parseCommandError } from "../lib/api";
import type { LookupHistoryEntry } from "../types/clair";
import { ExplanationCard } from "./ExplanationCard";
import { RegisterBadge } from "./RegisterBadge";

export function HistoryTab({ onCardSaved }: { onCardSaved: () => void }) {
  const [entries, setEntries] = useState<LookupHistoryEntry[]>([]);
  const [expandedId, setExpandedId] = useState<number | null>(null);
  const [savedIds, setSavedIds] = useState<Set<number>>(new Set());
  const [notice, setNotice] = useState<{ kind: "ok" | "err"; text: string } | null>(null);

  const loadHistory = useCallback(async () => {
    try {
      const list = await clairApi.listLookupHistory(100);
      setEntries(list);
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    }
  }, []);

  useEffect(() => {
    void loadHistory();
  }, [loadHistory]);

  const handleSaveEntry = async (entry: LookupHistoryEntry) => {
    try {
      await clairApi.saveFlashcard({
        source_lang: entry.source_lang,
        target_lang: entry.target_lang,
        phrase: entry.phrase,
        context_sentence: entry.context,
        meaning: entry.explanation.meaning,
        literal_translation: entry.explanation.literal_translation,
        register: entry.explanation.register,
        notes: entry.explanation.grammar_notes.join("\n") || null,
        example: entry.explanation.examples[0] ?? null,
      });
      setSavedIds((prev) => new Set(prev).add(entry.id));
      setNotice({ kind: "ok", text: `Saved “${entry.phrase}” to your deck.` });
      onCardSaved();
    } catch (err) {
      const parsed = parseCommandError(err);
      if (parsed.code === "duplicate_card") {
        setSavedIds((prev) => new Set(prev).add(entry.id));
        setNotice({ kind: "ok", text: `“${entry.phrase}” is already in your deck.` });
      } else {
        setNotice({ kind: "err", text: parsed.message });
      }
    }
  };

  const handleClear = async () => {
    try {
      await clairApi.clearLookupHistory();
      setEntries([]);
      setExpandedId(null);
      setNotice({ kind: "ok", text: "Lookup history cleared (saved cards remain intact)." });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    }
  };

  return (
    <div className="flex flex-col gap-[22px] px-[40px] pt-[8px] pb-[28px]">
      {/* Page Header */}
      <div className="flex items-center justify-between">
        <h1 className="text-[22px] font-bold leading-[28px] tracking-[-0.4px] text-[var(--clair-text-primary)]">
          History
        </h1>
        {entries.length > 0 && (
          <button
            type="button"
            onClick={() => void handleClear()}
            className="rounded-[6px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[10px] py-[4px] text-[11px] font-medium text-[var(--clair-text-secondary)] transition-colors hover:border-[var(--clair-border-rose)] hover:text-[var(--clair-text-rose)]"
          >
            Clear history
          </button>
        )}
      </div>

      {notice && (
        <div
          className={`rounded-[12px] border px-[14px] py-[10px] text-[12px] ${
            notice.kind === "ok"
              ? "border-[var(--clair-border-emerald)] bg-[var(--clair-bg-emerald-soft)] text-[var(--clair-text-emerald)]"
              : "border-[var(--clair-border-rose)] bg-[var(--clair-bg-rose-soft)] text-[var(--clair-text-rose)]"
          }`}
        >
          {notice.text}
        </div>
      )}

      {/* History Accordion Card (Figma Proto / 06 & 07) */}
      {entries.length === 0 ? (
        <div className="rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[24px] py-[56px] text-center shadow-[var(--clair-shadow-card)]">
          <p className="text-[13px] leading-[20px] text-[var(--clair-text-secondary)]">
            No lookup history yet. Highlight any expression anywhere and press your hotkey.
          </p>
        </div>
      ) : (
        <div className="divide-y divide-[var(--clair-border-subtle)] overflow-hidden rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] shadow-[var(--clair-shadow-card)]">
          {entries.map((entry) => {
            const isExpanded = expandedId === entry.id;
            const isSaved = savedIds.has(entry.id);
            return (
              <div key={entry.id}>
                <button
                  type="button"
                  onClick={() => setExpandedId(isExpanded ? null : entry.id)}
                  className="flex w-full items-center justify-between gap-[12px] px-[20px] py-[14px] text-left transition-colors hover:bg-[var(--clair-bg-canvas)]/55"
                >
                  <div className="flex min-w-0 items-center gap-[10px]">
                    <span className="shrink-0 text-[10px] font-medium leading-[14px] text-[var(--clair-text-muted)]">
                      {entry.source_lang.toUpperCase()}
                    </span>
                    <span
                      dir="auto"
                      className="truncate text-[15px] font-semibold leading-[21px] tracking-[-0.15px] text-[var(--clair-text-primary)]"
                    >
                      {entry.phrase}
                    </span>
                    <RegisterBadge register={entry.explanation.register} />
                  </div>
                  {isExpanded ? (
                    <ChevronUp className="size-[16px] shrink-0 text-[var(--clair-text-muted)]" />
                  ) : (
                    <ChevronDown className="size-[16px] shrink-0 text-[var(--clair-text-muted)]" />
                  )}
                </button>

                {isExpanded && (
                  <div className="border-t border-[var(--clair-border-subtle)] bg-[var(--clair-bg-canvas)] px-[20px] py-[16px]">
                    <ExplanationCard
                      phrase={entry.phrase}
                      sourceLang={entry.source_lang}
                      explanation={entry.explanation}
                      density="full"
                      expanded
                    />
                    <div className="mt-[14px] flex justify-end border-t border-[var(--clair-border-subtle)] pt-[12px]">
                      {isSaved ? (
                        <span className="inline-flex items-center gap-[6px] rounded-[8px] bg-[var(--clair-bg-emerald-soft)] px-[12px] py-[6px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-emerald)]">
                          <BookmarkCheck className="size-[13px]" />
                          Saved
                        </span>
                      ) : (
                        <button
                          type="button"
                          onClick={() => void handleSaveEntry(entry)}
                          className="inline-flex items-center gap-[6px] rounded-[8px] bg-[var(--clair-bg-brand-solid)] px-[12px] py-[6px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-on-brand)] transition-colors hover:bg-[var(--clair-bg-brand-hover)]"
                        >
                          <BookmarkPlus className="size-[13px]" />
                          Save card
                        </button>
                      )}
                    </div>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
