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
