import { useEffect, useRef, useState } from "react";
import {
  AlertCircle,
  BookmarkCheck,
  BookmarkPlus,
  BookOpen,
  ChevronDown,
  ChevronUp,
  ExternalLink,
  MessageSquare,
  MessageSquarePlus,
  Pin,
  PinOff,
  ScanText,
  Send,
  X,
} from "lucide-react";

import { clairApi, parseCommandError } from "../lib/api";
import { useTheme } from "../lib/theme";
import type {
  CommandError,
  LookupResult,
  LookupSnapshot,
  NewFlashcard,
  PopupChatState,
} from "../types/clair";
import { BrandAppIcon, BrandLogoLockup } from "./BrandMark";
import { commitTagText, TagInput } from "./EditCardModal";
import { ExplanationCard } from "./ExplanationCard";
import { FollowUpChat } from "./FollowUpChat";

const COMPACT_HEIGHT = 520;
const EXPANDED_HEIGHT = 690;
const EMPTY_CHAT: PopupChatState = {
  messages: [],
  savedChatId: null,
  savedMessageCount: 0,
};

export function PopupView() {
  useTheme();

  const [snapshot, setSnapshot] = useState<LookupSnapshot>({ status: "idle" });
  const [hotkey, setHotkey] = useState("Ctrl+Alt+T");
  const [ocrHotkey, setOcrHotkey] = useState("Ctrl+Alt+O");
  const [pinned, setPinned] = useState(false);
  const [expanded, setExpanded] = useState(false);

  // Follow-up chat state (never overrides the original highlighted explanation)
  const [showFollowUp, setShowFollowUp] = useState(false);
  const [followUp, setFollowUp] = useState("");
  const [chatState, setChatState] = useState<PopupChatState>(EMPTY_CHAT);
  const [pendingQuestion, setPendingQuestion] = useState<string | null>(null);
  const [chatError, setChatError] = useState<{ question: string; error: CommandError } | null>(
    null,
  );
  const [chatSaveStatus, setChatSaveStatus] = useState<"idle" | "saving">("idle");
  const [chatSaveError, setChatSaveError] = useState<string | null>(null);
  const [manualInput, setManualInput] = useState("");
  const [busyExplain, setBusyExplain] = useState(false);

  const lookupGenRef = useRef(0);
  const followUpInputRef = useRef<HTMLInputElement | null>(null);
  const chatEndRef = useRef<HTMLDivElement | null>(null);

  const resetChatUi = () => {
    setChatState(EMPTY_CHAT);
    setPendingQuestion(null);
    setChatError(null);
    setChatSaveStatus("idle");
    setChatSaveError(null);
    setShowFollowUp(false);
    setFollowUp("");
  };

  // Save Drawer state (Figma Popup Flow / 06)
  const [saveOpen, setSaveOpen] = useState(false);
  const [pinnedBeforeSave, setPinnedBeforeSave] = useState(false);
  const [draft, setDraft] = useState<NewFlashcard | null>(null);
  const [pendingTag, setPendingTag] = useState("");
  const [availableTags, setAvailableTags] = useState<string[]>([]);
  const [saveStatus, setSaveStatus] = useState<"idle" | "saving" | "saved">("idle");
  const [saveError, setSaveError] = useState<CommandError | null>(null);
  const [launchingOcr, setLaunchingOcr] = useState(false);

  const handleStartOcr = async () => {
    if (launchingOcr) return;
    setLaunchingOcr(true);
    try {
      await clairApi.startScreenOcr();
    } catch (err) {
      setSnapshot({
        status: "error",
        phrase: null,
        error: parseCommandError(err),
      });
    } finally {
      setLaunchingOcr(false);
    }
  };

  useEffect(() => {
    let active = true;

    const unlistenPromise = clairApi
      .onLookupUpdated((next) => {
        if (!active) return;
        lookupGenRef.current += 1;
        setSnapshot(next);
        setSaveOpen(false);
        setSaveStatus("idle");
        setSaveError(null);
        resetChatUi();
        setExpanded(false);
        void clairApi.resizePopup(COMPACT_HEIGHT).catch(() => {});
      })
      .catch(() => () => {});

    // Hydrate latest snapshot + active chat AFTER registering the listener so a lazily created
    // popup never misses a fast cached lookup transition.
    void unlistenPromise.then(() =>
      Promise.all([clairApi.getLatestLookup(), clairApi.getPopupChat()])
        .then(([initial, initialChat]) => {
          if (!active) return;
          setSnapshot(initial);
          if (initial.status === "ready" && initialChat.messages.length > 0) {
            setChatState(initialChat);
            setShowFollowUp(true);
            setExpanded(true);
            void clairApi.resizePopup(EXPANDED_HEIGHT).catch(() => {});
          }
        })
        .catch(() => {}),
    );

    const unlistenChatsPromise = clairApi
      .onChatsChanged(() => {
        if (!active) return;
        void clairApi
          .getPopupChat()
          .then((fresh) => {
            if (active) setChatState(fresh);
          })
          .catch(() => {});
      })
      .catch(() => () => {});

    void clairApi
      .getSettings()
      .then((s) => {
        if (!active) return;
        if (s.hotkey) setHotkey(s.hotkey);
        setOcrHotkey(s.ocr_hotkey ?? "");
      })
      .catch(() => {});

    return () => {
      active = false;
      void unlistenPromise.then((unlisten) => unlisten());
      void unlistenChatsPromise.then((unlisten) => unlisten());
    };
  }, []);

  useEffect(() => {
    if (chatState.messages.length > 0 || pendingQuestion || chatError) {
      chatEndRef.current?.scrollIntoView({ behavior: "smooth", block: "end" });
    }
  }, [chatState.messages.length, pendingQuestion, chatError]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        if (saveOpen) {
          setSaveOpen(false);
          if (!pinnedBeforeSave) {
            setPinned(false);
            void clairApi.setPopupPinned(false).catch(() => {});
          }
        } else {
          void clairApi.hidePopup();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [saveOpen, pinnedBeforeSave]);

  const togglePin = async () => {
    const next = !pinned;
    setPinned(next);
    await clairApi.setPopupPinned(next);
  };

  const toggleExpand = async () => {
    const next = !expanded;
    setExpanded(next);
    await clairApi.resizePopup(next ? EXPANDED_HEIGHT : COMPACT_HEIGHT).catch(() => {});
  };

  const runExplain = async (opts: {
    phrase: string;
    context?: string | null;
    forceRefresh?: boolean;
  }) => {
    const gen = lookupGenRef.current + 1;
    lookupGenRef.current = gen;
    setBusyExplain(true);
    setSaveError(null);
    resetChatUi();
    setSnapshot({
      status: "loading",
      phrase: opts.phrase,
      sourceLang: "auto",
      targetLang: "en",
    });
    try {
      const result = await clairApi.explainText(opts);
      if (lookupGenRef.current !== gen) return;
      setSnapshot({ status: "ready", result });
      setManualInput("");
    } catch (err) {
      if (lookupGenRef.current !== gen) return;
      setSnapshot({
        status: "error",
        phrase: opts.phrase,
        error: parseCommandError(err),
      });
    } finally {
      if (lookupGenRef.current === gen) {
        setBusyExplain(false);
      }
    }
  };

  const sendFollowUp = async (rawQuestion: string) => {
    const question = rawQuestion.trim();
    if (!question || pendingQuestion) return;

    const gen = lookupGenRef.current;
    setPendingQuestion(question);
    setChatError(null);
    setChatSaveError(null);
    setFollowUp("");
    setShowFollowUp(true);
    if (!expanded) {
      setExpanded(true);
      void clairApi.resizePopup(EXPANDED_HEIGHT).catch(() => {});
    }

    try {
      const reply = await clairApi.askFollowUp(question);
      if (lookupGenRef.current !== gen) return;
      setChatState(reply.chat);
    } catch (err) {
      if (lookupGenRef.current !== gen) return;
      setChatError({ question, error: parseCommandError(err) });
    } finally {
      if (lookupGenRef.current === gen) {
        setPendingQuestion(null);
      }
    }
  };

  const handleSaveChat = async () => {
    if (chatSaveStatus === "saving" || chatState.messages.length === 0) return;
    setChatSaveStatus("saving");
    setChatSaveError(null);
    try {
      const saved = await clairApi.saveFollowupChat();
      setChatState((prev) => ({
        ...prev,
        savedChatId: saved.id,
        savedMessageCount: saved.messages.length,
      }));
    } catch (err) {
      setChatSaveError(parseCommandError(err).message);
    } finally {
      setChatSaveStatus("idle");
    }
  };

  const closeSaveDrawer = () => {
    setSaveOpen(false);
    if (!pinnedBeforeSave) {
      setPinned(false);
      void clairApi.setPopupPinned(false).catch(() => {});
    }
  };

  const openSaveDrawer = (result: LookupResult) => {
    const primaryExample = result.explanation.examples[0] ?? null;
    const notesText = result.explanation.grammar_notes.join("\n• ");
    setDraft({
      source_lang: result.sourceLang,
      target_lang: result.targetLang,
      phrase: result.phrase,
      context_sentence: result.context,
      meaning: result.explanation.meaning,
      literal_translation: result.explanation.literal_translation,
      register: result.explanation.register,
      notes: notesText ? `• ${notesText}` : null,
      tags: [],
      example: primaryExample,
    });
    setPendingTag("");
    void clairApi
      .listFlashcardTags()
      .then(setAvailableTags)
      .catch(() => {});
    setSaveError(null);
    setSaveStatus("idle");
    setPinnedBeforeSave(pinned);
    if (!pinned) {
      setPinned(true);
      void clairApi.setPopupPinned(true).catch(() => {});
    }
    setSaveOpen(true);
  };

  const handleSaveCard = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!draft || saveStatus === "saving") return;
    setSaveStatus("saving");
    setSaveError(null);
    try {
      const saved = await clairApi.saveFlashcard({
        ...draft,
        phrase: draft.phrase.trim(),
        meaning: draft.meaning.trim(),
        context_sentence: draft.context_sentence?.trim() || null,
        tags: commitTagText(draft.tags ?? [], pendingTag),
      });
      setSaveStatus("saved");
      closeSaveDrawer();
      if (snapshot.status === "ready") {
        setSnapshot({
          status: "ready",
          result: { ...snapshot.result, existingCardId: saved.id },
        });
      }
    } catch (err) {
      setSaveStatus("idle");
      setSaveError(parseCommandError(err));
    }
  };

  const activeResult = snapshot.status === "ready" ? snapshot.result : null;
  const correctionCount = activeResult?.explanation.corrections?.length ?? 0;
  const hasCorrectedSentence = Boolean(
    activeResult?.explanation.corrected_sentence?.trim() &&
      activeResult.explanation.corrected_sentence.trim() !== activeResult.phrase.trim(),
  );
  const hasMistakes = correctionCount > 0 || hasCorrectedSentence;
  const hasExpandableDetails = Boolean(
    activeResult &&
      (activeResult.explanation.grammar_notes.length > 0 ||
        hasMistakes ||
        activeResult.explanation.idioms.some((i) => Boolean(i.literal)) ||
        activeResult.explanation.idioms.length > 1 ||
        activeResult.explanation.examples.length > 1),
  );
  const hasChatThread =
    chatState.messages.length > 0 || Boolean(pendingQuestion) || Boolean(chatError);
  const isChatSavedCurrent =
    Boolean(chatState.savedChatId) && chatState.messages.length <= chatState.savedMessageCount;
  const showFollowUpBar = showFollowUp || hasChatThread;

  return (
    <div className="h-screen w-screen bg-transparent p-[10px]">
      <div className="flex h-full w-full flex-col overflow-hidden rounded-[16px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] text-[var(--clair-text-primary)] shadow-[var(--clair-shadow-popup)]">
        {/* Draggable Borderless Header (Figma PopupHeader) */}
        <header
          data-tauri-drag-region
          className="flex shrink-0 items-center justify-between border-b border-[var(--clair-border-subtle)] py-[12px] pr-[14px] pl-[16px] select-none"
        >
          <div data-tauri-drag-region className="flex items-center gap-[8px]">
            <div className="pointer-events-none flex items-center gap-[8px]">
              <BrandLogoLockup variant="compact" />
              {snapshot.status === "idle" && (
                <span className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-muted)]">
                  {hotkey}
                </span>
              )}
              {snapshot.status === "loading" && (
                <span className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-muted)]">
                  {snapshot.sourceLang && snapshot.sourceLang !== "auto"
                    ? `${snapshot.sourceLang.toUpperCase()} · Decoding…`
                    : "Detecting…"}
                </span>
              )}
              {activeResult &&
                activeResult.sourceLang &&
                activeResult.sourceLang !== "auto" && (
                  <span className="text-[10px] font-medium leading-[14px] text-[var(--clair-text-muted)]">
                    {activeResult.sourceLang.toUpperCase()}
                  </span>
                )}
            </div>
            {activeResult && !saveOpen && (
              <span
                title={
                  activeResult.fromCache
                    ? "Served instantly from local cache"
                    : activeResult.providerUsed
                      ? `Answered by ${activeResult.providerUsed}`
                      : "Live explanation"
                }
                className="size-[6px] shrink-0 rounded-full"
                style={{
                  backgroundColor: activeResult.fromCache
                    ? "var(--clair-text-emerald)"
                    : "var(--clair-bg-brand-solid)",
                }}
              />
            )}
          </div>

        <div className="flex items-center gap-[4px]">
          <button
            type="button"
            disabled={launchingOcr}
            onClick={() => void handleStartOcr()}
            title={ocrHotkey ? `Scan screen text (${ocrHotkey})` : "Scan screen text (OCR)"}
            aria-label="Scan screen text with OCR"
            className="inline-flex h-[26px] items-center gap-[4px] rounded-[8px] border border-[var(--clair-border-brand)] bg-[var(--clair-bg-brand-soft)] px-[7px] text-[11px] font-semibold text-[var(--clair-text-brand)] transition-colors hover:bg-[var(--clair-bg-brand-solid)] hover:text-[var(--clair-text-on-brand)] disabled:opacity-50"
          >
            <ScanText className="size-[13px]" />
            <span>OCR</span>
          </button>
          <button
            type="button"
            aria-pressed={pinned}
            onClick={() => void togglePin()}
            title={pinned ? "Unpin popup" : "Pin popup on top"}
            aria-label={pinned ? "Unpin popup" : "Pin popup"}
            className={`inline-flex size-[26px] items-center justify-center rounded-[8px] transition-colors ${
              pinned
                ? "bg-[var(--clair-bg-brand-soft)] text-[var(--clair-text-brand)]"
                : "text-[var(--clair-text-muted)] hover:bg-[var(--clair-bg-subtle)] hover:text-[var(--clair-text-primary)]"
            }`}
          >
            {pinned ? <Pin className="size-[14px]" /> : <PinOff className="size-[14px]" />}
          </button>
          <button
            type="button"
            onClick={() => void clairApi.openCompanionWindow()}
            title="Open Clair Studio"
            aria-label="Open Clair Studio"
            className="inline-flex size-[26px] items-center justify-center rounded-[8px] text-[var(--clair-text-muted)] transition-colors hover:bg-[var(--clair-bg-subtle)] hover:text-[var(--clair-text-primary)]"
          >
            <ExternalLink className="size-[14px]" />
          </button>
          <button
            type="button"
            onClick={() => void clairApi.hidePopup()}
            title="Close (Esc)"
            aria-label="Close popup"
            className="inline-flex size-[26px] items-center justify-center rounded-[8px] text-[var(--clair-text-muted)] transition-colors hover:bg-[var(--clair-bg-rose-soft)] hover:text-[var(--clair-text-rose)]"
          >
            <X className="size-[14px]" />
          </button>
        </div>
      </header>

      {/* Main Scrollable Body */}
      <main className="flex flex-1 flex-col overflow-y-auto px-[20px] py-[16px]">
        {/* STATE 1: IDLE (Figma Popup Flow / 01) */}
        {snapshot.status === "idle" && (
          <div className="flex flex-1 flex-col items-center justify-center gap-[14px] text-center">
            <div className="flex size-[56px] items-center justify-center rounded-[16px] bg-[var(--clair-bg-brand-soft)]">
              <BrandAppIcon size={32} />
            </div>
            <div className="flex flex-col gap-[4px]">
              <h2 className="text-[15px] font-semibold leading-[21px] tracking-[-0.15px] text-[var(--clair-text-primary)]">
                Highlight text anywhere
              </h2>
              <p className="max-w-[260px] text-[12px] leading-[18px] text-[var(--clair-text-muted)]">
                Press <strong className="font-semibold text-[var(--clair-text-secondary)]">{hotkey}</strong> to decode idioms &amp; nuance, or type a phrase below.
              </p>
            </div>
            <form
              className="flex w-full items-center gap-[8px] pt-[6px]"
              onSubmit={(e) => {
                e.preventDefault();
                if (manualInput.trim()) {
                  void runExplain({ phrase: manualInput.trim() });
                }
              }}
            >
              <input
                type="text"
                autoFocus
                value={manualInput}
                onChange={(e) => setManualInput(e.target.value)}
                placeholder="e.g. Il m’a posé un lapin…"
                className="h-[38px] min-w-0 flex-1 rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] placeholder:text-[var(--clair-text-muted)] focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
              />
              <button
                type="submit"
                disabled={busyExplain || !manualInput.trim()}
                className="inline-flex h-[38px] shrink-0 items-center justify-center rounded-[8px] bg-[var(--clair-bg-brand-solid)] px-[14px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-on-brand)] transition-colors hover:bg-[var(--clair-bg-brand-hover)] disabled:opacity-50"
              >
                Explain
              </button>
            </form>
            <button
              type="button"
              disabled={launchingOcr}
              onClick={() => void handleStartOcr()}
              className="inline-flex w-full items-center justify-center gap-[7px] rounded-[10px] border border-[var(--clair-border-brand)] bg-[var(--clair-bg-brand-soft)] px-[14px] py-[8px] text-[12px] font-semibold text-[var(--clair-text-brand)] transition-colors hover:bg-[var(--clair-bg-brand-solid)] hover:text-[var(--clair-text-on-brand)] disabled:opacity-50"
            >
              <ScanText className="size-[14px]" />
              {launchingOcr
                ? "Capturing screen…"
                : ocrHotkey
                  ? `Scan screen text (${ocrHotkey})`
                  : "Scan screen text (OCR)"}
            </button>
          </div>
        )}

        {/* STATE 2: LOADING (Figma Popup Flow / 02) */}
        {snapshot.status === "loading" && (
          <div className="flex flex-col gap-[14px]">
            <p
              dir="auto"
              className="break-words text-[19px] font-semibold leading-[25px] tracking-[-0.2px] text-[var(--clair-text-primary)]"
            >
              “{snapshot.phrase}”
            </p>
            <div className="flex animate-pulse flex-col gap-[14px]">
              <div className="h-[52px] w-full rounded-[8px] bg-[var(--clair-bg-brand-soft)]" />
              <div className="h-[12px] w-[149px] rounded-[8px] bg-[var(--clair-bg-subtle)]" />
              <div className="h-[38px] w-full rounded-[8px] bg-[var(--clair-bg-subtle)]" />
              <div className="h-[12px] w-[205px] rounded-[8px] bg-[var(--clair-bg-subtle)]" />
              <div className="h-[34px] w-[85%] rounded-[8px] bg-[var(--clair-bg-subtle)]" />
            </div>
          </div>
        )}

        {/* ERROR STATE */}
        {snapshot.status === "error" && (
          <div
            role="alert"
            className="flex flex-col gap-[14px] rounded-[12px] border border-[var(--clair-border-rose)] bg-[var(--clair-bg-rose-soft)] p-[16px]"
          >
            <div className="flex items-start gap-[10px] text-[var(--clair-text-rose)]">
              <AlertCircle className="mt-[2px] size-[16px] shrink-0" />
              <div className="flex flex-col gap-[4px] text-[12px] leading-[18px]">
                <p className="font-semibold">
                  {snapshot.error.code === "ai_auth_missing" ||
                  snapshot.error.code === "ai_auth_invalid"
                    ? "API key required"
                    : snapshot.error.code === "ai_rate_limited"
                      ? "Rate limit reached"
                      : snapshot.error.code === "empty_selection"
                        ? "No highlighted text detected"
                        : "Could not explain selection"}
                </p>
                <p className="text-[var(--clair-text-primary)]">{snapshot.error.message}</p>
                {snapshot.error.retryAfterSecs && (
                  <p className="font-medium">
                    Try again in ~{snapshot.error.retryAfterSecs}s.
                  </p>
                )}
              </div>
            </div>

            <div className="flex flex-wrap gap-[8px]">
              {snapshot.error.code !== "ai_auth_missing" &&
                snapshot.error.code !== "ai_auth_invalid" && (
                  <button
                    type="button"
                    disabled={launchingOcr}
                    onClick={() => void handleStartOcr()}
                    className="inline-flex items-center gap-[6px] rounded-[8px] bg-[var(--clair-bg-brand-solid)] px-[12px] py-[6px] text-[12px] font-semibold text-[var(--clair-text-on-brand)] hover:bg-[var(--clair-bg-brand-hover)] disabled:opacity-50"
                  >
                    <ScanText className="size-[13px]" />
                    {launchingOcr ? "Capturing…" : "Scan screen (OCR)"}
                  </button>
                )}
              {(snapshot.error.code === "ai_auth_missing" ||
                snapshot.error.code === "ai_auth_invalid") && (
                <button
                  type="button"
                  onClick={() => void clairApi.openCompanionTab("settings")}
                  className="rounded-[8px] bg-[var(--clair-bg-brand-solid)] px-[12px] py-[6px] text-[12px] font-semibold text-[var(--clair-text-on-brand)] hover:bg-[var(--clair-bg-brand-hover)]"
                >
                  Open Settings
                </button>
              )}
              {snapshot.error.message.includes("Extras") && (
                <button
                  type="button"
                  onClick={() => void clairApi.openCompanionTab("extras")}
                  className="rounded-[8px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] py-[6px] text-[12px] font-semibold text-[var(--clair-text-primary)] hover:bg-[var(--clair-bg-subtle)]"
                >
                  Manage OCR languages
                </button>
              )}
              {snapshot.phrase && (
                <button
                  type="button"
                  onClick={() =>
                    void runExplain({ phrase: snapshot.phrase!, forceRefresh: true })
                  }
                  className="rounded-[8px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] py-[6px] text-[12px] font-semibold text-[var(--clair-text-primary)] hover:bg-[var(--clair-bg-subtle)]"
                >
                  Retry
                </button>
              )}
            </div>

            {snapshot.error.code === "empty_selection" && (
              <form
                className="flex gap-[8px] pt-[2px]"
                onSubmit={(e) => {
                  e.preventDefault();
                  if (manualInput.trim()) {
                    void runExplain({ phrase: manualInput.trim() });
                  }
                }}
              >
                <input
                  type="text"
                  autoFocus
                  value={manualInput}
                  onChange={(e) => setManualInput(e.target.value)}
                  placeholder="Type or paste a phrase…"
                  className="h-[36px] min-w-0 flex-1 rounded-[10px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[10px] text-[12px] text-[var(--clair-text-primary)] placeholder:text-[var(--clair-text-muted)] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
                />
                <button
                  type="submit"
                  disabled={busyExplain}
                  className="rounded-[8px] bg-[var(--clair-bg-brand-solid)] px-[12px] text-[12px] font-semibold text-[var(--clair-text-on-brand)] hover:bg-[var(--clair-bg-brand-hover)] disabled:opacity-50"
                >
                  Explain
                </button>
              </form>
            )}
          </div>
        )}

        {/* STATE 6: SAVE TO DECK DRAWER (Figma Popup Flow / 06) */}
        {activeResult && saveOpen && draft && (
          <form onSubmit={handleSaveCard} className="flex flex-col gap-[14px]">
            <div className="flex items-center justify-between">
              <h2 className="text-[15px] font-semibold leading-[21px] tracking-[-0.15px] text-[var(--clair-text-primary)]">
                Save to deck
              </h2>
              <button
                type="button"
                onClick={closeSaveDrawer}
                className="text-[11px] font-semibold leading-[14px] tracking-[0.2px] text-[var(--clair-text-muted)] transition-colors hover:text-[var(--clair-text-primary)]"
              >
                Cancel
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
                value={draft.phrase}
                onChange={(e) => setDraft({ ...draft, phrase: e.target.value })}
                className="h-[38px] w-full rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
              />
            </label>

            <label className="flex flex-col gap-[4px]">
              <span className="text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
                Meaning
              </span>
              <input
                type="text"
                required
                value={draft.meaning}
                onChange={(e) => setDraft({ ...draft, meaning: e.target.value })}
                className="h-[38px] w-full rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
              />
            </label>

            <label className="flex flex-col gap-[4px]">
              <span className="text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
                Context
              </span>
              <input
                type="text"
                value={draft.context_sentence ?? ""}
                onChange={(e) =>
                  setDraft({ ...draft, context_sentence: e.target.value || null })
                }
                placeholder="Surrounding sentence from conversation…"
                className="h-[38px] w-full rounded-[12px] border border-[var(--clair-border-default)] bg-[var(--clair-bg-surface)] px-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] placeholder:text-[var(--clair-text-muted)] focus:border-[1.5px] focus:border-[var(--clair-border-brand-focus)] focus:outline-none"
              />
            </label>

            <div className="flex flex-col gap-[4px]">
              <span className="text-[10px] font-medium leading-[14px] tracking-[0.3px] text-[var(--clair-text-muted)]">
                Tags
              </span>
              <TagInput
                tags={draft.tags ?? []}
                pending={pendingTag}
                onTagsChange={(tags) => setDraft({ ...draft, tags })}
                onPendingChange={setPendingTag}
                suggestions={availableTags}
                placeholder="slang, work, podcasts"
              />
            </div>

            {saveError && (
              <p
                role="alert"
                aria-live="polite"
                className="text-[12px] font-medium text-[var(--clair-text-rose)]"
              >
                {saveError.code === "duplicate_card"
                  ? "This phrase is already in your deck."
                  : saveError.message}
              </p>
            )}

            <button
              type="submit"
              disabled={saveStatus === "saving"}
              className="mt-[2px] inline-flex w-full items-center justify-center gap-[6px] rounded-[8px] bg-[var(--clair-bg-brand-solid)] px-[12px] py-[8px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-on-brand)] transition-colors hover:bg-[var(--clair-bg-brand-hover)] disabled:opacity-50"
            >
              <BookmarkPlus className="size-[13px]" />
              {saveStatus === "saving" ? "Saving…" : "Save to deck"}
            </button>
          </form>
        )}

        {/* STATES 3, 4, 7, 8: READY (Compact / Expanded / Follow-up Chat / Saved) */}
        {activeResult && !saveOpen && (
          <div className="flex flex-col gap-[14px]">
            <ExplanationCard
              phrase={activeResult.phrase}
              sourceLang={activeResult.sourceLang}
              explanation={activeResult.explanation}
              density="popup"
              expanded={expanded}
            />

            {hasExpandableDetails && (
              <button
                type="button"
                aria-expanded={expanded}
                onClick={() => void toggleExpand()}
                className={`flex w-full items-center justify-between rounded-[8px] px-[12px] py-[8px] transition-colors ${
                  expanded
                    ? "bg-[var(--clair-bg-subtle)] text-[var(--clair-text-secondary)] hover:bg-[var(--clair-bg-subtle-hover)]"
                    : "border border-[var(--clair-border-brand)] bg-[var(--clair-bg-brand-soft)] text-[var(--clair-text-brand)] hover:bg-[var(--clair-bg-brand-soft-hover)]"
                }`}
              >
                <span className="flex items-center gap-[6px]">
                  {!expanded && <BookOpen className="size-[13px] text-[var(--clair-text-brand)]" />}
                  <span className="text-[11px] font-semibold leading-[14px] tracking-[0.2px]">
                    {expanded ? "Show less" : "Expand grammar & nuances"}
                  </span>
                  {!expanded && hasMistakes && (
                    <span className="rounded-full border border-[var(--clair-border-rose)] bg-[var(--clair-bg-rose-soft)] px-[6px] py-[1px] text-[9.5px] font-semibold text-[var(--clair-text-rose)]">
                      {correctionCount > 0
                        ? `${correctionCount} ${correctionCount === 1 ? "fix" : "fixes"}`
                        : "Correction"}
                    </span>
                  )}
                </span>
                {expanded ? (
                  <ChevronUp className="size-[14px]" />
                ) : (
                  <ChevronDown className="size-[14px]" />
                )}
              </button>
            )}

            {/* Follow-up Chat Thread (original explanation above always stays intact) */}
            {hasChatThread && (
              <div className="flex flex-col gap-[10px] border-t border-[var(--clair-border-subtle)] pt-[12px]">
                <div className="flex items-center justify-between gap-[8px]">
                  <span className="inline-flex items-center gap-[5px] text-[10px] font-semibold tracking-[0.6px] text-[var(--clair-text-brand)] uppercase">
                    <MessageSquare className="size-[12px]" />
                    Follow-up chat
                  </span>

                  {chatState.messages.length > 0 &&
                    (isChatSavedCurrent ? (
                      <button
                        type="button"
                        onClick={() => void clairApi.openCompanionTab("history")}
                        className="inline-flex items-center gap-[4px] rounded-[6px] bg-[var(--clair-bg-emerald-soft)] px-[8px] py-[3px] text-[10.5px] font-semibold text-[var(--clair-text-emerald)] transition-[filter] hover:brightness-95 dark:hover:brightness-110"
                      >
                        <BookmarkCheck className="size-[11px]" />
                        Saved in History
                      </button>
                    ) : (
                      <button
                        type="button"
                        disabled={chatSaveStatus === "saving"}
                        onClick={() => void handleSaveChat()}
                        className="inline-flex items-center gap-[4px] rounded-[6px] border border-[var(--clair-border-brand)] bg-[var(--clair-bg-brand-soft)] px-[8px] py-[3px] text-[10.5px] font-semibold text-[var(--clair-text-brand)] transition-colors hover:bg-[var(--clair-bg-brand-solid)] hover:text-[var(--clair-text-on-brand)] disabled:opacity-50"
                      >
                        <BookmarkPlus className="size-[11px]" />
                        {chatSaveStatus === "saving"
                          ? "Saving…"
                          : chatState.savedChatId
                            ? "Update chat"
                            : "Save chat"}
                      </button>
                    ))}
                </div>

                {chatSaveError && (
                  <p className="text-[11px] font-medium text-[var(--clair-text-rose)]">
                    {chatSaveError}
                  </p>
                )}

                <FollowUpChat
                  messages={chatState.messages}
                  pendingQuestion={pendingQuestion}
                  error={chatError}
                  onRetry={(q) => void sendFollowUp(q)}
                  variant="popup"
                />
              </div>
            )}

            {/* Inline Ask Follow-up Input Bar */}
            {showFollowUpBar && (
              <form
                className="flex items-center gap-[8px]"
                onSubmit={(e) => {
                  e.preventDefault();
                  void sendFollowUp(followUp);
                }}
              >
                <input
                  ref={followUpInputRef}
                  type="text"
                  autoFocus
                  value={followUp}
                  disabled={Boolean(pendingQuestion)}
                  onChange={(e) => setFollowUp(e.target.value)}
                  placeholder={
                    chatState.messages.length > 0
                      ? "Ask another follow-up…"
                      : "Why 'posé' instead of 'mis'?"
                  }
                  className="h-[38px] min-w-0 flex-1 rounded-[12px] border-[1.5px] border-[var(--clair-border-brand-focus)] bg-[var(--clair-bg-surface)] px-[12px] text-[13px] leading-[20px] text-[var(--clair-text-primary)] placeholder:text-[var(--clair-text-muted)] focus:outline-none disabled:opacity-60"
                />
                <button
                  type="submit"
                  disabled={Boolean(pendingQuestion) || !followUp.trim()}
                  aria-label="Send follow-up question"
                  className="inline-flex size-[38px] shrink-0 items-center justify-center rounded-[8px] bg-[var(--clair-bg-brand-solid)] text-[var(--clair-text-on-brand)] transition-colors hover:bg-[var(--clair-bg-brand-hover)] disabled:opacity-50"
                >
                  <Send className="size-[14px]" />
                </button>
              </form>
            )}

            <div ref={chatEndRef} />
          </div>
        )}
      </main>

      {/* Footer Action Bar (Figma PopupFooter — hidden during Save Drawer) */}
      {activeResult && !saveOpen && (
        <footer className="flex shrink-0 items-center justify-between border-t border-[var(--clair-border-subtle)] bg-[var(--clair-bg-canvas)] px-[14px] py-[10px]">
          <button
            type="button"
            onClick={() => {
              if (hasChatThread) {
                setShowFollowUp(true);
                followUpInputRef.current?.focus();
              } else {
                setShowFollowUp((prev) => !prev);
              }
            }}
            className={`inline-flex items-center gap-[6px] rounded-[8px] px-[10px] py-[6px] text-[12px] font-semibold leading-[16px] transition-colors ${
              showFollowUpBar
                ? "bg-[var(--clair-bg-brand-soft)] text-[var(--clair-text-brand)]"
                : "text-[var(--clair-text-secondary)] hover:bg-[var(--clair-bg-subtle)] hover:text-[var(--clair-text-primary)]"
            }`}
          >
            <MessageSquarePlus className="size-[13px]" />
            Ask follow-up
          </button>

          {activeResult.existingCardId ? (
            <button
              type="button"
              onClick={() => void clairApi.openCompanionTab("deck")}
              className="inline-flex items-center gap-[6px] rounded-[8px] bg-[var(--clair-bg-emerald-soft)] px-[12px] py-[6px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-emerald)] transition-[filter] hover:brightness-95 dark:hover:brightness-110"
            >
              <BookmarkCheck className="size-[13px]" />
              Saved
            </button>
          ) : (
            <button
              type="button"
              onClick={() => openSaveDrawer(activeResult)}
              className="inline-flex items-center gap-[6px] rounded-[8px] bg-[var(--clair-bg-brand-solid)] px-[12px] py-[6px] text-[12px] font-semibold leading-[16px] text-[var(--clair-text-on-brand)] transition-colors hover:bg-[var(--clair-bg-brand-hover)]"
            >
              <BookmarkPlus className="size-[13px]" />
              Save card
            </button>
          )}
        </footer>
      )}
      </div>
    </div>
  );
}
