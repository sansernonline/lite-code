# Lite Code

Desktop app (Tauri 2 + React + TypeScript + Vite + Tailwind) for working with multiple AI agents. Requirements and plan: ../docs/README.md (อยู่นอก repo นี้ ในโฟลเดอร์โปรเจกต์).

## Prerequisites

Node 22 + npm 11 · Rust 1.96 (stable, MSVC toolchain on Windows) · WebView2 (Windows) / WebKitGTK 4.1 (Linux) · Visual Studio 2022 Build Tools (Windows).
On Windows the repo pins the MSVC toolchain locally (does not change your global default):

```
rustup override set stable-x86_64-pc-windows-msvc
```

The encrypted store (SQLCipher) builds its own OpenSSL from source, which needs Perl. On Windows install Strawberry Perl (`winget install StrawberryPerl.StrawberryPerl`). Git Bash users must put it before `/usr/bin` in `PATH`, because Git's own Perl cannot build OpenSSL:

```
export PATH="/c/Strawberry/perl/bin:$PATH"
```

Do not set `OPENSSL_DIR` or `OPENSSL_NO_VENDOR`: the build must use the bundled OpenSSL that CI ships, not a system copy.

## Commands

| Goal                          | Command                                                                           |
| ----------------------------- | --------------------------------------------------------------------------------- |
| Install                       | `npm ci`                                                                          |
| Run (desktop window)          | `npm run dev`                                                                     |
| Run (browser only)            | `npm run dev:web` → http://127.0.0.1:1420                                         |
| Test (unit + cargo)           | `npm test`                                                                        |
| End-to-end (browser)          | `npm run test:e2e` (first time: `npx playwright install chromium`)                |
| Smoke (typecheck + smoke e2e) | `npm run smoke`                                                                   |
| Type check                    | `npm run typecheck`                                                               |
| Format                        | `npm run format` · check: `npm run format:check` · Rust: `cargo fmt` in src-tauri |
| Colour check                  | `npm run lint:colors`                                                             |
| Build installers              | `npm run build`                                                                   |

## Layout

```
src/styles/tokens.css   colour, spacing, font tokens (the only place colours may be written)
src/ui/<feature>/       one folder per feature, tests beside code
src-tauri/              Rust core, tauri.conf.json (CSP, bundle), capabilities/
scripts/                colour checker
tests/structural/       config and CI checks · e2e/ Playwright
.github/workflows/      CI: Windows only for now (D128); macOS and Ubuntu deferred
```

Dependencies: add one only when the standard library or platform cannot do the job; say why in the PR. Questions: ask the project owner.
