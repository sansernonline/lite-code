import { expect, test, type Page } from "@playwright/test";

const rail = (page: Page) => page.getByRole("navigation", { name: "เมนูหลัก" });
const parentMark = (page: Page) =>
  rail(page).locator(".ag-rw").filter({ hasText: "ทำหน้ารายงานยอดขาย" }).locator(".st");

const running = (page: Page) =>
  page.evaluate(() => document.getAnimations().filter((a) => a.playState === "running").length);
const started = (page: Page) => page.evaluate(() => (window as unknown as { __motion: number }).__motion);

test.beforeEach(async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.addInitScript(() => {
    const w = window as unknown as { __motion: number };
    w.__motion = 0;
    for (const type of ["animationstart", "transitionrun"]) document.addEventListener(type, () => w.__motion++, true);
  });
});

const expectNoMotion = async (page: Page) => {
  await page.waitForTimeout(250);
  expect(await running(page)).toBe(0);
  expect(await started(page)).toBe(0);
};

test("NFR-USE-05_TC-NFR-033_no_animation_runs_on_any_screen_and_data_stays_complete", async ({ page }) => {
  await page.goto("/?mock=status");
  await expect(rail(page)).toBeVisible();
  await expectNoMotion(page);

  await page.getByRole("button", { name: "แผงภาพรวม", exact: true }).click();
  await expect(page.getByRole("complementary", { name: "ภาพรวม", exact: true })).toBeVisible();
  await expectNoMotion(page);

  await page.getByRole("button", { name: /^รออนุมัติ/ }).click();
  await expect(page.getByRole("heading", { name: "คำขอที่รออนุมัติ" })).toBeVisible();
  await expect(page.locator("article.apv").first()).toBeVisible();
  await expectNoMotion(page);

  await page.keyboard.press("ControlOrMeta+k");
  await page.getByRole("button", { name: "ความหมายของจุดสถานะ" }).click();
  await expect(page.locator(".legend tbody tr")).toHaveCount(12);
  await expect(page.locator(".legend tbody .st svg")).toHaveCount(12);
  await expectNoMotion(page);

  await page.getByRole("button", { name: "ตั้งค่า", exact: true }).click();
  await expect(page.getByRole("heading", { name: "ตั้งค่า" }).first()).toBeVisible();
  await page.locator(".seg button").first().click();
  await expectNoMotion(page);

  await page.getByRole("button", { name: "แชตใหม่" }).click();
  await expect(page.getByRole("heading", { name: /วันนี้อยากให้ช่วยอะไร/ })).toBeVisible();
  await rail(page).locator(".ag-proj").first().click();
  await expectNoMotion(page);
});

test("NFR-USE-05_TC-NFR-074_urgent_parent_is_a_static_shape_with_text_and_skeleton_is_still", async ({ page }) => {
  await page.addInitScript(() => {
    const w = window as unknown as { __mount?: () => void };
    const raf = window.requestAnimationFrame.bind(window);
    window.requestAnimationFrame = (cb) => {
      w.__mount = () => raf(cb);
      return 0;
    };
  });
  await page.goto("/?mock=status");
  const skeleton = page.getByRole("status", { name: "กำลังเตรียมแอป" });
  await expect(skeleton).toBeVisible();
  await expect(skeleton.locator(".skel").first()).toBeVisible();
  await expectNoMotion(page);

  await page.evaluate(() => (window as unknown as { __mount: () => void }).__mount());
  await expect(rail(page)).toBeVisible();

  await expect(parentMark(page)).toHaveAttribute("data-status", "awaiting_approval");
  await expect(parentMark(page).locator("svg")).toBeVisible();
  await expect(rail(page).locator(".ag-rw").filter({ hasText: "ทำหน้ารายงานยอดขาย" })).toContainText("รออนุมัติ");
  await expectNoMotion(page);
});
