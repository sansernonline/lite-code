import { expect, test, type Page } from "@playwright/test";
import { addOllama, fakeCore, input, rail, send, thread } from "./fake-app";

const ADDED = "ยังไม่ได้บอกว่าหมายถึงเรื่องไหน — ถ้าดูจากที่คุยกันแล้วยังไม่ชัด ให้ถามก่อนเริ่ม";
const REWRITTEN = `ทำต่อ\n${ADDED}`;
const SKIPPED = "สมองเล็กข้ามรอบนี้ — ส่งข้อความเดิมให้แล้ว ไม่มีอะไรถูกแก้";

async function ask(page: Page, rewrite = REWRITTEN) {
  await fakeCore(page, { brain: { rewrite }, models: ["llama3", "ministral-3:3b"] });
  await addOllama(page);
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await say(page);
}
async function say(page: Page) {
  await input(page).fill("ทำต่อ");
  await send(page).click();
}
const dialog = (page: Page) => page.getByRole("dialog", { name: "Mini Brain ปรับคำถามให้ — ดูส่วนต่างก่อนส่ง" });
const press = (page: Page, name: string) => dialog(page).getByRole("button", { name }).click();
const sent = (page: Page) => page.evaluate(() => (window as unknown as { __sent?: string }).__sent);
const answers = (page: Page) => thread(page).getByText("สวัสดีจากโมเดลจริง");

for (const width of [1440, 1024]) {
  test(`FR-BRAIN-05_TC-BRAIN-006_the_two_texts_are_side_by_side_at_${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await ask(page);

    await expect(dialog(page).getByRole("region", { name: "ต้นฉบับ" })).toHaveText("ต้นฉบับทำต่อ");
    await expect(dialog(page).locator("ins")).toContainText(ADDED);
    expect(await sent(page)).toBeUndefined();
    const [left, right] = await Promise.all(
      ["ต้นฉบับ", "ที่ปรับ"].map((name) => dialog(page).getByRole("region", { name }).boundingBox()),
    );
    expect(left!.y).toBe(right!.y);
    await page.screenshot({ path: test.info().outputPath(`rewrite-${width}.png`) });

    await press(page, "ใช้ที่ปรับ");

    await expect(answers(page)).toHaveCount(1);
    expect(await sent(page)).toBe(REWRITTEN);
    await expect(thread(page).getByText("ส่งด้วยข้อความที่ปรับแล้ว — ดูข้อความที่โมเดลได้รับ")).toBeVisible();
  });
}

test("FR-BRAIN-05_TC-BRAIN-007_the_original_alone_is_sent", async ({ page }) => {
  await ask(page);

  await press(page, "ใช้ต้นฉบับ");

  await expect(answers(page)).toHaveCount(1);
  expect(await sent(page)).toBe("ทำต่อ");
});

test("FR-BRAIN-05_a_key_typed_as_the_dialog_comes_up_chooses_nothing", async ({ page }) => {
  await ask(page);
  await expect(dialog(page)).toBeVisible();
  await expect(thread(page).getByText("ยังไม่ได้ส่ง — รอคุณเลือกข้อความ")).toBeVisible();

  await page.keyboard.press("Enter");
  await page.keyboard.press("Space");

  await expect(dialog(page)).toBeVisible();
  expect(await sent(page)).toBeUndefined();
  await page.keyboard.press("Shift+Tab");
  await expect(dialog(page).getByRole("button", { name: "ใช้ต้นฉบับ" })).toBeFocused();
});

test("FR-BRAIN-05_the_words_can_be_changed_in_the_message_box", async ({ page }) => {
  await ask(page);

  await press(page, "แก้ก่อนส่ง");

  await expect(input(page)).toHaveValue(REWRITTEN);
  await expect(input(page)).toBeFocused();
  await expect(page.getByText("แก้ในช่องพิมพ์ได้เลย แล้วส่งอีกครั้ง")).toBeVisible();
  await page.screenshot({ path: test.info().outputPath("rewrite-edit.png") });
  await input(page).fill("ทำหน้าจองคิวต่อ");
  await send(page).click();
  await expect(answers(page)).toHaveCount(1);
  expect(await sent(page)).toBe("ทำหน้าจองคิวต่อ");
  await expect(input(page)).toHaveValue("");
});

test("FR-BRAIN-05_closing_the_dialog_sends_nothing", async ({ page }) => {
  await ask(page);
  await expect(dialog(page)).toBeVisible();
  // Past the guard against a second press of the send button.
  await page.waitForTimeout(1000);

  await page.keyboard.press("Escape");

  await expect(dialog(page)).toHaveCount(0);
  await expect(send(page)).toBeVisible();
  expect(await sent(page)).toBeUndefined();
});

test("FR-BRAIN-05_a_chat_told_not_to_ask_can_be_told_to_ask_again", async ({ page }) => {
  await ask(page);
  await dialog(page).getByRole("checkbox").check();
  await press(page, "ใช้ที่ปรับ");
  await expect(answers(page)).toHaveCount(1);

  await say(page);
  await expect(answers(page)).toHaveCount(2);
  expect(await sent(page)).toBe(REWRITTEN);

  await page.getByRole("button", { name: "ตัวเลือกเพิ่มเติม" }).click();
  await page.getByRole("button", { name: "กลับไปถามก่อน" }).click();
  await page.keyboard.press("Escape");
  await say(page);
  await expect(dialog(page)).toBeVisible();
});

test("FR-BRAIN-04_TC-BRAIN-027_an_answer_off_the_schema_sends_the_original_and_says_so", async ({ page }) => {
  await ask(page, "!off_schema");

  await expect(answers(page)).toHaveCount(1);
  await expect(dialog(page)).toHaveCount(0);
  expect(await sent(page)).toBe("ทำต่อ");
  const panel = page.getByRole("complementary", { name: "ภาพรวม" });
  await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
  await panel.getByRole("button", { name: "รายละเอียด" }).click();
  await panel.getByText("ร่องรอยของข้อความนี้").click();
  await expect(panel.getByRole("region", { name: "Mini Brain" })).toContainText(SKIPPED);
});
