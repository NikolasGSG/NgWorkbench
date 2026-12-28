# NgWorkbench

Local-first macOS workbench (Tauri 2 + React 19 + TypeScript + SQLCipher SQLite).
Phase 2 scaffold: runnable shell, six studio placeholders, typed core-api IPC
door, and the layered Rust core boundary. Governance docs live in the parent
`NGSGprojectPad/` folder; `progress.md` there is the source of truth.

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
npm test               # Vitest unit suite (studio registry, error taxonomy)
cd src-tauri && cargo test   # Rust tests incl. O-10 SQLCipher build verification
```

## Layout

- `src/design/` — design tokens + provisional shell CSS (final field-station
  palette/fonts applied in Phase 4 per the owner's design spec).
- `src/shell/` — App, Sidebar, WorkArea, Inspector, Tabs.
- `src/workspace/` — workspace context (active studio, inspector visibility).
- `src/studios/` — manifest registry + six studio placeholders. Studios never
  import each other; registration is centralized in `studios/index.ts`.
- `src/core-api/` — single IPC door (`client.ts`), event door (`events.ts`),
  wire types, and the typed error taxonomy mirror.
- `src-tauri/src/` — `commands` -> `core` (services/repositories) layering,
  `error.rs` typed taxonomy, `window.rs` multi-window manager.

## Notes

- SQLCipher uses the macOS CommonCrypto backend (no Homebrew/OpenSSL needed).
  Bundled SQLite is asserted >= 3.54.0 (D-021 / CVE-2026-119375) by
  `src-tauri/tests/sqlcipher_build.rs`.
- `bundle.active` is false: no distribution/signing in Phase 2.
- CSP currently allows `'unsafe-inline'` scripts/styles for the Vite dev
  preamble; strict CSP hardening is a Phase 6 item (ARCHITECTURE §14).