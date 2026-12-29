import { expect, test, type Page } from "@playwright/test";
import { EMPTY_LOOP_PROMPT } from "../src/ui/chat/logic/composer";
import { STREAM_DROPPED_NOTICE } from "../src/ui/chat/logic/message-stats";

const rail = (page: Page) => page.getByRole("navigation", { name: "เมนูหลัก" });
const input = (page: Page) => page.getByRole("textbox", { name: "ข้อความ" });
const panel = (page: Page) => page.getByRole("complementary", { name: "ภาพรวม", exact: true });
const bubbles = (page: Page) => page.locator(".thread .bub");

async function pickMode(page: Page, label: string) {
  await page.getByRole("button", { name: /^วิธีทำงาน ตอนนี้/ }).click();
  await page.getByRole("menuitemradio", { name: new RegExp(label) }).click();
}

async function openConversation(page: Page) {
  await rail(page).getByRole("region", { name: "ปักหมุด" }).getByText("ย้าย billing service ไป Rust").click();
  await expect(page.getByLabel("ข้อความในแชต")).toBeVisible();
}

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { name: /วันนี้อยากให้ช่วยอะไร/ })).toBeVisible();
});

test("FR-UI-06_chat_empty_state_has_three_starters_that_fill_the_input", async ({ page }) => {
  await expect(page.getByRole("button", { name: /ถามอะไรก็ได้/ })).toBeVisible();
  await expect(page.locator(".hstart button")).toHaveCount(3);

  await page.getByRole("button", { name: /แก้บั๊กจากข้อความ error/ }).click();

  await expect(input(page)).toHaveValue(/ระบบขึ้น error/);
  await expect(input(page)).toBeFocused();
  await expect(page.getByRole("button", { name: /^วิธีทำงาน ตอนนี้ วางแผนก่อนทำ/ })).toBeVisible();
});

test("FR-UI-06_TC-UI-006_stats_line_shows_model_tokens_speed_ttft_and_cost", async ({ page }) => {
  await openConversation(page);

  const stats = page.getByLabel("สถิติข้อความ").first();

  await expect(stats).toHaveText(
    "Claude Sonnet 5 · 2,140 โทเค็น · 114 โทเค็น/วินาที · รอคำแรก (TTFT) 0.41 วิ · ≈ ฿1.10",
  );
});

test("FR-UI-09_TC-UI-009_the_overview_foot_follows_the_draft_and_the_model", async ({ page }) => {
  await expect(page.locator(".chat")).not.toContainText("บริบท"); // CR-18: not under the composer
  await page.keyboard.press("ControlOrMeta+Alt+o");
  await expect(panel(page)).toContainText("บริบท 0% · ฿0.00");
  await expect(panel(page)).not.toContainText("ส่งรอบนี้");

  await input(page).fill("a".repeat(400));

  await expect(panel(page)).toContainText("ส่งรอบนี้ ≈ ฿0.01 · ร่างนี้ ≈ 100 โทเค็น");

  await input(page).fill("a".repeat(40_000));

  await expect(panel(page)).toContainText("บริบท 5%");
  await expect(panel(page)).toContainText("ร่างนี้ ≈ 10000 โทเค็น");

  await page.getByRole("button", { name: /^โมเดล ตอนนี้/ }).click();
  await page.getByRole("menuitemradio", { name: "Qwen (ในเครื่อง)" }).click();

  await expect(panel(page)).toContainText("ส่งรอบนี้ ≈ ฿0.00");

  await openConversation(page);
  await input(page).fill("a".repeat(400));
  // The earlier 24.1k tokens are sent again, so they are part of the price.
  await expect(panel(page)).toContainText("ส่งรอบนี้ ≈ ฿2.61 · ร่างนี้ ≈ 100 โทเค็น");
});

test("FR-UI-12_TC-UI-012_mode_switches_per_turn_and_loop_shows_the_stop_note", async ({ page }) => {
  await expect(page.getByTestId("loop-stop-note")).toBeHidden();

  await pickMode(page, "ทำซ้ำจนเสร็จ");

  await expect(page.getByTestId("loop-stop-note")).toContainText("วนจนกว่า เทสต์ผ่านทั้งหมด · สูงสุด 6 รอบ · งบ ฿40");
  await page.getByLabel("เงื่อนไขหยุด").selectOption("ไม่มีของใหม่");
  await expect(page.getByTestId("loop-stop-note")).toContainText("วนจนกว่า ไม่มีของใหม่");

  await pickMode(page, "วางแผนก่อนทำ");
  await expect(page.getByTestId("loop-stop-note")).toBeHidden();
  await expect(page.getByText("ขออนุญาตก่อนเขียนไฟล์หรือรันคำสั่ง")).toBeVisible();
  await input(page).fill("ตรวจโค้ดให้หน่อย");
  await page.getByRole("button", { name: "ส่ง", exact: true }).click();
  await expect(page.getByText("รับงานแล้ว จะอ่านไฟล์ก่อน")).toBeVisible();

  await pickMode(page, "ถามตอบ");
  await input(page).fill("ถามต่อ");
  await page.getByRole("button", { name: "ส่ง", exact: true }).click();
  await expect(page.getByText("นี่คือคำตอบตัวอย่างของต้นแบบ")).toBeVisible();
});

test("FR-UI-12_TC-UI-055_loop_with_empty_input_refuses_with_the_message_and_focuses_input", async ({ page }) => {
  await pickMode(page, "ทำซ้ำจนเสร็จ");
  await page.getByRole("button", { name: "ส่ง", exact: true }).click();

  await expect(page.getByRole("alert")).toHaveText(EMPTY_LOOP_PROMPT);
  await expect(input(page)).toBeFocused();
  await expect(bubbles(page)).toHaveCount(0);
  await expect(page.getByTestId("loop-stop-note")).toBeVisible();
});

test("FR-UI-06_TC-UI-048_dropped_stream_keeps_partial_stats_and_shows_the_notice", async ({ page }) => {
  await openConversation(page);

  const dropped = page.locator(".msg", { hasText: "GPT-5.2 · 14:05" });

  await expect(dropped.getByLabel("สถิติข้อความ")).toContainText("GPT-5.2");
  await expect(dropped.getByLabel("สถิติข้อความ")).toContainText("บางส่วน");
  await expect(dropped.getByRole("note")).toContainText(STREAM_DROPPED_NOTICE);

  await dropped.getByRole("button", { name: "ลองต่อ" }).click();

  await expect(dropped.getByRole("note")).toHaveCount(0);
  await expect(dropped.getByLabel("สถิติข้อความ")).not.toContainText("บางส่วน");
});
