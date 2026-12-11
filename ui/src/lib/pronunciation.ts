/**
 * Pronunciation provider abstraction.
 *
 * v1 ships with Web Speech API (`speechSynthesis`) for zero-cost offline pronunciation.
 * Because every UI component calls this interface, v2 can swap in authentic native
 * audio/video pronunciation clips (e.g. Forvo, YouGlish, or neural cloud TTS)
 * without changing any React view.
 */
export interface PronunciationProvider {
  readonly name: string;
  isSupported(): boolean;
  speak(text: string, langCode: string): Promise<void>;
  stop(): void;
}

const LOCALE_MAP: Record<string, string> = {
  fr: "fr-FR",
  en: "en-US",
  es: "es-ES",
  de: "de-DE",
  it: "it-IT",
  pt: "pt-BR",
  ar: "ar-SA",
  ja: "ja-JP",
  ko: "ko-KR",
  zh: "zh-CN",
};

class WebSpeechPronunciation implements PronunciationProvider {
  readonly name = "Web Speech API";

  isSupported(): boolean {
    return typeof window !== "undefined" && "speechSynthesis" in window;
  }

  stop(): void {
    if (this.isSupported()) {
      window.speechSynthesis.cancel();
    }
  }

  speak(text: string, langCode: string): Promise<void> {
    if (!this.isSupported()) {
      return Promise.resolve();
    }

    const trimmed = text.trim();
    if (!trimmed) {
      return Promise.resolve();
    }

    const locale = LOCALE_MAP[langCode.toLowerCase()] ?? langCode;

    return new Promise((resolve) => {
      window.speechSynthesis.cancel();
      const utterance = new SpeechSynthesisUtterance(trimmed);
      utterance.lang = locale;
      utterance.rate = 0.94;

      const voices = window.speechSynthesis.getVoices();
      const exact = voices.find((v) => v.lang.toLowerCase() === locale.toLowerCase());
      const prefix = voices.find((v) =>
        v.lang.toLowerCase().startsWith(langCode.toLowerCase()),
      );
      if (exact ?? prefix) {
        utterance.voice = exact ?? prefix ?? null;
      }

      utterance.onend = () => resolve();
      utterance.onerror = () => resolve();
      window.speechSynthesis.speak(utterance);
    });
  }
}

export const pronunciation: PronunciationProvider = new WebSpeechPronunciation();
