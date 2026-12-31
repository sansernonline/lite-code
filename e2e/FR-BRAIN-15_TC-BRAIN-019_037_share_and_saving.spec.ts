import { expect, test, type Page } from "@playwright/test";
import { addOllama, fakeCore, rail, type FakeBrain } from "./fake-app";

async function openPage(page: Page, brain: FakeBrain) {
  await fakeCore(page, { brain, models: ["llama3", "ministral-3:3b"] });
  await addOllama(page);
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" }).click();
  await page.getByRole("button", { name: "ตั้งค่า Mini Brain" }).click();
}
const card = (page: Page, label: string) =>
  page.getByRole("main").locator(".card").filter({ hasText: label }).locator(".stat");
const SHARE = "ตอบเองโดยไม่เรียกโมเดลใหญ่";
const SAVING = "ประหยัดได้โดยประมาณ";

for (const width of [1440, 1024]) {
  test(`FR-BRAIN-15_TC-BRAIN-019_the_page_shows_what_was_counted_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    // As the core counts its 50 turns (src-tauri/src/brain/route/tests.rs).
    const stats = { answeredCount: 50, selfAnsweredCount: 16, savedUsdMicros: 38_538, unknownSavingCount: 3 };
    await openPage(page, { stats });

    await expect(card(page, SHARE)).toHaveText("32%");
    await expect(card(page, SAVING)).toHaveText("฿1.39");
    await expect(page.getByRole("main")).toContainText("16 จาก 50 ข้อความที่ได้คำตอบแล้ว");
    await expect(page.getByRole("main")).toContainText("ไม่นับ 3 ข้อความที่ไม่ทราบราคา");
    await page.screenshot({ path: `../_to_delete/2026-12-31-row21/savings-${width}.png` });
  });
}

test("FR-BRAIN-15_figures_that_cannot_be_read_leave_the_settings_usable", async ({ page }) => {
  await fakeCore(page, { brain: {}, fail: { brain_stats_get: "db_failed" } });
  await addOllama(page);
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" }).click();
  await page.getByRole("button", { name: "ตั้งค่า Mini Brain" }).click();
  const main_switch = page.getByRole("switch", { name: "เปิด Mini Brain ทั้งระบบ" });

  await expect(page.getByRole("alert")).toContainText("ส่วนหนึ่งของหน้านี้อ่านไม่ได้");
  await main_switch.click();
  await expect(main_switch).toHaveAttribute("aria-checked", "false");
  await page.screenshot({ path: "../_to_delete/2026-12-31-row21/savings-failed.png" });

  await page.evaluate(() => delete (window as any).__config.fail.brain_stats_get);
  await page.getByRole("button", { name: "ลองอ่านอีกครั้ง" }).click();
  await expect(card(page, SHARE)).toHaveText("0%");
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("FR-BRAIN-15_TC-BRAIN-037_nothing_asked_yet_is_zero", async ({ page }) => {
  await openPage(page, {});

  await expect(card(page, SHARE)).toHaveText("0%");
  await expect(card(page, SAVING)).toHaveText("฿0.00");
  await expect(page.getByRole("main")).not.toContainText("NaN");
  await expect(page.getByRole("alert")).toHaveCount(0);
  await page.screenshot({ path: "../_to_delete/2026-12-31-row21/savings-empty.png" });
});
