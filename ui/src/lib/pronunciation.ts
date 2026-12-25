import { clairApi } from "./api";
import type { AudioClip } from "../types/clair";

export type PlaybackOrigin = "wikimedia_human" | "piper_neural" | "web_speech";

export interface PlaybackResult {
  origin: PlaybackOrigin;
  attribution: string;
  fromCache: boolean;
}

/**
 * Multi-tier zero-token pronunciation provider:
 * 1. Permanent local disk cache -> instant offline replay.
 * 2. Wikimedia Commons / Lingua Libre real native human recordings (CC-licensed, $0).
 * 3. Optional local Piper ONNX neural voice (offline, $0).
 * 4. Built-in Web Speech API fallback for arbitrary multi-sentence text.
 */
export interface PronunciationProvider {
  readonly name: string;
  isSupported(): boolean;
  speak(
    text: string,
    langCode: string,
    onResolved?: (result: PlaybackResult) => void,
  ): Promise<PlaybackResult | null>;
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

class HybridHumanPronunciation implements PronunciationProvider {
  readonly name = "Clair Hybrid Human Audio";
  private activeAudio: HTMLAudioElement | null = null;
  private activeBlobUrl: string | null = null;
  private playbackGen = 0;

  isSupported(): boolean {
    return typeof window !== "undefined";
  }

  stop(): void {
    this.playbackGen += 1;
    this.cleanupActiveMedia();
  }

  private cleanupActiveMedia(): void {
    if (this.activeAudio) {
      this.activeAudio.pause();
      this.activeAudio.currentTime = 0;
      this.activeAudio = null;
    }
    if (this.activeBlobUrl) {
      URL.revokeObjectURL(this.activeBlobUrl);
      this.activeBlobUrl = null;
    }
    if (typeof window !== "undefined" && "speechSynthesis" in window) {
      window.speechSynthesis.cancel();
    }
  }

  async speak(
    text: string,
    langCode: string,
    onResolved?: (result: PlaybackResult) => void,
  ): Promise<PlaybackResult | null> {
    const trimmed = text.trim();
    if (!trimmed) {
      return null;
    }

    this.playbackGen += 1;
    const gen = this.playbackGen;
    this.cleanupActiveMedia();

    // Tier 1 & 2: Rust AudioService (permanent disk cache -> Wikimedia human -> local Piper neural)
    try {
      const clip = await clairApi.resolvePronunciation(trimmed, langCode);
      if (this.playbackGen !== gen) {
        return null;
      }
      if (clip) {
        const result: PlaybackResult = {
          origin: clip.source,
          attribution:
            clip.attribution ??
            (clip.source === "wikimedia_human" ? "Native speaker" : "Local neural voice"),
          fromCache: clip.fromCache,
        };
        onResolved?.(result);
        await this.playAudioClip(clip);
        return result;
      }
    } catch {
      if (this.playbackGen !== gen) {
        return null;
      }
      // Non-fatal: fall through to Web Speech API so the button always works.
    }

    if (this.playbackGen !== gen) {
      return null;
    }

    // Tier 3: Built-in Web Speech API fallback (works on arbitrary full sentences).
    const fallback: PlaybackResult = {
      origin: "web_speech",
      attribution: "System voice (Web Speech)",
      fromCache: false,
    };
    onResolved?.(fallback);
    await this.speakWithWebSpeech(trimmed, langCode);
    return fallback;
  }

  private playAudioClip(clip: AudioClip): Promise<void> {
    const binary = atob(clip.audioBase64);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) {
      bytes[i] = binary.charCodeAt(i);
    }

    const blob = new Blob([bytes], { type: clip.mimeType });
    const url = URL.createObjectURL(blob);
    const audio = new Audio(url);
    this.activeAudio = audio;
    this.activeBlobUrl = url;

    return new Promise((resolve) => {
      const cleanup = () => {
        if (this.activeAudio === audio) {
          this.activeAudio = null;
        }
        if (this.activeBlobUrl === url) {
          URL.revokeObjectURL(url);
          this.activeBlobUrl = null;
        }
        resolve();
      };

      audio.onended = cleanup;
      audio.onerror = cleanup;
      void audio.play().catch(cleanup);
    });
  }

  private speakWithWebSpeech(text: string, langCode: string): Promise<void> {
    if (typeof window === "undefined" || !("speechSynthesis" in window)) {
      return Promise.resolve();
    }

    const locale = LOCALE_MAP[langCode.toLowerCase()] ?? langCode;

    return new Promise((resolve) => {
      window.speechSynthesis.cancel();
      const utterance = new SpeechSynthesisUtterance(text);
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

export const pronunciation: PronunciationProvider = new HybridHumanPronunciation();
