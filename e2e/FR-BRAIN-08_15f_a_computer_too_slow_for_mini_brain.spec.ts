import { expect, test, type Page } from "@playwright/test";
import { addOllama, fakeCore, input, rail, send, thread } from "./fake-app";

const PAUSED =
  "เครื่องนี้ตอบช้ากว่าเวลารอที่ตั้งไว้ ตอนนี้จึงส่งข้อความทันทีโดยไม่รอ Mini Brain แอปจะลองวัดใหม่เป็นระยะ";
const WHY = "เครื่องนี้ตอบช้ากว่าเวลารอ จึงไม่รอ Mini Brain";

/** One message has gone while the app does not wait. */
async function sendPaused(page: Page) {
  await fakeCore(page, {
    brain: { reason: "too_slow", paused: { medianMs: 780, inTimeCount: 2, count: 5 } },
    models: ["ministral-3:3b"],
  });
  await addOllama(page);
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await input(page).fill("แก้บั๊กหน้าล็อกอิน");
  await send(page).click();
  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");
}
async function openPage(page: Page) {
  await page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" }).click();
  await page.getByRole("button", { name: "ตั้งค่า Mini Brain" }).click();
  await expect(page.getByRole("heading", { name: "Mini Brain", level: 2 })).toBeVisible();
}

test("FR-BRAIN-08_15f_the_page_says_why_the_app_does_not_wait", async ({ page }) => {
  await sendPaused(page);

  await openPage(page);

  const main = page.getByRole("main");
  const note = main.locator(".note").filter({ hasText: PAUSED });
  await expect(note).toContainText("780 มิลลิวินาที");
  await expect(note).toContainText("800 มิลลิวินาที");
  // The median alone can be under the wait time.
  await expect(note).toContainText("ตอบทัน 2 จาก 5 ครั้งล่าสุด");
  await expect(note).not.toHaveClass(/warm/);
  await expect(main.getByRole("alert")).toHaveCount(0);
});

test("FR-BRAIN-08_15f_the_page_says_nothing_of_it_while_the_app_waits", async ({ page }) => {
  await sendPaused(page);
  await page.evaluate(() => ((window as any).__config.brain.paused = undefined));

  await openPage(page);

  await expect(page.getByLabel("เวลารอสูงสุดต่อข้อความ")).toBeVisible();
  await expect(page.getByText(PAUSED)).toHaveCount(0);
});

test("FR-BRAIN-10_15f_the_trace_says_why_and_the_chat_shows_no_notice", async ({ page }) => {
  await sendPaused(page);
  await expect(page.getByRole("main").locator(".note")).toHaveCount(0);

  await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
  const panel = page.getByRole("complementary", { name: "ภาพรวม" });
  await panel.getByRole("button", { name: "รายละเอียด" }).click();
  await panel.getByText("ร่องรอยของข้อความนี้").click();

  await expect(panel.getByRole("region", { name: "Mini Brain" })).toContainText(WHY);
  await expect(panel.getByRole("region", { name: "Mini Brain" })).toContainText(
    "ไม่ได้รอผล — บางข้อความใช้วัดเวลากับตัวรันในเครื่องนี้",
  );
  await expect(panel).not.toContainText("ไม่ได้ส่งให้โมเดล");
});
