// Verify the REAL Lite Code window (Tauri + WebView2) and save screenshots. Run: npm run verify
// Windows: app started with a test-only CDP (Chrome DevTools Protocol) port on 127.0.0.1 via env var of the child
// process only. Nothing is written to app config, so the shipped app opens no port (CLAUDE.md rule).
// Other OS: see .claude/skills/verify-lite-code/SKILL.md (fallback = dev:web in Chromium, untested).
import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, writeFileSync, existsSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { chromium } from "@playwright/test";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..", "..");
const mockup = resolve(root, "..", "mockup", "Lite-Code-Mockup.html");
const stamp = new Date().toISOString().replace(/[:.]/g, "-");
const outDir = resolve(root, "..", "_to_delete", "verify-runs", stamp);
const READY_MS = Number(process.env.VERIFY_READY_MS ?? 240000); // first cargo build can be slow
const H1_MS = Number(process.env.VERIFY_H1_MS ?? 30000); // measured 5-13 s
// The app opens its database at start: under its own identifier it gets its own data folder, never the user's.
const IDENTIFIER = "com.litecode.app.verify";
const dataDir = () => join(process.env.LOCALAPPDATA, IDENTIFIER);
const SIZES = [
  { w: 1440, h: 900 },
  { w: 1024, h: 768 },
];
// Feature map: one line per check. Graphite = default dark palette from the mockup.
const EXPECT_HEADING = process.env.VERIFY_EXPECT_HEADING ?? "Lite Code";
const EXPECT_TOKENS = { paper: "rgb(18, 18, 18)", ink: "rgb(228, 228, 228)", accent: "rgb(151, 190, 255)" };

const results = [];
const check = (name, expected, actual) => {
  const ok = JSON.stringify(expected) === JSON.stringify(actual);
  results.push(ok);
  console.log(
    `${ok ? "PASS" : "FAIL"} ${name} | expected=${JSON.stringify(expected)} actual=${JSON.stringify(actual)}`,
  );
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const freePort = () =>
  new Promise((ok, bad) => {
    const s = createServer().listen(0, "127.0.0.1", () => {
      const { port } = s.address();
      s.close(() => ok(port));
    });
    s.on("error", bad);
  });
const DEV_PORT = 1420; // vite strictPort in vite.config / tauri.conf
const psOut = (cmd) => spawnSync("powershell", ["-NoProfile", "-Command", cmd], { encoding: "utf8" }).stdout.trim();
const portOwner = () =>
  psOut(
    `Get-NetTCPConnection -State Listen -LocalPort ${DEV_PORT} -ErrorAction SilentlyContinue | Select-Object -First 1 | ForEach-Object { $p = Get-CimInstance Win32_Process -Filter "ProcessId=$($_.OwningProcess)"; "PID $($_.OwningProcess) $($p.Name): $($p.CommandLine)" }`,
  );
// Never kills what this script did not start: report and stop.
function assertPortFree() {
  const owner = portOwner();
  if (owner)
    throw new Error(`port ${DEV_PORT} already in use by ${owner}\nStop it (taskkill /PID <pid> /T /F) and run again.`);
}
const killTree = (pid) => spawnSync("taskkill", ["/PID", String(pid), "/T", "/F"], { stdio: "ignore" });

// Ours = processes whose command line has this run's profile path (WebView2 helpers) plus the app
// process that is their parent. Anything else is never touched.
function killProfileProcesses(profile) {
  const ps = `$m = @(Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -like '*${profile.replace(/'/g, "''")}*' -and $_.ProcessId -ne ${process.pid} })
$ids = @($m | ForEach-Object { $_.ProcessId })
$apps = $m | ForEach-Object { Get-CimInstance Win32_Process -Filter "ProcessId=$($_.ParentProcessId)" } | Where-Object { $_ -and $_.Name -eq 'lite-code.exe' } | ForEach-Object { $_.ProcessId }
@($ids + $apps) | Sort-Object -Unique | ForEach-Object { Stop-Process -Id $_ -Force -ErrorAction SilentlyContinue }`;
  spawnSync("powershell", ["-NoProfile", "-Command", ps], { stdio: "ignore" });
}

// Helpers can release files a moment after exit: retry, ending leftovers of our profile each time.
async function removeFolder(folder, profile = folder) {
  for (let i = 0; i < 6; i++) {
    try {
      return rmSync(folder, { recursive: true, force: true });
    } catch (e) {
      if (i === 5) return console.error(`WARN: could not delete ${folder}: ${e.code}`);
      killProfileProcesses(profile);
      await sleep(1000);
    }
  }
}

let cleaned = false;
async function cleanup(child, profile, log, logFile) {
  if (cleaned) return;
  cleaned = true;
  if (child.pid) killTree(child.pid);
  killProfileProcesses(profile);
  await sleep(1000);
  writeFileSync(logFile, log.join(""));
  await removeFolder(profile);
  await removeFolder(dataDir(), profile);
  child.stdout.destroy();
  child.stderr.destroy();
  const left = portOwner();
  if (left) console.error(`WARN: port ${DEV_PORT} still held after cleanup by ${left} (not ours, not killed)`);
}

async function waitCdp(port, child, tail) {
  const end = Date.now() + READY_MS;
  while (Date.now() < end) {
    if (child.exitCode !== null) throw new Error(`app exited early (code ${child.exitCode}); log tail:\n${tail()}`);
    try {
      const r = await fetch(`http://127.0.0.1:${port}/json/version`);
      if (r.ok) return;
    } catch {}
    await sleep(1000);
  }
  throw new Error(`app window not ready within ${READY_MS} ms`);
}

async function mockupShots(size, file, dpr) {
  const b = await chromium.launch();
  try {
    const p = await b.newPage({ viewport: { width: size.w, height: size.h }, deviceScaleFactor: dpr });
    await p.goto(pathToFileURL(mockup).href);
    await p.waitForTimeout(500);
    await p.screenshot({ path: file });
  } finally {
    await b.close();
  }
}

async function main() {
  if (process.platform !== "win32")
    throw new Error("real-window verify is implemented for Windows (WebView2) only; see SKILL.md");
  assertPortFree();
  mkdirSync(outDir, { recursive: true });
  const port = await freePort();
  const logFile = join(outDir, "tauri-dev.log");
  const log = [];
  console.log(`run dir: ${outDir}\ncdp port: 127.0.0.1:${port} (test only)`);
  // Own WebView2 profile per run: no lock clash with a lingering instance, and never touches real user data.
  const profile = join(outDir, "webview-profile");
  const config = join(outDir, "tauri.verify.json");
  writeFileSync(config, JSON.stringify({ identifier: IDENTIFIER }));
  // Relative: the run folder has no spaces, the project path does.
  const child = spawn(`npm run dev -- --config ${relative(root, config)}`, {
    cwd: root,
    shell: true,
    env: {
      ...process.env,
      WEBVIEW2_USER_DATA_FOLDER: profile,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} --remote-debugging-address=127.0.0.1`,
    },
    stdio: ["ignore", "pipe", "pipe"],
  });
  child.stdout.on("data", (d) => log.push(String(d)));
  child.stderr.on("data", (d) => log.push(String(d)));
  let browser;
  for (const sig of ["SIGINT", "SIGTERM"])
    process.on(sig, async () => {
      await cleanup(child, profile, log, logFile);
      process.exit(130);
    });
  try {
    await waitCdp(port, child, () => log.join("").split("\n").slice(-15).join("\n"));
    browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
    let page;
    const pageEnd = Date.now() + 30000;
    while (Date.now() < pageEnd && !page) {
      page = browser
        .contexts()
        .flatMap((c) => c.pages())
        .find((p) => /^https?:\/\/(127\.0\.0\.1:1420|tauri\.localhost)/.test(p.url()));
      if (!page) await sleep(500);
    }
    if (!page)
      throw new Error(
        "no app page found over CDP: " + JSON.stringify(browser.contexts().map((c) => c.pages().map((p) => p.url()))),
      );
    // Playwright reports a light OS theme over CDP; the expected tokens are the dark ones.
    await page.emulateMedia({ colorScheme: "dark" });
    await page.waitForSelector("h1", { timeout: H1_MS }).catch(async (e) => {
      throw new Error(`${e.message.split("\n")[0]} | url=${page.url()} html=${(await page.content()).slice(0, 300)}`);
    });
    check("heading", EXPECT_HEADING, await page.locator("h1").first().innerText());
    check("native-shell", true, await page.evaluate(() => "__TAURI_INTERNALS__" in window));
    const tokens = await page.evaluate(() => {
      const c = (t) => {
        const i = document.createElement("i");
        i.style.backgroundColor = `var(--${t})`;
        document.body.append(i);
        const v = getComputedStyle(i).backgroundColor;
        i.remove();
        return v;
      };
      return { paper: c("paper"), ink: c("ink"), accent: c("accent") };
    });
    check("tokens", EXPECT_TOKENS, tokens);

    const cdp = await page.context().newCDPSession(page);
    const { windowId } = await cdp.send("Browser.getWindowForTarget");
    for (const s of SIZES) {
      // Window outer bounds include borders; adjust until the viewport equals the target size.
      let inner = { w: 0, h: 0 };
      let bw = s.w,
        bh = s.h;
      for (let i = 0; i < 3; i++) {
        await cdp.send("Browser.setWindowBounds", {
          windowId,
          bounds: { windowState: "normal", width: bw, height: bh },
        });
        await sleep(500);
        inner = await page.evaluate(() => ({ w: innerWidth, h: innerHeight }));
        if (inner.w === s.w && inner.h === s.h) break;
        bw += s.w - inner.w;
        bh += s.h - inner.h;
      }
      const name = `${s.w}x${s.h}`;
      await page.screenshot({ path: join(outDir, `app-${name}.png`) });
      await mockupShots(s, join(outDir, `mockup-${name}.png`), await page.evaluate(() => devicePixelRatio));
      check(`viewport-${name}`, { w: s.w, h: s.h }, inner);
      check(`screenshot-${name}`, true, existsSync(join(outDir, `app-${name}.png`)));
    }
  } finally {
    await browser?.close().catch(() => {});
    await cleanup(child, profile, log, logFile);
  }
  if (results.length === 0) throw new Error("no checks ran");
  const failed = results.filter((r) => !r).length;
  console.log(
    `${failed ? "FAILED" : "OK"}: ${results.length - failed}/${results.length} checks passed; screenshots in ${outDir}`,
  );
  process.exitCode = failed ? 1 : 0;
}

main().catch((e) => {
  console.error(`FAIL verify: ${e.message}`);
  process.exitCode = 1;
});
