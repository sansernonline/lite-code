import { expect, test, type Page } from "@playwright/test";

const inbox = (page: Page) => page.getByRole("button", { name: /^รออนุมัติ/ });
const cards = (page: Page) => page.locator("article.apv");
const waits = async (page: Page) =>
  (await page.locator(".r5-wait").allTextContents()).map((t) => {
    const [, min, sec] = /(?:(\d+) นาที )?(\d+) (?:วิ|วินาที)/.exec(t) ?? [];
    return Number(min ?? 0) * 60 + Number(sec);
  });
const railCount = async (page: Page) => Number(await inbox(page).locator(".n").textContent());

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await inbox(page).click();
  await expect(page.getByRole("heading", { name: "คำขอที่รออนุมัติ" })).toBeVisible();
});

test("FR-STAT-04_TC-STAT-004_wait_counter_grows_on_ask_page", async ({ page }) => {
  const first = (await waits(page))[0];

  await expect.poll(async () => (await waits(page))[0], { timeout: 5000 }).toBeGreaterThan(first);

  await expect(cards(page).first().locator(".ah svg")).toBeVisible();
});

test("FR-STAT-08_TC-STAT-008_one_click_from_every_page_all_sources_longest_wait_first", async ({ page }) => {
  for (const open of [
    async () => page.getByRole("button", { name: "แชตใหม่" }).click(),
    async () => page.getByRole("button", { name: "ตั้งค่า", exact: true }).click(),
  ]) {
    await open();
    await inbox(page).click();

    await expect(cards(page)).toHaveCount(7);
  }
  const list = await waits(page);
  expect(list).toEqual([...list].sort((a, b) => b - a));
  expect(await railCount(page)).toBe(7);
});

test("FR-STAT-08_TC-STAT-013_batch_level_1_shows_list_cancel_keeps_confirm_approves_once", async ({ page }) => {
  await page.getByRole("button", { name: "อนุมัติทั้งหมดที่ความเสี่ยงระดับ 1" }).click();
  const dialog = page.getByRole("dialog", { name: "อนุมัติครั้งเดียว 3 รายการ ความเสี่ยงระดับ 1?" });

  await expect(dialog.locator("li")).toHaveCount(3);
  await expect(dialog).not.toContainText("เขียนไฟล์");
  await expect(dialog).not.toContainText("อินเทอร์เน็ต");

  await dialog.getByRole("button", { name: "ยกเลิก" }).click();
  await expect(cards(page)).toHaveCount(7);

  await page.getByRole("button", { name: "อนุมัติทั้งหมดที่ความเสี่ยงระดับ 1" }).click();
  await dialog.getByRole("button", { name: "อนุมัติ 3 รายการ" }).click();

  await expect(cards(page)).toHaveCount(4);
  await expect(cards(page).filter({ hasText: "ขอเขียนไฟล์ 3 ไฟล์" })).toBeVisible();
  expect(await railCount(page)).toBe(4);
  expect(await page.evaluate(() => JSON.parse(localStorage.getItem("ask.audit") ?? "[]").length)).toBe(1);
});

test("FR-STAT-03_TC-STAT-019_icons_stay_still_while_counter_runs", async ({ page }) => {
  const icon = cards(page).first().locator(".ah svg");
  const first = (await waits(page))[0];

  await cards(page).first().hover();
  await cards(page).first().getByRole("button", { name: "อนุญาตครั้งนี้" }).focus();

  expect(await icon.evaluate((el) => el.getAnimations({ subtree: true }).length)).toBe(0);
  await expect.poll(async () => (await waits(page))[0], { timeout: 5000 }).toBeGreaterThan(first);
});

test("FR-STAT-04_TC-STAT-020_decided_in_other_window_shows_message_and_leaves_list", async ({ page, context }) => {
  const other = await context.newPage();
  await other.goto("/");
  await inbox(other).click();
  await cards(other).filter({ hasText: "ขอเขียนไฟล์ 3 ไฟล์" }).getByRole("button", { name: "อนุญาตครั้งนี้" }).click();

  await cards(page).filter({ hasText: "ขอเขียนไฟล์ 3 ไฟล์" }).getByRole("button", { name: "อนุญาตครั้งนี้" }).click();

  await expect(page.getByRole("status")).toContainText(/รายการนี้ตัดสินไปแล้ว \(อนุญาต เมื่อ \d\d:\d\d\)/);
  await expect(cards(page)).toHaveCount(6);
});

test("FR-STAT-08_TC-STAT-024_batch_skips_item_decided_elsewhere_and_keeps_network_item", async ({ page, context }) => {
  await page.getByRole("button", { name: "อนุมัติทั้งหมดที่ความเสี่ยงระดับ 1" }).click();
  const other = await context.newPage();
  await other.goto("/");
  await inbox(other).click();
  await cards(other).filter({ hasText: "ขอดูสถานะการแก้ไข" }).getByRole("button", { name: "อนุญาตครั้งนี้" }).click();

  await page.getByRole("button", { name: "อนุมัติ 3 รายการ" }).click();

  await expect(page.getByRole("status")).toContainText("ขอดูสถานะการแก้ไขในโฟลเดอร์งาน: รายการนี้ตัดสินไปแล้ว");
  await expect(page.getByRole("status")).toContainText("อนุมัติแล้ว 2 รายการ");
  await expect(cards(page).filter({ hasText: "ตรวจเวอร์ชันแพ็กเกจ" })).toBeVisible();
  expect(await page.evaluate(() => JSON.parse(localStorage.getItem("ask.audit") ?? "[]"))).toHaveLength(1);
});

test("FR-STAT-08_TC-STAT-008_header_has_first_request_button_tabs_and_no_chat_top_bar", async ({ page }) => {
  await expect(page.locator("header.hhead")).toHaveCount(0);
  const tabs = page.getByRole("tablist", { name: "หน้าที่ดูว่างานไปถึงไหน" }).getByRole("tab");
  await expect(tabs).toHaveCount(6);
  await expect(tabs.nth(1)).toHaveAttribute("aria-selected", "true");

  await page.getByRole("button", { name: "อนุญาตคำขอแรก" }).click();

  await expect(cards(page)).toHaveCount(6);
  await expect(cards(page).filter({ hasText: "ขอสิทธิ์ผู้ดูแลระบบครั้งเดียว" })).toHaveCount(0);
  await tabs.nth(0).click();
  await expect(page.getByRole("heading", { name: "งานที่กำลังทำ" })).toBeVisible();
});

test("FR-STAT-08_TC-STAT-013_write_queue_bar_shows_diff_and_approves_only_writes_after_confirm", async ({ page }) => {
  const bar = page.locator(".r5-wq");
  await expect(bar).toContainText("คิวการเขียนที่รออนุมัติ");
  await expect(bar).toContainText("1 คำขอ · 2 ไฟล์");
  await expect(cards(page).filter({ hasText: "ขอเขียนไฟล์ 3 ไฟล์" }).locator(".r5-diff")).toHaveCount(2);
  await expect(page.locator(".r5-dp").first()).toContainText("+5 −0");

  await bar.getByRole("button", { name: "อนุมัติทั้งชุด" }).click();
  await expect(cards(page)).toHaveCount(7);
  await page.getByRole("dialog").getByRole("button", { name: "อนุมัติทั้งชุด" }).click();

  await expect(cards(page)).toHaveCount(6);
  await expect(bar).toHaveCount(0);
});
