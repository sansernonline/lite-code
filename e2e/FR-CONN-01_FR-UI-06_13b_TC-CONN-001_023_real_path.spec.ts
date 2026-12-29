import { expect, test } from "@playwright/test";
import { NOT_AVAILABLE } from "../src/ui/chat/logic/composer";
import { addOllama, calls, fakeCore, input, rail, send, thread } from "./fake-app";

test("FR-CONN-01_TC-CONN-001_13b_add_chat_reopen_and_the_chat_is_still_there", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);
  expect((await calls(page)).filter((c) => c === "connection_add")).toHaveLength(1);

  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await input(page).fill("ทักทายหน่อย");
  await send(page).click();
  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");
  await expect(thread(page)).toContainText("฿0.00");
  await expect(input(page)).toHaveValue("");

  await page.reload();
  await rail(page).getByRole("button", { name: "ทักทายหน่อย" }).click();

  await expect(thread(page)).toContainText("ทักทายหน่อย");
  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");
  await expect(rail(page).getByRole("button", { name: /^การเชื่อมต่อ: Ollama/ })).toBeVisible();
});

test("FR-UI-06_13b_the_app_shows_no_made_up_chat_project_or_model", async ({ page }) => {
  await fakeCore(page);

  await expect(rail(page)).toContainText("ยังไม่มีแชต");
  await expect(rail(page).getByRole("button", { name: /รออนุมัติ/ })).toContainText("0");
  for (const sample of ["billing", "งานย้ายระบบ", "Server ออฟฟิศ", "Claude", "GPT"])
    await expect(page.locator("body")).not.toContainText(sample);
  await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
  const panel = page.getByRole("complementary", { name: "ภาพรวม", exact: true });
  await expect(panel).not.toContainText("2 งาน");
  await expect(panel).not.toContainText("แผนการแก้");

  await rail(page)
    .getByRole("button", { name: /รออนุมัติ/ })
    .click();
  await expect(page.locator("main")).not.toContainText("billing");
});

test("FR-CONN-01_13b_with_no_connection_the_chat_says_so_and_keeps_what_was_typed", async ({ page }) => {
  await fakeCore(page);
  await input(page).fill("ข้อความที่ยังไม่ได้ส่ง");
  await send(page).click();
  await expect(page.getByRole("alert")).toHaveText(
    "ยังไม่มีโมเดลที่ใช้ได้ — เชื่อมต่อผู้ให้บริการก่อนที่หน้า “การเชื่อมต่อ (API key)” หรือติดตั้งโมเดลในเครื่อง",
  );

  await page.getByRole("button", { name: "เพิ่มการเชื่อมต่อ" }).click();
  await expect(page.getByText("ยังไม่มีการเชื่อมต่อ", { exact: true })).toBeVisible();
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();

  await expect(input(page)).toHaveValue("ข้อความที่ยังไม่ได้ส่ง");
  expect(await calls(page)).not.toContain("turn_begin");
});

test("FR-CONN-01_TC-CONN-023_13b_a_wrong_key_is_explained_and_the_key_field_is_cleared", async ({ page }) => {
  await fakeCore(page, { status: 401 });
  await rail(page)
    .getByRole("button", { name: /^การเชื่อมต่อ:/ })
    .click();
  await page.getByRole("button", { name: "เริ่มตั้งค่า" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("ค่าสำเร็จรูป").selectOption("openai");
  const key = dialog.getByLabel("กุญแจ (API key)");
  await expect(key).toHaveAttribute("type", "password");
  await key.fill("test-key-abcdefgh9876");

  await dialog.getByRole("button", { name: "ทดสอบและบันทึก" }).click();

  await expect(dialog.getByRole("alert")).toContainText("ตรวจว่าคัดลอกกุญแจครบ");
  await expect(key).toHaveValue("");
});

test("FR-CONN-01_13b_removing_asks_first", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);

  await page.getByRole("button", { name: "จัดการ Ollama" }).click();
  await page.getByRole("button", { name: "เอาออก Ollama" }).click();
  const dialog = page.getByRole("dialog", { name: "เอา Ollama ออก?" });
  await dialog.getByRole("button", { name: "ยกเลิก" }).click();
  expect(await calls(page)).not.toContain("connection_remove");

  await page.getByRole("button", { name: "เอาออก Ollama" }).click();
  await dialog.getByRole("button", { name: "เอาออก", exact: true }).click();
  await expect(page.getByText("ยังไม่มีการเชื่อมต่อ", { exact: true })).toBeVisible();
});

test("FR-UI-12_13b_agent_and_loop_modes_say_they_are_not_available_and_send_nothing", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await input(page).fill("ทำงานให้หน่อย");
  for (const mode of ["วางแผนก่อนทำ", "ทำซ้ำจนเสร็จ"]) {
    await page.getByRole("button", { name: /^วิธีทำงาน ตอนนี้/ }).click();
    await page.getByRole("menuitemradio", { name: new RegExp(mode) }).click();
    await send(page).click();
    await expect(page.getByRole("alert")).toHaveText(NOT_AVAILABLE);
  }
  expect(await calls(page)).not.toContain("turn_begin");
});

test("FR-UI-06_13b_the_stop_button_keeps_what_arrived", async ({ page }) => {
  await fakeCore(page, { isHeld: true });
  await addOllama(page);
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await input(page).fill("เล่ายาว ๆ");
  await input(page).press("Control+Enter");
  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");

  // A stop right after the send is taken for the second press of a double press.
  await page.waitForTimeout(500);
  await page.getByRole("button", { name: "หยุด", exact: true }).click();

  await expect(thread(page)).toContainText("หยุดตามที่คุณสั่ง");
  await expect(send(page)).toBeVisible();
});

test("FR-OBS-06_TC-OBS-006_13b_an_open_trace_view_reads_again_after_a_send_and_history_lists_it", async ({ page }) => {
  await fakeCore(page);
  await addOllama(page);
  await rail(page).getByRole("button", { name: "แชตใหม่" }).click();
  await input(page).fill("ข้อแรก");
  await send(page).click();
  await expect(thread(page)).toContainText("สวัสดีจากโมเดลจริง");
  const panel = page.getByRole("complementary", { name: "ภาพรวม", exact: true });
  await page.getByRole("banner").getByRole("button", { name: "แผงภาพรวม" }).click();
  await panel.getByRole("button", { name: "รายละเอียด" }).click();
  await panel.getByText("ร่องรอยของข้อความนี้").click();
  await expect(panel).toContainText("localhost:11434 · Ollama");

  await input(page).fill("ข้อสอง");
  await send(page).click();

  await expect(panel.getByRole("combobox", { name: "ข้อความ" }).locator("option")).toHaveCount(2);
  await page.keyboard.press("ControlOrMeta+k");
  await page.getByRole("dialog", { name: "หน้าทั้งหมด" }).getByRole("searchbox").fill("ประวัติงาน");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("region", { name: "รายการคำขอ" }).getByRole("row")).toHaveCount(3);
});
