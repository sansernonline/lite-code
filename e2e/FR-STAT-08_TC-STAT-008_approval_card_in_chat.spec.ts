import { expect, test, type Page } from "@playwright/test";

const rail = (page: Page) => page.getByRole("navigation", { name: "เมนูหลัก" });
const row = (page: Page, title: string) => rail(page).locator(".ag-rw").filter({ hasText: title });
const inbox = (page: Page) => rail(page).getByRole("button", { name: /^รออนุมัติ/ });
const railCount = async (page: Page) => Number(await inbox(page).locator(".n").textContent());
const card = (page: Page) => page.getByRole("group", { name: "คำขออนุญาต" });
const openChat = (page: Page, title: string) => row(page, title).locator(".ag-row").click();

test.beforeEach(async ({ page }) => {
  await page.goto("/?mock=status");
  await expect(rail(page)).toBeVisible();
});

test("FR-STAT-08_TC-STAT-008_approval_card_in_chat_and_ask_page_share_one_list", async ({ page }) => {
  await openChat(page, "ย้าย billing service ไป Rust");
  await expect(card(page)).toContainText("ขอเขียนไฟล์ 3 ไฟล์");
  await expect(card(page)).toContainText("ยังมีอีก 3 คำขอ");
  expect(await railCount(page)).toBe(7);

  await card(page).getByRole("button", { name: "อนุญาต", exact: true }).click();

  expect(await railCount(page)).toBe(6);
  await expect(card(page)).not.toContainText("ขอเขียนไฟล์ 3 ไฟล์");
  await card(page).getByRole("button", { name: "ดูทั้งหมด" }).click();
  await expect(page.locator("article.apv")).toHaveCount(6);
  await page
    .locator("article.apv")
    .filter({ hasText: "ขอรันคำสั่ง 1 คำสั่ง" })
    .getByRole("button", { name: "ไม่อนุญาต" })
    .click();
  expect(await railCount(page)).toBe(5);
  await openChat(page, "ย้าย billing service ไป Rust");
  await expect(card(page)).toContainText("ยังมีอีก 1 คำขอ");
});

test("FR-STAT-08_TC-STAT-008_deny_in_chat_card_removes_the_request_everywhere", async ({ page }) => {
  await openChat(page, "ย้าย billing service ไป Rust");

  await card(page).getByRole("button", { name: "ไม่อนุญาต" }).click();

  expect(await railCount(page)).toBe(6);
  await inbox(page).click();
  await expect(page.locator("article.apv").filter({ hasText: "ขอเขียนไฟล์ 3 ไฟล์" })).toHaveCount(0);
});
