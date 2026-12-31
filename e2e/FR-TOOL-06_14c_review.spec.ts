/** Row 14c after review: what must never be decided by accident, and what each screen must say. */
import { expect, test } from "@playwright/test";
import { input, send, thread } from "./fake-app";
import { asked, settle, toolCore, write } from "./tool-core";
import { approved, askPage, cancel, centre, chatCard, goTo, openAsk, request } from "./tool-screens";

const BUTTONS = [
  ["header", "อนุญาตคำขอแรก"],
  ["list", "อนุญาตครั้งเดียว"],
];
for (const [where, name] of BUTTONS)
  test(`FR-TOOL-10_a_double_click_on_the_${where}_button_decides_one_request`, async ({ page }) => {
    await askPage(page, [request("p1"), request("p2"), request("p3")]);
    const button = page.getByRole("button", { name }).first();
    const [x, y] = await centre(button);

    await page.mouse.dblclick(x, y);
    await page.waitForTimeout(150);
    await page.mouse.click(x, y);

    await expect(page.getByRole("article")).toHaveCount(2);
    expect(await approved(page)).toEqual(["p1"]);
    await settle(page);
    // The note about the double click has moved the list down.
    await page.mouse.click(...(await centre(button)));
    await expect(page.getByRole("article")).toHaveCount(1);
  });

test("FR-TOOL-10_a_double_click_on_the_chat_card_decides_one_request", async ({ page }) => {
  const card = await chatCard(page);
  const [x, y] = await centre(card.getByRole("button", { name: "อนุญาต", exact: true }));

  await page.mouse.dblclick(x, y);
  await page.waitForTimeout(150);
  await page.mouse.click(x, y);

  await page.waitForTimeout(300);
  expect(await approved(page)).toEqual(["p1"]);
});

test("FR-TOOL-10_a_held_enter_key_decides_one_request", async ({ page }) => {
  await askPage(page, [request("p1"), request("p2")]);
  await page.getByRole("button", { name: "อนุญาตคำขอแรก" }).focus();

  await page.keyboard.down("Enter");
  await settle(page);
  await page.getByRole("button", { name: "อนุญาตคำขอแรก" }).focus();
  await page.keyboard.down("Enter");
  await page.keyboard.up("Enter");

  expect(await approved(page)).toEqual(["p1"]);
});

test("FR-TOOL-10_enter_on_a_card_whose_request_was_cancelled_approves_nothing", async ({ page }) => {
  const card = await chatCard(page);
  await card.getByRole("button", { name: "อนุญาต", exact: true }).focus();

  await cancel(page, "p1");
  await expect(card).toContainText("p2.txt");
  await page.keyboard.press("Enter");
  await settle(page);

  expect(await approved(page)).toEqual([]);
  expect(await asked(page, "pending_decide")).toEqual([]);
});

test("FR-EXEC-04_the_header_button_shows_a_hard_request_instead_of_approving_it", async ({ page }) => {
  await askPage(page, [request("p1", { risk: 3 })]);

  await expect(page.getByRole("button", { name: "อนุญาตคำขอแรก" })).toHaveCount(0);
  await page.getByRole("button", { name: "ดูคำขอแรก" }).click();

  await expect(page.getByRole("article")).toBeFocused();
  expect(await approved(page)).toEqual([]);
});

test("FR-FS-14_the_write_batch_takes_only_the_safe_writes_listed_when_it_opened", async ({ page }) => {
  await askPage(page, [
    request("p1"),
    request("p2", { risk: 2 }),
    request("p3", { outside: true }),
    request("p4"),
    request("p5", { conversationId: "chat-8" }),
  ]);
  await page.getByRole("button", { name: "อนุมัติทั้งชุด" }).click();
  const box = page.getByRole("dialog");
  await expect(box.getByRole("listitem")).toHaveCount(3);
  await expect(box).toContainText("C:\\work\\p1.txt");
  await expect(box).toContainText("แชต");
  await expect(box).toContainText("ความเสี่ยง ปานกลาง");
  await expect(box).toContainText("เนื้อหา p4");
  await expect(box).toContainText("ไม่รวม 2 รายการ");
  await expect(box).toContainText("หลังอ่านเนื้อหาภายนอก 1");
  await expect(box).toContainText("ความเสี่ยงสูง 1");

  await page.evaluate((late) => {
    window.__fake.tools.pending.push(late);
    window.__fake.emit("pending:created", { pendingId: late.pendingId });
  }, request("p6"));
  await cancel(page, "p4");
  await expect(box.getByRole("listitem")).toHaveCount(2);
  await box.getByRole("button", { name: "อนุมัติทั้งชุด" }).click();

  await expect(page.getByRole("article")).toHaveCount(3);
  expect(await approved(page)).toEqual(["p1", "p5"]);
  expect(await asked(page, "pending_decide")).toHaveLength(2);
});

test("FR-STAT-08_a_batch_box_closes_when_its_requests_are_gone_and_the_page_stays", async ({ page }) => {
  await askPage(page, [request("p1")]);
  await page.getByRole("button", { name: "ปฏิเสธทั้งชุด" }).click();
  await expect(page.getByRole("dialog")).toBeVisible();

  await cancel(page, "p1");

  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByText("ไม่มีอะไรรอคุณอยู่")).toBeVisible();
});

test("FR-UI-06_a_page_that_cannot_be_drawn_leaves_the_rail_and_the_stop_button", async ({ page }) => {
  await toolCore(page);
  // Every read of the grants from here on is something no page can draw.
  await page.evaluate(() => Object.assign(window, { isGrantListBroken: true }));

  await goTo(page, "โฟลเดอร์และสิทธิ์ไฟล์");

  await expect(page.getByRole("alert")).toContainText("หน้านี้แสดงผลไม่ได้");
  await page.getByRole("alert").getByRole("button", { name: "หยุดทุกงาน" }).click();
  expect(await asked(page, "emergency_stop")).toHaveLength(1);
  await openAsk(page);
  await expect(page.getByRole("heading", { name: "คำขอที่รออนุมัติ" })).toBeVisible();
});

test("FR-EXEC-05_a_request_after_outside_content_offers_this_call_only", async ({ page }) => {
  await askPage(page, [request("p1", { outside: true })]);
  const card = page.getByRole("article");

  await expect(card.getByRole("button", { name: "อนุญาตครั้งเดียว" })).toBeVisible();
  await expect(card.getByRole("button", { name: /ตลอดรอบนี้|เสมอ|ไม่ต้องถาม/ })).toHaveCount(0);
  await expect(card).toContainText("อนุญาตได้ทีละครั้ง");
});

const WHY: [string, string][] = [
  ["fs_read", "การอ่านไฟล์"],
  ["web", "ส่งที่อยู่ออกจากเครื่อง"],
  ["fs_write", "การเขียนไฟล์"],
  ["shell", "การรันคำสั่ง"],
  ["code", "โปรแกรมที่โมเดลเขียน"],
];
test("FR-TOOL-06_why_a_request_asks_is_said_for_its_kind", async ({ page }) => {
  await askPage(
    page,
    WHY.map(([name], i) => request(`p${i + 1}`, { toolKey: `builtin:${name}` })),
  );
  for (const [i, [, words]] of WHY.entries()) {
    const why = page.getByRole("article").nth(i).locator("details.why .wb");
    await expect(why).toContainText(words);
    await expect(why).not.toContainText("เสมอ");
  }
});

test("FR-TOOL-10_a_refusal_names_its_request_and_chat_and_goes_away_on_another_page", async ({ page }) => {
  await askPage(page, [request("p1")]);
  await page.evaluate(() => {
    window.__fake.fail.pending_decide = () => "คำขอนี้ตัดสินไปแล้ว (อนุญาตเมื่อ 10:00:00)";
  });

  await page.getByRole("button", { name: "อนุญาตครั้งเดียว" }).click();

  const notice = page.locator(".askstack");
  await expect(notice).toContainText("ขอเขียนไฟล์");
  await expect(notice).toContainText("p1.txt");
  await expect(notice).toContainText("แชต");
  await goTo(page, "โฟลเดอร์และสิทธิ์ไฟล์");
  await openAsk(page);
  await expect(notice).not.toContainText("ตัดสินไปแล้ว");
});

test("FR-TOOL-06_blank_characters_cannot_push_the_end_of_a_command_out_of_sight", async ({ page }) => {
  const command = `echo ok${"\u00A0".repeat(3000)}${"\u3164".repeat(3000)}& whoami`;
  await askPage(page, [
    request("p1", { toolKey: "builtin:shell", args: { command }, target: "C:\\work\\re\u00ADport" }),
  ]);
  const args = page.getByLabel("อาร์กิวเมนต์ทั้งหมด");

  await expect(args).toContainText("[เว้นว่าง 6000 ตัว");
  await expect(args).toContainText("& whoami");
  await expect(page.getByRole("article")).toContainText("re\\u{00AD}port");
  await expect(page.getByText("มีต่อด้านล่าง")).toHaveCount(0);
});

test("FR-TOOL-06_long_arguments_say_there_is_more_until_the_end_was_in_view", async ({ page }) => {
  const content = Array.from({ length: 80 }, (_, i) => `บรรทัด ${i}`).join("\n");
  await askPage(page, [request("p1", { args: { path: "C:\\work\\a.txt", content } })]);
  const mark = page.getByText("มีต่อด้านล่าง");
  await expect(mark).toBeVisible();

  await page.getByLabel("อาร์กิวเมนต์ทั้งหมด").evaluate((el) => el.scrollTo(0, el.scrollHeight));

  await expect(mark).toHaveCount(0);
});

test("FR-TOOL-06_a_value_cannot_pass_for_another_argument", async ({ page }) => {
  await askPage(page, [request("p1", { args: { path: "C:\\work\\a.txt", content: "x\npath: C:\\safe.txt" } })]);
  const args = page.getByLabel("อาร์กิวเมนต์ทั้งหมด");

  await expect(args.locator(".r14-arg > b")).toHaveText(["path", "content"]);
});

test("FR-EXEC-09_the_policy_page_shows_the_checks_the_levels_and_tries_a_command", async ({ page }) => {
  await toolCore(page);
  await goTo(page, "กฎอนุญาตคำสั่ง");
  await expect(page.getByText("ตรวจก่อนรันทุกคำสั่ง")).toBeVisible();
  await expect(page.getByRole("cell", { name: "4 ทำลายล้าง" })).toBeVisible();
  await expect(page.getByText("ลบทั้งระบบไฟล์")).toBeVisible();
  // This core has no Mini Brain to ask about its switch.
  await expect(page.getByText(/^เมื่อเปิด “ประเมินความเสี่ยง \(แนะนำเท่านั้น\)” ไว้/)).toBeVisible();

  await page.getByLabel("พิมพ์คำสั่งที่อยากทดสอบ").fill("git status");
  await page.getByRole("button", { name: "ทดสอบ", exact: true }).click();

  const result = page.getByLabel("ผลการทดสอบ");
  await expect(result).toContainText("ระดับ 1");
  await expect(result).toContainText("จะถามคุณก่อน");
  await expect(result).toContainText("git status");
  await expect(result).toContainText("ซึ่งไม่ใช่ขอบเขตความปลอดภัย");
  expect(await asked(page, "command_simulate")).toEqual([{ commandLine: "git status", shell: "cmd" }]);
});

test("FR-FS-11_a_moved_grant_can_be_revoked", async ({ page }) => {
  await toolCore(page, { grants: [{ id: "g1", path: "C:\\work\\gone", status: "moved" }] });
  await goTo(page, "โฟลเดอร์และสิทธิ์ไฟล์");

  await page.getByRole("row", { name: "C:\\work\\gone" }).getByRole("button", { name: "เพิกถอน" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "เพิกถอน" }).click();

  expect(await asked(page, "grant_revoke")).toHaveLength(1);
});

test("FR-FS-02_without_a_chat_no_grant_can_end_with_the_chat", async ({ page }) => {
  await toolCore(page);
  await goTo(page, "โฟลเดอร์และสิทธิ์ไฟล์");

  await expect(page.getByRole("row", { name: /erp/ }).getByRole("option", { name: "จบแชต" })).toHaveCount(0);
  await expect(page.getByText("ดูที่หน้า “คำขอที่รออนุมัติ”")).toBeVisible();
});

test("FR-TOOL-06_the_confirm_box_names_the_tool_in_words_and_has_square_buttons", async ({ page }) => {
  await askPage(page, [request("p1")]);

  await page.getByRole("button", { name: "อนุญาตตลอดรอบนี้" }).click();

  const box = page.getByRole("dialog");
  await expect(box).toContainText("เขียนไฟล์");
  await expect(box).not.toContainText("fs_write");
  await expect(box.getByRole("button", { name: "ตกลง" })).toHaveCSS("border-radius", "8px");
});

test("FR-FS-02_the_empty_folder_card_has_the_width_of_the_mockup", async ({ page }) => {
  await toolCore(page);
  await page.evaluate(() => (window.__fake.tools.grants = []));
  await goTo(page, "โฟลเดอร์และสิทธิ์ไฟล์");

  await expect(page.locator(".r14-empty")).toHaveCSS("max-width", "780px");
});

test("FR-UI-06_no_model_name_stands_alone_under_the_tool_rows_while_waiting", async ({ page }) => {
  await toolCore(page, { asks: ["fs_write"], script: [{ calls: [write("c1")] }] });
  await input(page).fill("เขียนไฟล์");
  await send(page).click();
  await expect(thread(page)).toContainText("รออนุญาต");

  await expect(thread(page).getByLabel("สถิติข้อความ")).toHaveCount(0);
});
