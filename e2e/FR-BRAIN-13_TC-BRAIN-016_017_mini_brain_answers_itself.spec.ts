import { expect, test, type Page } from "@playwright/test";
import { addOllama, fakeCore, input, rail, send, thread, type FakeBrain } from "./fake-app";

const TEXT = "ตอบเองโดยไม่เรียกโมเดลใหญ่ จากความจำที่บันทึกไว้: “ใช้ PostgreSQL 16”";
const LARGE = "สวัสดีจากโมเดลจริง";

async function ask(page: Page, brain: FakeBrain) {
  await fakeCore(page, { brain, models: ["llama3", "ministral-3:3b"] });
  await addOllama(page);
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await input(page).fill("เราใช้ฐานข้อมูลอะไร");
  await send(page).click();
}
const sent = (page: Page) => page.evaluate(() => (window as unknown as { __sent?: string }).__sent);
const panel = (page: Page) => page.getByRole("complementary", { name: "ภาพรวม" });
const slider = (page: Page) => page.getByRole("slider", { name: /ตอบเองเมื่อมั่นใจตั้งแต่/ });
async function openPage(page: Page) {
  await page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" }).click();
  await page.getByRole("button", { name: "ตั้งค่า Mini Brain" }).click();
  await page.getByText("ตั้งค่าขั้นสูง").click();
}

for (const width of [1440, 1024]) {
  test(`FR-BRAIN-13_TC-BRAIN-016_the_answer_says_who_gave_it_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await ask(page, { answer: { text: TEXT, confidence: 0.96 } });

    await expect(thread(page).getByText(TEXT)).toBeVisible();
    await expect(thread(page).getByLabel("สถิติข้อความ")).toHaveText(
      "Mini Brain · 64 โทเค็น · 180 ms · ฿0.00 · ความมั่นใจ 0.96",
    );
    // Without pointing at the answer.
    await expect(thread(page).getByRole("button", { name: "ถามโมเดลใหญ่" })).toHaveCSS("opacity", "1");
    await expect(thread(page).getByText(/สลับจาก/)).toHaveCount(0);
    expect(await sent(page)).toBeUndefined();
    await page.screenshot({ path: test.info().outputPath(`answer-${width}.png`) });

    await thread(page).getByRole("button", { name: "ถามโมเดลใหญ่" }).click();

    await expect(thread(page).getByText(LARGE)).toBeVisible();
    expect(await sent(page)).toBe("เราใช้ฐานข้อมูลอะไร");
  });
}

test("FR-BRAIN-13_TC-BRAIN-016_the_trace_shows_that_nothing_left", async ({ page }) => {
  await ask(page, { answer: { text: TEXT, confidence: 0.96 } });
  await expect(thread(page).getByText(TEXT)).toBeVisible();

  await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
  await panel(page).getByRole("button", { name: "รายละเอียด" }).click();
  await panel(page).getByText("ร่องรอยของข้อความนี้").click();

  for (const text of [
    "ตอบเองในเครื่อง — ไม่เรียกโมเดลใหญ่ (ความมั่นใจ 0.96)",
    "Mini Brain ตอบเอง (ความมั่นใจ 0.96 ≥ เกณฑ์ 0.95)",
    "ในเครื่อง · ไม่ใช้บัญชี",
    "PR-BRAIN-ROUTE-001 v1",
  ])
    await expect(panel(page)).toContainText(text);
});

test("FR-BRAIN-13_TC-BRAIN-017_below_the_threshold_the_model_answers", async ({ page }) => {
  await ask(page, { answer: { text: TEXT, confidence: 0.9 } });

  await expect(thread(page).getByText(LARGE)).toBeVisible();
  await expect(thread(page).getByText(TEXT)).toHaveCount(0);
  await expect(thread(page).getByRole("button", { name: "ลองใหม่" })).toBeVisible();
});

test("FR-BRAIN-13_the_threshold_is_kept_and_used", async ({ page }) => {
  await ask(page, { answer: { text: TEXT, confidence: 0.9 } });
  await expect(thread(page).getByText(LARGE)).toBeVisible();
  await openPage(page);
  await expect(slider(page)).toHaveValue("0.95");

  for (let i = 0; i < 10; i++) await slider(page).press("ArrowLeft");

  await expect(page.getByText("ตอบเองเมื่อมั่นใจตั้งแต่ 0.85")).toBeVisible();
  await page.screenshot({ path: test.info().outputPath("threshold.png"), fullPage: true });
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await input(page).fill("เราใช้ฐานข้อมูลอะไร");
  await send(page).click();
  await expect(thread(page).getByText(TEXT)).toBeVisible();
});

test("FR-BRAIN-13_a_threshold_that_is_not_kept_goes_back", async ({ page }) => {
  await ask(page, { isMinRefused: true });
  await openPage(page);

  await slider(page).press("ArrowLeft");

  await expect(page.getByRole("alert")).toContainText("บันทึกไม่สำเร็จ — ค่าเดิมยังอยู่");
  await expect(slider(page)).toHaveValue("0.95");
});
