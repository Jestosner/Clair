import { useCallback, useEffect, useState } from "react";
import { Pencil, Search, Trash2, X } from "lucide-react";

import { clairApi, parseCommandError } from "../lib/api";
import type { Flashcard, Register } from "../types/clair";
import { LANGUAGE_OPTIONS } from "../types/clair";
import { RegisterBadge, SpeakButton } from "./RegisterBadge";

export function DeckTab() {
  const [cards, setCards] = useState<Flashcard[]>([]);
  const [search, setSearch] = useState("");
  const [langFilter, setLangFilter] = useState("");
  const [editing, setEditing] = useState<Flashcard | null>(null);
  const [error, setError] = useState<string | null>(null);

  const loadCards = useCallback(async () => {
    try {
      const list = await clairApi.listFlashcards(langFilter || undefined, search || undefined);
      setCards(list);
      setError(null);
    } catch (err) {
      setError(parseCommandError(err).message);
    }
  }, [langFilter, search]);

  useEffect(() => {
    const timer = setTimeout(() => {
      void loadCards();
    }, 150);
    return () => clearTimeout(timer);
  }, [loadCards]);

  const handleDelete = async (card: Flashcard) => {
    try {
      await clairApi.deleteFlashcard(card.id);
      await loadCards();
    } catch (err) {
      setError(parseCommandError(err).message);
    }
  };

  const handleSaveEdit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!editing) return;
    try {
      await clairApi.updateFlashcard({
        id: editing.id,
        phrase: editing.phrase,
        context_sentence: editing.context_sentence,
        meaning: editing.meaning,
        literal_translation: editing.literal_translation,
        register: editing.register,
        notes: editing.notes,
        example: editing.example,
      });
      setEditing(null);
      await loadCards();
    } catch (err) {
      setError(parseCommandError(err).message);
    }
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center gap-2">
        <div className="relative flex-1 min-w-[200px]">
          <Search className="pointer-events-none absolute top-2.5 left-3 h-4 w-4 text-slate-400" />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search saved phrases, meanings, or notes…"
            className="w-full rounded-xl border border-slate-200 bg-white py-2 pr-3 pl-9 text-sm outline-none focus:border-indigo-500 dark:border-slate-800 dark:bg-slate-900"
          />
        </div>
        <select
          value={langFilter}
          onChange={(e) => setLangFilter(e.target.value)}
          className="rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm outline-none focus:border-indigo-500 dark:border-slate-800 dark:bg-slate-900"
        >
          <option value="">All languages</option>
          {LANGUAGE_OPTIONS.map((opt) => (
            <option key={opt.code} value={opt.code}>
              {opt.label}
            </option>
          ))}
        </select>
      </div>

      {error && (
        <div className="rounded-xl border border-rose-200 bg-rose-50 px-3.5 py-2 text-xs text-rose-700 dark:border-rose-900 dark:bg-rose-950/50 dark:text-rose-300">
          {error}
        </div>
      )}

      {cards.length === 0 ? (
        <div className="rounded-2xl border border-dashed border-slate-300 bg-white p-10 text-center text-xs text-slate-500 dark:border-slate-800 dark:bg-slate-900/60 dark:text-slate-400">
          No flashcards match your filter yet. Save phrases from the Lookup Popup or Playground!
        </div>
      ) : (
        <div className="space-y-2.5">
          {cards.map((card) => (
            <div
              key={card.id}
              className="rounded-xl border border-slate-200 bg-white p-4 shadow-xs transition hover:border-indigo-200 dark:border-slate-800 dark:bg-slate-900 dark:hover:border-indigo-900"
            >
              <div className="flex items-start justify-between gap-3">
                <div className="min-w-0 space-y-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-bold uppercase text-slate-600 dark:bg-slate-800 dark:text-slate-300">
                      {card.source_lang}
                    </span>
                    <h3 className="text-sm font-semibold text-slate-900 dark:text-slate-100">
                      {card.phrase}
                    </h3>
                    <RegisterBadge register={card.register} />
                    <span className="text-[11px] text-slate-400">
                      {card.srs.state} · {card.srs.reps} reps
                    </span>
                  </div>
                  <p className="text-sm text-slate-700 dark:text-slate-300">{card.meaning}</p>
                  {card.literal_translation && (
                    <p className="text-xs italic text-slate-500 dark:text-slate-400">
                      Lit. “{card.literal_translation}”
                    </p>
                  )}
                </div>

                <div className="flex shrink-0 items-center gap-1">
                  <SpeakButton text={card.phrase} lang={card.source_lang} compact />
                  <button
                    type="button"
                    onClick={() => setEditing(card)}
                    title="Edit card"
                    className="rounded-md p-1.5 text-slate-500 hover:bg-slate-100 hover:text-indigo-600 dark:hover:bg-slate-800"
                  >
                    <Pencil className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleDelete(card)}
                    title="Delete card"
                    className="rounded-md p-1.5 text-slate-500 hover:bg-rose-50 hover:text-rose-600 dark:hover:bg-rose-950/60"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
            </div>
          ))}
        </div>
      )}

      {/* Edit Modal */}
      {editing && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/50 p-4 backdrop-blur-xs">
          <form
            onSubmit={handleSaveEdit}
            className="w-full max-w-md space-y-3 rounded-2xl border border-slate-200 bg-white p-5 shadow-xl dark:border-slate-800 dark:bg-slate-900"
          >
            <div className="flex items-center justify-between">
              <h3 className="text-sm font-semibold">Edit Flashcard</h3>
              <button
                type="button"
                onClick={() => setEditing(null)}
                className="rounded p-1 text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <label className="block space-y-1 text-xs font-medium text-slate-600 dark:text-slate-300">
              Phrase
              <input
                type="text"
                required
                value={editing.phrase}
                onChange={(e) => setEditing({ ...editing, phrase: e.target.value })}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-1.5 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </label>

            <label className="block space-y-1 text-xs font-medium text-slate-600 dark:text-slate-300">
              Meaning
              <textarea
                rows={2}
                required
                value={editing.meaning}
                onChange={(e) => setEditing({ ...editing, meaning: e.target.value })}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-1.5 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </label>

            <div className="grid grid-cols-2 gap-2">
              <label className="block space-y-1 text-xs font-medium text-slate-600 dark:text-slate-300">
                Literal Translation
                <input
                  type="text"
                  value={editing.literal_translation ?? ""}
                  onChange={(e) =>
                    setEditing({
                      ...editing,
                      literal_translation: e.target.value || null,
                    })
                  }
                  className="w-full rounded-lg border border-slate-300 bg-slate-50 px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-950"
                />
              </label>

              <label className="block space-y-1 text-xs font-medium text-slate-600 dark:text-slate-300">
                Register
                <select
                  value={editing.register}
                  onChange={(e) =>
                    setEditing({ ...editing, register: e.target.value as Register })
                  }
                  className="w-full rounded-lg border border-slate-300 bg-slate-50 px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-950"
                >
                  <option value="formal">Formal</option>
                  <option value="neutral">Neutral</option>
                  <option value="casual">Casual</option>
                  <option value="slang">Slang</option>
                </select>
              </label>
            </div>

            <label className="block space-y-1 text-xs font-medium text-slate-600 dark:text-slate-300">
              Notes
              <textarea
                rows={2}
                value={editing.notes ?? ""}
                onChange={(e) => setEditing({ ...editing, notes: e.target.value || null })}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-950"
              />
            </label>

            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => setEditing(null)}
                className="rounded-lg border border-slate-300 px-3 py-1.5 text-xs font-medium dark:border-slate-700"
              >
                Cancel
              </button>
              <button
                type="submit"
                className="rounded-lg bg-indigo-600 px-4 py-1.5 text-xs font-semibold text-white hover:bg-indigo-700"
              >
                Save Changes
              </button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
}
