# Clair

**Clair** is a local-first Windows desktop background language-context assistant and Anki-style spaced-repetition studio built in **Rust + Tauri v2 + React/TypeScript**.

Highlight a French idiom, contraction, or part of a conversation in *any* Windows app (browser, Discord, PDF, chat), press **`Ctrl+Alt+T`**, and Clair pops up near your cursor with a structured AI breakdown—natural meaning, literal idiom translation, register/tone, grammar notes, examples, and audio pronunciation—and lets you save editable flashcards into a local SQLite + FSRS spaced-repetition deck.

Started with **French → English**, designed from day one with `(source_lang, target_lang)` throughout the database and prompt layer so scaling to Spanish, German, Italian, Arabic, Japanese, and more is a single Settings toggle.

---

## Architecture (Hexagonal Cargo Workspace)

All domain rules sit in pure Rust at the center, while OS APIs, SQLite, HTTP, and the UI plug in at the edges behind traits:

```text
french_app/
├── Cargo.toml                   # Virtual Cargo workspace + strict pedantic lints + release profile
├── crates/
│   ├── audio/                   # Zero-token human audio: permanent disk cache, Wikimedia/Lingua Libre, & Piper ONNX
│   ├── core/                    # Pure domain models, UTF-8 guardrails, FSRS scheduler, & core traits
│   ├── storage-sqlite/          # Bundled SQLite (WAL + user_version migrations), cache, history, JSON/CSV export
│   ├── ai-gemini/               # Async Google Gemini REST client (structured JSON schema + wiremock tests)
│   └── platform-win/            # Isolated Win32 SendInput/clipboard RAII guard & Windows Credential Manager
├── src-tauri/                   # Thin Tauri v2 desktop shell (system tray, global hotkey, dual windows, IPC)
├── ui/                          # Thin Vite + React 19 + TypeScript + Tailwind CSS v4 frontend
└── .github/workflows/           # Automated Windows CI & tagged NSIS/MSI release pipelines
```

### Rust Patterns Worth Comparing & Studying

| Crate | What It Demonstrates |
| :--- | :--- |
| `crates/audio` | Permanent SHA-256 atomic disk cache, Wikimedia Commons / Lingua Libre exact-match native human recordings (`0` LLM tokens), optional offline `Piper` ONNX neural TTS, `wiremock` cache-hit verification |
| `crates/core` | Newtype pattern (`LanguageCode`, `CardId`), algebraic enums (`Register`, `CardState`), UTF-8 `.chars().count()` vs `.len()`, single-allocation Unicode normalization, `thiserror` typed errors, object-safe async traits (`BoxFuture`), wrapping `rs-fsrs` behind a `Scheduler` trait |
| `crates/storage-sqlite` | Statically bundled SQLite 3 (`rusqlite`), WAL + foreign keys pragmas, transactional `PRAGMA user_version` migrations, thread-safe `Mutex<Connection>`, RFC-4180 CSV & JSON exports, fast in-memory integration tests |
| `crates/ai-gemini` | `reqwest` with Windows native Schannel TLS, API key sent strictly in `x-goog-api-key` header (never URL), Gemini `responseSchema` structured JSON enforcement, HTTP 401/403/429 classification, deterministic `wiremock` tests |
| `crates/platform-win` | Workspace-wide `unsafe_code = "forbid"` relaxed strictly to an isolated `win32.rs` FFI module with `// SAFETY:` comments, RAII `Drop` `ClipboardGuard` restoring clipboard even on error, modifier release before `SendInput` `Ctrl+C`, DPAPI Windows Credential Manager via `keyring` |
| `src-tauri` | `Arc<dyn Trait>` dependency injection in Tauri `AppState`, `spawn_blocking` for Win32 capture so the UI never freezes, snapshot + event hydration eliminating WebView mount race conditions, multi-monitor popup clamping, close-to-tray lifecycle |
| `ui/` | Multi-tier `HybridHumanPronunciation` provider (`ui/src/lib/pronunciation.ts`) playing cached/human/neural audio via `<audio>` with Web Speech fallback, plus collapsible **YouGlish** real native video clips (`ui/src/components/YouGlishPanel.tsx`) |

---

## Prerequisites (Windows)

- **Rust** (`>= 1.92`, `x86_64-pc-windows-msvc`) + Visual Studio Build Tools (**Desktop development with C++**)
- **Node.js** (`>= 20`) + `npm`
- **WebView2** (pre-installed on Windows 10/11)
- A free **Google Gemini API key** from [Google AI Studio](https://aistudio.google.com/apikey)

---

## Running & Building Locally

### 1. Install Frontend Dependencies
```powershell
npm --prefix ui install
```

### 2. Run Clair in Development Mode
```powershell
npx --prefix ui tauri dev
```
1. Open the **Settings** tab in Clair and paste your free Google AI Studio API key (encrypted in Windows Credential Manager).
2. Highlight any French phrase in another app (e.g. *Il m'a posé un lapin* or *chuis crevé*) and press **`Ctrl+Alt+T`**.
3. Use **Esc** to dismiss the popup, **Pin** to keep it open, **Context / Ask** for follow-ups, and **Save Card** to add it to your FSRS review deck.
4. In the **Review Studio**, press **`Space`** to flip a card and **`1` / `2` / `3` / `4`** to grade **Again / Hard / Good / Easy**.

### 3. Run the Full Quality Bar (Tests, Clippy, Formatting, UI Typecheck)
```powershell
npm --prefix ui run build
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### 4. Build Production Windows Installers (`.exe` & `.msi`)
```powershell
npx --prefix ui tauri build
```
Installers are written to `target/release/bundle/nsis/` and `target/release/bundle/msi/`.

---

## Storage & Privacy

- **Database:** `%APPDATA%\Clair\clair.db` (local SQLite; export anytime as JSON backup or Anki CSV in Settings)
- **API Key:** Stored exclusively in **Windows Credential Manager** under `dev.clair.desktop`
- **Guardrail:** Selections over `1,500` Unicode characters (configurable) are blocked before hitting the API
