import { expect, test } from "@playwright/test";

test("FR-UI-01_TC-UI-001_the_app_starts_in_a_window_that_draws_no_frame_yet", async ({ page }) => {
  // A hidden or covered window may be given no animation frame at all.
  await page.addInitScript(() => void (window.requestAnimationFrame = () => 0));

  await page.goto("/");

  await expect(page.getByRole("navigation", { name: "เมนูหลัก" })).toBeVisible();
});
