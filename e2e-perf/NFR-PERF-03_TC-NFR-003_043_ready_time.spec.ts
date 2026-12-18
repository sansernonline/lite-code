import { expect, test } from "@playwright/test";
import { installReadyProbe, MAX_READY_MS, median, readyMs } from "./perf-helpers";

// A new browser context per run is a cold start for the page (empty cache, fresh process state).
async function runs(browser: import("@playwright/test").Browser, url: string, count: number) {
  const results: number[] = [];
  for (let i = 0; i < count; i++) {
    const context = await browser.newContext({ baseURL: "http://127.0.0.1:4173" });
    const page = await context.newPage();
    await installReadyProbe(page);
    results.push(await readyMs(page, url));
    await context.close();
  }
  return results;
}

test("NFR-PERF-03_TC-NFR-003_app_is_ready_within_3s_median_of_5", async ({ browser }) => {
  const results = await runs(browser, "/", 5);

  console.log("TC-NFR-003 ready ms", JSON.stringify(results), "median", median(results));
  expect(median(results)).toBeLessThanOrEqual(MAX_READY_MS);
});

test("NFR-PERF-03_TC-NFR-043_app_is_ready_within_3s_median_of_10_with_maximum_data", async ({ browser }) => {
  const results = await runs(browser, "/?mock=big", 10);

  console.log("TC-NFR-043 ready ms", JSON.stringify(results), "median", median(results));
  expect(median(results)).toBeLessThanOrEqual(MAX_READY_MS);
});

declare global {
  interface Window {
    __skeletonAt?: number;
  }
}

test("NFR-PERF-03_TC-NFR-043_loading_skeleton_is_on_screen_from_the_first_frame_until_the_app_is_ready", async ({
  page,
}) => {
  const skeleton = page.getByRole("status", { name: "กำลังเตรียมแอป" });
  await installReadyProbe(page);
  await page.addInitScript(() => {
    const poll = () => {
      if (document.querySelector('[role="status"][aria-busy="true"]')) window.__skeletonAt = performance.now();
      else requestAnimationFrame(poll);
    };
    requestAnimationFrame(poll);
  });

  await page.goto("/?mock=big");
  await page.waitForFunction(() => window.__readyAt !== undefined);

  const { skeletonAt, readyAt } = await page.evaluate(() => ({
    skeletonAt: window.__skeletonAt!,
    readyAt: window.__readyAt!,
  }));
  console.log("TC-NFR-043 skeleton first seen ms", Math.round(skeletonAt), "ready ms", Math.round(readyAt));
  expect(skeletonAt).toBeLessThan(readyAt);
  await expect(skeleton).toBeHidden();
});
