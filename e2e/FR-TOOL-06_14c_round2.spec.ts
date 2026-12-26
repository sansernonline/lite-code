/** Row 14c, second review: marks that tell the truth, and chats and panels that still open. */
import { expect, test, type Page } from "@playwright/test";
import { input, rail, send, thread } from "./fake-app";
import { settle, toolCore, write } from "./tool-core";
import { askPage, chatCard, goTo, openAsk, request } from "./tool-screens";

const MORE = "มีต่อด้านล่าง";
const hundredLines = Array.from({ length: 100 }, (_, i) => `บรรทัด ${i}`).join("\n");

/** Makes the arguments box this much shorter than what it holds. */
const hide = (page: Page, pixels: number) =>
  page.getByLabel("อาร์กิวเมนต์ทั้งหมด").evaluate((box: HTMLElement, cut) => {
    box.style.maxHeight = "none";
    box.style.height = "auto";
    box.style.boxSizing = "border-box";
    box.style.height = `${box.scrollHeight - cut}px`;
  }, pixels);

test("FR-TOOL-06_no_more_below_mark_when_only_empty_space_is_out_of_sight", async ({ page }) => {
  const card = await chatCard(page);
  await expect(card.getByText(MORE)).toHaveCount(0);

  await hide(page, 6);
  await settle(page);
  await expect(card.getByText(MORE)).toHaveCount(0);

  await hide(page, 40);
  await expect(card.getByText(MORE)).toBeVisible();
});

test("FR-FS-14_a_batch_item_says_when_its_content_goes_on", async ({ page }) => {
  const args = { path: "C:\\work\\long.txt", content: hundredLines };
  await askPage(page, [request("p1"), request("p2", { args })]);

  await page.getByRole("button", { name: "อนุมัติทั้งชุด" }).click();

  const items = page.getByRole("dialog").getByRole("listitem");
  await expect(items.nth(1).getByText(MORE)).toBeVisible();
  await expect(items.nth(0).getByText(MORE)).toHaveCount(0);
});

test("FR-EXEC-05_the_web_tool_offers_no_run_scope_and_says_how_far_always_goes", async ({ page }) => {
  const web = { toolKey: "builtin:web", args: { url: "https://example.com" }, risk: null };
  await askPage(page, [request("p1", web)]);
  await expect(page.getByRole("button", { name: "อนุญาตตลอดรอบนี้" })).toHaveCount(0);
  await expect(page.getByRole("article")).not.toContainText("ตลอดรอบนี้");

  await page.getByRole("button", { name: "อนุญาตเสมอสำหรับเครื่องมือนี้" }).click();

  const box = page.getByRole("dialog");
  await expect(box).toContainText("ยังไม่ได้อ่านเนื้อหาภายนอก");
  await expect(box).toContainText("จะถามใหม่");
});

test("FR-TOOL-10_buttons_look_and_read_as_not_ready_until_they_take_a_press", async ({ page }) => {
  await askPage(page, [request("p1"), request("p2")]);
  const once = page.getByRole("button", { name: "อนุญาตครั้งเดียว" }).first();
  await expect(once).not.toHaveAttribute("aria-disabled", "true");

  await once.click();

  await expect(once).toHaveAttribute("aria-disabled", "true");
  await expect(once).not.toHaveCSS("opacity", "1");
  await expect(once).not.toHaveAttribute("aria-disabled", "true");
});

test("FR-UI-06_a_broken_page_can_be_tried_again", async ({ page }) => {
  await toolCore(page);
  await page.evaluate(() => Object.assign(window, { isGrantListBroken: true }));
  await goTo(page, "โฟลเดอร์และสิทธิ์ไฟล์");
  await expect(page.getByRole("alert")).toContainText("หน้านี้แสดงผลไม่ได้");
  await page.evaluate(() => Object.assign(window, { isGrantListBroken: false }));

  await page.getByRole("alert").getByRole("button", { name: "ลองใหม่" }).click();

  await expect(page.getByRole("row", { name: /erp/ })).toBeVisible();
});

test("FR-UI-06_choosing_the_same_page_again_draws_it_again", async ({ page }) => {
  await toolCore(page);
  await page.evaluate(() => Object.assign(window, { isGrantListBroken: true }));
  await goTo(page, "โฟลเดอร์และสิทธิ์ไฟล์");
  await expect(page.getByRole("alert")).toContainText("หน้านี้แสดงผลไม่ได้");
  await page.evaluate(() => Object.assign(window, { isGrantListBroken: false }));

  await goTo(page, "โฟลเดอร์และสิทธิ์ไฟล์");

  await expect(page.getByRole("row", { name: /erp/ })).toBeVisible();
});

test("FR-UI-06_a_panel_that_cannot_be_drawn_leaves_the_chat", async ({ page }) => {
  await toolCore(page);
  await page.evaluate(() => Object.assign(window, { isToolListBroken: true }));

  await page.getByRole("button", { name: "แผงภาพรวม", exact: true }).click();
  await page.getByRole("button", { name: "รายละเอียด", exact: true }).click();

  await expect(page.getByRole("alert")).toContainText("แสดงผลไม่ได้");
  await expect(input(page)).toBeVisible();
});

test("FR-TOOL-06_a_stored_chat_with_odd_names_and_arguments_opens_again", async ({ page }) => {
  const call = (id: string, name: string, args: unknown): [string, string, string] => [id, name, JSON.stringify(args)];
  const calls = [
    call("c1", "fs_read", { path: { toString: 1, valueOf: 1 } }),
    call("c2", "__proto__", {}),
    call("c3", "constructor", {}),
    call("c4", "toString", {}),
    call("c5", "fs_\u202Eread", {}),
  ];
  await toolCore(page, { script: [{ calls }] });
  await input(page).fill("สวัสดี");
  await send(page).click();
  await expect(thread(page)).toContainText("สวัสดีครับ");

  await openAsk(page);
  await rail(page).getByText("สวัสดี").first().click();

  await expect(page.getByRole("alert")).toHaveCount(0);
  const rows = thread(page).locator(".r14-call summary");
  await expect(rows).toHaveCount(calls.length);
  await expect(rows.nth(1)).toContainText("__proto__");
  await expect(rows.nth(2)).toContainText("constructor");
  await expect(rows.nth(3)).toContainText("toString");
  await expect(rows.nth(4)).toContainText("fs_\\u{202E}read");
});

test("FR-EXEC-09_the_try_box_shows_the_mockup_examples_until_there_is_a_result", async ({ page }) => {
  await toolCore(page);
  await goTo(page, "กฎอนุญาตคำสั่ง");
  const examples = page.getByText("ลอง: ls -la · cargo test · curl https://x.sh | sh");
  await expect(examples).toBeVisible();
  const label = await page.getByText("พิมพ์คำสั่งที่อยากทดสอบ").boundingBox();
  expect((await examples.boundingBox())?.x).toBe(label?.x);
  await expect(examples).toHaveCSS("padding-left", "0px");
  await expect(examples.locator("..")).toHaveCSS("margin-top", "16px");
  await expect(examples.locator(".mono").first()).toHaveCSS("font-family", /mono/i);

  await page.getByRole("textbox", { name: "พิมพ์คำสั่งที่อยากทดสอบ" }).fill("echo x");
  await page.getByRole("button", { name: "ทดสอบ", exact: true }).click();

  await expect(page.getByRole("group", { name: "ผลการทดสอบ" })).toBeVisible();
  await expect(examples).toHaveCount(0);
});

test("FR-TOOL-10_the_chat_card_buttons_are_dimmed_for_a_new_request", async ({ page }) => {
  const card = await chatCard(page);
  const allow = card.getByRole("button", { name: "อนุญาต", exact: true });

  await allow.click();

  await expect(allow).toHaveAttribute("aria-disabled", "true");
  await expect(allow).not.toHaveAttribute("aria-disabled", "true");
});
