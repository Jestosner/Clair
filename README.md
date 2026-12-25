# Clair (v1.1.2)

**Clair** is a local-first Windows desktop background language-context assistant and Anki-style spaced-repetition studio built in **Rust + Tauri v2 + React/TypeScript**.

Highlight a French idiom, contraction, or part of a conversation in *any* Windows app (browser, Discord, PDF, chat), press **`Ctrl+Alt+T`**, and Clair pops up near your cursor with a structured AI breakdown—natural meaning, literal idiom translation, register/tone, grammar & nuance notes, examples, native human audio pronunciation, and real native video clips—and lets you save editable flashcards into a local SQLite + FSRS spaced-repetition deck.

Started with **French → English**, designed from day one with `(source_lang, target_lang)` throughout the database, audio pipeline, and prompt layer so scaling to Spanish, German, Italian, Arabic, Japanese, and more is a single Settings toggle.

---

## Key Features (1.1.2)

- **Instant Background Lookup (`Ctrl+Alt+T`):** Runs silently in the Windows system tray as a lightweight single-instance service (~15–25 MB idle RAM with zero background WebView2 processes when windows are closed), with automatic language detection across Latin, Arabic, Japanese, Korean, Chinese, Cyrillic, and more.
- **100% Local On-Device Screen OCR:** Drag over unselectable text in images, PDFs, videos, or games to recognize text locally on CPU (PaddleOCR PP-OCRv5 mobile ONNX models via dynamically downloaded ONNX Runtime — zero screenshots uploaded to AI APIs, zero installer bloat). Install only the script packs you need (`Latin & European`, `Arabic`, `Chinese & Japanese`, `Cyrillic`, `Korean`) in **Extras**.
- **Automatic Signed In-App Updates:** Dedicated **Updates** tab with cryptographic signature verification (`tauri-plugin-updater`), release notes, live download progress, and automatic GitHub Releases fallback.
- **Automatic AI Failover (Gemini + Groq):** Routes requests across Google Gemini (`gemini-4-hydrogen` → `gemini-3.8-flash` → `gemini-3.5-flash-lite`) and Groq (`qwen/qwen3.8-27b` → `openai/gpt-oss-120b` → `openai/gpt-oss-20b`, plus live model refresh) automatically on `429` rate limits or `503` high traffic.
- **Zero-Token Human Pronunciation Pipeline:**
  1. Permanent local disk cache (`%APPDATA%\Clair\audio\`) for instant offline replay
  2. CC-licensed native-speaker human recordings from Wikimedia Commons / Lingua Libre
  3. One-click in-app offline neural voice installer (Piper ONNX: French, Arabic, English, Spanish, German, Italian — right inside **Extras** with live progress bar)
  4. Native YouGlish WebView2 viewer with an integrated `← Back to Clair` bar for real native-speaker YouTube clips
- **Anki-Style FSRS Spaced Repetition:** Full `rs-fsrs` scheduling (`Again [1]`, `Hard [2]`, `Good [3]`, `Easy [4]`) with live next-interval previews, Space-to-flip keyboard controls, Deck search/editing, and Lookup History with separate **Saved chats**.
- **Follow-Up Chat & Sentence Corrections:** Ask multi-turn follow-up questions in the popup without overriding the original explanation (with optional **Save chat** / **Update chat** into History), and see genuine spelling, accent, or grammar mistakes highlighted inline with the corrected sentence in **Grammar & Nuance**.
- **Warm Editorial Alabaster & Midnight Ink Themes:** Light & Dark themes synced live across both the Companion Studio and floating Lookup Popup, with offline-bundled `Cinzel` and `Inter` typography.
- **100% Local-First Privacy:** Flashcards and lookup cache live locally in `%APPDATA%\Clair\clair.db` with one-click Anki CSV and full JSON backup exports; API keys live exclusively in Windows Credential Manager.

---

## Architecture (Hexagonal Cargo Workspace)

All domain rules sit in pure Rust at the center, while OS APIs, SQLite, HTTP, audio, and the UI plug in at the edges behind traits:

```text
french_app/
├── Cargo.toml                   # Virtual Cargo workspace (v1.1.2) + strict pedantic lints + release profile
├── crates/
│   ├── audio/                   # Zero-token human audio: bounded disk cache, Wikimedia/Lingua Libre, & Piper ONNX
│   ├── core/                    # Pure domain models, UTF-8 guardrails, FSRS scheduler, & core traits
│   ├── ocr/                     # 100% local multi-script PP-OCRv5 ONNX engine + dynamic runtime & language pack manager
│   ├── storage-sqlite/          # Bundled SQLite (WAL + user_version migrations), cache, history, JSON backup/restore & CSV export
│   ├── ai/                      # Async Google Gemini + Groq REST clients, prompt fencing, cooldowns & failover chain
│   └── platform-win/            # Isolated Win32 SendInput/clipboard/monitor capture & Windows Credential Manager
├── src-tauri/                   # Thin Tauri v2 desktop shell (tray, hotkey, lazy windows, signed updater, IPC)
├── ui/                          # Thin Vite + React 19 + TypeScript + Tailwind CSS v4 frontend
├── scripts/                     # Helper PowerShell script (background service launcher)
└── .github/workflows/           # Automated Windows CI & tagged NSIS/MSI release pipelines
```

---

## Prerequisites (Windows)

- **Rust** (`>= 1.92`, `x86_64-pc-windows-msvc`) + Visual Studio Build Tools (**Desktop development with C++**)
- **Node.js** (`>= 20`) + `npm`
- **WebView2** (pre-installed on Windows 10/11)
- A free **Google Gemini API key** ([Google AI Studio](https://aistudio.google.com/apikey)) and/or free **Groq API key** ([Groq Console](https://console.groq.com/keys))

---

## Running & Building Locally

### 1. Install Frontend Dependencies
```powershell
npm --prefix ui install
```

### 2. Optional: Download Screen OCR Languages & Offline Voices (In-App — No Scripts Needed)
Open **Extras** inside Clair to install individual **Screen OCR Languages** (`Latin & European`, `Arabic`, `Chinese & Japanese`, `Cyrillic`, `Korean`) and **Offline Neural Voices** (French, Arabic, English, Spanish, German, or Italian) on demand with live progress bars.

### 3. Run Clair in Development Mode
```powershell
npx --prefix ui tauri dev
```
1. Open **Settings** and store your Google Gemini and/or Groq API key (encrypted in Windows Credential Manager).
2. Highlight any French phrase in another app (e.g. *Il m'a posé un lapin* or *chuis crevé*) and press **`Ctrl+Alt+T`**.
3. Use **`Esc`** to dismiss the popup, **Pin** to keep it open, **Expand grammar & nuances** for deep dives, **Ask follow-up** for conversational questions, and **Save card** to add it to your FSRS deck.
4. In **Review**, press **`Space`** to flip a card and **`1` / `2` / `3` / `4`** to grade **Again / Hard / Good / Easy**.

### 4. Run the Full Quality Bar (Tests, Clippy, Formatting, UI Typecheck)
```powershell
npm --prefix ui run typecheck
npm --prefix ui run build
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### 5. Build Production Windows Installers (`.exe` & `.msi`)
```powershell
npx --prefix ui tauri build
```
Installers are written to `target/release/bundle/nsis/` and `target/release/bundle/msi/`.

---

## Storage, Privacy & Rollback

- **Database:** `%APPDATA%\Clair\clair.db` (local SQLite; export anytime as JSON backup or Anki CSV, restore from JSON, or wipe all local data from **Settings -> Data & Backups**)
- **Audio Cache, Voices & Local OCR Models:** `%APPDATA%\Clair\audio\` (150 MB oldest-first cap), `%APPDATA%\Clair\voices\`, and `%APPDATA%\Clair\ocr\`
- **Logs:** `%APPDATA%\Clair\clair.log` (rotated to `clair.log.1` at 5 MB; captures fatal panics)
- **API Keys:** Stored exclusively in **Windows Credential Manager** under `dev.clair.desktop`
- **Guardrails:** Selections over `1,500` Unicode characters (configurable) are blocked before hitting any AI API; highlighted text and context are XML-fenced as untrusted data; output tokens and follow-up chat history are bounded.
- **Rollback:** Installers are published on [GitHub Releases](https://github.com/Jestosner/Clair/releases). To roll back, download and run the previous release's NSIS `.exe` installer, or disable automatic updates in **Settings**. Export a JSON backup first if downgrading across schema migrations.
