import { useCallback, useEffect, useState } from "react";
import {
  BookmarkCheck,
  BookmarkPlus,
  ChevronDown,
  ChevronUp,
  MessageSquare,
  Trash2,
} from "lucide-react";

import { clairApi, parseCommandError } from "../lib/api";
import type { LookupHistoryEntry, SavedFollowUpChat } from "../types/clair";
import { ExplanationCard } from "./ExplanationCard";
import { FollowUpChat } from "./FollowUpChat";
import { RegisterBadge } from "./RegisterBadge";

type HistorySection = "lookups" | "chats";

function formatShortDate(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

export function HistoryTab({ onCardSaved }: { onCardSaved: () => void }) {
  const [loading, setLoading] = useState(true);
  const [section, setSection] = useState<HistorySection>("lookups");
  const [entries, setEntries] = useState<LookupHistoryEntry[]>([]);
  const [chats, setChats] = useState<SavedFollowUpChat[]>([]);
  const [expandedId, setExpandedId] = useState<number | null>(null);
  const [expandedChatId, setExpandedChatId] = useState<string | null>(null);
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

  const loadChats = useCallback(async () => {
    try {
      const list = await clairApi.listFollowupChats(100);
      setChats(list);
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    }
  }, []);

  useEffect(() => {
    void Promise.all([loadHistory(), loadChats()]).finally(() => {
      setLoading(false);
    });

    const unlistenChatsPromise = clairApi
      .onChatsChanged(() => {
        void loadChats();
      })
      .catch(() => () => {});

    return () => {
      void unlistenChatsPromise.then((unlisten) => unlisten());
    };
  }, [loadHistory, loadChats]);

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

  const handleClearLookups = async () => {
    try {
      await clairApi.clearLookupHistory();
      setEntries([]);
      setExpandedId(null);
      setNotice({
        kind: "ok",
        text: "Lookup history cleared (saved cards and saved chats remain intact).",
      });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    }
  };

  const handleDeleteChat = async (chat: SavedFollowUpChat) => {
    try {
      await clairApi.deleteFollowupChat(chat.id);
      setChats((prev) => prev.filter((c) => c.id !== chat.id));
      if (expandedChatId === chat.id) setExpandedChatId(null);
      setNotice({ kind: "ok", text: `Deleted saved chat for “${chat.phrase}”.` });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    }
  };

  const handleClearChats = async () => {
    try {
      await clairApi.clearFollowupChats();
      setChats([]);
      setExpandedChatId(null);
      setNotice({
        kind: "ok",
        text: "Saved follow-up chats cleared (lookup history and cards remain intact).",
      });
    } catch (err) {
      setNotice({ kind: "err", text: parseCommandError(err).message });
    }
  };

  return (
    <div className="flex flex-col gap-[22px] px-[40px] pt-[8px] pb-[28px]">
      {/* Page Header */}
      <div className="flex flex-wrap items-center justify-between gap-[12px]">
        <div className="flex items-center gap-[16px]">
          <h1 className="text-[22px] font-bold leading-[28px] tracking-[-0.4px] text-[var(--clair-text-primary)]">
            History
          </h1>

          {/* Segmented Sub-tab Switch: Lookups vs Saved chats */}
          <div
            role="tablist"
            aria-label="History sections"
            className="inline-flex items-center gap-[2px] rounded-[10px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] p-[3px]"
          >
            <button
              type="button"
              role="tab"
              aria-selected={section === "lookups"}
              onClick={() => {
                setSection("lookups");
                setNotice(null);
              }}
              className={`inline-flex items-center gap-[6px] rounded-[7px] px-[10px] py-[4px] text-[12px] font-semibold transition-colors ${
                section === "lookups"
                  ? "bg-[var(--clair-bg-brand-soft)] text-[var(--clair-text-brand)]"
                  : "text-[var(--clair-text-secondary)] hover:text-[var(--clair-text-primary)]"
              }`}
            >
              <span>Lookups</span>
              <span className="text-[10px] font-medium opacity-75">{entries.length}</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={section === "chats"}
              onClick={() => {
                setSection("chats");
                setNotice(null);
              }}
              className={`inline-flex items-center gap-[6px] rounded-[7px] px-[10px] py-[4px] text-[12px] font-semibold transition-colors ${
                section === "chats"
                  ? "bg-[var(--clair-bg-brand-soft)] text-[var(--clair-text-brand)]"
                  : "text-[var(--clair-text-secondary)] hover:text-[var(--clair-text-primary)]"
              }`}
            >
              <MessageSquare className="size-[12px]" />
              <span>Saved chats</span>
              <span className="text-[10px] font-medium opacity-75">{chats.length}</span>
            </button>
          </div>
        </div>

        {section === "lookups" && entries.length > 0 && (
          <button
            type="button"
            onClick={() => void handleClearLookups()}
            className="rounded-[6px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[10px] py-[4px] text-[11px] font-medium text-[var(--clair-text-secondary)] transition-colors hover:border-[var(--clair-border-rose)] hover:text-[var(--clair-text-rose)]"
          >
            Clear history
          </button>
        )}

        {section === "chats" && chats.length > 0 && (
          <button
            type="button"
            onClick={() => void handleClearChats()}
            className="rounded-[6px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[10px] py-[4px] text-[11px] font-medium text-[var(--clair-text-secondary)] transition-colors hover:border-[var(--clair-border-rose)] hover:text-[var(--clair-text-rose)]"
          >
            Clear chats
          </button>
        )}
      </div>

      {notice && (
        <div
          aria-live="polite"
          className={`rounded-[12px] border px-[14px] py-[10px] text-[12px] ${
            notice.kind === "ok"
              ? "border-[var(--clair-border-emerald)] bg-[var(--clair-bg-emerald-soft)] text-[var(--clair-text-emerald)]"
              : "border-[var(--clair-border-rose)] bg-[var(--clair-bg-rose-soft)] text-[var(--clair-text-rose)]"
          }`}
        >
          {notice.text}
        </div>
      )}

      {/* Lookups Accordion */}
      {section === "lookups" &&
        (loading ? (
          <div
            aria-busy="true"
            className="flex animate-pulse flex-col gap-[12px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] p-[20px] shadow-[var(--clair-shadow-card)]"
          >
            <div className="h-[36px] rounded-[10px] bg-[var(--clair-bg-subtle)]" />
            <div className="h-[36px] rounded-[10px] bg-[var(--clair-bg-subtle)]" />
            <div className="h-[36px] rounded-[10px] bg-[var(--clair-bg-subtle)]" />
          </div>
        ) : entries.length === 0 ? (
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
                    aria-expanded={isExpanded}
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
        ))}

      {/* Saved Follow-up Chats Accordion */}
      {section === "chats" &&
        (loading ? (
          <div
            aria-busy="true"
            className="flex animate-pulse flex-col gap-[12px] rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] p-[20px] shadow-[var(--clair-shadow-card)]"
          >
            <div className="h-[36px] rounded-[10px] bg-[var(--clair-bg-subtle)]" />
            <div className="h-[36px] rounded-[10px] bg-[var(--clair-bg-subtle)]" />
          </div>
        ) : chats.length === 0 ? (
          <div className="rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[24px] py-[56px] text-center shadow-[var(--clair-shadow-card)]">
            <p className="text-[13px] leading-[20px] text-[var(--clair-text-secondary)]">
              No saved chats yet. Ask a follow-up in the popup and click{" "}
              <strong className="font-semibold text-[var(--clair-text-primary)]">Save chat</strong>{" "}
              to keep it here.
            </p>
          </div>
        ) : (
          <div className="divide-y divide-[var(--clair-border-subtle)] overflow-hidden rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] shadow-[var(--clair-shadow-card)]">
            {chats.map((chat) => {
              const isExpanded = expandedChatId === chat.id;
              const userTurns = chat.messages.filter((m) => m.role === "user").length;
              return (
                <div key={chat.id}>
                  <button
                    type="button"
                    aria-expanded={isExpanded}
                    onClick={() => setExpandedChatId(isExpanded ? null : chat.id)}
                    className="flex w-full items-center justify-between gap-[12px] px-[20px] py-[14px] text-left transition-colors hover:bg-[var(--clair-bg-canvas)]/55"
                  >
                    <div className="flex min-w-0 items-center gap-[10px]">
                      <span className="shrink-0 text-[10px] font-medium leading-[14px] text-[var(--clair-text-muted)]">
                        {chat.source_lang.toUpperCase()}
                      </span>
                      <span
                        dir="auto"
                        className="truncate text-[15px] font-semibold leading-[21px] tracking-[-0.15px] text-[var(--clair-text-primary)]"
                      >
                        {chat.phrase}
                      </span>
                      <RegisterBadge register={chat.explanation.register} />
                      <span className="shrink-0 rounded-full border border-[var(--clair-border-brand)] bg-[var(--clair-bg-brand-soft)] px-[7px] py-[1px] text-[10px] font-medium text-[var(--clair-text-brand)]">
                        {userTurns} {userTurns === 1 ? "question" : "questions"}
                      </span>
                    </div>
                    <div className="flex shrink-0 items-center gap-[10px]">
                      <span className="text-[11px] text-[var(--clair-text-muted)]">
                        {formatShortDate(chat.updated_at)}
                      </span>
                      {isExpanded ? (
                        <ChevronUp className="size-[16px] text-[var(--clair-text-muted)]" />
                      ) : (
                        <ChevronDown className="size-[16px] text-[var(--clair-text-muted)]" />
                      )}
                    </div>
                  </button>

                  {isExpanded && (
                    <div className="border-t border-[var(--clair-border-subtle)] bg-[var(--clair-bg-canvas)] px-[20px] py-[16px]">
                      <ExplanationCard
                        phrase={chat.phrase}
                        sourceLang={chat.source_lang}
                        explanation={chat.explanation}
                        density="full"
                        expanded
                      />

                      <div className="mt-[16px] flex flex-col gap-[10px] border-t border-[var(--clair-border-subtle)] pt-[14px]">
                        <span className="inline-flex items-center gap-[5px] text-[10px] font-semibold tracking-[0.6px] text-[var(--clair-text-brand)] uppercase">
                          <MessageSquare className="size-[12px]" />
                          Follow-up chat
                        </span>
                        <FollowUpChat messages={chat.messages} variant="history" />
                      </div>

                      <div className="mt-[14px] flex justify-end border-t border-[var(--clair-border-subtle)] pt-[12px]">
                        <button
                          type="button"
                          onClick={() => void handleDeleteChat(chat)}
                          className="inline-flex items-center gap-[6px] rounded-[8px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] py-[6px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-secondary)] transition-colors hover:border-[var(--clair-border-rose)] hover:text-[var(--clair-text-rose)]"
                        >
                          <Trash2 className="size-[13px]" />
                          Delete chat
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        ))}
    </div>
  );
}
