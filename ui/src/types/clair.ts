export type Register = "formal" | "neutral" | "casual" | "slang";

export type CardState = "new" | "learning" | "review" | "relearning";

export type ReviewRating = "again" | "hard" | "good" | "easy";

export interface IdiomNote {
  expression: string;
  literal: string;
  meaning: string;
}

export interface ExampleSentence {
  source: string;
  translation: string;
}

export interface SentenceCorrection {
  original: string;
  corrected: string;
  reason: string;
}

export type ChatRole = "user" | "assistant";

export interface FollowUpMessage {
  role: ChatRole;
  content: string;
}

export interface PopupChatState {
  messages: FollowUpMessage[];
  savedChatId: string | null;
  savedMessageCount: number;
}

export interface FollowUpReply {
  reply: string;
  providerUsed: string;
  chat: PopupChatState;
}

export interface SavedFollowUpChat {
  id: string;
  source_lang: string;
  target_lang: string;
  phrase: string;
  normalized_phrase: string;
  context: string | null;
  explanation: Explanation;
  messages: FollowUpMessage[];
  created_at: string;
  updated_at: string;
}

export interface Explanation {
  detected_language?: string | null;
  meaning: string;
  literal_translation: string | null;
  idioms: IdiomNote[];
  register: Register;
  grammar_notes: string[];
  corrected_sentence?: string | null;
  corrections?: SentenceCorrection[];
  examples: ExampleSentence[];
}

export interface SrsState {
  due: string;
  stability: number;
  difficulty: number;
  elapsed_days: number;
  scheduled_days: number;
  reps: number;
  lapses: number;
  state: CardState;
  last_review: string | null;
}

export interface Flashcard {
  id: string;
  source_lang: string;
  target_lang: string;
  phrase: string;
  normalized_phrase: string;
  context_sentence: string | null;
  meaning: string;
  literal_translation: string | null;
  register: Register;
  notes: string | null;
  tags: string[];
  example: ExampleSentence | null;
  srs: SrsState;
  created_at: string;
  updated_at: string;
}

export interface NewFlashcard {
  source_lang: string;
  target_lang: string;
  phrase: string;
  context_sentence: string | null;
  meaning: string;
  literal_translation: string | null;
  register: Register;
  notes: string | null;
  tags?: string[];
  example: ExampleSentence | null;
}

export interface UpdateFlashcard {
  id: string;
  phrase: string;
  context_sentence: string | null;
  meaning: string;
  literal_translation: string | null;
  register: Register;
  notes: string | null;
  tags?: string[];
  example: ExampleSentence | null;
}

export interface RatingPreview {
  again: string;
  hard: string;
  good: string;
  easy: string;
}

export interface StudyStats {
  total_cards: number;
  due_now: number;
  reviewed_today: number;
  new_cards: number;
  mastered_cards: number;
  streak_days: number;
}

export interface LookupHistoryEntry {
  id: number;
  source_lang: string;
  target_lang: string;
  phrase: string;
  normalized_phrase: string;
  context: string | null;
  explanation: Explanation;
  created_at: string;
}

export type PrimaryAiProvider = "gemini" | "groq";

export interface AppSettings {
  source_lang: string;
  target_lang: string;
  hotkey: string;
  ocr_hotkey: string;
  primary_provider: PrimaryAiProvider;
  gemini_model: string;
  gemini_fallback_models: string[];
  groq_model: string;
  max_selection_chars: number;
  launch_at_startup: boolean;
  start_minimized: boolean;
  daily_reminder_enabled: boolean;
  daily_reminder_hour: number;
  auto_update_enabled: boolean;
}

export interface OcrPreviewPayload {
  dataUrl: string;
  width: number;
  height: number;
}

export interface OcrLanguageEntry {
  id: string;
  label: string;
  description: string;
  sizeMb: number;
  installed: boolean;
}

export interface OcrStatus {
  runtimeInstalled: boolean;
  detectorInstalled: boolean;
  engineReady: boolean;
  modelsDir: string;
  installedBytes: number;
  installedLanguages: string[];
  availableLanguages: OcrLanguageEntry[];
}

export interface OcrInstallProgress {
  lang: string;
  stage: string;
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number;
}

export interface ClearOcrResult {
  status: OcrStatus;
  runtimeLockedUntilRestart: boolean;
}

export type UpdateStatus =
  | { status: "idle"; lastCheckedAt?: string | null }
  | { status: "checking" }
  | { status: "upToDate"; currentVersion: string; lastCheckedAt?: string | null }
  | {
      status: "available";
      currentVersion: string;
      version: string;
      notes: string | null;
      pubDate?: string | null;
      lastCheckedAt?: string | null;
      downloadUrl?: string | null;
    }
  | {
      status: "downloading";
      version: string;
      downloadedBytes: number;
      totalBytes: number | null;
      percent: number;
    }
  | { status: "installing"; version: string }
  | { status: "error"; message: string; lastCheckedAt?: string | null };

export interface ApiKeyStatus {
  configured: boolean;
  maskedPreview: string | null;
}

export interface ImportSummary {
  imported: number;
  updated: number;
  skipped: number;
  totalInFile: number;
}

export type AudioSource = "wikimedia_human" | "piper_neural";

export interface AudioClip {
  audioBase64: string;
  mimeType: string;
  source: AudioSource;
  attribution: string | null;
  fromCache: boolean;
}

export interface AudioCacheStats {
  clipCount: number;
  totalBytes: number;
}

export interface VoiceCatalogEntry {
  lang: string;
  label: string;
  modelId: string;
  sizeMb: number;
  installed: boolean;
}

export interface VoiceInstallProgress {
  lang: string;
  stage: string;
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number;
}

export interface PiperStatus {
  binaryFound: boolean;
  voiceModelFound: boolean;
  voicesDir: string;
  activeModel: string | null;
  installedVoices: string[];
  availableVoices: VoiceCatalogEntry[];
}

export interface AudioStatus {
  cache: AudioCacheStats;
  piper: PiperStatus;
}

export interface ServiceStatus {
  running: boolean;
  pid: number;
  autostartEnabled: boolean;
  startMinimized: boolean;
  hotkey: string;
  ocrHotkey: string;
}

export interface CommandError {
  code: string;
  message: string;
  retryAfterSecs?: number;
  existingCardId?: string;
}

export interface LookupResult {
  phrase: string;
  normalizedPhrase: string;
  sourceLang: string;
  targetLang: string;
  context: string | null;
  explanation: Explanation;
  fromCache: boolean;
  existingCardId: string | null;
  providerUsed?: string | null;
}

export type LookupSnapshot =
  | { status: "idle" }
  | {
      status: "loading";
      phrase: string;
      sourceLang: string;
      targetLang: string;
    }
  | {
      status: "ready";
      result: LookupResult;
    }
  | {
      status: "error";
      phrase: string | null;
      error: CommandError;
    };

export const LANGUAGE_OPTIONS: { code: string; label: string }[] = [
  { code: "fr", label: "French" },
  { code: "en", label: "English" },
  { code: "es", label: "Spanish" },
  { code: "de", label: "German" },
  { code: "it", label: "Italian" },
  { code: "pt", label: "Portuguese" },
  { code: "ar", label: "Arabic" },
  { code: "ja", label: "Japanese" },
  { code: "ko", label: "Korean" },
  { code: "zh", label: "Chinese" },
];
