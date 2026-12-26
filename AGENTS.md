# Clair — Agent & Architecture Guide

Local-first Windows desktop language-context assistant and FSRS spaced-repetition studio (**Rust + Tauri v2 + React 19 / TypeScript / Tailwind v4**).

## Architecture (Hexagonal Cargo Workspace)

Pure domain models, scheduling, and traits live in `crates/core`. Platform APIs, SQLite, AI providers, audio, OCR, and the Tauri/React UI plug in at the edges behind traits.

```text
React UI (ui/src/)
  ├─ CompanionView (?window=main, default)
  ├─ PopupView     (?window=popup)
  └─ OcrOverlayView (?window=ocr)
        │  Tauri IPC (ui/src/lib/api.ts → src-tauri/src/commands.rs)
        ▼
Tauri Shell (src-tauri/src/)
  ├─ state.rs    (AppState: Arc<dyn Storage|Scheduler|SelectionCapturer|SecretStore>, AudioService, LocalOcrService)
  ├─ service.rs  (Lookup orchestration, caching, AI failover, audio/OCR helpers)
  ├─ hotkey.rs / tray.rs / windows.rs / reminder.rs / updater.rs
        │
        ▼
Workspace Crates (crates/)
  ├─ core/            Domain models, UTF-8 helpers, FSRS scheduler (rs-fsrs), core traits, errors
  ├─ storage-sqlite/  Bundled SQLite (WAL + user_version migrations), cache, history, JSON backup/restore & Anki CSV export
  ├─ ai/              Gemini + Groq REST clients, prompt fencing, cached JSON schema, cooldowns, failover chain
  ├─ audio/           Bounded local disk cache (150 MB), Wikimedia/Lingua Libre fetcher, Piper ONNX installer/runner
  ├─ ocr/             Local PP-OCRv5 mobile ONNX engine + dynamic ONNX Runtime & script pack manager
  └─ platform-win/    Win32 clipboard/SendInput/monitor capture (JPEG preview), Credential Manager secrets
```

### Runtime Storage (Windows)
- `%APPDATA%\Clair\clair.db` — SQLite DB (cards, lookup cache, history, settings)
- `%APPDATA%\Clair\audio\`, `voices\`, `ocr\` — Audio cache, Piper voices, OCR runtime/models
- `%APPDATA%\Clair\clair.log` — Logs (rotated at 5 MB to `clair.log.1`, captures fatal panics)
- Windows Credential Manager (`dev.clair.desktop`) — Gemini / Groq API keys

## Repository Map

| Path | Responsibility |
| :--- | :--- |
| `Cargo.toml` | Virtual workspace (`edition = "2024"`, `rust-version = "1.92"`), shared deps, lints, release profile |
| `crates/core/src/` | `models.rs`, `flashcard.rs`, `scheduler.rs`, `traits.rs`, `error.rs` |
| `crates/storage-sqlite/src/` | `lib.rs` (`SqliteStorage`, prepared-statement cache, pruning, restore/reset), `migrations.rs` (v1-v3), `export.rs` (JSON backup/restore & Anki CSV) |
| `crates/ai/src/` | `lib.rs`, `gemini.rs`, `groq.rs`, `fallback.rs`, `prompt.rs`, `schema.rs` |
| `crates/audio/src/` | `lib.rs` (`AudioService`), `cache.rs`, `wikimedia.rs`, `piper.rs`, `installer.rs` |
| `crates/ocr/src/` | `lib.rs` (`LocalOcrService`), `engine.rs`, `models.rs` |
| `crates/platform-win/src/` | `win32.rs`, `clipboard.rs`, `screen.rs`, `secrets.rs` |
| `src-tauri/src/` | `lib.rs` (boot + `invoke_handler`), `commands.rs`, `service.rs`, `state.rs`, `error.rs`, `hotkey.rs`, `tray.rs`, `windows.rs`, `reminder.rs`, `updater.rs` |
| `ui/src/App.tsx` | Window router (`?window=ocr` / `?window=popup` / default companion) |
| `ui/src/components/` | Views (`CompanionView`, `PopupView`, `OcrOverlayView`), `ErrorBoundary`, & tabs/widgets (`ReviewTab`, `DeckTab`, `HistoryTab`, `ExtrasTab`, `SettingsTab`, `UpdatesTab`, `ExplanationCard`, `FollowUpChat`, `RealClipsButton`, `RegisterBadge`, `BrandMark`) |
| `ui/src/lib/` | `api.ts` (typed Tauri IPC wrappers), `pronunciation.ts`, `theme.ts` |
| `ui/src/types/clair.ts` | Shared TypeScript interfaces mirroring Rust `#[serde(rename_all = "camelCase")]` payloads |
| `scripts/` | Helper PowerShell script (`start-service.ps1`) |

## Feature Routing Guide (Start Here, Don't Scan Everything)

- **New domain field / flashcard / FSRS change:** `crates/core/src/` → `crates/storage-sqlite/src/` (add migration in `migrations.rs`) → `src-tauri/src/commands.rs` → `ui/src/types/clair.ts` + UI tab.
- **AI prompt / model / failover change:** `crates/ai/src/` (`prompt.rs`, `schema.rs`, `fallback.rs`, `gemini.rs`, `groq.rs`) → `src-tauri/src/service.rs`.
- **Pronunciation / voice change:** `crates/audio/src/` → `src-tauri/src/commands.rs` → `ui/src/lib/pronunciation.ts` / `ExtrasTab.tsx`.
- **OCR / screen capture change:** `crates/ocr/src/` and/or `crates/platform-win/src/screen.rs` → `src-tauri/src/commands.rs` → `OcrOverlayView.tsx`.
- **New Tauri IPC command:** implement in `src-tauri/src/commands.rs`, register in `src-tauri/src/lib.rs` (`invoke_handler`), add wrapper in `ui/src/lib/api.ts`, mirror types in `ui/src/types/clair.ts`.
- **Version bump:** keep in sync across `Cargo.toml`, `src-tauri/tauri.conf.json`, `ui/package.json`, `ui/package-lock.json`, `README.md`, and `.github/workflows/release.yml` (HTTP User-Agents read `env!("CARGO_PKG_VERSION")` automatically).

## Hard Conventions

- **Lints:** `unsafe_code = "forbid"` workspace-wide; `clippy::all` and `clippy::pedantic` are enabled (`-D warnings` in verification).
- **IPC serialization:** Rust payloads returned to UI use `#[serde(rename_all = "camelCase")]`.
- **Multi-language ready:** Always preserve `(source_lang, target_lang)` pairs rather than hardcoding French/English.
- **Context hygiene:** Never read `target/`, `Cargo.lock`, `ui/node_modules/`, `ui/dist/`, or `src-tauri/gen/` unless explicitly debugging a build/dependency issue. Search by symbol and read targeted line ranges.

## Git & PR Workflow

- **Never push features or bugfixes directly to `main`.** Branch from `main` using `feat/<short-name>` or `fix/<short-name>`, run the verification bar below, commit, and push the branch for PR review and merge into `main`.
- **CI:** `.github/workflows/ci.yml` runs on every PR targeting `main` (and post-merge on `main`), cancelling superseded PR runs automatically via concurrency groups.
- **Releases:** Merge the version-bump PR into `main` first; only cut `v*` tags or run manual release dispatches from `main`.

## Verification Commands

**Targeted (fast, use while iterating):**
```powershell
cargo check -p <crate>
cargo test -p <crate> <test_name>
npm --prefix ui run typecheck
```

**Full bar (run once before finishing a feature):**
```powershell
npm --prefix ui run typecheck
npm --prefix ui run build
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

**Dev run:** `npx --prefix ui tauri dev`
