---
name: verify-lite-code
description: Use when you must prove a feature works on the real Lite Code app (Tauri window, not just the Vite page), reproduce a bug, or check a screen against the mockup before handing over.
---

# verify-lite-code

Opens the REAL Tauri window, runs the checks, saves screenshots, closes everything. One command, Windows 11:

```
npm run verify          # from lite-code/ ; first run compiles Rust (minutes), later ~30 s
```

- Exit 0 = every check PASS. Exit 1 = any FAIL, app not ready in 240 s (`VERIFY_READY_MS`), no `h1` in 30 s (`VERIFY_H1_MS`, measured 5-13 s), or zero checks ran.
- Output lines: `PASS|FAIL <check> | expected=... actual=...`.
- Evidence goes to `../_to_delete/verify-runs/<timestamp>/`: `app-1440x900.png`, `app-1024x768.png`, matching `mockup-*.png` (same size and pixel ratio, taken from `../mockup/Lite-Code-Mockup.html`), `tauri-dev.log`. Open the PNGs with the Read tool and compare app vs mockup yourself.
- Feature map = the `check(...)` calls in `test/e2e/verify.mjs` (single source; add one line per feature there, do not describe steps in prose). Today: heading, native shell present, graphite tokens, two window sizes.

## How it connects

Runs `npm run dev` (tauri dev) with env `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<free port>` on the child process only, then Playwright `chromium.connectOverCDP`. The port is localhost, test-time only, never in app config (project rule: no listening port by default). Window resized via CDP `Browser.setWindowBounds`. Cleanup (once, also on Ctrl+C, exit 130): `taskkill /T /F` on the spawned tree, plus any process whose command line contains this run's `WEBVIEW2_USER_DATA_FOLDER` path (and the `lite-code.exe` parent of those). Then the profile folder is deleted (screenshots and log stay). Nothing else is ever killed; if another process still holds 1420 afterwards, verify prints `WARN` with its PID.

## Rules

- Do not run alongside another `tauri dev` / `vite` on port 1420 (strictPort). verify checks first and exits 1 with `port 1420 already in use by PID <pid> <name>`; stop that process yourself (`taskkill /PID <pid> /T /F`), the script never kills what it did not start.
- If the dev child dies before the window is ready, verify fails at once with `app exited early` plus the last 15 log lines (full log: `tauri-dev.log` in the run dir).
- Test data: the app opens its encrypted database at start, so verify runs it as `com.litecode.app.verify` (`tauri dev --config`), with its own `%LOCALAPPDATA%\com.litecode.app.verify\` folder, removed after the run. Windows Credential Manager is shared with the real app (service `lite-code`): the database key is reused, and a check that adds a connection must remove it. Never the user's real data, real provider API keys or paid calls.
- Check no orphans after a run: `tasklist | grep -i "lite-code\|cargo"` must be empty. A foreign `lite-code.exe` (not started by this run) is left alone.
- Never commit anything under `_to_delete/`.

## Other OS (ยังไม่ได้ทดสอบ)

- Linux: tauri-driver + WebKitWebDriver (WebDriver).
- macOS: WKWebView has no WebDriver; fall back to `npm run dev:web` in Chromium (not the real window).
  The script exits 1 on non-Windows rather than pretending to pass.
