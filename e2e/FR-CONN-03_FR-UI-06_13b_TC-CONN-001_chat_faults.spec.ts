import { expect, test, type Page } from "@playwright/test";
import { DATA_IMPORTED } from "../src/core/data/export/archive";
import { NOT_AVAILABLE } from "../src/ui/chat/logic/composer";
import { addOllama, calls, fakeCore, input, rail, send, thread } from "./fake-app";

const stop = (page: Page) => page.getByRole("button", { name: "หยุด", exact: true });
const newChat = (page: Page) => rail(page).getByRole("button", { name: "แชตใหม่" }).click();

async function ask(page: Page, text: string) {
  await newChat(page);
  await input(page).fill(text);
  await send(page).click();
}

test("FR-MDL-06_13b_a_missing_model_is_not_replaced_and_nothing_is_sent", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);
  await ask(page, "จำโมเดลไว้");
  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");
  await page.evaluate(() => localStorage.setItem("fake.down", '["conn-1"]'));
  await page.reload();
  await rail(page).getByRole("button", { name: "จำโมเดลไว้" }).click();

  await input(page).fill("อีกข้อ");
  await send(page).click();

  await expect(page.getByRole("alert")).toContainText("โมเดลที่เลือกไว้ (llama3 · Ollama) ใช้ไม่ได้ตอนนี้");
  await expect(page.getByRole("button", { name: /^โมเดล ตอนนี้/ })).toContainText("ยังไม่มีโมเดล");
  await expect(rail(page).getByRole("button", { name: "การเชื่อมต่อ: Ollama · เชื่อมต่อไม่ได้" })).toBeVisible();
  expect(await calls(page)).not.toContain("turn_begin");
});

test("FR-UI-06_13b_line_breaks_of_a_code_block_are_kept", async ({ page }) => {
  await fakeCore(page, { pieces: ["```ts\nconst a = 1;\n  const b = 2;\n```"] });
  await addOllama(page);

  await ask(page, "บรรทัดหนึ่ง\nบรรทัดสอง");

  const bubbles = thread(page).locator(".bub");
  await expect(bubbles.nth(1)).toContainText("const b");
  expect(await bubbles.nth(0).innerText()).toContain("บรรทัดหนึ่ง\nบรรทัดสอง");
  expect(await bubbles.nth(1).innerText()).toContain("const a = 1;\n  const b = 2;");
});

test("FR-UI-06_13b_a_double_press_on_send_does_not_stop_the_answer", async ({ page }) => {
  await fakeCore(page, { isHeld: true });
  await addOllama(page);
  await newChat(page);
  await input(page).fill("เล่ายาว ๆ");

  await send(page).dblclick();

  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");
  await expect(stop(page)).toBeVisible();
  expect(await calls(page)).not.toContain("provider_cancel");
});

test("FR-EXEC-08_13b_ctrl_period_stops_everything_and_is_audited", async ({ page }) => {
  await fakeCore(page, { isHeld: true });
  await addOllama(page);
  await ask(page, "เล่ายาว ๆ");
  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");

  await page.keyboard.press("Control+.");

  await expect(thread(page)).toContainText("หยุดตามที่คุณสั่ง");
  expect(await calls(page)).toContain("emergency_stop");
});

test("FR-DATA-02_13b_an_import_waits_for_the_running_answer_to_be_stored", async ({ page }) => {
  await fakeCore(page, { isHeld: true });
  await addOllama(page);
  await ask(page, "ค้างไว้");
  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");
  await rail(page).getByRole("button", { name: "ตั้งค่า" }).click();

  await page.getByRole("button", { name: "นำเข้าเพิ่มจากไฟล์" }).click();

  await expect.poll(() => calls(page)).toContain("data_import_archive");
  const made = await calls(page);
  expect(made.lastIndexOf("message_save")).toBeLessThan(made.indexOf("data_import_archive"));
  expect(made.indexOf("provider_cancel")).toBeGreaterThan(-1);
});

test("FR-DATA-02_13b_the_open_chat_is_read_again_after_an_import", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);
  await ask(page, "ยังอยู่ไหม");
  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");

  await page.evaluate((name) => window.dispatchEvent(new Event(name)), DATA_IMPORTED);

  await expect.poll(async () => (await calls(page)).filter((c) => c === "conversation_list").length).toBeGreaterThan(2);
  await expect(page.getByText("กำลังอ่านข้อความ")).toBeHidden();
  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");
});

test("FR-UI-06_16e_the_app_offers_the_starters_of_both_ways_of_working", async ({ page }) => {
  await fakeCore(page);

  await expect(page.locator(".hstart button")).toHaveCount(3);
  await expect(page.locator(".hstart")).toContainText("ถามอะไรก็ได้");
  await page.getByRole("button", { name: /แก้บั๊กจากข้อความ error/ }).click();
  await expect(page.getByRole("button", { name: /^วิธีทำงาน ตอนนี้ วางแผนก่อนทำ/ })).toBeVisible();
});

test("FR-CTX-15_13b_a_list_that_is_loading_or_failed_does_not_look_empty", async ({ page }) => {
  await fakeCore(page, { fail: { conversation_list: "db_failed" } });
  await expect(rail(page).getByRole("alert")).toContainText("อ่านรายการแชตไม่ได้");
  await expect(rail(page)).not.toContainText("ยังไม่มีแชต");

  await page.evaluate(() => delete (window as any).__config.fail.conversation_list);
  await rail(page).getByRole("button", { name: "ลองอีกครั้ง" }).click();

  await expect(rail(page)).toContainText("ยังไม่มีแชต");
});

test("FR-UI-12_13b_a_permission_choice_that_is_not_built_says_so_and_sends_nothing", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);
  await newChat(page);
  await input(page).fill("ทำเลย");

  await page.getByRole("button", { name: /^สิทธิ์ ตอนนี้/ }).click();
  await page.getByRole("menuitemradio", { name: /ทำเองในโฟลเดอร์ที่อนุญาต/ }).click();
  await send(page).click();

  await expect(page.getByRole("alert")).toHaveText(NOT_AVAILABLE);
  expect(await calls(page)).not.toContain("turn_begin");
});

test("NFR-USE_13b_the_message_box_keeps_the_focus_after_the_first_send", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);
  await newChat(page);
  await input(page).fill("ข้อแรก");

  await input(page).press("Control+Enter");

  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");
  await expect(input(page)).toBeFocused();
});

test("NFR-USE_13b_a_dialog_keeps_the_focus_inside_and_gives_it_back", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);
  const opener = page.getByRole("button", { name: "ตั้งค่าการเชื่อมต่อเอง" });
  await opener.click();
  const dialog = page.getByRole("dialog");

  for (let i = 0; i < 9; i++) {
    await page.keyboard.press("Tab");
    await expect(dialog.locator(":focus")).toHaveCount(1);
  }
  await page.keyboard.press("Shift+Tab");
  await expect(dialog.locator(":focus")).toHaveCount(1);
  await page.keyboard.press("Escape");

  await expect(opener).toBeFocused();
});

test("FR-CONN-01_13b_cancel_while_testing_keeps_nothing", async ({ page }) => {
  await fakeCore(page, { isListHeld: true });
  await rail(page)
    .getByRole("button", { name: /^การเชื่อมต่อ:/ })
    .click();
  await page.getByRole("button", { name: "เริ่มตั้งค่า" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "ทดสอบและบันทึก" }).click();
  await expect(dialog.getByRole("status")).toContainText("กำลังทดสอบ");

  await dialog.getByRole("button", { name: "ยกเลิก" }).click();

  await expect.poll(() => calls(page)).toContain("connection_remove");
  expect(await calls(page)).not.toContain("connection_confirm");
  await expect(page.getByText("ยังไม่มีการเชื่อมต่อ", { exact: true })).toBeVisible();
});
