# NgWorkbench — application

Local-first macOS workbench (Tauri 2 + React 19 + TypeScript + Rust +
SQLCipher). This folder is the application; the repository-level
[README](../README.md) covers the full project scope, studios, data model,
and safety rules.

## Requirements

- macOS 13.0+ (developed on Ventura 13.7.8, Intel x86_64)
- Node 24+, npm 11+
- Rust 1.89+ (stable), Xcode Command Line Tools (clang)

## Commands

```sh
npm install            # install frontend deps
npm run dev            # Vite dev server only (browser; IPC unavailable)
npm run tauri:dev      # full app: Vite + Tauri WKWebView window
npm run build          # typecheck (tsc --noEmit) + Vite production build
npm test               # Vitest unit suite
cd src-tauri && cargo test   # Rust tests incl. SQLCipher build verification
```

## Layout

- `src/design/` — design tokens + shell CSS (plain CSS custom properties).
- `src/shell/` — App, Sidebar, WorkArea, Inspector, Tabs, command palette.
- `src/workspace/` — per-window workspace context.
- `src/studios/` — manifest registry + the six studios (plan, create,
  research, build, operate, deliver). Studios never import each other;
  registration is centralized in `studios/index.ts`.
- `src/core-api/` — single IPC door (`client.ts`), event door (`events.ts`),
  wire types, and the typed error taxonomy mirror.
- `src-tauri/src/` — `commands` (231 Tauri commands) → `core`
  (services/repositories) layering, `error.rs` typed taxonomy, `window.rs`
  multi-window manager. SQLite migrations in `src-tauri/migrations/`.

## Notes

- SQLCipher uses the macOS CommonCrypto backend (no Homebrew/OpenSSL needed).
  Bundled SQLite is asserted >= 3.54.0 by `src-tauri/tests/sqlcipher_build.rs`.
- `bundle.active` is false: no distribution/signing yet.
- The database key lives in the macOS Keychain; content files live in the
  user-chosen project folder. See the root README and
  `docs/ARCHITECTURE.md` for the full model.
