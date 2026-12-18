import { expect, test, type Page } from "@playwright/test";
import { JANK_MS, MIN_FPS, scrollThread, startFrames, stopFrames } from "./perf-helpers";

async function openMock(page: Page, query: string) {
  await page.goto(`/?mock=${query}`);
  await expect(page.getByLabel("ข้อความในแชต")).toBeVisible();
}

async function measureStream(page: Page) {
  await startFrames(page);
  await page.evaluate(() => window.__mockStream!.start());
  await page.waitForFunction(() => window.__mockStream!.done, undefined, { timeout: 60_000 });
  return stopFrames(page);
}

function expectSmooth(m: { fps: number; maxMs: number }) {
  expect(m.fps).toBeGreaterThanOrEqual(MIN_FPS);
  expect(m.maxMs).toBeLessThanOrEqual(JANK_MS);
}

test("NFR-PERF-02_TC-NFR-002_scrolling_a_100_message_chat_keeps_60_fps", async ({ page }) => {
  await openMock(page, "stream");

  await startFrames(page);
  await scrollThread(page, 3000);
  const m = await stopFrames(page);

  console.log("TC-NFR-002 scroll", JSON.stringify(m));
  expectSmooth(m);
});

test("NFR-PERF-02_TC-NFR-002_042_streaming_8000_tokens_keeps_60_fps", async ({ page }) => {
  await openMock(page, "stream");

  const m = await measureStream(page);

  console.log("TC-NFR-042 stream x1", JSON.stringify(m));
  expectSmooth(m);
});

test("NFR-PERF-02_TC-NFR-042_two_streams_at_once_keep_60_fps", async ({ page }) => {
  await openMock(page, "stream&streams=2");

  const m = await measureStream(page);

  console.log("TC-NFR-042 stream x2", JSON.stringify(m));
  expectSmooth(m);
});
