import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  ApiKeyStatus,
  AppSettings,
  AudioCacheStats,
  AudioClip,
  AudioStatus,
  ClearOcrResult,
  CommandError,
  Flashcard,
  FollowUpReply,
  ImportSummary,
  LookupHistoryEntry,
  LookupResult,
  LookupSnapshot,
  NewFlashcard,
  OcrInstallProgress,
  OcrPreviewPayload,
  OcrStatus,
  PopupChatState,
  RatingPreview,
  ReviewRating,
  SavedFollowUpChat,
  ServiceStatus,
  StudyStats,
  UpdateFlashcard,
  UpdateStatus,
  VoiceInstallProgress,
} from "../types/clair";

export type CompanionTab = "review" | "deck" | "history" | "extras" | "settings" | "updates";

export const EVENT_LOOKUP_UPDATED = "clair://lookup-updated";
export const EVENT_NAVIGATE_TAB = "clair://navigate-tab";
export const EVENT_CARDS_CHANGED = "clair://cards-changed";
export const EVENT_CHATS_CHANGED = "clair://chats-changed";
export const EVENT_THEME_CHANGED = "clair://theme-changed";
export const EVENT_VOICE_INSTALL_PROGRESS = "clair://voice-install-progress";
export const EVENT_OCR_INSTALL_PROGRESS = "clair://ocr-install-progress";
export const EVENT_OCR_SESSION_READY = "clair://ocr-session-ready";
export const EVENT_UPDATE_STATUS = "clair://update-status";

export function parseCommandError(err: unknown): CommandError {
  if (typeof err === "object" && err !== null && "message" in err && "code" in err) {
    return err as CommandError;
  }
  if (err instanceof Error) {
    return { code: "unknown", message: err.message };
  }
  return { code: "unknown", message: String(err) };
}

export const clairApi = {
  getLatestLookup: () => invoke<LookupSnapshot>("get_latest_lookup"),
  getPopupChat: () => invoke<PopupChatState>("get_popup_chat"),

  onLookupUpdated: (handler: (snapshot: LookupSnapshot) => void): Promise<UnlistenFn> =>
    listen<LookupSnapshot>(EVENT_LOOKUP_UPDATED, (event) => handler(event.payload)),

  onNavigateTab: (handler: (tab: CompanionTab) => void): Promise<UnlistenFn> =>
    listen<CompanionTab>(EVENT_NAVIGATE_TAB, (event) => handler(event.payload)),

  onCardsChanged: (handler: () => void): Promise<UnlistenFn> =>
    listen<void>(EVENT_CARDS_CHANGED, () => handler()),

  onChatsChanged: (handler: () => void): Promise<UnlistenFn> =>
    listen<void>(EVENT_CHATS_CHANGED, () => handler()),

  onThemeChanged: (handler: (theme: "light" | "dark") => void): Promise<UnlistenFn> =>
    listen<"light" | "dark">(EVENT_THEME_CHANGED, (event) => handler(event.payload)),

  onVoiceInstallProgress: (
    handler: (progress: VoiceInstallProgress) => void,
  ): Promise<UnlistenFn> =>
    listen<VoiceInstallProgress>(EVENT_VOICE_INSTALL_PROGRESS, (event) =>
      handler(event.payload),
    ),

  onOcrInstallProgress: (
    handler: (progress: OcrInstallProgress) => void,
  ): Promise<UnlistenFn> =>
    listen<OcrInstallProgress>(EVENT_OCR_INSTALL_PROGRESS, (event) =>
      handler(event.payload),
    ),

  onOcrSessionReady: (handler: () => void): Promise<UnlistenFn> =>
    listen<void>(EVENT_OCR_SESSION_READY, () => handler()),

  onUpdateStatus: (handler: (status: UpdateStatus) => void): Promise<UnlistenFn> =>
    listen<UpdateStatus>(EVENT_UPDATE_STATUS, (event) => handler(event.payload)),

  explainText: (input: {
    phrase: string;
    context?: string | null;
    forceRefresh?: boolean;
  }) =>
    invoke<LookupResult>("explain_text", {
      input: {
        phrase: input.phrase,
        context: input.context ?? null,
        forceRefresh: input.forceRefresh ?? false,
      },
    }),

  askFollowUp: (question: string) =>
    invoke<FollowUpReply>("ask_follow_up", { input: { question } }),

  saveFollowupChat: () => invoke<SavedFollowUpChat>("save_followup_chat"),
  listFollowupChats: (limit = 100) =>
    invoke<SavedFollowUpChat[]>("list_followup_chats", { limit }),
  deleteFollowupChat: (chatId: string) =>
    invoke<void>("delete_followup_chat", { chatId }),
  clearFollowupChats: () => invoke<void>("clear_followup_chats"),

  triggerHotkeyLookupNow: () => invoke<void>("trigger_hotkey_lookup_now"),
  setHotkeysSuspended: (suspended: boolean) =>
    invoke<void>("set_hotkeys_suspended", { suspended }),
  setPopupPinned: (pinned: boolean) => invoke<void>("set_popup_pinned", { pinned }),
  hidePopup: () => invoke<void>("hide_popup"),
  openPopupWindow: () => invoke<void>("open_popup_window"),
  resizePopup: (height: number) => invoke<void>("resize_popup", { height }),
  hideCompanionWindow: () => invoke<void>("hide_companion_window"),
  minimizeCompanionWindow: () => invoke<void>("minimize_companion_window"),
  toggleMaximizeCompanionWindow: () => invoke<boolean>("toggle_maximize_companion_window"),
  isCompanionMaximized: () => invoke<boolean>("is_companion_maximized"),
  openCompanionWindow: () => invoke<void>("open_companion_window"),
  openCompanionTab: (tab: CompanionTab) => invoke<void>("open_companion_tab", { tab }),
  broadcastTheme: (theme: "light" | "dark") => invoke<void>("broadcast_theme", { theme }),
  getServiceStatus: () => invoke<ServiceStatus>("get_service_status"),
  openRealClips: (phrase: string, sourceLang: string, returnTo: "popup" | "main" = "main") =>
    invoke<void>("open_real_clips", { phrase, sourceLang, returnTo }),

  saveFlashcard: (draft: NewFlashcard) => invoke<Flashcard>("save_flashcard", { draft }),
  updateFlashcard: (update: UpdateFlashcard) => invoke<Flashcard>("update_flashcard", { update }),
  deleteFlashcard: (cardId: string) => invoke<void>("delete_flashcard", { cardId }),
  listFlashcards: (sourceLang?: string, search?: string, tag?: string) =>
    invoke<Flashcard[]>("list_flashcards", {
      sourceLang: sourceLang || null,
      search: search || null,
      tag: tag || null,
    }),
  listDueFlashcards: (sourceLang?: string, limit = 50, tag?: string) =>
    invoke<Flashcard[]>("list_due_flashcards", {
      sourceLang: sourceLang || null,
      limit,
      tag: tag || null,
    }),
  listFlashcardTags: () => invoke<string[]>("list_flashcard_tags"),
  previewCardRatings: (cardId: string) =>
    invoke<RatingPreview>("preview_card_ratings", { cardId }),
  submitReview: (cardId: string, rating: ReviewRating) =>
    invoke<Flashcard>("submit_review", { cardId, rating }),
  getStudyStats: () => invoke<StudyStats>("get_study_stats"),

  listLookupHistory: (limit = 100) => invoke<LookupHistoryEntry[]>("list_lookup_history", { limit }),
  clearLookupHistory: () => invoke<void>("clear_lookup_history"),

  getSettings: () => invoke<AppSettings>("get_settings"),
  updateSettings: (settings: AppSettings) => invoke<AppSettings>("update_settings", { settings }),
  getGeminiApiKeyStatus: () => invoke<ApiKeyStatus>("get_gemini_api_key_status"),
  setGeminiApiKey: (apiKey: string) => invoke<ApiKeyStatus>("set_gemini_api_key", { apiKey }),
  deleteGeminiApiKey: () => invoke<ApiKeyStatus>("delete_gemini_api_key"),
  getGroqApiKeyStatus: () => invoke<ApiKeyStatus>("get_groq_api_key_status"),
  setGroqApiKey: (apiKey: string) => invoke<ApiKeyStatus>("set_groq_api_key", { apiKey }),
  deleteGroqApiKey: () => invoke<ApiKeyStatus>("delete_groq_api_key"),
  listGroqModels: () => invoke<string[]>("list_groq_models"),

  exportCardsJson: () => invoke<string>("export_cards_json"),
  importCardsJson: (json: string, overwriteExisting = false) =>
    invoke<ImportSummary>("import_cards_json", { json, overwriteExisting }),
  exportCardsAnkiCsv: () => invoke<string>("export_cards_anki_csv"),
  resetLocalData: (includeApiKeys = false) =>
    invoke<void>("reset_local_data", { includeApiKeys }),

  resolvePronunciation: (phrase: string, sourceLang: string) =>
    invoke<AudioClip | null>("resolve_pronunciation", { phrase, sourceLang }),
  getAudioStatus: (sourceLang?: string) =>
    invoke<AudioStatus>("get_audio_status", { sourceLang: sourceLang || null }),
  clearAudioCache: () => invoke<AudioCacheStats>("clear_audio_cache"),
  installVoiceModel: (lang: string) => invoke<AudioStatus>("install_voice_model", { lang }),
  removeVoiceModel: (lang: string) => invoke<AudioStatus>("remove_voice_model", { lang }),

  getOcrStatus: () => invoke<OcrStatus>("get_ocr_status"),
  installOcrLanguage: (lang: string) => invoke<OcrStatus>("install_ocr_language", { lang }),
  removeOcrLanguage: (lang: string) => invoke<OcrStatus>("remove_ocr_language", { lang }),
  clearOcrModels: () => invoke<ClearOcrResult>("clear_ocr_models"),

  startScreenOcr: () => invoke<void>("start_screen_ocr"),
  getOcrScreenshot: () => invoke<OcrPreviewPayload | null>("get_ocr_screenshot"),
  cancelScreenOcr: () => invoke<void>("cancel_screen_ocr"),
  submitOcrRegion: (xFrac: number, yFrac: number, wFrac: number, hFrac: number) =>
    invoke<void>("submit_ocr_region", { xFrac, yFrac, wFrac, hFrac }),

  getAppVersion: () => invoke<string>("get_app_version"),
  getUpdateStatus: () => invoke<UpdateStatus>("get_update_status"),
  checkForUpdate: (installIfFound = false) =>
    invoke<UpdateStatus>("check_for_update", { installIfFound }),

  openExternalUrl: (url: string) => invoke<void>("open_external_url", { url }),
};

/** Helper to trigger a browser file download from an exported text payload. */
export function downloadTextFile(filename: string, content: string, mimeType: string): void {
  const blob = new Blob([content], { type: mimeType });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  document.body.appendChild(link);
  link.click();
  link.remove();
  URL.revokeObjectURL(url);
}
