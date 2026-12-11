import { useCallback, useEffect, useState } from "react";
import { BookmarkPlus, ChevronDown, ChevronUp, Trash2 } from "lucide-react";

import { clairApi, parseCommandError } from "../lib/api";
import type { LookupHistoryEntry } from "../types/clair";
import { ExplanationCard } from "./ExplanationCard";
import { RegisterBadge } from "./RegisterBadge";

export function HistoryTab() {
  const [entries, setEntries] = useState<LookupHistoryEntry[]>([]);
  const [expandedId, setExpandedId] = useState<number | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  const loadHistory = useCallback(async () => {
    const list = await clairApi.listLookupHistory(100);
    setEntries(list);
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
      setMessage(`Saved “${entry.phrase}” to your flashcard deck.`);
    } catch (err) {
      const parsed = parseCommandError(err);
      setMessage(
        parsed.code === "duplicate_card"
          ? `“${entry.phrase}” is already in your flashcard deck.`
          : parsed.message,
      );
    }
  };

  const handleClear = async () => {
    await clairApi.clearLookupHistory();
    setEntries([]);
    setMessage("Lookup history cleared (saved flashcards & cache remain intact).");
  };

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <p className="text-xs text-slate-500 dark:text-slate-400">
          Recent phrases decoded by Clair (cached locally for instant repeat lookups).
        </p>
        {entries.length > 0 && (
          <button
            type="button"
            onClick={() => void handleClear()}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs font-medium text-slate-600 hover:border-rose-200 hover:text-rose-600 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300"
          >
            <Trash2 className="h-3.5 w-3.5" />
            Clear History
          </button>
        )}
      </div>

      {message && (
        <div className="rounded-xl border border-indigo-200 bg-indigo-50 px-3.5 py-2 text-xs text-indigo-800 dark:border-indigo-900 dark:bg-indigo-950/60 dark:text-indigo-200">
          {message}
        </div>
      )}

      {entries.length === 0 ? (
        <div className="rounded-2xl border border-dashed border-slate-300 bg-white p-10 text-center text-xs text-slate-500 dark:border-slate-800 dark:bg-slate-900/60 dark:text-slate-400">
          No lookup history yet. Highlight a French expression anywhere and press your hotkey!
        </div>
      ) : (
        <div className="space-y-2.5">
          {entries.map((entry) => {
            const isExpanded = expandedId === entry.id;
            return (
              <div
                key={entry.id}
                className="overflow-hidden rounded-xl border border-slate-200 bg-white shadow-xs dark:border-slate-800 dark:bg-slate-900"
              >
                <div className="flex items-center justify-between gap-3 px-4 py-3">
                  <button
                    type="button"
                    onClick={() => setExpandedId(isExpanded ? null : entry.id)}
                    className="flex min-w-0 flex-1 items-center gap-2.5 text-left"
                  >
                    <span className="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-bold uppercase text-slate-600 dark:bg-slate-800 dark:text-slate-300">
                      {entry.source_lang}→{entry.target_lang}
                    </span>
                    <span className="truncate text-sm font-semibold text-slate-900 dark:text-slate-100">
                      {entry.phrase}
                    </span>
                    <RegisterBadge register={entry.explanation.register} />
                  </button>

                  <div className="flex shrink-0 items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() => void handleSaveEntry(entry)}
                      title="Save as flashcard"
                      className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2.5 py-1 text-xs font-medium text-slate-700 hover:border-indigo-300 hover:text-indigo-700 dark:border-slate-700 dark:text-slate-300"
                    >
                      <BookmarkPlus className="h-3.5 w-3.5" />
                      Save
                    </button>
                    <button
                      type="button"
                      onClick={() => setExpandedId(isExpanded ? null : entry.id)}
                      className="rounded p-1 text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
                    >
                      {isExpanded ? (
                        <ChevronUp className="h-4 w-4" />
                      ) : (
                        <ChevronDown className="h-4 w-4" />
                      )}
                    </button>
                  </div>
                </div>

                {isExpanded && (
                  <div className="border-t border-slate-100 px-4 py-4 dark:border-slate-800">
                    <ExplanationCard
                      phrase={entry.phrase}
                      sourceLang={entry.source_lang}
                      explanation={entry.explanation}
                    />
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
