// Writes e2e/mockup-styles.json: what the mockup computes for each part of e2e/mockup-parts.mjs.
// The mockup sits outside this repository, so run this after it changes and commit the JSON.
import { chromium } from "@playwright/test";
import { writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { measure, PARTS } from "../e2e/mockup-parts.mjs";

const mockup = pathToFileURL(resolve(process.argv[2] ?? "../mockup/Lite-Code-Mockup.html")).href;
const VIEWS = {
  home: () => window.go("home"),
  thread: () => window.openChat("c1"),
  ask: () => window.go("ask"),
  settings: () => window.go("settings"),
  legend: () => window.go("legend"),
  conn: () => window.go("conn"),
  dialog: () => {
    window.go("conn");
    const open = [...document.querySelectorAll("button")].find(
      (b) => b.textContent.trim() === "ตั้งค่าการเชื่อมต่อเอง",
    );
    open.click();
  },
  hist: () => window.go("hist"),
  tools: () => {
    window.go("home");
    window.R6_ins("full");
    window.R6_open("tl");
  },
  files: () => window.go("files"),
  noask: () => {
    window.go("ask");
    window.openDrawer("ปิดคำถามนี้เฉพาะเส้นทางนี้", window.ALLOW());
  },
  grant: () => {
    window.closeDrawer();
    window.go("files");
    window.secGrantDlg();
  },
};

const browser = await chromium.launch();
const styles = {};
for (const [theme, key] of [
  ["light", "l"],
  ["dark", "d"],
]) {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, reducedMotion: "reduce" });
  await page.goto(`${mockup}#noonb`);
  await page.evaluate((k) => window.setTheme(k), key);
  styles[theme] = {};
  for (const [view, open] of Object.entries(VIEWS)) {
    await page.evaluate(open);
    await page.waitForTimeout(400);
    const parts = PARTS.filter((p) => p[1] === view).map(([name, , selector, , props]) => [name, selector, props]);
    // The mockup focuses its composer by itself; measure it at rest, once the transition is over.
    await page.evaluate(() => document.activeElement?.blur?.());
    await page.waitForTimeout(400);
    Object.assign(styles[theme], await page.evaluate(measure, parts));
  }
  await page.close();
}
await browser.close();

const missing = Object.entries(styles.light).filter(([, v]) => !v);
if (missing.length) throw new Error(`not in the mockup: ${missing.map(([name]) => name).join(", ")}`);
writeFileSync("e2e/mockup-styles.json", JSON.stringify(styles, null, 2) + "\n");
console.log(`${PARTS.length} parts written to e2e/mockup-styles.json`);
