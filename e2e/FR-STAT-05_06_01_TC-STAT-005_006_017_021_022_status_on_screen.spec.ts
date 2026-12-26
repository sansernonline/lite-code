import { expect, test, type Locator, type Page } from "@playwright/test";

const rail = (page: Page) => page.getByRole("navigation", { name: "เมนูหลัก" });
const row = (page: Page, title: string) => rail(page).locator(".ag-rw").filter({ hasText: title });
const mark = (page: Page, title: string): Locator => row(page, title).locator(".st");
const unseenRows = (page: Page) => rail(page).locator(".ag-row small", { hasText: "เสร็จ ยังไม่ได้ดู" });
const inbox = (page: Page) => rail(page).getByRole("button", { name: /^รออนุมัติ/ });
const openChat = (page: Page, title: string) => row(page, title).locator(".ag-row").click();
const drive = (page: Page, call: string) => page.evaluate(`window.__mockStatus.${call}`);

const PARENT = "แก้บั๊กหน้า login";
const EXPIRED_MESSAGE =
  "ทำต่อไม่ได้ทันที: สิทธิ์โฟลเดอร์ ~/work/erp หมดอายุ — ให้สิทธิ์ใหม่ที่หน้า “โฟลเดอร์และสิทธิ์ไฟล์” แล้วกดทำต่อ";

test.beforeEach(async ({ page }) => {
  await page.goto("/?mock=status");
  await expect(rail(page)).toBeVisible();
});

test("FR-STAT-05_TC-STAT-005_done_unseen_text_goes_away_when_the_chat_is_opened", async ({ page }) => {
  await expect(row(page, "เลือกไลบรารีกราฟ")).toContainText("เสร็จ ยังไม่ได้ดู");

  await openChat(page, "เลือกไลบรารีกราฟ");

  await expect(row(page, "เลือกไลบรารีกราฟ")).not.toContainText("เสร็จ ยังไม่ได้ดู");
  await expect(mark(page, "เลือกไลบรารีกราฟ")).toHaveAttribute("data-status", "idle");
});

test("FR-STAT-05_TC-STAT-021_finish_while_open_shows_no_dot_and_opened_chat_never_comes_back", async ({ page }) => {
  await openChat(page, "ร่างอีเมลตอบลูกค้า");
  await drive(page, 'finish("c4")');
  await expect(mark(page, "ร่างอีเมลตอบลูกค้า")).toHaveAttribute("data-status", "idle");

  await drive(page, 'finish("c14")');
  await expect(unseenRows(page)).toHaveCount(2);

  await openChat(page, "เลือกไลบรารีกราฟ");
  await expect(unseenRows(page)).toHaveCount(1);
  await openChat(page, "ร่างอีเมลตอบลูกค้า");
  await page.getByRole("button", { name: "ตั้งค่า", exact: true }).click();

  await expect(unseenRows(page)).toHaveCount(1);
  await expect(row(page, "เลือกไลบรารีกราฟ")).not.toContainText("เสร็จ ยังไม่ได้ดู");
});

test("FR-STAT-06_TC-STAT-006_parent_with_3_running_agents_and_1_approval_shows_waiting_approval", async ({ page }) => {
  const parent = "ทำหน้ารายงานยอดขาย";

  await expect(row(page, parent)).toContainText("รออนุมัติ");
  await expect(row(page, parent)).not.toContainText("กำลังทำ");
  await expect(mark(page, parent)).toHaveAttribute("data-status", "awaiting_approval");

  await inbox(page).click();
  for (const title of [
    "ขอสิทธิ์ผู้ดูแลระบบครั้งเดียว",
    "ขอดูสถานะการแก้ไขในโฟลเดอร์งาน",
    "ขอตรวจเวอร์ชันแพ็กเกจจากอินเทอร์เน็ต",
  ]) {
    await page
      .locator("article.apv")
      .filter({ hasText: title })
      .getByRole("button", { name: "อนุญาตครั้งนี้" })
      .click();
  }
  await expect(mark(page, parent)).toHaveAttribute("data-status", "running");
});

test("FR-STAT-06_TC-STAT-022_parent_status_follows_the_urgency_order_as_children_resolve", async ({ page }) => {
  const shows = async (status: string, label: string) => {
    await expect(mark(page, PARENT)).toHaveAttribute("data-status", status);
    await expect(mark(page, PARENT)).toHaveAttribute("title", label);
  };

  await shows("awaiting_decision", "รอการตัดสินใจ");
  await drive(page, 'set("c12-w5", "running")');
  await shows("failed", "ล้มเหลว");
  await drive(page, 'remove("c12-w4")');
  await shows("blocked_external", "ติดขัดจากภายนอก");
  await drive(page, 'finish("c12-w3")');
  await shows("running", "กำลังทำงาน");
  await drive(page, 'remove("c12-w2")');
  await drive(page, 'remove("c12-w3")');
  await drive(page, 'remove("c12-w5")');
  await shows("running", "กำลังทำงาน");
});

test("FR-STAT-01_TC-STAT-017_resume_refused_when_folder_grant_expired_keeps_paused_everywhere", async ({ page }) => {
  const task = "ไล่หาสาเหตุหน้าจอค้าง";
  await openChat(page, task);
  await page.getByRole("button", { name: "แผงภาพรวม", exact: true }).click();
  const panel = page.getByRole("complementary", { name: "ภาพรวม" });
  await expect(panel).toContainText("หยุดชั่วคราว");

  await panel.getByRole("button", { name: "ทำต่อ" }).click();

  await expect(panel.getByRole("status")).toHaveText(EXPIRED_MESSAGE);
  await expect(mark(page, task)).toHaveAttribute("data-status", "paused");
  await expect(mark(page, task)).toHaveAttribute("title", "หยุดชั่วคราว");
  await expect(panel).toContainText("หยุดชั่วคราว");
  await page.keyboard.press("ControlOrMeta+k");
  await page.getByRole("button", { name: "ความหมายของจุดสถานะ" }).click();
  await expect(page.locator('.legend tr[data-status="paused"] .st')).toContainText("หยุดชั่วคราว");
});
